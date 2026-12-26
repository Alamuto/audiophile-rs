//! Comunidade (R3.7): o lado social do Soulseek na interface. Salas, conversas privadas, amigos e
//! interesses; o estado que a tela mostra, as ações e os eventos que chegam do cliente.
//!
//! As conversas guardam no máximo [`MAX_MENSAGENS`] mensagens na memória; o resto fica no histórico
//! em arquivo, que o cliente lê ao abrir.

pub(crate) mod desenho;

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use engine::soulseek::cliente::config::Amigo;
use engine::soulseek::cliente::conversa::{self, Conversa, Linha, MembroSala, MudancaSala};
use engine::soulseek::cliente::transferencia::agora;
use engine::soulseek::{Evento, Pedido, PedidoSocial};
use gpui_kit::component::input::InputState;
use gpui_kit::{AppContext, Context, Entity, ScrollHandle, Window};

use crate::app::{Casca, Tela};
use crate::sons::Som;
use crate::telas::slsk::Aba;

/// Mensagens guardadas por conversa (o histórico inteiro fica no arquivo).
pub const MAX_MENSAGENS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AbaSocial {
    #[default]
    Salas,
    Conversas,
    Amigos,
    Interesses,
}

impl AbaSocial {
    pub const TODAS: [AbaSocial; 4] = [
        AbaSocial::Salas,
        AbaSocial::Conversas,
        AbaSocial::Amigos,
        AbaSocial::Interesses,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            AbaSocial::Salas => tr!("Salas"),
            AbaSocial::Conversas => tr!("Conversas"),
            AbaSocial::Amigos => tr!("Amigos"),
            AbaSocial::Interesses => tr!("Interesses"),
        }
    }

    pub fn icone(self) -> &'static str {
        match self {
            AbaSocial::Salas => "hash",
            AbaSocial::Conversas => "message-circle",
            AbaSocial::Amigos => "users",
            AbaSocial::Interesses => "sparkles",
        }
    }
}

/// Uma mensagem como a tela mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mensagem {
    /// "14:05"
    pub hora: String,
    pub autor: String,
    pub texto: String,
    /// `/me`
    pub acao: bool,
    pub nossa: bool,
    pub mencao: bool,
    /// veio do histórico (aparece mais apagada)
    pub antiga: bool,
    /// aviso da própria tela (entrou, saiu), sem autor
    pub sistema: bool,
}

impl Mensagem {
    fn de_linha(l: Linha, nosso: &str) -> Self {
        Self {
            hora: l.quando.get(11..16).unwrap_or("").to_owned(),
            nossa: !l.autor.is_empty() && l.autor == nosso,
            sistema: l.autor.is_empty(),
            autor: l.autor,
            texto: l.texto,
            acao: l.acao,
            mencao: false,
            antiga: true,
        }
    }

    pub fn nova(quando: u64, autor: &str, texto: &str, nossa: bool, mencao: bool) -> Self {
        let (texto, acao) = match conversa::acao(texto) {
            Some(a) => (a.to_owned(), true),
            None => (texto.to_owned(), false),
        };
        Self {
            hora: conversa::hora_local(quando, "%H:%M"),
            autor: autor.to_owned(),
            texto,
            acao,
            nossa,
            mencao,
            antiga: false,
            sistema: false,
        }
    }

    fn sistema(texto: String) -> Self {
        Self {
            hora: conversa::hora_local(agora(), "%H:%M"),
            autor: String::new(),
            texto,
            acao: false,
            nossa: false,
            mencao: false,
            antiga: false,
            sistema: true,
        }
    }
}

fn empurrar(v: &mut VecDeque<Mensagem>, m: Mensagem) {
    v.push_back(m);
    while v.len() > MAX_MENSAGENS {
        v.pop_front();
    }
}

pub struct Sala {
    pub nome: String,
    pub membros: Vec<MembroSala>,
    pub tickers: Vec<(String, String)>,
    pub mensagens: VecDeque<Mensagem>,
    pub nao_lidas: usize,
    pub mencoes: usize,
    /// (dono, operadores), nas privadas
    pub privada: Option<(String, Vec<String>)>,
    /// quem tem acesso (privadas; chega à parte)
    pub com_acesso: Vec<String>,
}

impl Sala {
    fn ordenar(&mut self) {
        self.membros.sort_by_key(|m| m.nome.to_lowercase());
    }
}

pub struct Privada {
    pub usuario: String,
    pub mensagens: VecDeque<Mensagem>,
    pub nao_lidas: usize,
    /// para ordenar a lista (a mais recente em cima)
    pub ultima: u64,
}

/// Lista de salas do servidor.
#[derive(Default, Clone)]
pub struct ListaSalas {
    pub publicas: Vec<(String, u32)>,
    pub nossas: Vec<(String, u32)>,
    pub membro: Vec<(String, u32)>,
}

/// Item escolhido nas recomendações: (item, quem gosta, o que combina); `None` enquanto chega.
pub type ItemAberto = (String, Option<Vec<String>>, Option<Vec<(String, i32)>>);

pub struct Social {
    pub aba: AbaSocial,
    pub salas: Vec<Sala>,
    /// `None`: o catálogo de salas
    pub sala_sel: Option<usize>,
    pub lista_salas: Option<ListaSalas>,
    pub privadas: Vec<Privada>,
    pub privada_sel: usize,
    /// status conhecido de quem aparece aqui (amigos, conversas)
    pub status: HashMap<String, u32>,
    /// (velocidade, arquivos)
    pub numeros: HashMap<String, (u32, u32)>,
    pub recomendacoes: Option<(bool, Vec<(String, i32)>)>,
    pub semelhantes: Option<Vec<(String, u32)>>,
    /// item escolhido nas recomendações: (item, quem gosta, recomendações parecidas)
    pub item: Option<ItemAberto>,
    pub pedindo_recomendacoes: bool,
    pub historico_pendente: HashMap<String, Vec<Linha>>,
    pub criar_privada: bool,
    /// sala pedida pelo campo: ao entrar, vai para a frente
    pub esperando_sala: Option<String>,
    pub nota_editando: Option<String>,
    pub campo_sala: Entity<InputState>,
    pub campo_msg_sala: Entity<InputState>,
    pub campo_msg_privada: Entity<InputState>,
    pub campo_conversa: Entity<InputState>,
    pub campo_amigo: Entity<InputState>,
    pub campo_interesse: Entity<InputState>,
    pub campo_nota: Entity<InputState>,
    pub campo_convidar: Entity<InputState>,
    pub filtro_salas: Entity<InputState>,
    pub rolagem_sala: ScrollHandle,
    pub rolagem_privada: ScrollHandle,
    /// descer até o fim no próximo quadro (mensagem nova com a conversa no fim, ou troca de conversa)
    pub descer: bool,
    /// mensagens que acabaram de chegar (entram deslizando)
    pub chegou: Option<Instant>,
}

