//! Servidor Soulseek falso, local, para os testes (critério de aceite da R3). Faz o papel do
//! servidor de verdade no que importa para os clientes: login, endereços, pedidos de conexão
//! indireta, busca pela rede distribuída (manda as buscas às raízes de galho e indica pais a quem
//! está sem), busca em usuário e em sala, status, estatísticas, salas, mensagens privadas,
//! interesses e "a conta entrou em outro lugar". Também permite simular falhas: derrubar um
//! usuário, anunciar uma porta errada (usuário atrás de firewall) e injetar mensagens.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};

use slsk_proto::pares::distribuida::{self, Distribuida};
use slsk_proto::servidor::envio::Envio;
use slsk_proto::servidor::recebe::{self, Recebe};
use slsk_proto::tipos::{Estatisticas, Salas, UsuarioSala, UsuariosSala};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use crate::conexao::{self, Aviso, Moldura};

/// Um usuário conectado ao servidor falso.
struct Sessao {
    conn: u64,
    saida: mpsc::UnboundedSender<Vec<u8>>,
    leitor: AbortHandle,
    ip: Ipv4Addr,
    porta: u32,
    status: u32,
    estatisticas: Estatisticas,
    sem_pai: bool,
    aceita_filhos: bool,
    salas: HashSet<String>,
    gosta: Vec<String>,
    odeia: Vec<String>,
    vigia: HashSet<String>,
}

#[derive(Default)]
struct Sala {
    membros: Vec<String>,
    tickers: BTreeMap<String, String>,
    dono: Option<String>,
    operadores: Vec<String>,
    privada: bool,
}

#[derive(Default)]
struct Estado {
    senhas: HashMap<String, String>,
    sessoes: HashMap<String, Sessao>,
    por_conn: HashMap<u64, String>,
    salas: BTreeMap<String, Sala>,
    portas_falsas: HashMap<String, u32>,
    /// não responde ao Login (servidor mudo); guarda a saída para a conexão ficar aberta
    mudo: bool,
    caladas: Vec<mpsc::UnboundedSender<Vec<u8>>>,
    /// aceita o login de nome novo sem criar a conta (a conta não aparece no WatchUser)
    sem_registro: bool,
    nao_registrados: HashSet<String>,
    /// mensagens privadas para quem estava desconectado
    guardadas: HashMap<String, Vec<recebe::MessageUser>>,
    /// (usuário, nome da mensagem) na ordem em que chegaram
    registro: Vec<(String, String)>,
    proximo_id: u32,
    conn: u64,
    velocidade_minima: u32,
    razao: u32,
    intervalo_wishlist: u32,
    frases: Vec<String>,
}

/// O servidor falso rodando numa porta local.
pub struct ServidorFalso {
    porta: u16,
    estado: Arc<Mutex<Estado>>,
    escuta: AbortHandle,
}

impl Drop for ServidorFalso {
    fn drop(&mut self) {
        self.escuta.abort();
        for s in self.e().sessoes.values() {
            s.leitor.abort();
        }
    }
}

fn mandar(s: &Sessao, m: impl Into<Recebe>) {
    let _ = s.saida.send(m.into().quadro());
}

impl ServidorFalso {
    /// Sobe numa porta livre de 127.0.0.1. Contas novas entram com qualquer senha (e ela fica
    /// valendo), como no servidor de verdade.
    pub async fn iniciar() -> std::io::Result<Self> {
        let l = TcpListener::bind("127.0.0.1:0").await?;
        let porta = l.local_addr()?.port();
        let estado = Arc::new(Mutex::new(Estado {
            velocidade_minima: 0,
            razao: 50,
            intervalo_wishlist: 720,
            ..Estado::default()
        }));
        let est = estado.clone();
        let escuta = tokio::spawn(async move {
            while let Ok((s, a)) = l.accept().await {
                Self::atender(est.clone(), s, a);
            }
        })
        .abort_handle();
        Ok(Self { porta, estado, escuta })
    }

    pub fn porta(&self) -> u16 {
        self.porta
    }

