//! O núcleo da rede: uma tarefa só guarda todo o estado (sessão com o servidor, conexões com pares,
//! pedidos de conexão em andamento, rede distribuída) e as conexões são tarefas que só leem e
//! escrevem. Nada de trava: o núcleo recebe comandos de fora e avisos das conexões por canais.
//!
//! Comportamento do Nicotine+ seguido (documentação e código como especificação):
//! - conexão com um par: pede o endereço ao servidor; com o endereço, tenta direto e, ao mesmo
//!   tempo, pede ao servidor que o par se conecte a nós (ConnectToPeer); vale o que chegar primeiro;
//!   sem nada em 20 s, desiste;
//! - IP 0.0.0.0 na resposta do endereço quer dizer usuário desconectado;
//! - conexões P paradas há 60 s fecham (a que ainda recebe ou envia uma lista não está parada); D e F não;
//! - queda do servidor: reconecta depois de 5 a 15 s (sorteado), dobrando até 5 min; senha
//!   recusada ou "a conta entrou em outro lugar" não reconectam.

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slsk_proto::campo::Codigo;
use slsk_proto::pares::abertura::{self, Abertura};
use slsk_proto::pares::distribuida::{self, Distribuida};
use slsk_proto::pares::{Par, arquivo};
use slsk_proto::servidor::envio::{self, Envio};
use slsk_proto::servidor::recebe::{self, Recebe};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;
use tracing::{debug, info, warn};

use crate::conexao::{self, Andamento, Aviso, Moldura};
use crate::limites::{Entrantes, Leitura, Orcamento, Pedidos, Vaga};
use crate::porta::{self, Metodo};
use crate::quadro;

const TEMPO_CONEXAO: Duration = Duration::from_secs(10);
const TEMPO_INDIRETO: Duration = Duration::from_secs(20);
const TEMPO_ABERTURA: Duration = Duration::from_secs(30);
const VALIDADE_ENDERECO: Duration = Duration::from_secs(1800);
const TEMPO_TOKEN_ARQUIVO: Duration = Duration::from_secs(60);
const MAX_ESPERA: u64 = 300;
/// Teto de filhos na rede distribuída (o Nicotine+ usa 10 pelo limite de soquetes).
const MAX_FILHOS: u32 = 10;

/// O que é preciso para entrar na rede.
#[derive(Clone)]
pub struct Opcoes {
    pub servidor: String,
    pub porta_servidor: u16,
    pub usuario: String,
    pub senha: String,
    /// primeira e última porta de escuta a tentar
    pub portas: (u16, u16),
    /// abrir a porta no roteador (NAT-PMP/UPnP)
    pub mapear_porta: bool,
    /// IP local a usar (vazio: o da rota padrão)
    pub ip_local: Option<Ipv4Addr>,
    /// Onde a porta de escuta abre. O app usa `UNSPECIFIED` (todas as interfaces: os pares do Soulseek
    /// chegam de fora); testes, exemplos e bancada usam `LOCALHOST`, e o firewall do Windows não pergunta nada.
    pub escuta: Ipv4Addr,
    /// primeira espera antes de reconectar, sorteada nessa faixa (segundos); depois dobra até 5 min
    pub espera: (u64, u64),
    /// segundos esperando a resposta do Login antes de desistir e tentar de novo
    pub espera_login: u64,
    /// conexão entre pares sem receber nem enviar nada por esse tempo é fechada (numa mensagem grande, 16 KiB
    /// recebidos contam como atividade)
    pub ociosa: Duration,
    /// quanto cada 16 KiB nossos podem demorar para sair numa conexão entre pares antes de ela contar como parada
    pub envio_parado: Duration,
}

/// Por que estamos esperando para reconectar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MotivoEspera {
    /// o servidor aceita a conexão mas não responde ao Login
    SemResposta,
    /// a conexão caiu ou não abriu, com o que se sabe do porquê
    Caiu(String),
}

impl std::fmt::Display for MotivoEspera {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SemResposta => f.write_str("sem resposta do servidor"),
            Self::Caiu(m) => f.write_str(m),
        }
    }
}

impl Opcoes {
    /// Servidor oficial, porta 2234, mapeamento ligado, espera de 5 a 15 s (os padrões do Nicotine+).
    pub fn novo(usuario: &str, senha: &str) -> Self {
        Self {
            servidor: slsk_proto::servidor::SERVIDOR.0.into(),
            porta_servidor: slsk_proto::servidor::SERVIDOR.1,
            usuario: usuario.into(),
            senha: senha.into(),
            portas: (2234, 2234),
            mapear_porta: true,
            ip_local: None,
            // escuta-todas: o app de verdade recebe pares de fora
            escuta: Ipv4Addr::UNSPECIFIED,
            espera: (5, 15),
            espera_login: 20,
            ociosa: Duration::from_secs(60),
            envio_parado: Duration::from_secs(180),
        }
    }
}

// sem `Debug` derivado: a senha não pode sair num `{:?}`
impl std::fmt::Debug for Opcoes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Opcoes")
            .field("servidor", &self.servidor)
            .field("porta_servidor", &self.porta_servidor)
            .field("portas", &self.portas)
            .field("mapear_porta", &self.mapear_porta)
            .field("escuta", &self.escuta)
            .finish_non_exhaustive()
    }
}

/// Pedidos à rede.
#[derive(Debug)]
pub enum Comando {
    Conectar(Opcoes),
    /// sai da rede de propósito (sem reconectar)
    Desconectar,
    Servidor(Envio),
    /// manda uma mensagem a um par, abrindo a conexão P se for preciso
    Par {
        usuario: String,
        msg: Par,
    },
    /// abre uma conexão F para enviar um arquivo (somos quem envia)
    AbrirArquivo {
        usuario: String,
        token: u32,
        resposta: oneshot::Sender<Result<ArquivoSaida, String>>,
    },
    /// fecha a conexão P com um usuário (cancelar navegação, por exemplo)
    FecharPar {
        usuario: String,
    },
    Encerrar,
}

/// Conexão F pronta para enviar: o outro lado já disse de onde começar.
#[derive(Debug)]
pub struct ArquivoSaida {
    pub conexao: TcpStream,
    pub offset: u64,
}

/// Conexão F de quem vai nos mandar um arquivo: responda com o offset ([`arquivo::file_offset`])
/// e leia os bytes.
#[derive(Debug)]
pub struct ArquivoEntrada {
    pub usuario: String,
    pub token: u32,
    pub conexao: TcpStream,
}

/// Estado da sessão com o servidor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    Desconectado,
    Conectando,
    Conectado {
        usuario: String,
        ip: Ipv4Addr,
        porta: u16,
        mensagem_do_dia: String,
    },
    /// caiu; tenta de novo em tantos segundos
    Esperando {
        segundos: u64,
        motivo: MotivoEspera,
    },
    /// o servidor recusou o login (sem nova tentativa)
    Recusado {
        motivo: String,
    },
    /// a conta entrou em outro lugar (sem nova tentativa)
    Substituido,
    /// nenhuma porta de escuta livre na faixa
    SemPorta {
        erro: String,
    },
}

/// Onde estamos na rede distribuída.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InfoDistribuida {
    pub pai: Option<String>,
    pub nivel: u32,
    pub raiz: String,
    pub filhos: usize,
    pub max_filhos: u32,
    pub servidor_e_pai: bool,
}