/// Separa um marcador "Mensagem para a sala  (/me age, …)" em (o marcador curto, a dica dos comandos).
/// Assim o campo mostra só o começo (cabe em qualquer largura) e os comandos viram uma linha de dica
/// embaixo dele, com a mesma frase traduzida (nenhum catálogo muda).
pub fn dividir_dica(texto: &str) -> (String, Option<String>) {
    match texto.find('(') {
        Some(i) if i > 0 => {
            let (a, b) = texto.split_at(i);
            let b = b.trim().trim_start_matches('(');
            // a dica vai até o ")" que fecha (o pseudo-idioma da bancada põe enchimento e ⟧ depois dele)
            let b = b.rfind(')').map_or(b, |j| &b[..j]).trim();
            let a = a.trim_end();
            (a.to_owned(), (!b.is_empty()).then(|| b.to_owned()))
        }
        _ => (texto.to_owned(), None),
    }
}

impl Social {
    pub fn novo(window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let campo = |ph: &str, window: &mut Window, cx: &mut Context<Casca>| {
            let ph = dividir_dica(ph).0;
            cx.new(|cx| InputState::new(window, cx).placeholder(ph))
        };
        Self {
            aba: AbaSocial::Salas,
            salas: Vec::new(),
            sala_sel: None,
            lista_salas: None,
            privadas: Vec::new(),
            privada_sel: 0,
            status: HashMap::new(),
            numeros: HashMap::new(),
            recomendacoes: None,
            semelhantes: None,
            item: None,
            pedindo_recomendacoes: false,
            historico_pendente: HashMap::new(),
            criar_privada: false,
            esperando_sala: None,
            nota_editando: None,
            campo_sala: campo(tr!("Nome da sala"), window, cx),
            campo_msg_sala: campo(
                tr!("Mensagem para a sala  (/me age, /np anuncia a faixa, /ticker deixa recado)"),
                window,
                cx,
            ),
            campo_msg_privada: campo(tr!("Mensagem  (/me age, /np anuncia a faixa)"), window, cx),
            campo_conversa: campo(tr!("Conversar com…"), window, cx),
            campo_amigo: campo(tr!("Nome de quem adicionar"), window, cx),
            campo_interesse: campo(tr!("Artista, gênero, assunto…"), window, cx),
            campo_nota: campo(tr!("Nota sobre o amigo"), window, cx),
            campo_convidar: campo(tr!("Convidar alguém"), window, cx),
            filtro_salas: campo(tr!("Procurar sala"), window, cx),
            rolagem_sala: ScrollHandle::new(),
            rolagem_privada: ScrollHandle::new(),
            descer: false,
            chegou: None,
        }
    }

    pub fn nao_lidas_privadas(&self) -> usize {
        self.privadas.iter().map(|p| p.nao_lidas).sum()
    }

    pub fn nao_lidas_salas(&self) -> usize {
        self.salas.iter().map(|s| s.mencoes).sum()
    }

    fn sala(&mut self, nome: &str) -> Option<&mut Sala> {
        self.salas.iter_mut().find(|s| s.nome == nome)
    }

    /// Conversa privada (cria se não existe). Devolve o índice.
    fn privada(&mut self, usuario: &str) -> usize {
        if let Some(i) = self.privadas.iter().position(|p| p.usuario == usuario) {
            return i;
        }
        self.privadas.push(Privada {
            usuario: usuario.to_owned(),
            mensagens: VecDeque::new(),
            nao_lidas: 0,
            ultima: 0,
        });
        self.privadas.len() - 1
    }

    /// A conversa está no fim (ou perto): mensagem nova desce junto.
    fn no_fim(h: &ScrollHandle) -> bool {
        let (o, m) = (h.offset().y, h.max_offset().y);
        f32::from(m) <= 0.0 || f32::from(-o) >= f32::from(m) - 48.0
    }
}

/// O que a tela da Comunidade pede.
#[derive(Debug, Clone, PartialEq)]
pub enum AcaoSocial {
    Aba(AbaSocial),
    /// `None`: catálogo
    SelSala(Option<usize>),
    /// entra na sala do campo
    EntrarSala,
    EntrarSalaNome(String),
    AlternarCriarPrivada,
    SairSala(usize),
    ListarSalas,
    EnviarSala,
    SelPrivada(usize),
    FecharPrivada(usize),
    /// abre a conversa do campo
    NovaConversa,
    ConversarCom(String),
    EnviarPrivada,
    AdicionarAmigo,
    AdicionarAmigoNome(String),
    RemoverAmigo(String),
    AlternarAvisar(String),
    AlternarConfiavel(String),
    AlternarPrioridade(String),
    EditarNota(String),
    SalvarNota,
    /// `true`: gosto; `false`: não gosto
    AdicionarInteresse(bool),
    RemoverInteresse(String, bool),
    Recomendacoes(bool),
    Semelhantes,
    Item(String),
    FecharItem,
    /// abre a pessoa na tela do Soulseek (arquivos e perfil)
    VerUsuario(String),
    /// dá acesso à sala privada a quem está no campo
    Convidar(usize),
}

/// "agora há pouco", "há 3 h", "há 2 dias".
pub fn ha_quanto(desde: u64) -> String {
    let s = agora().saturating_sub(desde);
    match s {
        0..=89 => tr!("agora há pouco").into(),
        90..=3599 => trf!("há {a0} min", a0 = s / 60),
        3600..=86_399 => trf!("há {a0} h", a0 = s / 3600),
        86_400..=172_799 => tr!("ontem").into(),
        _ => trf!("há {a0} dias", a0 = s / 86_400),
    }
}

impl Casca {
    fn social_pedir(&self, p: PedidoSocial) {
        self.motor.soulseek_pedir(Pedido::Social(p));
    }

    fn nosso_nome(&self) -> String {
        self.motor.config().soulseek.usuario.clone()
    }

