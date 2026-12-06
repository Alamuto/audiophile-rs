//! O núcleo do cliente: ouve a rede e os pedidos da interface, guarda buscas, wishlist e o resto
//! do estado, e conta o que mudou em [`Evento`]s.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use slsk_net::proto::pares::{FileSearchResponse, Par};
use slsk_net::proto::servidor::envio;
use slsk_net::proto::servidor::recebe::Recebe;
use slsk_net::{Comando, Estado, InfoDistribuida, Opcoes, Rede};
use tokio::sync::mpsc;
use tracing::{debug, info};

use crate::busca::{self, Modo, Resposta, Resultado, Termo};
use crate::config::{ConfigSoulseek, Desejo};
use crate::pais;

/// Limite do histórico de buscas (o do Nicotine+).
const MAX_HISTORICO: usize = 200;

/// O que a interface pede.
#[derive(Debug)]
pub enum Pedido {
    /// entra na rede com esta senha (a configuração já está no cliente)
    Conectar {
        senha: String,
    },
    Desconectar,
    /// configuração nova (feita pela interface)
    Config(Box<ConfigSoulseek>),
    Buscar {
        token: u32,
        termo: String,
        modo: Modo,
    },
    /// para de aceitar resultados (a aba fechou)
    PararBusca {
        token: u32,
    },
    /// manda a mesma busca de novo
    RepetirBusca {
        token: u32,
    },
    AdicionarDesejo {
        termo: String,
    },
    RemoverDesejo {
        termo: String,
    },
    /// busca o desejo agora (fora do intervalo)
    BuscarDesejo {
        termo: String,
    },
    Ausente(bool),
    Encerrar,
}

/// O que o cliente conta.
#[derive(Debug, Clone)]
pub enum Evento {
    Estado(Estado),
    Distribuida(InfoDistribuida),
    Porta(Result<String, String>),
    BuscaIniciada {
        token: u32,
        termo: Termo,
        modo: Modo,
    },
    Resultados {
        token: u32,
        usuario: String,
        resultados: Vec<Resultado>,
    },
    BuscaFalhou {
        token: u32,
        motivo: String,
    },
    /// um item da wishlist foi buscado (automaticamente ou a pedido)
    DesejoBuscado {
        termo: String,
        token: u32,
    },
    /// algo novo apareceu para um item da wishlist
    DesejoEncontrado {
        termo: String,
        quantos: usize,
    },
    /// intervalo da wishlist que o servidor mandou
    IntervaloDesejos(u32),
    /// mensagem do servidor (administração) ou aviso para o registro
    Aviso(String),
    /// a configuração mudou por dentro (histórico, wishlist); a interface grava
    Config(Box<ConfigSoulseek>),
}

struct BuscaAtiva {
    termo: Termo,
    modo: Modo,
    resultados: usize,
    usuarios: HashSet<String>,
    /// item da wishlist (os resultados só valem depois que ele foi buscado)
    desejo: Option<String>,
    ativa: bool,
}

pub(crate) struct Nucleo {
    config: ConfigSoulseek,
    _pasta: PathBuf,
    eventos: async_channel::Sender<Evento>,
    tokens: Arc<AtomicU32>,
    rede: Option<Rede>,
    rede_ev: Option<mpsc::UnboundedReceiver<slsk_net::Evento>>,
    estado: Estado,
    nosso: String,
    buscas: HashMap<u32, BuscaAtiva>,
    /// tokens próprios (buscas em nós mesmos que devem receber resposta)
    proprios: HashSet<u32>,
    frases_excluidas: Vec<String>,
    intervalo_desejos: u32,
    proximo_desejo: Option<Instant>,
    desejo_vez: usize,
}

impl Nucleo {
    pub(crate) fn novo(
        config: ConfigSoulseek,
        pasta: PathBuf,
        eventos: async_channel::Sender<Evento>,
        tokens: Arc<AtomicU32>,
    ) -> Self {
        Self {
            config,
            _pasta: pasta,
            eventos,
            tokens,
            rede: None,
            rede_ev: None,
            estado: Estado::Desconectado,
            nosso: String::new(),
            buscas: HashMap::new(),
            proprios: HashSet::new(),
            frases_excluidas: Vec::new(),
            intervalo_desejos: 0,
            proximo_desejo: None,
            desejo_vez: 0,
        }
    }