    fn e(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Cadastra uma conta com senha (para testar senha errada).
    pub fn conta(&self, usuario: &str, senha: &str) {
        self.e().senhas.insert(usuario.into(), senha.into());
    }

    /// Servidor mudo: aceita a conexão e nunca responde ao Login.
    pub fn mudo(&self, sim: bool) {
        self.e().mudo = sim;
    }

    /// Aceita o login de um nome novo sem criar a conta: o WatchUser do próprio nome diz que não existe.
    pub fn sem_registro(&self, sim: bool) {
        self.e().sem_registro = sim;
    }

    /// Faz o servidor anunciar outra porta para o usuário: conexões diretas até ele falham.
    pub fn porta_falsa(&self, usuario: &str, porta: u32) {
        self.e().portas_falsas.insert(usuario.into(), porta);
    }

    /// Fecha a conexão do usuário, como uma queda.
    pub fn derrubar(&self, usuario: &str) {
        let mut e = self.e();
        if let Some(s) = e.sessoes.remove(usuario) {
            s.leitor.abort();
            e.por_conn.remove(&s.conn);
        }
    }

    /// Manda uma mensagem do servidor para o usuário.
    pub fn injetar(&self, usuario: &str, m: impl Into<Recebe>) {
        if let Some(s) = self.e().sessoes.get(usuario) {
            mandar(s, m);
        }
    }

    pub fn conectados(&self) -> Vec<String> {
        let mut v: Vec<String> = self.e().sessoes.keys().cloned().collect();
        v.sort();
        v
    }

    /// Nomes das mensagens que o usuário mandou, em ordem.
    pub fn recebidas(&self, usuario: &str) -> Vec<String> {
        self.e()
            .registro
            .iter()
            .filter(|(u, _)| u == usuario)
            .map(|(_, m)| m.clone())
            .collect()
    }

    /// Intervalo da wishlist mandado no login (segundos).
    pub fn intervalo_wishlist(&self, segundos: u32) {
        self.e().intervalo_wishlist = segundos;
    }

    /// Frases que o servidor proíbe nos resultados (mandadas no login).
    pub fn frases_excluidas(&self, frases: &[&str]) {
        self.e().frases = frases.iter().map(|f| (*f).to_owned()).collect();
    }

    /// Velocidade de envio que o servidor diz ter medido para o usuário.
    pub fn velocidade(&self, usuario: &str, v: u32) {
        let mut e = self.e();
        if let Some(s) = e.sessoes.get_mut(usuario) {
            s.estatisticas.velocidade = v;
            let w = recebe::GetUserStats {
                usuario: usuario.into(),
                estatisticas: s.estatisticas,
            };
            mandar(s, w);
        }
    }

    fn atender(estado: Arc<Mutex<Estado>>, s: TcpStream, a: SocketAddr) {
        conexao::ajustar(&s, false);
        let ip = conexao::ipv4(a);
        let (tx, mut rx) = mpsc::unbounded_channel::<Aviso>();
        let id = {
            let mut e = estado.lock().unwrap_or_else(|p| p.into_inner());
            e.conn += 1;
            e.conn
        };
        let laco = conexao::iniciar(id, s, Moldura::Servidor, tx, None, None);
        let (saida, leitor) = (laco.saida, laco.leitor);
        tokio::spawn(async move {
            let mut pendente = Some((saida, leitor));
            while let Some(a) = rx.recv().await {
                let mut e = estado.lock().unwrap_or_else(|p| p.into_inner());
                match a {
                    Aviso::Quadro { codigo, corpo, .. } => {
                        let Ok(m) = Envio::decodificar(codigo, &corpo) else {
                            continue;
                        };
                        let nome = e.por_conn.get(&id).cloned();
                        match (nome, m) {
                            (None, Envio::Login(l)) => {
                                let Some((saida, leitor)) = pendente.take() else {
                                    continue;
                                };
                                e.login(id, l, ip, saida, leitor);
                            }
                            (Some(u), m) => {
                                e.registro.push((u.clone(), m.nome().into()));
                                e.tratar(&u, m);
                            }
                            (None, _) => {}
                        }
                    }
                    Aviso::Fechou { .. } => {
                        if let Some(u) = e.por_conn.remove(&id) {
                            e.saiu(&u);
                        }
                        return;
                    }
                }
            }
        });
    }
}

impl Estado {
    fn login(
        &mut self,
        conn: u64,
        l: slsk_proto::servidor::envio::Login,
        ip: Ipv4Addr,
        saida: mpsc::UnboundedSender<Vec<u8>>,
        leitor: AbortHandle,
    ) {
        let recusa = |motivo: &str| {
            let r = recebe::Login::Recusado {
                motivo: motivo.into(),
                detalhe: None,
            };
            let _ = saida.send(Recebe::from(r).quadro());
        };
        if self.mudo {
            self.caladas.push(saida);
            let _ = leitor;
            return;
        }
        if l.usuario.is_empty() || l.usuario.len() > 30 {
            recusa("INVALIDUSERNAME");
            return;
        }
        if l.senha.is_empty() {
            recusa("EMPTYPASSWORD");
            return;
        }
        match self.senhas.get(&l.usuario) {
            Some(s) if *s != l.senha => {
                recusa("INVALIDPASS");
                return;
            }
            Some(_) => {}
            None if self.sem_registro => {
                self.nao_registrados.insert(l.usuario.clone());
            }
            None => {
                self.senhas.insert(l.usuario.clone(), l.senha.clone());
            }
        }
        if let Some(velha) = self.sessoes.remove(&l.usuario) {
            mandar(&velha, recebe::Relogged {});
            self.por_conn.remove(&velha.conn);
        }
        let s = Sessao {
            conn,
            saida,
            leitor,
            ip,
            porta: 0,
            status: 2,
            estatisticas: Estatisticas::default(),
            sem_pai: false,
            aceita_filhos: false,
            salas: HashSet::new(),
            gosta: Vec::new(),
            odeia: Vec::new(),
            vigia: HashSet::new(),
        };
        mandar(
            &s,
            recebe::Login::aceito("Bem-vindo ao servidor falso", ip, &l.senha, false),
        );
        mandar(
            &s,
            recebe::ParentMinSpeed {
                velocidade: self.velocidade_minima,
            },
        );
        mandar(&s, recebe::ParentSpeedRatio { razao: self.razao });
        mandar(
            &s,
            recebe::WishlistInterval {
                segundos: self.intervalo_wishlist,
            },
        );
        if let Some(guardadas) = self.guardadas.remove(&l.usuario) {
            for m in guardadas {
                mandar(&s, recebe::MessageUser { nova: false, ..m });
            }
        }
        self.por_conn.insert(conn, l.usuario.clone());
        self.sessoes.insert(l.usuario.clone(), s);
        self.status_mudou(&l.usuario, 2);
    }