    /// A conversa privada está na frente do usuário (não conta como não lida).
    fn vendo_privada(&self, usuario: &str) -> bool {
        self.tela == Tela::Comunidade
            && self.social.aba == AbaSocial::Conversas
            && self
                .social
                .privadas
                .get(self.social.privada_sel)
                .is_some_and(|p| p.usuario == usuario)
    }

    fn vendo_sala(&self, sala: &str) -> bool {
        self.tela == Tela::Comunidade
            && self.social.aba == AbaSocial::Salas
            && self
                .social
                .sala_sel
                .and_then(|i| self.social.salas.get(i))
                .is_some_and(|s| s.nome == sala)
    }

    /// Eventos do lado social. Devolve o evento se não for um deles.
    pub fn social_evento(&mut self, e: Evento) -> Option<Evento> {
        let nosso = self.nosso_nome();
        match e {
            Evento::Salas {
                publicas,
                nossas,
                membro,
                ..
            } => {
                let mut publicas = publicas;
                publicas.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                self.social.lista_salas = Some(ListaSalas {
                    publicas,
                    nossas,
                    membro,
                });
            }
            Evento::SalaEntrou {
                sala,
                usuarios,
                privada,
            } => {
                let linhas = self.social.historico_pendente.remove(&sala).unwrap_or_default();
                let mensagens = linhas.into_iter().map(|l| Mensagem::de_linha(l, &nosso)).collect();
                if let Some(s) = self.social.sala(&sala) {
                    s.membros = usuarios;
                    s.privada = privada;
                    s.ordenar();
                } else {
                    let mut s = Sala {
                        nome: sala.clone(),
                        membros: usuarios,
                        tickers: Vec::new(),
                        mensagens,
                        nao_lidas: 0,
                        mencoes: 0,
                        privada,
                        com_acesso: Vec::new(),
                    };
                    s.ordenar();
                    self.social.salas.push(s);
                }
                // a sala que acabou de entrar a pedido vai para a frente
                if self.social.aguardando_sala(&sala) {
                    self.social.sala_sel = self.social.salas.iter().position(|s| s.nome == sala);
                    self.social.descer = true;
                }
            }
            Evento::SalaSaiu { sala } => {
                if let Some(i) = self.social.salas.iter().position(|s| s.nome == sala) {
                    self.social.salas.remove(i);
                    self.social.sala_sel = match self.social.sala_sel {
                        Some(j) if j == i => None,
                        Some(j) if j > i => Some(j - 1),
                        x => x,
                    };
                }
            }
            Evento::SalaRecusada { sala } => {
                self.recusar(trf!("A sala {sala} é privada de outra pessoa", sala = sala));
                self.tocar_som(Som::Erro);
            }
            Evento::SalaMensagem {
                sala,
                usuario,
                texto,
                quando,
                mencao,
            } => {
                let vendo = self.vendo_sala(&sala);
                let fim = Social::no_fim(&self.social.rolagem_sala);
                let nossa = usuario == nosso;
                let n = self.motor.config().soulseek.notificacoes.clone();
                if let Some(s) = self.social.sala(&sala) {
                    empurrar(
                        &mut s.mensagens,
                        Mensagem::nova(quando, &usuario, &texto, nossa, mencao),
                    );
                    if !vendo {
                        s.nao_lidas += 1;
                        if mencao {
                            s.mencoes += 1;
                        }
                    }
                }
                if vendo && (fim || nossa) {
                    self.social.descer = true;
                }
                self.social.chegou = Some(Instant::now());
                if (!vendo || self.janela_fora()) && !nossa {
                    let previa: String = texto.chars().take(80).collect();
                    let alvo = format!("sala:{sala}");
                    if (mencao && n.mencao_sala) || n.sala {
                        self.notificar_mensagem(format!("{sala} · {usuario}: {previa}"), alvo.clone());
                    }
                    if mencao && n.mencao_sala {
                        self.avisar(
                            trf!("{usuario} citou você em {sala}", usuario = usuario, sala = sala),
                            false,
                        );
                        self.notificar_windows(
                            &trf!("{usuario} citou você em {sala}", usuario = usuario, sala = sala),
                            &previa,
                            &alvo,
                        );
                        self.som_slsk(Som::Atencao);
                    } else if n.sala {
                        self.avisar(
                            format!("{sala} · {usuario}: {}", previa.chars().take(60).collect::<String>()),
                            false,
                        );
                        self.notificar_windows(&format!("{sala} · {usuario}"), &previa, &alvo);
                        self.som_slsk(Som::Chegou);
                    }
                }
            }
            Evento::SalaEntrada { sala, membro } => {
                if let Some(s) = self.social.sala(&sala) {
                    s.membros.retain(|m| m.nome != membro.nome);
                    let nome = membro.nome.clone();
                    s.membros.push(membro);
                    s.ordenar();
                    empurrar(&mut s.mensagens, Mensagem::sistema(trf!("{nome} entrou", nome = nome)));
                }
            }
            Evento::SalaSaida { sala, usuario } => {
                if let Some(s) = self.social.sala(&sala) {
                    s.membros.retain(|m| m.nome != usuario);
                    s.tickers.retain(|(u, _)| *u != usuario);
                    empurrar(
                        &mut s.mensagens,
                        Mensagem::sistema(trf!("{usuario} saiu", usuario = usuario)),
                    );
                }
            }
            Evento::SalaTickers { sala, tickers } => {
                if let Some(s) = self.social.sala(&sala) {
                    s.tickers = tickers;
                }
            }
            Evento::SalaTicker { sala, usuario, texto } => {
                if let Some(s) = self.social.sala(&sala) {
                    s.tickers.retain(|(u, _)| *u != usuario);
                    if let Some(t) = texto {
                        s.tickers.push((usuario, t));
                    }
                }
            }
            Evento::SalaPrivada { sala, mudanca } => self.mudanca_sala(&sala, mudanca),
            Evento::Privada {
                usuario,
                texto,
                quando,
                nossa,
                nova,
                mencao,
            } => {
                let vendo = self.vendo_privada(&usuario);
                let fim = Social::no_fim(&self.social.rolagem_privada);
                let autor = if nossa { nosso.clone() } else { usuario.clone() };
                let i = self.social.privada(&usuario);
                let p = &mut self.social.privadas[i];
                let mut m = Mensagem::nova(quando, &autor, &texto, nossa, mencao && !nossa);
                m.antiga = !nova;
                empurrar(&mut p.mensagens, m);
                p.ultima = quando;
                if !nossa && !vendo {
                    p.nao_lidas += 1;
                }
                if vendo && (fim || nossa) {
                    self.social.descer = true;
                }
                self.social.chegou = Some(Instant::now());
                let n = self.motor.config().soulseek.notificacoes.clone();
                if !nossa
                    && (!vendo || self.janela_fora())
                    && nova
                    && (n.mensagem_privada || (mencao && n.mencao_privada))
                {
                    let previa: String = texto.chars().take(80).collect();
                    self.notificar_mensagem(format!("{usuario}: {previa}"), format!("privada:{usuario}"));
                    self.avisar(format!("{usuario}: {previa}"), false);
                    self.notificar_windows(&usuario, &previa, &format!("privada:{usuario}"));
                    self.som_slsk(if mencao { Som::Atencao } else { Som::Chegou });
                }
            }
            Evento::Historico { conversa, linhas } => match conversa {
                Conversa::Sala(nome) => {
                    if let Some(s) = self.social.sala(&nome) {
                        if s.mensagens.is_empty() {
                            s.mensagens = linhas.into_iter().map(|l| Mensagem::de_linha(l, &nosso)).collect();
                        }
                    } else {
                        self.social.historico_pendente.insert(nome, linhas);
                    }
                }
                Conversa::Privada(u) => {
                    let i = self.social.privada(&u);
                    let p = &mut self.social.privadas[i];
                    if p.mensagens.is_empty() {
                        p.mensagens = linhas.into_iter().map(|l| Mensagem::de_linha(l, &nosso)).collect();
                    }
                }
            },
            Evento::Recomendacoes { global, gosta, .. } => {
                let mut g = gosta;
                g.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                self.social.recomendacoes = Some((global, g));
                self.social.pedindo_recomendacoes = false;
            }
            Evento::Semelhantes { item: None, usuarios } => {
                let mut u = usuarios;
                u.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                self.social.semelhantes = Some(u);
            }
            Evento::Semelhantes {
                item: Some(item),
                usuarios,
            } => {
                if let Some((i, quem, _)) = &mut self.social.item
                    && *i == item
                {
                    *quem = Some(usuarios.into_iter().map(|(u, _)| u).collect());
                }
            }
            Evento::RecomendacoesDoItem { item, recomendacoes } => {
                if let Some((i, _, recs)) = &mut self.social.item
                    && *i == item
                {
                    let mut r = recomendacoes;
                    r.sort_by_key(|x| std::cmp::Reverse(x.1));
                    *recs = Some(r);
                }
            }
            Evento::Interesses { .. } => {}
            Evento::Status {
                usuario,
                status,
                privilegiado,
            } => {
                let antes = self.social.status.insert(usuario.clone(), status);
                let amigo = self
                    .motor
                    .config()
                    .soulseek
                    .amigos
                    .clone()
                    .into_iter()
                    .find(|a| a.nome == usuario);
                if let (Some(a), Some(antes)) = (amigo, antes)
                    && a.avisar
                    && (antes == 0) != (status == 0)
                {
                    let txt = if status == 0 {
                        tr!("saiu do Soulseek")
                    } else {
                        tr!("entrou no Soulseek")
                    };
                    self.avisar(format!("{usuario} {txt}"), false);
                    self.tocar_som(Som::Pareado);
                }
                return Some(Evento::Status {
                    usuario,
                    status,
                    privilegiado,
                });
            }
            Evento::Estatisticas {
                usuario,
                velocidade,
                arquivos,
                pastas,
            } => {
                self.social.numeros.insert(usuario.clone(), (velocidade, arquivos));
                return Some(Evento::Estatisticas {
                    usuario,
                    velocidade,
                    arquivos,
                    pastas,
                });
            }
            Evento::Estado(s) => {
                if !matches!(s, engine::soulseek::Estado::Conectado { .. }) {
                    // fora da rede não há sala aberta; as conversas privadas ficam
                    self.social.salas.clear();
                    self.social.sala_sel = None;
                    self.social.status.clear();
                }
                return Some(Evento::Estado(s));
            }
            e => return Some(e),
        }
        None
    }