/// O que a rede conta para quem a usa.
#[derive(Debug)]
pub enum Evento {
    Estado(Estado),
    Servidor(Recebe),
    Par {
        usuario: String,
        ip: Ipv4Addr,
        msg: Par,
    },
    /// não deu para falar com o usuário; as mensagens que esperavam voltam
    FalhaPar {
        usuario: String,
        mensagens: Vec<Par>,
        desconectado: bool,
    },
    /// alguém buscou isto (rede distribuída ou servidor)
    Busca {
        usuario: String,
        token: u32,
        termo: String,
    },
    Arquivo(ArquivoEntrada),
    Porta(Result<Metodo, String>),
    Distribuida(InfoDistribuida),
}

/// Ponta para mandar comandos; o núcleo para quando todas as pontas somem ou com `Encerrar`.
#[derive(Clone)]
pub struct Rede {
    tx: mpsc::UnboundedSender<Comando>,
}

impl Rede {
    /// Começa o núcleo (precisa estar dentro de um runtime tokio).
    pub fn iniciar() -> (Rede, mpsc::UnboundedReceiver<Evento>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let (tx_ev, rx_ev) = mpsc::unbounded_channel();
        tokio::spawn(Nucleo::novo(tx_ev).rodar(rx));
        (Rede { tx }, rx_ev)
    }

    pub fn enviar(&self, c: Comando) {
        let _ = self.tx.send(c);
    }

    pub fn servidor(&self, m: impl Into<Envio>) {
        self.enviar(Comando::Servidor(m.into()));
    }

    pub fn par(&self, usuario: &str, m: impl Into<Par>) {
        self.enviar(Comando::Par {
            usuario: usuario.to_owned(),
            msg: m.into(),
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tipo {
    P,
    D,
    F,
}

impl Tipo {
    fn texto(self) -> &'static str {
        match self {
            Tipo::P => "P",
            Tipo::D => "D",
            Tipo::F => "F",
        }
    }
    fn de(t: &str) -> Option<Tipo> {
        match t {
            "P" => Some(Tipo::P),
            "D" => Some(Tipo::D),
            "F" => Some(Tipo::F),
            _ => None,
        }
    }
}

/// Avisos internos (tarefas de conexão, de abertura e de mapeamento).
enum Interno {
    Conexao(Aviso),
    Servidor(Result<TcpStream, String>),
    Entrada {
        stream: TcpStream,
        ip: Ipv4Addr,
        abertura: Abertura,
        vaga: Vaga,
    },
    Conectado {
        init: u64,
        stream: TcpStream,
    },
    Falhou {
        init: u64,
    },
    Porta(Result<Metodo, String>),
}

struct Conn {
    tipo: Option<Tipo>,
    usuario: String,
    ip: Ipv4Addr,
    saida: mpsc::UnboundedSender<Vec<u8>>,
    leitor: AbortHandle,
    andamento: Arc<Andamento>,
    init: Option<u64>,
}

/// Um pedido de conexão com um par, do começo até a conexão existir.
struct Init {
    usuario: String,
    tipo: Tipo,
    fila: Vec<Par>,
    conn: Option<u64>,
    direto: bool,
    indireto: Option<(u32, Instant)>,
    /// respondendo a um ConnectToPeer: abrir com PierceFireWall
    pierce: Option<u32>,
    /// conexão F para enviar
    arquivo: Option<(u32, oneshot::Sender<Result<ArquivoSaida, String>>)>,
    /// endereço dado de antemão (candidatos a pai)
    endereco: Option<SocketAddrV4>,
}

#[derive(Default)]
struct Candidato {
    conn: Option<u64>,
    nivel: Option<i32>,
    raiz: Option<String>,
}

#[derive(Default)]
struct Dist {
    pai: Option<(u64, String)>,
    nivel: u32,
    raiz: String,
    servidor_pai: bool,
    candidatos: HashMap<String, Candidato>,
    filhos: HashMap<String, u64>,
    max_filhos: u32,
    velocidade: u32,
    vel_minima: u32,
    razao: u32,
}

struct Nucleo {
    eventos: mpsc::UnboundedSender<Evento>,
    tx: mpsc::UnboundedSender<Interno>,
    rx: Option<mpsc::UnboundedReceiver<Interno>>,
    opcoes: Option<Opcoes>,
    nosso: String,
    ip_local: Ipv4Addr,
    servidor: Option<u64>,
    conectando: Option<AbortHandle>,
    logado: bool,
    manual: bool,
    espera: i64,
    reconectar_em: Option<Instant>,
    /// prazo da resposta do Login
    login_ate: Option<Instant>,
    escuta: Option<(AbortHandle, u16)>,
    mapeada: Option<Metodo>,
    renovar_em: Option<Instant>,
    conns: HashMap<u64, Conn>,
    inits: HashMap<u64, Init>,
    por_chave: HashMap<(Tipo, String), u64>,
    por_token: HashMap<u32, u64>,
    esperando_endereco: HashMap<String, Vec<u64>>,
    enderecos: HashMap<String, (SocketAddrV4, Instant)>,
    token: u32,
    id: u64,
    dist: Dist,
    entrantes: Entrantes,
    pedidos: Pedidos,
    orcamento: Orcamento,
}

impl Nucleo {
    fn novo(eventos: mpsc::UnboundedSender<Evento>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            eventos,
            tx,
            rx: Some(rx),
            opcoes: None,
            nosso: String::new(),
            ip_local: Ipv4Addr::LOCALHOST,
            servidor: None,
            conectando: None,
            logado: false,
            manual: true,
            espera: -1,
            reconectar_em: None,
            login_ate: None,
            escuta: None,
            mapeada: None,
            renovar_em: None,
            conns: HashMap::new(),
            inits: HashMap::new(),
            por_chave: HashMap::new(),
            por_token: HashMap::new(),
            esperando_endereco: HashMap::new(),
            enderecos: HashMap::new(),
            token: fastrand::u32(1..1 << 30),
            id: 0,
            dist: Dist::default(),
            entrantes: Entrantes::default(),
            pedidos: Pedidos::default(),
            orcamento: Orcamento::default(),
        }
    }

    async fn rodar(mut self, mut comandos: mpsc::UnboundedReceiver<Comando>) {
        let mut internos = self.rx.take().expect("receptor interno");
        let mut relogio = tokio::time::interval(Duration::from_secs(1));
        relogio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                c = comandos.recv() => match c {
                    None | Some(Comando::Encerrar) => break,
                    Some(c) => self.comando(c),
                },
                Some(i) = internos.recv() => self.interno(i),
                _ = relogio.tick() => self.relogio(),
            }
        }
        self.desconectar(true);
    }

    fn emitir(&self, e: Evento) {
        let _ = self.eventos.send(e);
    }

    fn proximo_id(&mut self) -> u64 {
        self.id += 1;
        self.id
    }

    fn proximo_token(&mut self) -> u32 {
        self.token = self.token.wrapping_add(1);
        self.token
    }

    // ---------- comandos ----------