    fn saiu(&mut self, u: &str) {
        let Some(s) = self.sessoes.remove(u) else { return };
        for sala in s.salas {
            self.sair_da_sala(u, &sala);
        }
        self.status_mudou(u, 0);
    }

    fn status_mudou(&self, u: &str, status: u32) {
        for (nome, s) in &self.sessoes {
            let na_sala = self
                .sessoes
                .get(u)
                .is_some_and(|x| x.salas.iter().any(|r| s.salas.contains(r)));
            if nome != u && (s.vigia.contains(u) || na_sala) {
                mandar(
                    s,
                    recebe::GetUserStatus {
                        usuario: u.into(),
                        status,
                        privilegiado: false,
                    },
                );
            }
        }
    }

    fn porta_de(&self, u: &str) -> Option<(Ipv4Addr, u32)> {
        let s = self.sessoes.get(u)?;
        Some((s.ip, self.portas_falsas.get(u).copied().unwrap_or(s.porta)))
    }

    fn responder(&self, u: &str, m: impl Into<Recebe>) {
        if let Some(s) = self.sessoes.get(u) {
            mandar(s, m);
        }
    }

    fn sessao(&self, u: &str) -> Option<&Sessao> {
        self.sessoes.get(u)
    }

    fn tratar(&mut self, u: &str, m: Envio) {
        match m {
            Envio::SetWaitPort(p) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.porta = p.porta;
                }
            }
            Envio::GetPeerAddress(p) => {
                let (ip, porta) = self.porta_de(&p.usuario).unwrap_or((Ipv4Addr::UNSPECIFIED, 0));
                let r = recebe::GetPeerAddress {
                    usuario: p.usuario,
                    ip,
                    porta,
                    ofuscacao: 0,
                    porta_ofuscada: 0,
                };
                self.responder(u, r);
            }
            Envio::ConnectToPeer(c) => {
                let Some((ip, porta)) = self.porta_de(u) else { return };
                match self.sessao(&c.usuario) {
                    Some(alvo) => mandar(
                        alvo,
                        recebe::ConnectToPeer {
                            usuario: u.into(),
                            tipo: c.tipo,
                            ip,
                            porta,
                            token: c.token,
                            privilegiado: false,
                            ofuscada: Some((0, 0)),
                        },
                    ),
                    None => {
                        self.responder(u, recebe::CantConnectToPeer { token: c.token });
                    }
                }
            }
            Envio::CantConnectToPeer(c) => {
                if let Some(s) = self.sessao(&c.usuario) {
                    mandar(s, recebe::CantConnectToPeer { token: c.token });
                }
            }
            Envio::SetStatus(s) => {
                let status = u32::try_from(s.status).unwrap_or(2);
                if let Some(x) = self.sessoes.get_mut(u) {
                    x.status = status;
                }
                self.status_mudou(u, status);
            }
            Envio::SharedFoldersFiles(c) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.estatisticas.pastas = c.pastas;
                    s.estatisticas.arquivos = c.arquivos;
                }
            }
            Envio::SendUploadSpeed(v) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.estatisticas.velocidade = v.velocidade;
                }
            }
            Envio::WatchUser(w) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.vigia.insert(w.usuario.clone());
                }
                let dados = self
                    .sessao(&w.usuario)
                    .filter(|_| !self.nao_registrados.contains(&w.usuario))
                    .map(|x| recebe::Visto {
                        status: x.status,
                        estatisticas: x.estatisticas,
                        pais: Some(String::new()),
                    });
                let existe = dados.is_some() || self.senhas.contains_key(&w.usuario);
                let dados = dados.or_else(|| {
                    existe.then_some(recebe::Visto {
                        status: 0,
                        estatisticas: Estatisticas::default(),
                        pais: None,
                    })
                });
                let r = recebe::WatchUser {
                    usuario: w.usuario,
                    dados,
                };
                self.responder(u, r);
            }
            Envio::UnwatchUser(w) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.vigia.remove(&w.usuario);
                }
            }
            Envio::GetUserStatus(g) => {
                let status = self.sessao(&g.usuario).map_or(0, |s| s.status);
                let r = recebe::GetUserStatus {
                    usuario: g.usuario,
                    status,
                    privilegiado: false,
                };
                self.responder(u, r);
            }
            Envio::GetUserStats(g) => {
                let estatisticas = self.sessao(&g.usuario).map(|s| s.estatisticas).unwrap_or_default();
                let r = recebe::GetUserStats {
                    usuario: g.usuario,
                    estatisticas,
                };
                self.responder(u, r);
            }
            Envio::FileSearch(b) => self.busca_global(u, b.token, &b.termo),
            Envio::WishlistSearch(b) => self.busca_global(u, b.token, &b.termo),
            Envio::UserSearch(b) => {
                if let Some(alvo) = self.sessao(&b.usuario) {
                    mandar(
                        alvo,
                        recebe::FileSearch {
                            usuario: u.into(),
                            token: b.token,
                            termo: b.termo,
                        },
                    );
                }
            }
            Envio::RoomSearch(b) => {
                let membros = self.salas.get(&b.sala).map(|s| s.membros.clone()).unwrap_or_default();
                for m in membros.iter().filter(|m| *m != u) {
                    if let Some(alvo) = self.sessao(m) {
                        mandar(
                            alvo,
                            recebe::FileSearch {
                                usuario: u.into(),
                                token: b.token,
                                termo: b.termo.clone(),
                            },
                        );
                    }
                }
            }
            Envio::HaveNoParent(h) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.sem_pai = h.sem_pai;
                }
                if h.sem_pai {
                    let pais: Vec<(String, Ipv4Addr, u32)> = self
                        .sessoes
                        .iter()
                        .filter(|(n, s)| *n != u && s.aceita_filhos)
                        .take(10)
                        .filter_map(|(n, _)| self.porta_de(n).map(|(ip, p)| (n.clone(), ip, p)))
                        .collect();
                    if !pais.is_empty() {
                        self.responder(u, recebe::PossibleParents { pais });
                    }
                }
            }
            Envio::AcceptChildren(a) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.aceita_filhos = a.aceita;
                }
            }
            Envio::MessageUser(m) => {
                self.proximo_id += 1;
                let msg = recebe::MessageUser {
                    id: self.proximo_id,
                    quando: agora(),
                    usuario: u.into(),
                    texto: m.texto,
                    nova: true,
                };
                match self.sessao(&m.usuario) {
                    Some(alvo) => mandar(alvo, msg),
                    None => self.guardadas.entry(m.usuario).or_default().push(msg),
                }
            }
            Envio::MessageUsers(m) => {
                for alvo in m.usuarios {
                    self.proximo_id += 1;
                    let msg = recebe::MessageUser {
                        id: self.proximo_id,
                        quando: agora(),
                        usuario: u.into(),
                        texto: m.texto.clone(),
                        nova: true,
                    };
                    if let Some(s) = self.sessao(&alvo) {
                        mandar(s, msg);
                    }
                }
            }
            Envio::JoinRoom(j) => self.entrar_na_sala(u, &j.sala, j.tipo == 1),
            Envio::LeaveRoom(l) => {
                self.sair_da_sala(u, &l.sala);
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.salas.remove(&l.sala);
                    mandar(s, recebe::LeaveRoom { sala: l.sala });
                }
            }
            Envio::SayChatroom(c) => {
                let membros = self.salas.get(&c.sala).map(|s| s.membros.clone()).unwrap_or_default();
                if !membros.iter().any(|m| m == u) {
                    return;
                }
                for m in &membros {
                    if let Some(s) = self.sessao(m) {
                        mandar(
                            s,
                            recebe::SayChatroom {
                                sala: c.sala.clone(),
                                usuario: u.into(),
                                texto: c.texto.clone(),
                            },
                        );
                    }
                }
            }
            Envio::SetRoomTicker(t) => {
                let Some(sala) = self.salas.get_mut(&t.sala) else {
                    return;
                };
                if t.texto.is_empty() {
                    sala.tickers.remove(u);
                } else {
                    sala.tickers.insert(u.into(), t.texto.clone());
                }
                let membros = sala.membros.clone();
                for m in &membros {
                    if let Some(s) = self.sessao(m) {
                        if t.texto.is_empty() {
                            mandar(
                                s,
                                recebe::RoomTickerRemoved {
                                    sala: t.sala.clone(),
                                    usuario: u.into(),
                                },
                            );
                        } else {
                            mandar(
                                s,
                                recebe::RoomTickerAdded {
                                    sala: t.sala.clone(),
                                    usuario: u.into(),
                                    texto: t.texto.clone(),
                                },
                            );
                        }
                    }
                }
            }
            Envio::RoomList(_) => {
                let salas = Salas(
                    self.salas
                        .iter()
                        .filter(|(_, s)| !s.privada)
                        .map(|(n, s)| (n.clone(), s.membros.len() as u32))
                        .collect(),
                );
                let donas = Salas(
                    self.salas
                        .iter()
                        .filter(|(_, s)| s.privada && s.dono.as_deref() == Some(u))
                        .map(|(n, s)| (n.clone(), s.membros.len() as u32))
                        .collect(),
                );
                let r = recebe::RoomList {
                    salas,
                    donas,
                    membro: Salas::default(),
                    operador: Vec::new(),
                };
                self.responder(u, r);
            }
            Envio::AddThingILike(i) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.gosta.push(i.item);
                }
            }
            Envio::RemoveThingILike(i) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.gosta.retain(|x| *x != i.item);
                }
            }
            Envio::AddThingIHate(i) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.odeia.push(i.item);
                }
            }
            Envio::RemoveThingIHate(i) => {
                if let Some(s) = self.sessoes.get_mut(u) {
                    s.odeia.retain(|x| *x != i.item);
                }
            }
            Envio::UserInterests(i) => {
                let (gosta, odeia) = self
                    .sessao(&i.usuario)
                    .map(|s| (s.gosta.clone(), s.odeia.clone()))
                    .unwrap_or_default();
                let r = recebe::UserInterests {
                    usuario: i.usuario,
                    gosta,
                    odeia,
                };
                self.responder(u, r);
            }
            Envio::Recommendations(_) | Envio::GlobalRecommendations(_) => {
                let mut contagem: BTreeMap<String, i32> = BTreeMap::new();
                for (n, s) in &self.sessoes {
                    if n != u {
                        for g in &s.gosta {
                            *contagem.entry(g.clone()).or_default() += 1;
                        }
                    }
                }
                let recomendacoes: Vec<(String, i32)> = contagem.into_iter().collect();
                let global = matches!(m, Envio::GlobalRecommendations(_));
                if let Some(s) = self.sessao(u) {
                    if global {
                        mandar(
                            s,
                            recebe::GlobalRecommendations {
                                recomendacoes,
                                desrecomendacoes: Some(Vec::new()),
                            },
                        );
                    } else {
                        mandar(
                            s,
                            recebe::Recommendations {
                                recomendacoes,
                                desrecomendacoes: Some(Vec::new()),
                            },
                        );
                    }
                }
            }
            Envio::SimilarUsers(_) => {
                let meus = self.sessao(u).map(|s| s.gosta.clone()).unwrap_or_default();
                let usuarios: Vec<(String, u32)> = self
                    .sessoes
                    .iter()
                    .filter(|(n, _)| *n != u)
                    .map(|(n, s)| (n.clone(), s.gosta.iter().filter(|g| meus.contains(g)).count() as u32))
                    .filter(|(_, c)| *c > 0)
                    .collect();
                self.responder(u, recebe::SimilarUsers { usuarios });
            }
            Envio::CheckPrivileges(_) => {
                self.responder(u, recebe::CheckPrivileges { segundos: 0 });
            }
            Envio::ServerPing(_) => {
                self.responder(u, recebe::ServerPing {});
            }
            _ => {}
        }
    }

    /// Busca global: o servidor manda às raízes de galho (quem está sem pai), embutida.
    fn busca_global(&self, u: &str, token: u32, termo: &str) {
        let corpo = Distribuida::from(distribuida::DistribSearch::nova(u, token, termo)).corpo();
        for (n, s) in &self.sessoes {
            if n != u && s.sem_pai {
                mandar(
                    s,
                    recebe::EmbeddedMessage {
                        codigo: 3,
                        mensagem: slsk_proto::campo::Resto(corpo.clone()),
                    },
                );
            }
        }
    }

    fn entrar_na_sala(&mut self, u: &str, nome: &str, privada: bool) {
        let sala = self.salas.entry(nome.to_owned()).or_insert_with(|| Sala {
            privada,
            dono: privada.then(|| u.to_owned()),
            ..Sala::default()
        });
        if sala.privada && sala.dono.as_deref() != Some(u) && !sala.operadores.iter().any(|o| o == u) {
            if let Some(s) = self.sessoes.get(u) {
                mandar(s, recebe::CantCreateRoom { sala: nome.into() });
            }
            return;
        }
        if !sala.membros.iter().any(|m| m == u) {
            sala.membros.push(u.to_owned());
        }
        let membros = sala.membros.clone();
        let tickers: Vec<(String, String)> = sala.tickers.iter().map(|(a, b)| (a.clone(), b.clone())).collect();
        let privada = sala
            .privada
            .then(|| (sala.dono.clone().unwrap_or_default(), sala.operadores.clone()));
        let usuarios = UsuariosSala(
            membros
                .iter()
                .filter_map(|m| {
                    self.sessoes.get(m).map(|s| UsuarioSala {
                        nome: m.clone(),
                        status: s.status,
                        estatisticas: s.estatisticas,
                        vagas_cheias: 0,
                        pais: String::new(),
                    })
                })
                .collect(),
        );
        if let Some(s) = self.sessoes.get_mut(u) {
            s.salas.insert(nome.to_owned());
        }
        let Some(eu) = self.sessoes.get(u) else { return };
        mandar(
            eu,
            recebe::JoinRoom {
                sala: nome.into(),
                usuarios,
                privada,
            },
        );
        mandar(
            eu,
            recebe::RoomTickers {
                sala: nome.into(),
                tickers,
            },
        );
        let (status, estatisticas) = (eu.status, eu.estatisticas);
        for m in membros.iter().filter(|m| *m != u) {
            if let Some(s) = self.sessoes.get(m) {
                mandar(
                    s,
                    recebe::UserJoinedRoom {
                        sala: nome.into(),
                        usuario: u.into(),
                        status,
                        estatisticas,
                        vagas_cheias: 0,
                        pais: String::new(),
                    },
                );
            }
        }
    }

    fn sair_da_sala(&mut self, u: &str, nome: &str) {
        let Some(sala) = self.salas.get_mut(nome) else { return };
        sala.membros.retain(|m| m != u);
        sala.tickers.remove(u);
        let membros = sala.membros.clone();
        if membros.is_empty() && !sala.privada {
            self.salas.remove(nome);
        }
        for m in &membros {
            if let Some(s) = self.sessoes.get(m) {
                mandar(
                    s,
                    recebe::UserLeftRoom {
                        sala: nome.into(),
                        usuario: u.into(),
                    },
                );
            }
        }
    }
}

fn agora() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as u32)
}