    fn mudanca_sala(&mut self, sala: &str, m: MudancaSala) {
        let Some(s) = self.social.sala(sala) else {
            if let MudancaSala::Membro(true) = m {
                self.avisar(trf!("Você foi aceito na sala privada {sala}", sala = sala), false);
            }
            return;
        };
        match m {
            MudancaSala::Membros(v) => s.com_acesso = v,
            MudancaSala::Operadores(v) => {
                if let Some((_, ops)) = &mut s.privada {
                    *ops = v;
                }
            }
            MudancaSala::MembroEntrou(u) => {
                if !s.com_acesso.contains(&u) {
                    s.com_acesso.push(u.clone());
                }
                empurrar(
                    &mut s.mensagens,
                    Mensagem::sistema(trf!("{u} ganhou acesso à sala", u = u)),
                );
            }
            MudancaSala::MembroSaiu(u) => {
                s.com_acesso.retain(|x| *x != u);
                empurrar(
                    &mut s.mensagens,
                    Mensagem::sistema(trf!("{u} perdeu o acesso à sala", u = u)),
                );
            }
            MudancaSala::OperadorEntrou(u) => {
                if let Some((_, ops)) = &mut s.privada
                    && !ops.contains(&u)
                {
                    ops.push(u);
                }
            }
            MudancaSala::OperadorSaiu(u) => {
                if let Some((_, ops)) = &mut s.privada {
                    ops.retain(|x| *x != u);
                }
            }
            MudancaSala::Membro(false) => {
                empurrar(
                    &mut s.mensagens,
                    Mensagem::sistema(tr!("Você perdeu o acesso a esta sala").into()),
                );
            }
            MudancaSala::Membro(true) | MudancaSala::Operador(_) => {}
        }
    }

    fn texto_de(&self, e: &Entity<InputState>, cx: &Context<Self>) -> String {
        e.read(cx).value().trim().to_owned()
    }

    fn limpar(&self, e: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) {
        e.update(cx, |s, cx| s.set_value("", window, cx));
    }

    fn mudar_amigo(&mut self, nome: &str, f: impl FnOnce(&mut Amigo)) {
        if let Some(mut a) = self
            .motor
            .config()
            .soulseek
            .amigos
            .clone()
            .into_iter()
            .find(|a| a.nome == nome)
        {
            f(&mut a);
            self.social_pedir(PedidoSocial::MudarAmigo(a));
        }
    }