    fn comando(&mut self, c: Comando) {
        match c {
            Comando::Conectar(o) => {
                self.desconectar(false);
                self.opcoes = Some(o);
                self.manual = false;
                self.espera = -1;
                self.conectar_servidor();
            }
            Comando::Desconectar => {
                self.desconectar(true);
                self.emitir(Evento::Estado(Estado::Desconectado));
            }
            Comando::Servidor(m) => self.ao_servidor(m),
            Comando::Par { usuario, msg } => self.enviar_par(usuario, msg),
            Comando::AbrirArquivo {
                usuario,
                token,
                resposta,
            } => {
                if !self.logado {
                    let _ = resposta.send(Err("desconectado do servidor".into()));
                    return;
                }
                let id = self.novo_init(usuario, Tipo::F);
                if let Some(i) = self.inits.get_mut(&id) {
                    i.arquivo = Some((token, resposta));
                }
                self.iniciar(id);
            }
            Comando::FecharPar { usuario } => {
                if let Some(&id) = self.por_chave.get(&(Tipo::P, usuario))
                    && let Some(c) = self.inits.get(&id).and_then(|i| i.conn)
                {
                    self.fechar(c);
                }
            }
            Comando::Encerrar => {}
        }
    }

    fn ao_servidor(&mut self, m: Envio) {
        let Some(id) = self.servidor else { return };
        if !self.logado && !matches!(m, Envio::Login(_)) {
            debug!("mensagem {} descartada: sem login", m.nome());
            return;
        }
        if let Some(c) = self.conns.get(&id) {
            let _ = c.saida.send(m.quadro());
        }
    }

    // ---------- servidor ----------

    fn conectar_servidor(&mut self) {
        let Some(o) = self.opcoes.clone() else { return };
        self.reconectar_em = None;
        self.nosso = o.usuario.clone();
        self.ip_local = o.ip_local.unwrap_or_else(porta::ip_local);
        if self.escuta.is_none()
            && let Err(erro) = self.escutar(o.escuta, o.portas)
        {
            warn!("sem porta de escuta: {erro}");
            self.manual = true;
            self.emitir(Evento::Estado(Estado::SemPorta { erro }));
            return;
        }
        self.emitir(Evento::Estado(Estado::Conectando));
        info!("conectando a {}:{}", o.servidor, o.porta_servidor);
        let tx = self.tx.clone();
        self.conectando = Some(
            tokio::spawn(async move {
                let r = tokio::time::timeout(
                    TEMPO_CONEXAO,
                    TcpStream::connect((o.servidor.as_str(), o.porta_servidor)),
                )
                .await;
                let r = match r {
                    Ok(Ok(s)) => Ok(s),
                    Ok(Err(e)) => Err(e.to_string()),
                    Err(_) => Err("tempo esgotado".into()),
                };
                let _ = tx.send(Interno::Servidor(r));
            })
            .abort_handle(),
        );
    }

    fn escutar(&mut self, ip: Ipv4Addr, (de, ate): (u16, u16)) -> Result<(), String> {
        let mut ultimo = String::from("faixa vazia");
        for p in de..=ate.max(de) {
            // `ip` vem das opções: todas as interfaces no app, loopback nos testes
            let std = match std::net::TcpListener::bind((ip, p)) {
                Ok(l) => l,
                Err(e) => {
                    ultimo = format!("porta {p}: {e}");
                    continue;
                }
            };
            let porta = std.local_addr().map(|a| a.port()).unwrap_or(p);
            std.set_nonblocking(true).map_err(|e| e.to_string())?;
            let l = TcpListener::from_std(std).map_err(|e| e.to_string())?;
            let tx = self.tx.clone();
            let entrantes = self.entrantes.clone();
            let h = tokio::spawn(async move {
                loop {
                    let Ok((s, a)) = l.accept().await else {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        continue;
                    };
                    let ip = conexao::ipv4(a);
                    let Some(vaga) = entrantes.entrar(ip) else {
                        debug!("conexão recusada: já há demais");
                        continue;
                    };
                    conexao::ajustar(&s, false);
                    tokio::spawn(abertura_entrante(s, ip, vaga, tx.clone()));
                }
            });
            info!("escutando na porta {porta}");
            self.escuta = Some((h.abort_handle(), porta));
            return Ok(());
        }
        Err(ultimo)
    }

    fn porta(&self) -> u16 {
        self.escuta.as_ref().map_or(0, |e| e.1)
    }

    fn servidor_conectado(&mut self, s: TcpStream) {
        self.conectando = None;
        conexao::ajustar(&s, true);
        let id = self.proximo_id();
        let ip = s.peer_addr().map(conexao::ipv4).unwrap_or(Ipv4Addr::UNSPECIFIED);
        let laco = conexao::iniciar(id, s, Moldura::Servidor, self.avisos(), None, None);
        self.conns.insert(
            id,
            Conn {
                tipo: None,
                usuario: String::new(),
                ip,
                saida: laco.saida,
                leitor: laco.leitor,
                andamento: laco.andamento,
                init: None,
            },
        );
        self.servidor = Some(id);
        let Some(o) = &self.opcoes else { return };
        self.login_ate = Some(Instant::now() + Duration::from_secs(o.espera_login.max(1)));
        let login = envio::Login::novo(&o.usuario, &o.senha);
        self.ao_servidor(login.into());
        let porta = u32::from(self.porta());
        self.ao_servidor_sempre(envio::SetWaitPort { porta, ofuscada: None }.into());
    }

    /// Manda mesmo antes de o login terminar (só SetWaitPort, que vai junto do Login).
    fn ao_servidor_sempre(&mut self, m: Envio) {
        if let Some(c) = self.servidor.and_then(|id| self.conns.get(&id)) {
            let _ = c.saida.send(m.quadro());
        }
    }

    fn avisos(&self) -> mpsc::UnboundedSender<Aviso> {
        // ponte: as conexões falam `Aviso`, o núcleo recebe `Interno`
        let (tx, mut rx) = mpsc::unbounded_channel::<Aviso>();
        let interno = self.tx.clone();
        tokio::spawn(async move {
            while let Some(a) = rx.recv().await {
                if interno.send(Interno::Conexao(a)).is_err() {
                    break;
                }
            }
        });
        tx
    }

    fn agendar_reconexao(&mut self, motivo: MotivoEspera) {
        let (de, ate) = self.opcoes.as_ref().map_or((5, 15), |o| o.espera);
        self.espera = if self.espera < 0 {
            fastrand::u64(de..=ate.max(de)) as i64
        } else {
            (self.espera * 2).min(MAX_ESPERA as i64)
        };
        let s = self.espera as u64;
        info!("reconectando em {s} s ({motivo})");
        self.reconectar_em = Some(Instant::now() + Duration::from_secs(s));
        self.emitir(Evento::Estado(Estado::Esperando { segundos: s, motivo }));
    }

    fn servidor_caiu(&mut self, motivo: MotivoEspera) {
        let estava = self.logado;
        self.limpar_sessao();
        if self.manual {
            return;
        }
        if estava {
            self.espera = -1;
        }
        self.agendar_reconexao(motivo);
    }

    /// Fecha tudo o que depende da sessão (pares, rede distribuída, pedidos).
    fn limpar_sessao(&mut self) {
        self.logado = false;
        self.login_ate = None;
        if let Some(id) = self.servidor.take() {
            self.fechar_conn_sem_aviso(id);
        }
        let ids: Vec<u64> = self.conns.keys().copied().collect();
        for id in ids {
            self.fechar_conn_sem_aviso(id);
        }
        let inits: Vec<u64> = self.inits.keys().copied().collect();
        for id in inits {
            self.falhar(id, false);
        }
        self.esperando_endereco.clear();
        self.enderecos.clear();
        self.pedidos.limpar();
        let (vel, min, razao) = (self.dist.velocidade, self.dist.vel_minima, self.dist.razao);
        self.dist = Dist {
            velocidade: vel,
            vel_minima: min,
            razao,
            ..Dist::default()
        };
    }