    pub(crate) async fn rodar(mut self, mut pedidos: mpsc::UnboundedReceiver<Pedido>) {
        let (rede, ev) = Rede::iniciar();
        self.rede = Some(rede);
        self.rede_ev = Some(ev);
        let mut rede_ev = self.rede_ev.take().expect("eventos da rede");
        let mut relogio = tokio::time::interval(Duration::from_secs(1));
        relogio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                p = pedidos.recv() => match p {
                    None | Some(Pedido::Encerrar) => break,
                    Some(p) => self.pedido(p),
                },
                Some(e) = rede_ev.recv() => self.da_rede(e),
                _ = relogio.tick() => self.relogio(),
            }
        }
        if let Some(r) = &self.rede {
            r.enviar(Comando::Desconectar);
            r.enviar(Comando::Encerrar);
        }
        // dá um instante para o núcleo da rede desfazer o mapeamento de porta
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    fn emitir(&self, e: Evento) {
        let _ = self.eventos.try_send(e);
    }

    fn rede(&self) -> &Rede {
        self.rede.as_ref().expect("rede iniciada")
    }

    fn token(&self) -> u32 {
        self.tokens.fetch_add(1, Ordering::Relaxed)
    }

    fn logado(&self) -> bool {
        matches!(self.estado, Estado::Conectado { .. })
    }

    fn config_mudou(&self) {
        self.emitir(Evento::Config(Box::new(self.config.clone())));
    }

    // ---------- pedidos ----------

    fn pedido(&mut self, p: Pedido) {
        match p {
            Pedido::Conectar { senha } => {
                let c = &self.config;
                let ip_local = c.interface.trim().parse().ok();
                let opcoes = Opcoes {
                    servidor: c.servidor.clone(),
                    porta_servidor: c.porta_servidor,
                    portas: (c.porta_de, c.porta_ate.max(c.porta_de)),
                    mapear_porta: c.mapear_porta,
                    ip_local,
                    ..Opcoes::novo(&c.usuario, &senha)
                };
                self.nosso = c.usuario.clone();
                self.rede().enviar(Comando::Conectar(opcoes));
            }
            Pedido::Desconectar => self.rede().enviar(Comando::Desconectar),
            Pedido::Config(c) => {
                let ausente_mudou = c.ausente != self.config.ausente;
                self.config = *c;
                if ausente_mudou {
                    self.mandar_status();
                }
            }
            Pedido::Buscar { token, termo, modo } => self.buscar(token, &termo, modo),
            Pedido::PararBusca { token } => {
                if let Some(b) = self.buscas.get_mut(&token) {
                    if b.desejo.is_some() {
                        b.ativa = false;
                    } else {
                        self.buscas.remove(&token);
                    }
                }
            }
            Pedido::RepetirBusca { token } => {
                if let Some(b) = self.buscas.get(&token) {
                    let (t, m) = (b.termo.clone(), b.modo.clone());
                    self.enviar_busca(token, &t, &m);
                }
            }
            Pedido::AdicionarDesejo { termo } => {
                let termo = termo.trim().to_owned();
                if termo.is_empty() || self.config.busca.desejos.iter().any(|d| d.termo == termo) {
                    return;
                }
                self.config.busca.desejos.push(Desejo {
                    termo,
                    automatico: true,
                    adicionado: agora(),
                    ..Desejo::default()
                });
                self.config_mudou();
            }
            Pedido::RemoverDesejo { termo } => {
                self.config.busca.desejos.retain(|d| d.termo != termo);
                self.buscas.retain(|_, b| b.desejo.as_deref() != Some(termo.as_str()));
                self.config_mudou();
            }
            Pedido::BuscarDesejo { termo } => self.buscar_desejo(&termo),
            Pedido::Ausente(a) => {
                if self.config.ausente != a {
                    self.config.ausente = a;
                    self.mandar_status();
                    self.config_mudou();
                }
            }
            Pedido::Encerrar => {}
        }
    }

    fn mandar_status(&self) {
        if self.logado() {
            let status = if self.config.ausente { 1 } else { 2 };
            self.rede().servidor(envio::SetStatus { status });
        }
    }

    // ---------- buscas ----------

    fn buscar(&mut self, token: u32, termo: &str, modo: Modo) {
        let t = busca::tratar(termo);
        if t.transmitido.is_empty() {
            self.emitir(Evento::BuscaFalhou {
                token,
                motivo: "busca vazia".into(),
            });
            return;
        }
        if self.config.busca.historico_ligado {
            let h = &mut self.config.busca.historico;
            h.retain(|x| *x != t.limpo);
            h.insert(0, t.limpo.clone());
            h.truncate(MAX_HISTORICO);
            self.config_mudou();
        }
        self.buscas.insert(
            token,
            BuscaAtiva {
                termo: t.clone(),
                modo: modo.clone(),
                resultados: 0,
                usuarios: HashSet::new(),
                desejo: None,
                ativa: true,
            },
        );
        self.emitir(Evento::BuscaIniciada {
            token,
            termo: t.clone(),
            modo: modo.clone(),
        });
        self.enviar_busca(token, &t, &modo);
    }

    fn enviar_busca(&mut self, token: u32, t: &Termo, modo: &Modo) {
        if !self.logado() {
            self.emitir(Evento::BuscaFalhou {
                token,
                motivo: "sem conexão com o Soulseek".into(),
            });
            return;
        }
        let termo = t.transmitido.clone();
        match modo {
            Modo::Global => self.rede().servidor(envio::FileSearch { token, termo }),
            Modo::Desejo => self.rede().servidor(envio::WishlistSearch { token, termo }),
            Modo::Sala(sala) => self.rede().servidor(envio::RoomSearch {
                sala: sala.clone(),
                token,
                termo,
            }),
            Modo::Amigos => {
                for a in &self.config.amigos {
                    self.rede().servidor(envio::UserSearch {
                        usuario: a.nome.clone(),
                        token,
                        termo: termo.clone(),
                    });
                }
            }
            Modo::Usuario(u) => {
                if *u == self.nosso {
                    self.proprios.insert(token);
                }
                self.rede().servidor(envio::UserSearch {
                    usuario: u.clone(),
                    token,
                    termo,
                });
            }
        }
    }

    fn token_do_desejo(&mut self, termo: &str) -> u32 {
        if let Some((t, _)) = self.buscas.iter().find(|(_, b)| b.desejo.as_deref() == Some(termo)) {
            return *t;
        }
        let token = self.token();
        self.buscas.insert(
            token,
            BuscaAtiva {
                termo: busca::tratar(termo),
                modo: Modo::Desejo,
                resultados: 0,
                usuarios: HashSet::new(),
                desejo: Some(termo.to_owned()),
                ativa: false,
            },
        );
        token
    }

    fn buscar_desejo(&mut self, termo: &str) {
        if !self.logado() || !self.config.busca.desejos.iter().any(|d| d.termo == termo) {
            return;
        }
        let token = self.token_do_desejo(termo);
        let t = busca::tratar(termo);
        if let Some(b) = self.buscas.get_mut(&token) {
            b.ativa = true;
        }
        info!("buscando item da wishlist");
        self.enviar_busca(token, &t, &Modo::Desejo);
        self.emitir(Evento::DesejoBuscado {
            termo: termo.to_owned(),
            token,
        });
    }

    /// O próximo item automático da wishlist, em rodízio.
    fn proximo_da_wishlist(&mut self) {
        let autos: Vec<String> = self
            .config
            .busca
            .desejos
            .iter()
            .filter(|d| d.automatico)
            .map(|d| d.termo.clone())
            .collect();
        if autos.is_empty() {
            return;
        }
        let termo = autos[self.desejo_vez % autos.len()].clone();
        self.desejo_vez = self.desejo_vez.wrapping_add(1);
        self.buscar_desejo(&termo);
    }

    fn resultados(&mut self, usuario: String, ip: std::net::Ipv4Addr, r: FileSearchResponse) {
        let ignorado =
            self.config.ignorados.contains(&usuario) || self.config.ips_ignorados.contains_key(&ip.to_string());
        let Some(b) = self.buscas.get_mut(&r.token) else { return };
        if ignorado || !b.ativa {
            return;
        }
        if let Some(d) = &b.desejo
            && self
                .config
                .busca
                .desejos
                .iter()
                .any(|x| x.termo == *d && x.ignorados.contains(&usuario))
        {
            return;
        }
        let resp = Resposta {
            vaga_livre: r.vaga_livre,
            velocidade: r.velocidade,
            fila: r.fila,
            pais: pais::de(ip),
        };
        let max = self.config.busca.max_mostrados as usize;
        let mut novos = Vec::new();
        let listas = [(&r.arquivos, false), (&r.privados, true)];
        for (lista, privado) in listas {
            for a in lista.iter() {
                if b.resultados + novos.len() >= max {
                    break;
                }
                if busca::confere_termo(&b.termo, &a.caminho) {
                    novos.push(Resultado::de_arquivo(a, &usuario, privado, &resp));
                }
            }
        }
        if novos.is_empty() {
            return;
        }
        b.resultados += novos.len();
        b.usuarios.insert(usuario.clone());
        if let Some(d) = b.desejo.clone() {
            let quantos = novos.len();
            self.emitir(Evento::DesejoEncontrado { termo: d, quantos });
        }
        self.emitir(Evento::Resultados {
            token: r.token,
            usuario,
            resultados: novos,
        });
    }

    // ---------- rede ----------

    fn da_rede(&mut self, e: slsk_net::Evento) {
        use slsk_net::Evento as E;
        match e {
            E::Estado(s) => {
                let entrou = matches!(s, Estado::Conectado { .. }) && !self.logado();
                if !matches!(s, Estado::Conectado { .. }) {
                    self.frases_excluidas.clear();
                    self.proprios.clear();
                    self.intervalo_desejos = 0;
                    self.proximo_desejo = None;
                }
                self.estado = s.clone();
                self.emitir(Evento::Estado(s));
                if entrou {
                    self.ao_entrar();
                }
            }
            E::Distribuida(i) => self.emitir(Evento::Distribuida(i)),
            E::Porta(r) => self.emitir(Evento::Porta(r.map(|m| m.nome().to_owned()))),
            E::Servidor(m) => self.do_servidor(m),
            E::Par { usuario, ip, msg } => self.de_par(usuario, ip, msg),
            E::FalhaPar {
                usuario,
                mensagens,
                desconectado,
            } => {
                debug!(
                    "sem conexão com {usuario} ({} mensagens, fora: {desconectado})",
                    mensagens.len()
                );
            }
            E::Busca { usuario, token, termo } => self.pedido_de_busca(&usuario, token, &termo),
            E::Arquivo(_) => {}
        }
    }

    fn ao_entrar(&mut self) {
        self.mandar_status();
        let nosso = self.nosso.clone();
        self.rede().servidor(envio::WatchUser { usuario: nosso });
        self.rede().servidor(envio::CheckPrivileges {});
        self.rede()
            .servidor(envio::SharedFoldersFiles { pastas: 0, arquivos: 0 });
    }

    fn do_servidor(&mut self, m: Recebe) {
        match m {
            Recebe::WishlistInterval(w) => {
                self.intervalo_desejos = w.segundos;
                self.emitir(Evento::IntervaloDesejos(w.segundos));
                if w.segundos > 0 {
                    self.proximo_desejo = Some(Instant::now() + Duration::from_secs(u64::from(w.segundos)));
                }
            }
            Recebe::ExcludedSearchPhrases(f) => {
                self.frases_excluidas = f.frases.iter().map(|x| x.to_lowercase()).collect();
            }
            Recebe::AdminMessage(a) => self.emitir(Evento::Aviso(a.texto)),
            _ => {}
        }
    }

    fn de_par(&mut self, usuario: String, ip: std::net::Ipv4Addr, msg: Par) {
        if let Par::FileSearchResponse(r) = msg {
            self.resultados(usuario, ip, r);
        }
    }

    /// Alguém buscou: a resposta vem na R3.4 (compartilhamento).
    fn pedido_de_busca(&mut self, usuario: &str, token: u32, _termo: &str) {
        if usuario == self.nosso && !self.proprios.remove(&token) {}
    }

    fn relogio(&mut self) {
        if self.logado() && self.intervalo_desejos > 0 && self.proximo_desejo.is_some_and(|t| t <= Instant::now()) {
            self.proximo_desejo = Some(Instant::now() + Duration::from_secs(u64::from(self.intervalo_desejos)));
            self.proximo_da_wishlist();
        }
    }
}

fn agora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}