    /// `/np` vira o que está tocando, no modelo das configurações. Sem nada tocando, avisa e
    /// devolve `None` (o texto fica no campo).
    fn expandir_np(&mut self, texto: String) -> Option<String> {
        if texto.trim() != "/np" {
            return Some(texto);
        }
        let Some(f) = self.atual.as_ref() else {
            self.recusar(tr!("Nada tocando agora para anunciar"));
            self.tocar_som(Som::Atencao);
            return None;
        };
        let s = crate::telas::slsk::cfg::np_de(&self.motor.config().soulseek.tocando_agora.formato, f);
        if s.is_empty() {
            self.recusar(tr!("O modelo do /np ficou vazio para esta faixa"));
            return None;
        }
        Some(s)
    }

    /// A janela não está na frente (minimizada, na bandeja ou atrás de outra).
    pub fn janela_fora(&self) -> bool {
        self.integracao.hwnd != 0 && !crate::sistema::em_frente(self.integracao.hwnd)
    }

    /// Notificação do Windows, só com a janela fora da frente (na frente, o aviso do próprio app basta).
    pub fn notificar_windows(&self, titulo: &str, corpo: &str, alvo: &str) {
        if !self.motor.config().soulseek.notificacoes.windows || !self.janela_fora() {
            return;
        }
        if let Some(s) = &self.sistema {
            s.notificar(titulo, corpo, alvo);
        }
    }