    fn desconectar(&mut self, manual: bool) {
        self.manual = manual || self.manual;
        if let Some(h) = self.conectando.take() {
            h.abort();
        }
        self.reconectar_em = None;
        self.limpar_sessao();
        if let Some((h, porta)) = self.escuta.take() {
            h.abort();
            if let Some(m) = self.mapeada.take() {
                let ip = self.ip_local;
                tokio::spawn(porta::desmapear(ip, porta, m));
            }
        }
        self.renovar_em = None;
    }

    fn quadro_do_servidor(&mut self, codigo: u32, corpo: &[u8]) {
        let msg = match Recebe::decodificar(codigo, corpo) {
            Ok(m) => m,
            Err(e) => {
                warn!("mensagem do servidor {} ilegível: {e}", Recebe::nome_do_codigo(codigo));
                if codigo == 1 {
                    self.manual = true;
                    self.emitir(Evento::Estado(Estado::Recusado {
                        motivo: format!("resposta de login ilegível: {e}"),
                    }));
                    self.limpar_sessao();
                }
                return;
            }
        };
        match msg {
            Recebe::Login(recebe::Login::Aceito {
                mensagem_do_dia, ip, ..
            }) => {
                self.logado = true;
                self.login_ate = None;
                self.espera = -1;
                let porta = self.porta();
                info!("login aceito");
                let (nosso, local) = (self.nosso.clone(), SocketAddrV4::new(self.ip_local, porta));
                self.enderecos.insert(nosso.clone(), (local, Instant::now()));
                self.emitir(Evento::Estado(Estado::Conectado {
                    usuario: nosso,
                    ip,
                    porta,
                    mensagem_do_dia,
                }));
                self.sem_pai();
                if self.opcoes.as_ref().is_some_and(|o| o.mapear_porta) {
                    self.mapear();
                }
            }
            Recebe::Login(recebe::Login::Recusado { motivo, .. }) => {
                warn!("login recusado: {motivo}");
                self.manual = true;
                self.emitir(Evento::Estado(Estado::Recusado { motivo }));
                self.limpar_sessao();
            }
            Recebe::Relogged(_) => {
                warn!("a conta entrou em outro lugar");
                self.manual = true;
                self.emitir(Evento::Estado(Estado::Substituido));
                self.limpar_sessao();
            }
            Recebe::ConnectToPeer(c) => self.pedido_indireto(c),
            Recebe::CantConnectToPeer(c) => {
                if let Some(id) = self.por_token.remove(&c.token) {
                    if let Some(i) = self.inits.get_mut(&id) {
                        i.indireto = None;
                    }
                    self.talvez_falhar(id);
                }
            }
            Recebe::GetPeerAddress(e) => self.endereco(e),
            Recebe::GetUserStatus(s) => {
                if s.status == 0 {
                    self.enderecos.remove(&s.usuario);
                }
                self.emitir(Evento::Servidor(Recebe::GetUserStatus(s)));
            }
            Recebe::WatchUser(w) => {
                if w.usuario == self.nosso {
                    if let Some(d) = &w.dados {
                        self.nova_velocidade(d.estatisticas.velocidade);
                    }
                } else if w.dados.is_none() {
                    self.enderecos.remove(&w.usuario);
                }
                self.emitir(Evento::Servidor(Recebe::WatchUser(w)));
            }
            Recebe::GetUserStats(s) => {
                if s.usuario == self.nosso {
                    self.nova_velocidade(s.estatisticas.velocidade);
                }
                self.emitir(Evento::Servidor(Recebe::GetUserStats(s)));
            }
            Recebe::PossibleParents(p) => self.possiveis_pais(p),
            Recebe::ParentMinSpeed(m) => {
                self.dist.vel_minima = m.velocidade;
                self.atualizar_max_filhos();
            }
            Recebe::ParentSpeedRatio(m) => {
                self.dist.razao = m.razao;
                self.atualizar_max_filhos();
            }
            Recebe::ResetDistributed(_) => {
                info!("o servidor pediu para refazer a rede distribuída");
                if let Some((c, _)) = self.dist.pai.take() {
                    self.fechar_conn_sem_aviso(c);
                }
                let filhos: Vec<u64> = self.dist.filhos.drain().map(|(_, c)| c).collect();
                for c in filhos {
                    self.fechar_conn_sem_aviso(c);
                }
                self.sem_pai();
            }
            Recebe::EmbeddedMessage(m) => {
                if self.dist.pai.is_some() {
                    return;
                }
                if !self.dist.servidor_pai {
                    self.dist.servidor_pai = true;
                    if (self.dist.filhos.len() as u32) < self.dist.max_filhos {
                        self.ao_servidor(envio::AcceptChildren { aceita: true }.into());
                    }
                    self.info_dist();
                }
                let quadro = m.codigo.fechar(&m.mensagem.0);
                self.repassar(&quadro);
                if let Ok(Distribuida::DistribSearch(b)) = Distribuida::decodificar(m.codigo, &m.mensagem.0) {
                    self.emitir(Evento::Busca {
                        usuario: b.usuario,
                        token: b.token,
                        termo: b.termo,
                    });
                }
            }
            Recebe::FileSearch(b) => self.emitir(Evento::Busca {
                usuario: b.usuario,
                token: b.token,
                termo: b.termo,
            }),
            outra => self.emitir(Evento::Servidor(outra)),
        }
    }

    fn mapear(&mut self) {
        let (ip, porta, tx) = (self.ip_local, self.porta(), self.tx.clone());
        self.renovar_em = Some(Instant::now() + porta::RENOVAR);
        tokio::spawn(async move {
            let _ = tx.send(Interno::Porta(porta::mapear(ip, porta).await));
        });
    }

    // ---------- pares ----------

    fn novo_init(&mut self, usuario: String, tipo: Tipo) -> u64 {
        let id = self.proximo_id();
        if tipo != Tipo::F {
            self.por_chave.insert((tipo, usuario.clone()), id);
        }
        self.inits.insert(
            id,
            Init {
                usuario,
                tipo,
                fila: Vec::new(),
                conn: None,
                direto: false,
                indireto: None,
                pierce: None,
                arquivo: None,
                endereco: None,
            },
        );
        id
    }

    fn enviar_par(&mut self, usuario: String, msg: Par) {
        if self.logado {
            self.pedidos.mandando(&usuario, &msg);
        }
        if let Some(&id) = self.por_chave.get(&(Tipo::P, usuario.clone())) {
            let conn = self.inits.get(&id).and_then(|i| i.conn);
            match conn.and_then(|c| self.conns.get_mut(&c)) {
                Some(c) => {
                    c.andamento.andou();
                    let _ = c.saida.send(msg.quadro());
                }
                None => {
                    if let Some(i) = self.inits.get_mut(&id) {
                        i.fila.push(msg);
                    }
                }
            }
            return;
        }
        if !self.logado {
            self.emitir(Evento::FalhaPar {
                usuario,
                mensagens: vec![msg],
                desconectado: false,
            });
            return;
        }
        let id = self.novo_init(usuario, Tipo::P);
        if let Some(i) = self.inits.get_mut(&id) {
            i.fila.push(msg);
        }
        self.iniciar(id);
    }

    /// Endereço conhecido e recente: conecta; senão pergunta ao servidor.
    fn iniciar(&mut self, id: u64) {
        let Some(i) = self.inits.get(&id) else { return };
        let usuario = i.usuario.clone();
        let fixo = i.endereco;
        let conhecido = self.enderecos.get(&usuario).and_then(|(a, quando)| {
            let vencido = usuario != self.nosso && quando.elapsed() > VALIDADE_ENDERECO;
            (a.port() != 0 && !vencido).then_some(*a)
        });
        match fixo.or(conhecido) {
            Some(a) => self.conectar_par(id, a),
            None => {
                let lista = self.esperando_endereco.entry(usuario.clone()).or_default();
                lista.push(id);
                if lista.len() == 1 {
                    self.ao_servidor(envio::GetPeerAddress { usuario }.into());
                }
            }
        }
    }

    fn endereco(&mut self, e: recebe::GetPeerAddress) {
        let desconectado = e.ip.is_unspecified();
        let a = SocketAddrV4::new(e.ip, u16::try_from(e.porta).unwrap_or(0));
        if e.usuario != self.nosso {
            if desconectado || a.port() == 0 {
                self.enderecos.remove(&e.usuario);
            } else {
                self.enderecos.insert(e.usuario.clone(), (a, Instant::now()));
            }
        }
        for id in self.esperando_endereco.remove(&e.usuario).unwrap_or_default() {
            if desconectado {
                self.falhar(id, true);
            } else {
                self.conectar_par(id, a);
            }
        }
        self.emitir(Evento::Servidor(Recebe::GetPeerAddress(e)));
    }