    /// Clicaram numa notificação do Windows: traz a janela e abre o que ela anunciava.
    pub fn abrir_aviso(&mut self, alvo: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.integracao.hwnd != 0 {
            crate::sistema::mostrar(self.integracao.hwnd);
        }
        match alvo.split_once(':') {
            Some(("privada", u)) => self.executar(
                &crate::app::Acao::Social(AcaoSocial::ConversarCom(u.to_owned())),
                window,
                cx,
            ),
            Some(("sala", nome)) => {
                self.ir(Tela::Comunidade);
                self.executar(&crate::app::Acao::Social(AcaoSocial::Aba(AbaSocial::Salas)), window, cx);
                self.executar(
                    &crate::app::Acao::Social(AcaoSocial::EntrarSalaNome(nome.to_owned())),
                    window,
                    cx,
                );
            }
            Some(("desejo", termo)) => {
                self.ir(Tela::Soulseek);
                self.executar(
                    &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::Aba(Aba::Buscar)),
                    window,
                    cx,
                );
                if let Some(i) = self.slsk.buscas.iter().position(|b| b.termo == termo) {
                    self.slsk.busca_sel = i;
                    self.slsk.ver_desejos = false;
                }
            }
            _ => {
                let aba = if alvo == "envios" { Aba::Envios } else { Aba::Downloads };
                self.ir(Tela::Soulseek);
                self.executar(
                    &crate::app::Acao::Slsk(crate::telas::slsk::AcaoSlsk::Aba(aba)),
                    window,
                    cx,
                );
            }
        }
    }

    pub fn executar_social(&mut self, a: &AcaoSocial, window: &mut Window, cx: &mut Context<Self>) {
        let conectado = self.slsk.conectado();
        match a {
            AcaoSocial::Aba(x) => {
                self.social.aba = *x;
                let i = AbaSocial::TODAS.iter().position(|y| y == x).unwrap_or(0) as f32;
                self.alvo("social_aba", "smooth", i);
                self.ao_ver_social();
                if *x == AbaSocial::Salas && self.social.lista_salas.is_none() && conectado {
                    self.social_pedir(PedidoSocial::ListarSalas);
                }
                if *x == AbaSocial::Interesses && self.social.recomendacoes.is_none() && conectado {
                    self.social.pedindo_recomendacoes = true;
                    self.social_pedir(PedidoSocial::Recomendacoes { global: false });
                    self.social_pedir(PedidoSocial::Semelhantes);
                }
            }
            AcaoSocial::SelSala(i) => {
                self.social.sala_sel = *i;
                if i.is_none() && conectado {
                    self.social_pedir(PedidoSocial::ListarSalas);
                }
                self.ao_ver_social();
            }
            AcaoSocial::EntrarSala => {
                let nome = self.texto_de(&self.social.campo_sala, cx);
                if nome.is_empty() {
                    return;
                }
                let campo = self.social.campo_sala.clone();
                self.limpar(&campo, window, cx);
                self.executar(&crate::app::Acao::Social(AcaoSocial::EntrarSalaNome(nome)), window, cx);
            }
            AcaoSocial::EntrarSalaNome(nome) => {
                if let Some(i) = self.social.salas.iter().position(|s| s.nome == *nome) {
                    self.executar(&crate::app::Acao::Social(AcaoSocial::SelSala(Some(i))), window, cx);
                    return;
                }
                if !conectado {
                    self.recusar(tr!("Conecte ao Soulseek para entrar numa sala"));
                    return;
                }
                self.social.esperando_sala = Some(nome.clone());
                let privada = self.social.criar_privada;
                self.social_pedir(PedidoSocial::EntrarSala {
                    sala: nome.clone(),
                    privada,
                });
                self.tocar_som(Som::Enviado);
            }
            AcaoSocial::AlternarCriarPrivada => self.social.criar_privada = !self.social.criar_privada,
            AcaoSocial::SairSala(i) => {
                if let Some(s) = self.social.salas.get(*i) {
                    let sala = s.nome.clone();
                    self.social_pedir(PedidoSocial::SairSala { sala });
                }
            }
            AcaoSocial::ListarSalas => {
                if conectado {
                    self.social_pedir(PedidoSocial::ListarSalas);
                }
            }
            AcaoSocial::EnviarSala => {
                let texto = self.social.campo_msg_sala.read(cx).value().to_string();
                let Some(sala) = self
                    .social
                    .sala_sel
                    .and_then(|i| self.social.salas.get(i))
                    .map(|s| s.nome.clone())
                else {
                    return;
                };
                if texto.trim().is_empty() {
                    return;
                }
                let Some(texto) = self.expandir_np(texto) else { return };
                let campo = self.social.campo_msg_sala.clone();
                self.limpar(&campo, window, cx);
                if let Some(t) = texto.trim().strip_prefix("/ticker") {
                    let t = t.trim().to_owned();
                    let msg = if t.is_empty() {
                        tr!("Recado tirado")
                    } else {
                        tr!("Recado deixado na sala")
                    };
                    self.social_pedir(PedidoSocial::Ticker { sala, texto: t });
                    self.avisar(msg, false);
                    return;
                }
                if texto.trim() == "/sair" {
                    self.social_pedir(PedidoSocial::SairSala { sala });
                    return;
                }
                self.social_pedir(PedidoSocial::FalarSala { sala, texto });
                self.tocar_som(Som::Enviado);
            }
            AcaoSocial::SelPrivada(i) => {
                self.social.privada_sel = *i;
                self.ao_ver_social();
            }
            AcaoSocial::FecharPrivada(i) => {
                if *i < self.social.privadas.len() {
                    let p = self.social.privadas.remove(*i);
                    self.social_pedir(PedidoSocial::FecharPrivada { usuario: p.usuario });
                    if self.social.privada_sel >= self.social.privadas.len() {
                        self.social.privada_sel = self.social.privadas.len().saturating_sub(1);
                    }
                }
            }
            AcaoSocial::NovaConversa => {
                let nome = self.texto_de(&self.social.campo_conversa, cx);
                if nome.is_empty() {
                    return;
                }
                let campo = self.social.campo_conversa.clone();
                self.limpar(&campo, window, cx);
                self.executar(&crate::app::Acao::Social(AcaoSocial::ConversarCom(nome)), window, cx);
            }
            AcaoSocial::ConversarCom(u) => {
                let i = self.social.privada(u);
                self.social.privada_sel = i;
                self.social_pedir(PedidoSocial::AbrirPrivada { usuario: u.clone() });
                if self.tela != Tela::Comunidade {
                    self.ir(Tela::Comunidade);
                }
                self.executar(
                    &crate::app::Acao::Social(AcaoSocial::Aba(AbaSocial::Conversas)),
                    window,
                    cx,
                );
                let campo = self.social.campo_msg_privada.clone();
                campo.update(cx, |s, cx| s.focus(window, cx));
            }
            AcaoSocial::EnviarPrivada => {
                let texto = self.social.campo_msg_privada.read(cx).value().to_string();
                let Some(u) = self
                    .social
                    .privadas
                    .get(self.social.privada_sel)
                    .map(|p| p.usuario.clone())
                else {
                    return;
                };
                if texto.trim().is_empty() {
                    return;
                }
                if !conectado {
                    self.recusar(tr!("Conecte ao Soulseek para mandar mensagens"));
                    return;
                }
                let Some(texto) = self.expandir_np(texto) else { return };
                let campo = self.social.campo_msg_privada.clone();
                self.limpar(&campo, window, cx);
                self.social_pedir(PedidoSocial::MandarPrivada { usuario: u, texto });
                self.tocar_som(Som::Enviado);
            }
            AcaoSocial::AdicionarAmigo => {
                let nome = self.texto_de(&self.social.campo_amigo, cx);
                if nome.is_empty() {
                    return;
                }
                let campo = self.social.campo_amigo.clone();
                self.limpar(&campo, window, cx);
                self.executar(
                    &crate::app::Acao::Social(AcaoSocial::AdicionarAmigoNome(nome)),
                    window,
                    cx,
                );
            }
            AcaoSocial::AdicionarAmigoNome(nome) => {
                if self.motor.config().soulseek.amigos.iter().any(|a| a.nome == *nome) {
                    self.avisar(trf!("{nome} já é amigo", nome = nome), false);
                    return;
                }
                self.social_pedir(PedidoSocial::AdicionarAmigo { usuario: nome.clone() });
                self.avisar(trf!("{nome} entrou nos amigos", nome = nome), false);
                self.tocar_som(Som::Pareado);
            }
            AcaoSocial::RemoverAmigo(nome) => {
                self.social_pedir(PedidoSocial::RemoverAmigo { usuario: nome.clone() });
                self.avisar(trf!("{nome} saiu dos amigos", nome = nome), false);
            }
            AcaoSocial::AlternarAvisar(n) => self.mudar_amigo(n, |a| a.avisar = !a.avisar),
            AcaoSocial::AlternarConfiavel(n) => self.mudar_amigo(n, |a| a.confiavel = !a.confiavel),
            AcaoSocial::AlternarPrioridade(n) => self.mudar_amigo(n, |a| a.prioridade = !a.prioridade),
            AcaoSocial::EditarNota(n) => {
                let atual = self
                    .motor
                    .config()
                    .soulseek
                    .amigos
                    .clone()
                    .into_iter()
                    .find(|a| a.nome == *n)
                    .map(|a| a.nota)
                    .unwrap_or_default();
                self.social.nota_editando = Some(n.clone());
                let campo = self.social.campo_nota.clone();
                campo.update(cx, |s, cx| {
                    s.set_value(atual, window, cx);
                    s.focus(window, cx);
                });
            }
            AcaoSocial::SalvarNota => {
                if let Some(n) = self.social.nota_editando.take() {
                    let nota = self.texto_de(&self.social.campo_nota, cx);
                    self.mudar_amigo(&n, |a| a.nota = nota);
                }
            }
            AcaoSocial::AdicionarInteresse(gosta) => {
                let item = self.texto_de(&self.social.campo_interesse, cx);
                if item.is_empty() {
                    return;
                }
                let campo = self.social.campo_interesse.clone();
                self.limpar(&campo, window, cx);
                self.social_pedir(PedidoSocial::Interesse {
                    item,
                    gosta: *gosta,
                    por: true,
                });
                // as recomendações mudam com os interesses
                if conectado {
                    self.social.pedindo_recomendacoes = true;
                    self.social_pedir(PedidoSocial::Recomendacoes { global: false });
                }
            }
            AcaoSocial::RemoverInteresse(item, gosta) => {
                self.social_pedir(PedidoSocial::Interesse {
                    item: item.clone(),
                    gosta: *gosta,
                    por: false,
                });
            }
            AcaoSocial::Recomendacoes(global) => {
                if conectado {
                    self.social.pedindo_recomendacoes = true;
                    self.social_pedir(PedidoSocial::Recomendacoes { global: *global });
                }
            }
            AcaoSocial::Semelhantes => {
                if conectado {
                    self.social_pedir(PedidoSocial::Semelhantes);
                }
            }
            AcaoSocial::Item(item) => {
                self.social.item = Some((item.clone(), None, None));
                if conectado {
                    self.social_pedir(PedidoSocial::SemelhantesDoItem { item: item.clone() });
                    self.social_pedir(PedidoSocial::RecomendacoesDoItem { item: item.clone() });
                }
            }
            AcaoSocial::FecharItem => self.social.item = None,
            AcaoSocial::VerUsuario(u) => {
                self.slsk_abrir_usuario(u.clone());
                self.slsk.aba = Aba::Usuarios;
                self.ir(Tela::Soulseek);
            }
            AcaoSocial::Convidar(i) => {
                let u = self.texto_de(&self.social.campo_convidar, cx);
                if u.is_empty() {
                    return;
                }
                if let Some(s) = self.social.salas.get(*i) {
                    let sala = s.nome.clone();
                    let campo = self.social.campo_convidar.clone();
                    self.limpar(&campo, window, cx);
                    self.avisar(trf!("{u} foi convidado para {sala}", u = u, sala = sala), false);
                    self.social_pedir(PedidoSocial::Membro {
                        sala,
                        usuario: u,
                        dar: true,
                    });
                }
            }
        }
    }

    /// A conversa da frente foi vista: zera as não lidas e desce até o fim.
    pub fn ao_ver_social(&mut self) {
        if self.tela != Tela::Comunidade {
            return;
        }
        match self.social.aba {
            AbaSocial::Salas => {
                if let Some(s) = self.social.sala_sel.and_then(|i| self.social.salas.get_mut(i)) {
                    s.nao_lidas = 0;
                    s.mencoes = 0;
                    self.social.descer = true;
                }
            }
            AbaSocial::Conversas => {
                if let Some(p) = self.social.privadas.get_mut(self.social.privada_sel) {
                    p.nao_lidas = 0;
                    self.social.descer = true;
                }
            }
            _ => {}
        }
    }

    /// Enter e Esc com um campo da Comunidade em foco. `true`: tratada.
    pub fn social_tecla(&mut self, tecla: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.tela != Tela::Comunidade {
            return false;
        }
        let foco = |e: &Entity<InputState>, window: &Window, cx: &Context<Self>| {
            gpui_kit::Focusable::focus_handle(e, cx).is_focused(window)
        };
        let sc = &self.social;
        let campos = [
            (sc.campo_sala.clone(), AcaoSocial::EntrarSala),
            (sc.campo_msg_sala.clone(), AcaoSocial::EnviarSala),
            (sc.campo_msg_privada.clone(), AcaoSocial::EnviarPrivada),
            (sc.campo_conversa.clone(), AcaoSocial::NovaConversa),
            (sc.campo_amigo.clone(), AcaoSocial::AdicionarAmigo),
            (sc.campo_interesse.clone(), AcaoSocial::AdicionarInteresse(true)),
            (sc.campo_nota.clone(), AcaoSocial::SalvarNota),
            (
                sc.campo_convidar.clone(),
                AcaoSocial::Convidar(sc.sala_sel.unwrap_or(usize::MAX)),
            ),
            (sc.filtro_salas.clone(), AcaoSocial::ListarSalas),
        ];
        let Some((_, acao)) = campos.into_iter().find(|(e, _)| foco(e, window, cx)) else {
            return false;
        };
        match tecla {
            "enter" => {
                if acao != AcaoSocial::ListarSalas {
                    self.executar(&crate::app::Acao::Social(acao.clone()), window, cx);
                }
            }
            "escape" => {
                if acao == AcaoSocial::SalvarNota {
                    self.social.nota_editando = None;
                }
                window.focus(&self.foco, cx);
            }
            _ => return false,
        }
        true
    }

    /// Dados de exemplo para as capturas (`--abrir comunidade*`).
    #[cfg(feature = "bancada")]
    pub fn social_demo(&mut self, qual: &str) {
        let h = |hm: &str| hm.to_owned();
        let msg = |hora: &str, autor: &str, texto: &str, nossa: bool| Mensagem {
            hora: h(hora),
            autor: autor.into(),
            texto: texto.into(),
            acao: false,
            nossa,
            mencao: false,
            antiga: false,
            sistema: false,
        };
        let membro = |nome: &str, status: u32, vel: u32, arq: u32| MembroSala {
            nome: nome.into(),
            status,
            velocidade: vel,
            arquivos: arq,
        };
        let mut jazz = VecDeque::new();
        for (i, (a, t)) in [
            (
                "discoteca_azul",
                tr!("alguém tem a remasterização de 2020 do Kind of Blue?"),
            ),
            ("vinil_e_cafe", tr!("tenho a de 1997, em FLAC 24/96")),
            ("ouvinte_exemplo", tr!("eu tenho a de 2020, pode pegar na pasta Jazz")),
            ("discoteca_azul", tr!("valeu, ouvinte_exemplo! já está na fila")),
        ]
        .into_iter()
        .enumerate()
        {
            let mut m = msg(&format!("21:{:02}", 2 + i * 3), a, t, a == "ouvinte_exemplo");
            m.antiga = i < 1;
            m.mencao = i == 3;
            jazz.push_back(m);
        }
        jazz.insert(
            1,
            Mensagem {
                sistema: true,
                ..msg("21:04", "", "vinil_e_cafe entrou", false)
            },
        );
        let mut acao = msg("21:15", "vinil_e_cafe", "põe Naima para tocar", false);
        acao.acao = true;
        jazz.push_back(acao);
        self.social.salas = vec![
            Sala {
                nome: "jazz".into(),
                membros: vec![
                    membro("discoteca_azul", 2, 4_800_000, 12_480),
                    membro("ouvinte_exemplo", 2, 1_200_000, 2_873),
                    membro("sax_tenor", 1, 300_000, 811),
                    membro("vinil_e_cafe", 2, 2_100_000, 40_210),
                ],
                tickers: vec![("vinil_e_cafe".into(), tr!("ouvindo A Love Supreme").into())],
                mensagens: jazz,
                nao_lidas: 0,
                mencoes: 0,
                privada: None,
                com_acesso: Vec::new(),
            },
            Sala {
                nome: tr!("bossa nova").into(),
                membros: vec![membro("ouvinte_exemplo", 2, 1_200_000, 2_873)],
                tickers: Vec::new(),
                mensagens: VecDeque::new(),
                nao_lidas: 12,
                mencoes: 1,
                privada: None,
                com_acesso: Vec::new(),
            },
        ];
        self.social.sala_sel = Some(0);
        self.social.lista_salas = Some(ListaSalas {
            publicas: vec![
                ("indie".into(), 412),
                ("metal".into(), 380),
                ("jazz".into(), 128),
                ("eletronica".into(), 96),
                ("classica".into(), 77),
                (tr!("bossa nova").into(), 41),
            ],
            nossas: Vec::new(),
            membro: Vec::new(),
        });
        let mut conversa = VecDeque::new();
        conversa.push_back(Mensagem {
            antiga: true,
            ..msg("ontem", "vinil_e_cafe", "oi! vi que você tem o box do Coltrane", false)
        });
        conversa.push_back(msg("20:58", "ouvinte_exemplo", "tenho sim, tudo em FLAC", true));
        conversa.push_back(msg(
            "20:59",
            "vinil_e_cafe",
            "posso baixar a pasta inteira? são 9 discos",
            false,
        ));
        conversa.push_back(msg(
            "21:01",
            "ouvinte_exemplo",
            "claro, você é amigo, passa na frente da fila",
            true,
        ));
        self.social.privadas = vec![
            Privada {
                usuario: "vinil_e_cafe".into(),
                mensagens: conversa,
                nao_lidas: 0,
                ultima: agora(),
            },
            Privada {
                usuario: "discoteca_azul".into(),
                mensagens: VecDeque::from([msg("19:40", "discoteca_azul", "obrigado pelos discos!", false)]),
                nao_lidas: 2,
                ultima: agora() - 3600,
            },
        ];
        for (u, st) in [
            ("vinil_e_cafe", 2),
            ("discoteca_azul", 2),
            ("sax_tenor", 1),
            ("velha_guarda", 0),
        ] {
            self.social.status.insert(u.into(), st);
        }
        self.social.numeros.insert("vinil_e_cafe".into(), (2_100_000, 40_210));
        self.social.numeros.insert("discoteca_azul".into(), (4_800_000, 12_480));
        self.social.numeros.insert("sax_tenor".into(), (300_000, 811));
        self.social.recomendacoes = Some((
            false,
            vec![
                (tr!("hard bop").into(), 18),
                (tr!("modal jazz").into(), 15),
                (tr!("cool jazz").into(), 12),
                (tr!("bossa nova").into(), 9),
                (tr!("free jazz").into(), 7),
                (tr!("soul jazz").into(), 6),
                ("fusion".into(), 4),
            ],
        ));
        self.social.semelhantes = Some(vec![
            ("vinil_e_cafe".into(), 6),
            ("sax_tenor".into(), 4),
            ("discoteca_azul".into(), 3),
        ]);
        // amigos e interesses vivem na configuração (o perfil portátil das capturas)
        let amigo = |nome: &str, nota: &str, avisar: bool, confiavel: bool, prioridade: bool, visto: u64| Amigo {
            nome: nome.into(),
            nota: nota.into(),
            avisar,
            confiavel,
            prioridade,
            visto,
            ..Amigo::default()
        };
        let agora_s = agora();
        let _ = self.motor.soulseek_mudar(|c| {
            c.amigos = vec![
                amigo(
                    "vinil_e_cafe",
                    tr!("troca discos de jazz; tem o box do Coltrane"),
                    true,
                    true,
                    true,
                    0,
                ),
                amigo("discoteca_azul", "", true, false, false, 0),
                amigo("sax_tenor", tr!("toca na banda do bairro"), false, false, false, 0),
                amigo(
                    "velha_guarda",
                    tr!("samba de raiz"),
                    false,
                    true,
                    false,
                    agora_s - 3 * 86_400,
                ),
            ];
            c.interesses.gosta = vec![
                "jazz".into(),
                tr!("bossa nova").into(),
                tr!("john coltrane").into(),
                "samba".into(),
                tr!("trilhas sonoras").into(),
            ];
            c.interesses.nao_gosta = vec!["sertanejo".into()];
        });
        self.social.aba = match qual {
            "comunidade_conversas" => AbaSocial::Conversas,
            "comunidade_amigos" => AbaSocial::Amigos,
            "comunidade_interesses" => AbaSocial::Interesses,
            _ => AbaSocial::Salas,
        };
        if qual == "comunidade_catalogo" {
            self.social.sala_sel = None;
        }
        let i = AbaSocial::TODAS.iter().position(|a| *a == self.social.aba).unwrap_or(0) as f32;
        self.alvo("social_aba", "smooth", i);
    }
}