    /// Tenta direto e, se não é resposta a pedido indireto, pede o indireto ao mesmo tempo.
    fn conectar_par(&mut self, id: u64, a: SocketAddrV4) {
        let token = self.proximo_token();
        let Some(i) = self.inits.get_mut(&id) else { return };
        if i.pierce.is_none() {
            i.indireto = Some((token, Instant::now()));
            let pedido = envio::ConnectToPeer {
                token,
                usuario: i.usuario.clone(),
                tipo: i.tipo.texto().into(),
            };
            self.por_token.insert(token, id);
            self.ao_servidor(pedido.into());
        }
        let Some(i) = self.inits.get_mut(&id) else { return };
        if a.port() == 0 || a.ip().is_unspecified() {
            self.talvez_falhar(id);
            return;
        }
        i.direto = true;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match tokio::time::timeout(TEMPO_CONEXAO, TcpStream::connect(a)).await {
                Ok(Ok(stream)) => {
                    conexao::ajustar(&stream, false);
                    let _ = tx.send(Interno::Conectado { init: id, stream });
                }
                _ => {
                    let _ = tx.send(Interno::Falhou { init: id });
                }
            }
        });
    }

    fn pedido_indireto(&mut self, c: recebe::ConnectToPeer) {
        let Some(tipo) = Tipo::de(&c.tipo) else {
            debug!("ConnectToPeer de tipo desconhecido: {:?}", c.tipo);
            return;
        };
        if tipo != Tipo::F && self.por_chave.contains_key(&(tipo, c.usuario.clone())) {
            debug!("ConnectToPeer {} de {} ignorado: já há conexão", c.tipo, c.usuario);
            return;
        }
        let id = self.novo_init(c.usuario.clone(), tipo);
        if let Some(i) = self.inits.get_mut(&id) {
            i.pierce = Some(c.token);
        }
        let a = SocketAddrV4::new(c.ip, u16::try_from(c.porta).unwrap_or(0));
        self.conectar_par(id, a);
    }

    fn falhou_direto(&mut self, id: u64) {
        let Some(i) = self.inits.get_mut(&id) else { return };
        i.direto = false;
        if let Some(token) = i.pierce {
            let usuario = i.usuario.clone();
            self.ao_servidor(envio::CantConnectToPeer { token, usuario }.into());
            self.remover_init(id);
            return;
        }
        self.talvez_falhar(id);
    }

    /// Desiste se não há conexão, nem tentativa direta, nem pedido indireto em aberto.
    fn talvez_falhar(&mut self, id: u64) {
        if let Some(i) = self.inits.get(&id)
            && i.conn.is_none()
            && !i.direto
            && i.indireto.is_none()
        {
            self.falhar(id, false);
        }
    }

    fn remover_init(&mut self, id: u64) -> Option<Init> {
        let i = self.inits.remove(&id)?;
        if self.por_chave.get(&(i.tipo, i.usuario.clone())) == Some(&id) {
            self.por_chave.remove(&(i.tipo, i.usuario.clone()));
        }
        if let Some((t, _)) = i.indireto {
            self.por_token.remove(&t);
        }
        Some(i)
    }

    fn falhar(&mut self, id: u64, desconectado: bool) {
        let Some(mut i) = self.remover_init(id) else { return };
        if let Some(c) = i.conn.take() {
            self.fechar_conn_sem_aviso(c);
        }
        if let Some((_, r)) = i.arquivo.take() {
            let motivo = if desconectado {
                "usuário desconectado"
            } else {
                "não deu para conectar"
            };
            let _ = r.send(Err(motivo.into()));
            return;
        }
        if i.tipo == Tipo::D || i.pierce.is_some() {
            return;
        }
        debug!("sem conexão {} com {}", i.tipo.texto(), i.usuario);
        self.pedidos.desistir(&i.usuario);
        self.emitir(Evento::FalhaPar {
            usuario: i.usuario,
            mensagens: i.fila,
            desconectado,
        });
    }

    /// A conexão do pedido `id` existe (direta, ou o par veio até nós com PierceFireWall).
    fn estabelecer(&mut self, id: u64, stream: TcpStream, abrir: Option<Vec<u8>>, vaga: Option<Vaga>) {
        let Some(i) = self.inits.get_mut(&id) else { return };
        if let Some((t, _)) = i.indireto.take() {
            self.por_token.remove(&t);
        }
        let Some(i) = self.inits.get_mut(&id) else { return };
        i.direto = false;
        let (usuario, tipo, pierce) = (i.usuario.clone(), i.tipo, i.pierce);
        let ip = stream.peer_addr().map(conexao::ipv4).unwrap_or(Ipv4Addr::UNSPECIFIED);
        if tipo == Tipo::F {
            let Some(i) = self.remover_init(id) else { return };
            let ev = self.eventos.clone();
            tokio::spawn(arquivo_pronto(stream, abrir, i.arquivo, usuario, ev, vaga));
            return;
        }
        let cid = self.proximo_id();
        let moldura = if tipo == Tipo::P {
            Moldura::Par(Leitura {
                usuario: usuario.clone(),
                pedidos: self.pedidos.clone(),
                orcamento: self.orcamento.clone(),
            })
        } else {
            Moldura::Distribuida
        };
        let prazo_envio = self.opcoes.as_ref().filter(|_| tipo == Tipo::P).map(|o| o.envio_parado);
        let laco = conexao::iniciar(cid, stream, moldura, self.avisos(), prazo_envio, vaga);
        if let Some(b) = abrir {
            let _ = laco.saida.send(b);
        }
        let Some(i) = self.inits.get_mut(&id) else { return };
        for m in i.fila.drain(..) {
            let _ = laco.saida.send(m.quadro());
        }
        i.conn = Some(cid);
        self.conns.insert(
            cid,
            Conn {
                tipo: Some(tipo),
                usuario: usuario.clone(),
                ip,
                saida: laco.saida,
                leitor: laco.leitor,
                andamento: laco.andamento,
                init: Some(id),
            },
        );
        if tipo == Tipo::D {
            if let Some(c) = self.dist.candidatos.get_mut(&usuario) {
                c.conn = Some(cid);
            } else if pierce.is_some() {
                // respondemos ao pedido de alguém que quer ser nosso filho
                self.aceitar_filho(cid, usuario);
            }
        }
    }

    fn conectado(&mut self, id: u64, stream: TcpStream) {
        let Some(i) = self.inits.get(&id) else { return };
        if i.conn.is_some() {
            // a conexão indireta chegou antes
            return;
        }
        let abrir = match i.pierce {
            Some(token) => Abertura::from(abertura::PierceFireWall { token }).quadro(),
            None => Abertura::from(abertura::PeerInit::novo(&self.nosso, i.tipo.texto())).quadro(),
        };
        self.estabelecer(id, stream, Some(abrir), None);
    }

    fn entrada(&mut self, stream: TcpStream, ip: Ipv4Addr, a: Abertura, vaga: Vaga) {
        match a {
            Abertura::PierceFireWall(p) => {
                let Some(id) = self.por_token.remove(&p.token) else {
                    debug!("PierceFireWall com token vencido {}", p.token);
                    return;
                };
                let tem_conn = self.inits.get(&id).is_some_and(|i| i.conn.is_some());
                if tem_conn {
                    return;
                }
                self.estabelecer(id, stream, None, Some(vaga));
            }
            Abertura::PeerInit(p) => {
                let Some(tipo) = Tipo::de(&p.tipo) else { return };
                if p.usuario.is_empty()
                    || p.usuario.len() > 256
                    || p.usuario == "server"
                    || p.usuario.chars().any(char::is_control)
                {
                    debug!("PeerInit com nome inválido de {ip}");
                    return;
                }
                match tipo {
                    Tipo::F => {
                        let ev = self.eventos.clone();
                        tokio::spawn(arquivo_pronto(stream, None, None, p.usuario, ev, Some(vaga)));
                    }
                    Tipo::P => {
                        // substitui a conexão que houver, levando as mensagens que esperavam
                        let id = match self.por_chave.get(&(Tipo::P, p.usuario.clone())).copied() {
                            Some(id) => {
                                if let Some(c) = self.inits.get_mut(&id).and_then(|i| i.conn.take()) {
                                    self.fechar_conn_sem_aviso(c);
                                }
                                id
                            }
                            None => self.novo_init(p.usuario.clone(), Tipo::P),
                        };
                        self.estabelecer(id, stream, None, Some(vaga));
                    }
                    Tipo::D => {
                        if self.dist.candidatos.contains_key(&p.usuario) {
                            let id = match self.por_chave.get(&(Tipo::D, p.usuario.clone())).copied() {
                                Some(id) if self.inits.get(&id).is_some_and(|i| i.conn.is_some()) => return,
                                Some(id) => id,
                                None => self.novo_init(p.usuario.clone(), Tipo::D),
                            };
                            self.estabelecer(id, stream, None, Some(vaga));
                            return;
                        }
                        if !self.pode_aceitar_filho(&p.usuario) {
                            return;
                        }
                        let id = self.novo_init(p.usuario.clone(), Tipo::D);
                        self.estabelecer(id, stream, None, Some(vaga));
                        let cid = self.inits.get(&id).and_then(|i| i.conn);
                        if let Some(cid) = cid {
                            self.aceitar_filho(cid, p.usuario);
                        }
                    }
                }
            }
            Abertura::Desconhecida { codigo, .. } => {
                debug!("abertura desconhecida {codigo} de {ip}");
            }
        }
    }

    fn quadro_de_par(&mut self, cid: u64, codigo: u32, corpo: &[u8]) {
        let Some(c) = self.conns.get_mut(&cid) else { return };
        c.andamento.andou();
        let (usuario, ip) = (c.usuario.clone(), c.ip);
        if !self.pedidos.chegou(&usuario, codigo) {
            // nem abre: a lista descompactada ocupa muito mais do que o que chegou
            debug!("{} de {usuario} sem termos pedido", Par::nome_do_codigo(codigo));
            return;
        }
        match Par::decodificar(codigo, corpo) {
            Ok(Par::Desconhecida { codigo, .. }) => {
                debug!("mensagem P desconhecida {codigo} de {usuario}");
            }
            Ok(msg) => self.emitir(Evento::Par { usuario, ip, msg }),
            Err(e) => debug!("mensagem P {} de {usuario} ilegível: {e}", Par::nome_do_codigo(codigo)),
        }
    }

    // ---------- conexões ----------

    fn fechar_conn_sem_aviso(&mut self, id: u64) {
        if let Some(c) = self.conns.remove(&id) {
            c.leitor.abort();
            if let Some(init) = c.init
                && self.inits.get(&init).is_some_and(|i| i.conn == Some(id))
            {
                self.remover_init(init);
            }
        }
    }

    fn fechar(&mut self, id: u64) {
        let Some(c) = self.conns.get(&id) else { return };
        let (tipo, usuario) = (c.tipo, c.usuario.clone());
        self.fechar_conn_sem_aviso(id);
        if self.servidor == Some(id) {
            self.servidor = None;
            self.servidor_caiu(MotivoEspera::Caiu("conexão perdida".into()));
            return;
        }
        if tipo == Some(Tipo::D) {
            if self.dist.pai.as_ref().is_some_and(|(p, _)| *p == id) {
                info!("o pai da rede distribuída saiu");
                self.sem_pai();
            } else if self.dist.filhos.get(&usuario) == Some(&id) {
                self.remover_filho(&usuario);
            } else if let Some(c) = self.dist.candidatos.get_mut(&usuario)
                && c.conn == Some(id)
            {
                c.conn = None;
            }
        }
    }

    fn interno(&mut self, i: Interno) {
        match i {
            Interno::Conexao(Aviso::Quadro {
                id,
                codigo,
                corpo,
                conta: _conta,
            }) => {
                if self.servidor == Some(id) {
                    self.quadro_do_servidor(codigo, &corpo);
                    return;
                }
                match self.conns.get(&id).and_then(|c| c.tipo) {
                    Some(Tipo::P) => self.quadro_de_par(id, codigo, &corpo),
                    Some(Tipo::D) => self.quadro_distribuido(id, codigo as u8, &corpo),
                    _ => {}
                }
            }
            Interno::Conexao(Aviso::Fechou { id }) => self.fechar(id),
            Interno::Servidor(Ok(s)) => {
                if self.manual {
                    return;
                }
                info!("conectado ao servidor; entrando");
                self.servidor_conectado(s);
            }
            Interno::Servidor(Err(e)) => {
                self.conectando = None;
                warn!("sem conexão com o servidor: {e}");
                if !self.manual {
                    self.agendar_reconexao(MotivoEspera::Caiu(e));
                }
            }
            Interno::Entrada {
                stream,
                ip,
                abertura,
                vaga,
            } => {
                if self.logado {
                    self.entrada(stream, ip, abertura, vaga);
                }
            }
            Interno::Conectado { init, stream } => self.conectado(init, stream),
            Interno::Falhou { init } => self.falhou_direto(init),
            Interno::Porta(r) => {
                match &r {
                    Ok(m) => {
                        info!("porta {} aberta no roteador por {}", self.porta(), m.nome());
                        self.mapeada = Some(*m);
                    }
                    Err(e) => info!("não deu para abrir a porta no roteador: {e}"),
                }
                self.emitir(Evento::Porta(r));
            }
        }
    }

    fn relogio(&mut self) {
        let agora = Instant::now();
        if self.reconectar_em.is_some_and(|t| t <= agora) && !self.manual {
            self.conectar_servidor();
        }
        if !self.logado && self.login_ate.is_some_and(|t| t <= agora) {
            warn!("o servidor não respondeu ao login");
            self.servidor_caiu(MotivoEspera::SemResposta);
        }
        if self.logado && self.renovar_em.is_some_and(|t| t <= agora) {
            self.mapear();
        }
        let vencidos: Vec<(u32, u64)> = self
            .inits
            .iter()
            .filter_map(|(id, i)| {
                i.indireto
                    .filter(|(_, t)| agora.duration_since(*t) >= TEMPO_INDIRETO)
                    .map(|(tok, _)| (tok, *id))
            })
            .collect();
        for (tok, id) in vencidos {
            self.por_token.remove(&tok);
            if let Some(i) = self.inits.get_mut(&id) {
                i.indireto = None;
            }
            self.talvez_falhar(id);
        }
        let Some(prazo) = self.opcoes.as_ref().map(|o| o.ociosa) else {
            return;
        };
        let ociosas: Vec<u64> = self
            .conns
            .iter()
            .filter(|(_, c)| c.tipo == Some(Tipo::P) && c.andamento.ociosa(prazo))
            .map(|(id, c)| {
                debug!("conexão {id}: parada há {:?}, fechada", c.andamento.parada_ha());
                *id
            })
            .collect();
        for id in ociosas {
            self.fechar(id);
        }
    }

    // ---------- rede distribuída ----------

    fn info_dist(&self) {
        self.emitir(Evento::Distribuida(InfoDistribuida {
            pai: self.dist.pai.as_ref().map(|(_, n)| n.clone()),
            nivel: self.dist.nivel,
            raiz: self.dist.raiz.clone(),
            filhos: self.dist.filhos.len(),
            max_filhos: self.dist.max_filhos,
            servidor_e_pai: self.dist.servidor_pai,
        }));
    }

    /// Avisa o servidor que estamos sem pai: ele manda candidatos ou passa a mandar as buscas.
    fn sem_pai(&mut self) {
        if !self.logado {
            return;
        }
        self.dist.pai = None;
        self.dist.nivel = 0;
        self.dist.raiz = self.nosso.clone();
        let raiz = self.nosso.clone();
        self.ao_servidor(envio::HaveNoParent { sem_pai: true }.into());
        self.ao_servidor(envio::BranchRoot { usuario: raiz }.into());
        self.ao_servidor(envio::BranchLevel { nivel: 0 }.into());
        self.ao_servidor(envio::AcceptChildren { aceita: false }.into());
        self.info_dist();
    }

    fn possiveis_pais(&mut self, p: recebe::PossibleParents) {
        if self.dist.pai.is_some() {
            return;
        }
        self.fechar_candidatos();
        debug!("{} candidatos a pai", p.pais.len());
        for (usuario, ip, porta) in p.pais {
            if usuario == self.nosso {
                continue;
            }
            self.dist.candidatos.insert(usuario.clone(), Candidato::default());
            if self.por_chave.contains_key(&(Tipo::D, usuario.clone())) {
                continue;
            }
            let id = self.novo_init(usuario, Tipo::D);
            if let Some(i) = self.inits.get_mut(&id) {
                i.endereco = Some(SocketAddrV4::new(ip, u16::try_from(porta).unwrap_or(0)));
            }
            self.iniciar(id);
        }
    }

    fn fechar_candidatos(&mut self) {
        let pai = self.dist.pai.as_ref().map(|(c, _)| *c);
        let nomes: Vec<String> = self.dist.candidatos.keys().cloned().collect();
        for n in nomes {
            let Some(c) = self.dist.candidatos.remove(&n) else {
                continue;
            };
            if let Some(cid) = c.conn
                && Some(cid) != pai
            {
                self.fechar_conn_sem_aviso(cid);
            }
            if let Some(&id) = self.por_chave.get(&(Tipo::D, n.clone()))
                && self.inits.get(&id).is_some_and(|i| i.conn.is_none())
            {
                self.remover_init(id);
            }
        }
    }

    fn adotar_pai(&mut self, usuario: &str) {
        let Some(c) = self.dist.candidatos.get(usuario) else {
            return;
        };
        let (Some(cid), Some(nivel), Some(raiz)) = (c.conn, c.nivel, c.raiz.clone()) else {
            return;
        };
        self.dist.pai = Some((cid, usuario.to_owned()));
        self.dist.nivel = u32::try_from(nivel).unwrap_or(0) + 1;
        self.dist.raiz = raiz.clone();
        self.dist.servidor_pai = false;
        self.fechar_candidatos();
        info!("pai na rede distribuída: nível {}", self.dist.nivel);
        let nivel = self.dist.nivel;
        self.ao_servidor(envio::HaveNoParent { sem_pai: false }.into());
        self.ao_servidor(envio::BranchRoot { usuario: raiz.clone() }.into());
        self.ao_servidor(envio::BranchLevel { nivel }.into());
        if (self.dist.filhos.len() as u32) < self.dist.max_filhos {
            self.ao_servidor(envio::AcceptChildren { aceita: true }.into());
        }
        let q1 = Distribuida::from(distribuida::DistribBranchLevel { nivel: nivel as i32 }).quadro();
        let q2 = Distribuida::from(distribuida::DistribBranchRoot { usuario: raiz }).quadro();
        self.repassar(&q1);
        self.repassar(&q2);
        self.dist.filhos.remove(usuario);
        self.info_dist();
    }

    /// Conferência do Nicotine+: só o pai pode mandar buscas e níveis; sem pai, espera.
    fn status_pai(&self, cid: u64) -> Option<bool> {
        self.dist.pai.as_ref().map(|(p, _)| *p == cid)
    }

    fn quadro_distribuido(&mut self, cid: u64, codigo: u8, corpo: &[u8]) {
        let Some(c) = self.conns.get(&cid) else { return };
        let usuario = c.usuario.clone();
        let msg = match Distribuida::decodificar(codigo, corpo) {
            Ok(m) => m,
            Err(e) => {
                debug!("mensagem D ilegível de {usuario}: {e}");
                return;
            }
        };
        match msg {
            Distribuida::DistribSearch(_) | Distribuida::DistribEmbeddedMessage(_) => {
                let (quadro, busca) = match msg {
                    Distribuida::DistribSearch(b) => (codigo.fechar(corpo), Some(b)),
                    Distribuida::DistribEmbeddedMessage(m) => {
                        let b = match Distribuida::decodificar(m.codigo, &m.mensagem.0) {
                            Ok(Distribuida::DistribSearch(b)) => Some(b),
                            _ => None,
                        };
                        (m.codigo.fechar(&m.mensagem.0), b)
                    }
                    _ => return,
                };
                if self.dist.pai.is_none() {
                    self.adotar_pai(&usuario);
                }
                match self.status_pai(cid) {
                    Some(true) => {
                        self.repassar(&quadro);
                        if let Some(b) = busca
                            && b.identificador == 49
                        {
                            self.emitir(Evento::Busca {
                                usuario: b.usuario,
                                token: b.token,
                                termo: b.termo,
                            });
                        }
                    }
                    Some(false) => self.fechar(cid),
                    None => {}
                }
            }
            Distribuida::DistribBranchLevel(n) => {
                if n.nivel < 0 {
                    self.fechar(cid);
                    return;
                }
                match self.status_pai(cid) {
                    Some(true) => {
                        self.dist.nivel = n.nivel as u32 + 1;
                        let nivel = self.dist.nivel;
                        self.ao_servidor(envio::BranchLevel { nivel }.into());
                        let q = Distribuida::from(distribuida::DistribBranchLevel { nivel: nivel as i32 }).quadro();
                        self.repassar(&q);
                        self.info_dist();
                    }
                    None => {
                        if let Some(c) = self.dist.candidatos.get_mut(&usuario) {
                            c.conn = Some(cid);
                            c.nivel = Some(n.nivel);
                            if n.nivel == 0 {
                                c.raiz = Some(usuario.clone());
                            }
                        }
                    }
                    Some(false) => {
                        if !self.dist.filhos.contains_key(&usuario) {
                            self.fechar(cid);
                        }
                    }
                }
            }
            Distribuida::DistribBranchRoot(r) => {
                if r.usuario.is_empty() || r.usuario.len() > 256 || r.usuario == "server" {
                    self.fechar(cid);
                    return;
                }
                match self.status_pai(cid) {
                    Some(true) => {
                        self.dist.raiz = r.usuario.clone();
                        self.ao_servidor(
                            envio::BranchRoot {
                                usuario: r.usuario.clone(),
                            }
                            .into(),
                        );
                        let q = Distribuida::from(distribuida::DistribBranchRoot { usuario: r.usuario }).quadro();
                        self.repassar(&q);
                        self.info_dist();
                    }
                    None => {
                        if let Some(c) = self.dist.candidatos.get_mut(&usuario) {
                            c.conn = Some(cid);
                            c.raiz = Some(r.usuario);
                        }
                    }
                    Some(false) => {
                        if !self.dist.filhos.contains_key(&usuario) {
                            self.fechar(cid);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn repassar(&self, quadro: &[u8]) {
        for cid in self.dist.filhos.values() {
            if let Some(c) = self.conns.get(cid) {
                let _ = c.saida.send(quadro.to_vec());
            }
        }
    }

    fn pode_aceitar_filho(&self, usuario: &str) -> bool {
        usuario != self.nosso
            && (self.dist.pai.is_some() || self.dist.servidor_pai)
            && !self.dist.filhos.contains_key(usuario)
            && (self.dist.filhos.len() as u32) < self.dist.max_filhos
    }

    fn aceitar_filho(&mut self, cid: u64, usuario: String) {
        if !self.pode_aceitar_filho(&usuario) {
            self.fechar_conn_sem_aviso(cid);
            return;
        }
        let q1 = Distribuida::from(distribuida::DistribBranchLevel {
            nivel: self.dist.nivel as i32,
        })
        .quadro();
        let q2 = Distribuida::from(distribuida::DistribBranchRoot {
            usuario: self.dist.raiz.clone(),
        })
        .quadro();
        if let Some(c) = self.conns.get(&cid) {
            let _ = c.saida.send(q1);
            let _ = c.saida.send(q2);
        }
        self.dist.filhos.insert(usuario, cid);
        if self.dist.filhos.len() as u32 >= self.dist.max_filhos {
            self.ao_servidor(envio::AcceptChildren { aceita: false }.into());
        }
        self.info_dist();
    }

    fn remover_filho(&mut self, usuario: &str) {
        self.dist.filhos.remove(usuario);
        if self.dist.filhos.len() as u32 + 1 == self.dist.max_filhos {
            self.ao_servidor(envio::AcceptChildren { aceita: true }.into());
        }
        self.info_dist();
    }

    fn nova_velocidade(&mut self, v: u32) {
        self.dist.velocidade = v;
        self.atualizar_max_filhos();
    }

    fn atualizar_max_filhos(&mut self) {
        let antes = self.dist.max_filhos;
        let d = &self.dist;
        self.dist.max_filhos = max_filhos(d.velocidade, d.vel_minima, d.razao);
        let n = self.dist.filhos.len() as u32;
        if self.dist.max_filhos <= n && n < antes {
            self.ao_servidor(envio::AcceptChildren { aceita: false }.into());
        }
        if antes != self.dist.max_filhos {
            self.info_dist();
        }
    }
}

/// Quantos filhos podemos ter: velocidade ÷ razão ÷ 100, até 10, se passamos da velocidade mínima.
pub fn max_filhos(velocidade: u32, minima: u32, razao: u32) -> u32 {
    if razao > 0 && velocidade >= minima {
        (velocidade / razao / 100).min(MAX_FILHOS)
    } else {
        0
    }
}

/// Lê a primeira mensagem de uma conexão que chegou e entrega ao núcleo.
async fn abertura_entrante(mut s: TcpStream, ip: Ipv4Addr, vaga: Vaga, tx: mpsc::UnboundedSender<Interno>) {
    let r = tokio::time::timeout(TEMPO_ABERTURA, quadro::ler_curto(&mut s, quadro::LIMITE_CURTO)).await;
    let Ok(Ok((codigo, corpo))) = r else { return };
    let Ok(abertura) = Abertura::decodificar(codigo, &corpo) else {
        return;
    };
    let _ = tx.send(Interno::Entrada {
        stream: s,
        ip,
        abertura,
        vaga,
    });
}

/// Termina de abrir uma conexão F. Enviando (`saida`): manda o token e espera o offset. Recebendo:
/// lê o token que quem envia manda e entrega a conexão.
async fn arquivo_pronto(
    mut s: TcpStream,
    abrir: Option<Vec<u8>>,
    saida: Option<(u32, oneshot::Sender<Result<ArquivoSaida, String>>)>,
    usuario: String,
    eventos: mpsc::UnboundedSender<Evento>,
    // até a transferência começar: quem abre e cala também ocupa um lugar
    _vaga: Option<Vaga>,
) {
    if let Some(b) = abrir
        && s.write_all(&b).await.is_err()
    {
        if let Some((_, r)) = saida {
            let _ = r.send(Err("conexão fechada".into()));
        }
        return;
    }
    match saida {
        Some((token, r)) => {
            let res = async {
                s.write_all(&arquivo::file_transfer_init(token)).await?;
                let offset = s.read_u64_le().await?;
                Ok::<_, std::io::Error>(offset)
            };
            let _ = match tokio::time::timeout(TEMPO_TOKEN_ARQUIVO, res).await {
                Ok(Ok(offset)) => r.send(Ok(ArquivoSaida { conexao: s, offset })),
                Ok(Err(e)) => r.send(Err(e.to_string())),
                Err(_) => r.send(Err("o outro lado não respondeu".into())),
            };
        }
        None => {
            let Ok(Ok(token)) = tokio::time::timeout(TEMPO_TOKEN_ARQUIVO, s.read_u32_le()).await else {
                return;
            };
            let _ = eventos.send(Evento::Arquivo(ArquivoEntrada {
                usuario,
                token,
                conexao: s,
            }));
        }
    }
}