impl Social {
    fn aguardando_sala(&mut self, nome: &str) -> bool {
        if self.esperando_sala.as_deref() == Some(nome) {
            self.esperando_sala = None;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn dica_sai_do_marcador() {
        let (ph, dica) = dividir_dica("Mensagem para a sala  (/me age, /np anuncia)");
        assert_eq!(ph, "Mensagem para a sala");
        assert_eq!(dica.as_deref(), Some("/me age, /np anuncia"));
        // pseudo-idioma: enchimento e ⟧ depois do ")"
        let (_, dica) = dividir_dica("⟦Mênsá (/mê ágê)xwxw⟧");
        assert_eq!(dica.as_deref(), Some("/mê ágê"));
        assert_eq!(dividir_dica("Sem dica").1, None);
    }

    #[test]
    fn quanto_tempo_em_portugues() {
        let a = agora();
        assert_eq!(ha_quanto(a), "agora há pouco");
        assert_eq!(ha_quanto(a - 600), "há 10 min");
        assert_eq!(ha_quanto(a - 7200), "há 2 h");
        assert_eq!(ha_quanto(a - 100_000), "ontem");
        assert_eq!(ha_quanto(a - 5 * 86_400), "há 5 dias");
    }

    #[test]
    fn mensagem_de_acao_e_do_historico() {
        let m = Mensagem::nova(0, "ana", "/me dança", false, false);
        assert!(m.acao);
        assert_eq!(m.texto, "dança");
        let l = Linha {
            quando: "2026-12-06 21:05:09".into(),
            autor: "ana".into(),
            texto: "oi".into(),
            acao: false,
        };
        let m = Mensagem::de_linha(l, "ana");
        assert_eq!(
            (m.hora.as_str(), m.nossa, m.antiga, m.sistema),
            ("21:05", true, true, false)
        );
    }

    #[test]
    fn conversa_guarda_no_maximo_o_limite() {
        let mut v = VecDeque::new();
        for i in 0..MAX_MENSAGENS + 10 {
            empurrar(&mut v, Mensagem::sistema(format!("{i}")));
        }
        assert_eq!(v.len(), MAX_MENSAGENS);
        assert_eq!(v.front().unwrap().texto, "10");
    }
}
