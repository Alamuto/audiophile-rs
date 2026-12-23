//! O núcleo do cliente: ouve a rede e os pedidos da interface, guarda buscas, wishlist e o resto
//! do estado, e conta o que mudou em [`Evento`]s.

mod baixar;
mod servir;
mod social;
mod usuarios;

use core_model::trava::Trava as _;
pub use social::PedidoSocial;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slsk_net::proto::pares::{FileSearchResponse, Par};
use slsk_net::proto::servidor::envio;
use slsk_net::proto::servidor::recebe::Recebe;
use slsk_net::proto::tipos::direcao;
use slsk_net::{Comando, Estado, InfoDistribuida, Opcoes, Rede};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use tracing::{debug, info};

use crate::busca::{self, Modo, Resposta, Resultado, Termo};
use crate::compartilhar::Indice;
use crate::config::{ConfigSoulseek, Desejo};
use crate::conversa::{Conversa, Linha as LinhaConversa, MembroSala, MudancaSala};
use crate::download::Lista;
use crate::envio::Fila;
use crate::pais;
use crate::transferencia::{self, EstadoTransf, Falha, IdTransf, Limite, Transferencia};

/// Limite do histórico de buscas (o do Nicotine+).
const MAX_HISTORICO: usize = 200;

/// Um arquivo de pasta já conhecido: caminho virtual completo, tamanho e atributos.
pub type ArquivoConhecido = (String, u64, Vec<(u32, u32)>);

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
        /// feita pela esteira: não vira aba nem entra no histórico
        auto: bool,
    },
    /// para de aceitar resultados (a aba fechou)
    PararBusca {
        token: u32,
    },
    /// quanto uma busca da pessoa espera antes de contar como vazia (só os testes mudam)
    #[doc(hidden)]
    EsperaVazia(Duration),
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
    /// varre as pastas compartilhadas de novo
    Reescanear,
    CancelarEnvios(Vec<IdTransf>),
    RepetirEnvios(Vec<IdTransf>),
    /// tira da lista (os que estão na fila recebem recusa)
    LimparEnvios(Vec<IdTransf>),
    /// tira da lista todos os terminados (concluídos e falhos)
    LimparEnviosTerminados,
    Banir {
        usuario: String,
    },
    Desbanir {
        usuario: String,
    },
    Ignorar {
        usuario: String,
    },
    Designorar {
        usuario: String,
    },
    /// baixa um arquivo (de um resultado de busca ou de navegar); `pasta` vazia: o destino padrão
    Baixar {
        usuario: String,
        caminho: String,
        tamanho: u64,
        atributos: Vec<(u32, u32)>,
        pasta: Option<PathBuf>,
    },
    /// baixa uma pasta inteira (pede o conteúdo ao outro lado). `conhecidos`: arquivos dela que já
    /// se sabe (os que vieram na busca: caminho virtual completo, tamanho, atributos) entram na fila
    /// na hora, sem esperar a resposta; se o outro lado não responder, ficam só eles.
    BaixarPasta {
        usuario: String,
        pasta: String,
        destino: Option<PathBuf>,
        conhecidos: Vec<ArquivoConhecido>,
    },
    PausarDownloads(Vec<IdTransf>),
    /// tenta de novo (pausados e falhos)
    RetomarDownloads(Vec<IdTransf>),
    LimparDownloads(Vec<IdTransf>),
    LimparDownloadsTerminados,
    /// pede a lista de compartilhamento de alguém (chega em [`Evento::Lista`])
    Navegar {
        usuario: String,
    },
    /// pede o perfil, as estatísticas e o status de alguém
    Perfil {
        usuario: String,
    },
    /// a aba do usuário fechou: respostas que ainda chegarem são descartadas
    PararUsuario {
        usuario: String,
    },
    /// salas, privadas, amigos e interesses
    Social(PedidoSocial),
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
        /// feita pela esteira (a tela de busca não mostra)
        auto: bool,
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
    /// buscas da pessoa seguidas sem nenhum resultado, depois de outras terem dado: o servidor
    /// provavelmente parou de passar as buscas desta conta adiante; as automáticas ficam pausadas
    BuscasPararam {
        vazias: u32,
    },
    /// uma busca voltou a dar resultado: as automáticas seguem
    BuscasVoltaram,
    /// mensagem do servidor (administração) ou aviso para o registro
    Aviso(String),
    /// a configuração mudou por dentro (histórico, wishlist); a interface grava
    Config(Box<ConfigSoulseek>),
    /// varredura do compartilhamento: começou (`escaneando`) ou terminou com estes números
    Compartilhamento {
        escaneando: bool,
        pastas: u32,
        arquivos: u32,
    },
    /// um envio entrou na lista ou mudou
    Envio(Transferencia),
    EnvioRemovido(IdTransf),
    /// atividade para o registro (alguém navegando, envio começou...)
    Registro(String),
    /// um download entrou na lista ou mudou
    Download(Transferencia),
    DownloadRemovido(IdTransf),
    /// arquivo baixado e no lugar (entrega para a esteira, R4)
    DownloadConcluido {
        id: IdTransf,
        usuario: String,
        caminho: String,
        arquivo: PathBuf,
    },
    /// todos os arquivos de uma pasta de destino terminaram
    PastaConcluida {
        usuario: String,
        pasta: PathBuf,
    },
    /// o conteúdo da pasta pedida chegou e foi para a fila
    PastaRecebida {
        usuario: String,
        pasta: String,
        arquivos: usize,
    },
    PastaFalhou {
        usuario: String,
        pasta: String,
        motivo: String,
    },
    /// lista de compartilhamento de alguém (navegar)
    Lista {
        usuario: String,
        pastas: Vec<slsk_net::proto::tipos::Pasta>,
        /// pastas que o outro lado não libera para nós (aparecem trancadas)
        privadas: Vec<slsk_net::proto::tipos::Pasta>,
    },
    Perfil {
        usuario: String,
        descricao: String,
        imagem: Option<Vec<u8>>,
        vagas: u32,
        fila: u32,
        vaga_livre: bool,
        /// quem pode mandar arquivos para o usuário (`tipos::permissao_upload`)
        permissao: Option<u32>,
    },
    Estatisticas {
        usuario: String,
        /// bytes/s
        velocidade: u32,
        arquivos: u32,
        pastas: u32,
    },
    /// O servidor confirmou (ou não) que a nossa conta existe, depois do login aceito
    /// (resposta ao WatchUser do próprio nome).
    Conta {
        ativa: bool,
    },
    /// status no servidor (`tipos::status`)
    Status {
        usuario: String,
        status: u32,
        privilegiado: bool,
    },
    /// não deu para navegar (`lista`) ou ver o perfil
    UsuarioFalhou {
        usuario: String,
        lista: bool,
        motivo: String,
    },
    /// lista de salas: públicas, privadas nossas, privadas em que somos membros (nome e pessoas) e
    /// aquelas em que somos operadores
    Salas {
        publicas: Vec<(String, u32)>,
        nossas: Vec<(String, u32)>,
        membro: Vec<(String, u32)>,
        operador: Vec<String>,
    },
    /// entramos na sala; nas privadas vêm o dono e os operadores
    SalaEntrou {
        sala: String,
        usuarios: Vec<MembroSala>,
        privada: Option<(String, Vec<String>)>,
    },
    SalaSaiu {
        sala: String,
    },
    /// o servidor não deixou entrar (sala privada de outra pessoa)
    SalaRecusada {
        sala: String,
    },
    SalaMensagem {
        sala: String,
        usuario: String,
        texto: String,
        quando: u64,
        /// cita nosso nome ou uma palavra vigiada
        mencao: bool,
    },
    SalaEntrada {
        sala: String,
        membro: MembroSala,
    },
    SalaSaida {
        sala: String,
        usuario: String,
    },
    /// todos os tickers da sala (usuário, texto)
    SalaTickers {
        sala: String,
        tickers: Vec<(String, String)>,
    },
    /// um ticker mudou (`None`: saiu)
    SalaTicker {
        sala: String,
        usuario: String,
        texto: Option<String>,
    },
    SalaPrivada {
        sala: String,
        mudanca: MudancaSala,
    },
    /// mensagem privada que chegou ou que mandamos (`nossa`); `nova` falso: guardada enquanto
    /// estávamos fora
    Privada {
        usuario: String,
        texto: String,
        quando: u64,
        nossa: bool,
        nova: bool,
        mencao: bool,
    },
    /// as últimas linhas guardadas de uma conversa (ao abrir)
    Historico {
        conversa: Conversa,
        linhas: Vec<LinhaConversa>,
    },
    Recomendacoes {
        global: bool,
        gosta: Vec<(String, i32)>,
        nao_gosta: Vec<(String, i32)>,
    },
    /// usuários parecidos conosco (`item` vazio, com a nota) ou que gostam de um item
    Semelhantes {
        item: Option<String>,
        usuarios: Vec<(String, u32)>,
    },
    RecomendacoesDoItem {
        item: String,
        recomendacoes: Vec<(String, i32)>,
    },
    Interesses {
        usuario: String,
        gosta: Vec<String>,
        nao_gosta: Vec<String>,
    },
}

/// Pedido de conteúdo de pasta esperando resposta.
struct PastaPedida {
    token: u32,
    prazo: Instant,
    tentou: bool,
    destino: Option<PathBuf>,
    /// quantos arquivos já foram para a fila antes da resposta (sem resposta não é erro, então)
    adiantados: usize,
}

/// Recados das tarefas do próprio cliente (varredura, envios) para o núcleo.
enum Interno {
    Varredura(Box<Indice>),
    EnvioComecou { id: IdTransf, offset: u64 },
    EnvioProgresso { id: IdTransf, pos: u64, velocidade: u64 },
    EnvioFim { id: IdTransf, resultado: Result<(), Falha> },
    DownloadComecou { id: IdTransf, offset: u64 },
    DownloadProgresso { id: IdTransf, pos: u64, velocidade: u64 },
    DownloadFim { id: IdTransf, resultado: Result<(), Falha> },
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
    pasta: PathBuf,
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
    /// a vez das buscas pela wishlist do servidor, dividida com o app ([`crate::vez`])
    vez: Arc<Mutex<crate::vez::Vez>>,
    /// as buscas da pessoa, para ver se o servidor parou de responder
    vigia: crate::vez::Vigia,
    interno: mpsc::UnboundedSender<Interno>,
    interno_rx: Option<mpsc::UnboundedReceiver<Interno>>,
    indice: Indice,
    escaneando: bool,
    /// varredura pedida enquanto outra rodava
    reescanear_depois: bool,
    /// pedidos de envio que chegaram durante a varredura
    adiados: Vec<(String, Ipv4Addr, Par)>,
    envios: Fila,
    limite_envio: Limite,
    tarefas: HashMap<IdTransf, AbortHandle>,
    prazos: HashMap<IdTransf, Instant>,
    /// Envios em `Pedindo` que quem baixa pediu de novo: se o pedido vencer, voltam à fila na hora, sem
    /// esperar a reposição de 3 min (quem baixa provavelmente fechou e abriu de novo no meio).
    repedidos: std::collections::HashSet<IdTransf>,
    /// início do envio atual (para a velocidade média mandada ao servidor)
    inicio_envio: HashMap<IdTransf, (Instant, u64)>,
    privilegiados: HashSet<String>,
    velocidade_envio: u32,
    ultimo_pedido: HashMap<(String, u8), Instant>,
    proxima_fila: Instant,
    proxima_reposicao: Instant,
    /// dia (aaaammdd) da última varredura diária
    varredura_diaria: Option<i64>,
    downloads: Lista,
    limite_download: Limite,
    tarefas_dl: HashMap<IdTransf, AbortHandle>,
    prazos_dl: HashMap<IdTransf, Instant>,
    inicio_download: HashMap<IdTransf, Instant>,
    /// o outro lado mandou outro tamanho: o incompleto recomeça
    tamanho_mudou: HashSet<IdTransf>,
    /// já ganharam a nova tentativa depois de um UploadFailed
    retentados: HashSet<IdTransf>,
    /// quantos tentar de novo quando a fila cheia do usuário andar
    limites_usuario: HashMap<String, usize>,
    filtro_download: Option<regex::Regex>,
    vigiados: HashSet<String>,
    online: HashSet<String>,
    fora: HashSet<String>,
    pastas_pedidas: HashMap<(String, String), PastaPedida>,
    proximas_posicoes: Instant,
    proxima_retentativa_dl: Instant,
    proxima_retentativa_io: Instant,
    sujo: Cell<bool>,
    proxima_gravacao: Instant,
    /// listas e perfis pedidos, esperando resposta
    navegando: HashSet<String>,
    perfis: HashSet<String>,
    /// salas em que estamos
    salas_abertas: HashSet<String>,
    /// já receberam a resposta automática nesta ausência
    respondidos_ausente: HashSet<String>,
    amigos_online: HashSet<String>,
}

impl Nucleo {
    pub(crate) fn novo(
        config: ConfigSoulseek,
        pasta: PathBuf,
        eventos: async_channel::Sender<Evento>,
        tokens: Arc<AtomicU32>,
        vez: Arc<Mutex<crate::vez::Vez>>,
    ) -> Self {
        let (tx_interno, rx_interno) = mpsc::unbounded_channel();
        Self {
            config,
            pasta,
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
            vez,
            vigia: crate::vez::Vigia::default(),
            interno: tx_interno,
            interno_rx: Some(rx_interno),
            indice: Indice::default(),
            escaneando: false,
            reescanear_depois: false,
            adiados: Vec::new(),
            envios: Fila::novo(1),
            limite_envio: Limite::default(),
            tarefas: HashMap::new(),
            prazos: HashMap::new(),
            repedidos: Default::default(),
            inicio_envio: HashMap::new(),
            privilegiados: HashSet::new(),
            velocidade_envio: 0,
            ultimo_pedido: HashMap::new(),
            proxima_fila: Instant::now(),
            proxima_reposicao: Instant::now() + Duration::from_secs(180),
            varredura_diaria: None,
            downloads: Lista::novo(1_000_000),
            limite_download: Limite::default(),
            tarefas_dl: HashMap::new(),
            prazos_dl: HashMap::new(),
            inicio_download: HashMap::new(),
            tamanho_mudou: HashSet::new(),
            retentados: HashSet::new(),
            limites_usuario: HashMap::new(),
            filtro_download: None,
            vigiados: HashSet::new(),
            online: HashSet::new(),
            fora: HashSet::new(),
            pastas_pedidas: HashMap::new(),
            proximas_posicoes: Instant::now() + Duration::from_secs(300),
            proxima_retentativa_dl: Instant::now() + Duration::from_secs(180),
            proxima_retentativa_io: Instant::now() + Duration::from_secs(900),
            sujo: Cell::new(false),
            proxima_gravacao: Instant::now() + Duration::from_secs(10),
            navegando: HashSet::new(),
            perfis: HashSet::new(),
            salas_abertas: HashSet::new(),
            respondidos_ausente: HashSet::new(),
            amigos_online: HashSet::new(),
        }
    }

    pub(crate) async fn rodar(mut self, mut pedidos: mpsc::UnboundedReceiver<Pedido>) {
        let (rede, ev) = Rede::iniciar();
        self.rede = Some(rede);
        self.rede_ev = Some(ev);
        let mut rede_ev = self.rede_ev.take().expect("eventos da rede");
        let mut interno = self.interno_rx.take().expect("recados internos");
        let mut relogio = tokio::time::interval(Duration::from_secs(1));
        relogio.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        self.atualizar_filtro_download();
        self.atualizar_limite_download();
        self.carregar_lista();
        self.reabrir_privadas();
        self.escanear();
        loop {
            tokio::select! {
                p = pedidos.recv() => match p {
                    None | Some(Pedido::Encerrar) => break,
                    Some(p) => self.pedido(p),
                },
                Some(e) = rede_ev.recv() => self.da_rede(e),
                Some(i) = interno.recv() => self.do_interno(i),
                _ = relogio.tick() => self.relogio(),
            }
        }
        for (_, t) in self.tarefas.drain().chain(self.tarefas_dl.drain()) {
            t.abort();
        }
        self.marcar_sujo();
        self.gravar_lista();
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

    /// Uma transferência terminou: conta nas estatísticas e, se pedido, anota no registro de
    /// transferências (`transferencias.log` na pasta de dados).
    fn contar_transferencia(&mut self, envio: bool, bytes: u64, usuario: &str, caminho: &str) {
        let e = &mut self.config.estatisticas;
        if envio {
            e.envios_concluidos += 1;
            e.enviado += bytes;
        } else {
            e.downloads_concluidos += 1;
            e.baixado += bytes;
        }
        if self.config.conversas.registrar_transferencias {
            let texto = if envio {
                format!("Envio terminado: {caminho} para {usuario}")
            } else {
                format!("Download terminado: {caminho} de {usuario}")
            };
            let arquivo = self.pasta.join("transferencias.log");
            if let Err(err) = crate::conversa::gravar(&arquivo, agora(), "transferências", &texto) {
                tracing::warn!("não deu para gravar o registro de transferências: {err}");
            }
        }
        self.config_mudou();
    }

    // ---------- pedidos ----------

    fn pedido(&mut self, p: Pedido) {
        match p {
            Pedido::Conectar { senha } => {
                let c = &self.config;
                let ip_local: Option<std::net::Ipv4Addr> = c.interface.trim().parse().ok();
                // interface de loopback (testes, exemplo `palco`, bancada): a escuta fica só nela;
                // senão, todas, como sempre (os pares chegam de fora)
                let escuta = ip_local
                    .filter(std::net::Ipv4Addr::is_loopback)
                    .unwrap_or(std::net::Ipv4Addr::UNSPECIFIED);
                let opcoes = Opcoes {
                    servidor: c.servidor.clone(),
                    porta_servidor: c.porta_servidor,
                    portas: (c.porta_de, c.porta_ate.max(c.porta_de)),
                    mapear_porta: c.mapear_porta,
                    ip_local,
                    escuta,
                    ..Opcoes::novo(&c.usuario, &senha)
                };
                self.nosso = c.usuario.clone();
                self.rede().enviar(Comando::Conectar(opcoes));
            }
            Pedido::Desconectar => self.rede().enviar(Comando::Desconectar),
            Pedido::Config(c) => {
                let ausente_mudou = c.ausente != self.config.ausente;
                let (a, b) = (&c.transferencias, &self.config.transferencias);
                let pastas_mudaram = a.compartilhadas != b.compartilhadas
                    || a.so_amigos != b.so_amigos
                    || a.de_confianca != b.de_confianca
                    || a.filtros_compartilhar != b.filtros_compartilhar;
                let revelar_mudou = a.revelar_amigos != b.revelar_amigos || a.revelar_confianca != b.revelar_confianca;
                // os contadores são do núcleo; a interface só os zera (muda `desde`)
                let zerou = c.estatisticas.desde != self.config.estatisticas.desde;
                let contadores = self.config.estatisticas.clone();
                self.config = *c;
                if !zerou {
                    self.config.estatisticas = contadores;
                }
                if ausente_mudou {
                    if !self.config.ausente {
                        self.voltou_do_ausente();
                    }
                    self.mandar_status();
                }
                if pastas_mudaram {
                    self.escanear();
                } else if revelar_mudou {
                    self.mandar_contagem();
                }
                self.atualizar_limite();
                self.atualizar_filtro_download();
                self.atualizar_limite_download();
                self.verificar_fila();
            }
            Pedido::Buscar {
                token,
                termo,
                modo,
                auto,
            } => self.buscar(token, &termo, modo, auto),
            Pedido::EsperaVazia(t) => self.vigia.espera = t,
            Pedido::PararBusca { token } => {
                self.vigia.fechou(token);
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
                    if !a {
                        self.voltou_do_ausente();
                    }
                    self.mandar_status();
                    self.config_mudou();
                }
            }
            Pedido::Reescanear => self.escanear(),
            Pedido::CancelarEnvios(ids) => {
                for id in ids {
                    self.cancelar_envio(id, false);
                }
                self.verificar_fila();
            }
            Pedido::RepetirEnvios(ids) => {
                for id in ids {
                    self.repetir_envio(id);
                }
                self.verificar_fila();
            }
            Pedido::LimparEnvios(ids) => {
                for id in ids {
                    self.cancelar_envio(id, true);
                }
                self.verificar_fila();
            }
            Pedido::LimparEnviosTerminados => {
                let ids: Vec<IdTransf> = self
                    .envios
                    .itens
                    .values()
                    .filter(|t| t.estado.terminada())
                    .map(|t| t.id)
                    .collect();
                for id in ids {
                    self.envios.remover(id);
                    self.emitir(Evento::EnvioRemovido(id));
                }
            }
            Pedido::Banir { usuario } => {
                if !self.config.banidos.contains(&usuario) {
                    self.config.banidos.push(usuario.clone());
                    self.config_mudou();
                }
                self.recusar_tudo_de(&usuario);
            }
            Pedido::Desbanir { usuario } => {
                let antes = self.config.banidos.len();
                self.config.banidos.retain(|u| *u != usuario);
                if self.config.banidos.len() != antes {
                    self.config_mudou();
                }
            }
            Pedido::Ignorar { usuario } => {
                if !self.config.ignorados.contains(&usuario) {
                    self.config.ignorados.push(usuario);
                    self.config_mudou();
                }
            }
            Pedido::Designorar { usuario } => {
                let antes = self.config.ignorados.len();
                self.config.ignorados.retain(|u| *u != usuario);
                if self.config.ignorados.len() != antes {
                    self.config_mudou();
                }
            }
            Pedido::Baixar {
                usuario,
                caminho,
                tamanho,
                atributos,
                pasta,
            } => {
                self.baixar(&usuario, &caminho, tamanho, atributos, pasta);
            }
            Pedido::BaixarPasta {
                usuario,
                pasta,
                destino,
                conhecidos,
            } => self.baixar_pasta(&usuario, &pasta, destino, conhecidos),
            Pedido::PausarDownloads(ids) => self.pausar_downloads(ids),
            Pedido::RetomarDownloads(ids) => self.retomar_downloads(ids),
            Pedido::LimparDownloads(ids) => self.limpar_downloads(ids),
            Pedido::LimparDownloadsTerminados => {
                let ids: Vec<IdTransf> = self
                    .downloads
                    .itens
                    .values()
                    .filter(|t| t.estado.terminada())
                    .map(|t| t.id)
                    .collect();
                self.limpar_downloads(ids);
            }
            Pedido::Navegar { usuario } => self.navegar(&usuario),
            Pedido::Perfil { usuario } => self.ver_perfil(&usuario),
            Pedido::PararUsuario { usuario } => self.parar_usuario(&usuario),
            Pedido::Social(p) => self.pedido_social(p),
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

    fn buscar(&mut self, token: u32, termo: &str, modo: Modo, auto: bool) {
        let t = busca::tratar(termo);
        if t.transmitido.is_empty() {
            self.emitir(Evento::BuscaFalhou {
                token,
                motivo: "busca vazia".into(),
            });
            return;
        }
        if self.config.busca.historico_ligado && !auto {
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
        // sem conexão ela nem sai (`enviar_busca` avisa): não há resposta a esperar
        if !auto && modo == Modo::Global && self.logado() {
            self.vigia.comecou(token, Instant::now());
        }
        if auto && modo == Modo::Desejo {
            self.vez.trava().saiu(Instant::now(), false);
        }
        self.emitir(Evento::BuscaIniciada {
            token,
            termo: t.clone(),
            modo: modo.clone(),
            auto,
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
        // o log não leva o termo nem nomes (vai no diagnóstico): só o token e o tipo de busca
        let tipo = match modo {
            Modo::Global => "rede",
            Modo::Desejo => "desejo",
            Modo::Sala(_) => "sala",
            _ => "outra",
        };
        info!("busca {token} enviada ({tipo})");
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
        self.vez.trava().saiu(Instant::now(), true);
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
        // o app pode ter usado a vez há pouco: espera o intervalo dela
        let agora = Instant::now();
        let falta = {
            let v = self.vez.trava();
            (!v.pessoa_pode(agora)).then(|| v.falta(agora))
        };
        if let Some(f) = falta {
            self.proximo_desejo = Some(agora + f);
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
        if b.resultados == 0 {
            info!("busca {}: primeiros resultados", r.token);
        }
        b.resultados += novos.len();
        b.usuarios.insert(usuario.clone());
        if let Some(d) = b.desejo.clone() {
            let quantos = novos.len();
            self.emitir(Evento::DesejoEncontrado { termo: d, quantos });
        }
        if self.vigia.resultados(r.token) == Some(crate::vez::Veredito::Voltou) {
            self.vez.trava().pausada = false;
            info!("buscas voltaram a dar resultado: automáticas seguem");
            self.emitir(Evento::BuscasVoltaram);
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
                let saiu = !matches!(s, Estado::Conectado { .. }) && self.logado();
                if saiu {
                    self.estado = s.clone();
                    self.vigia.caiu();
                    self.downloads_ao_sair();
                    self.social_ao_sair();
                }
                if !matches!(s, Estado::Conectado { .. }) {
                    self.frases_excluidas.clear();
                    self.proprios.clear();
                    self.intervalo_desejos = 0;
                    self.proximo_desejo = None;
                    // a última busca fica: reconectar não abre uma rajada
                    self.vez.trava().intervalo_s = 0;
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
                self.falha_par_download(&usuario, &mensagens, desconectado);
                self.falha_par_usuario(&usuario, &mensagens, desconectado);
                let mut mudou = false;
                for m in mensagens {
                    if let Par::TransferRequest(r) = m
                        && r.direcao == direcao::ENVIAR
                        && let Some(id) = self.envios.por_token(&usuario, r.token)
                    {
                        let f = if desconectado {
                            Falha::UsuarioSaiu
                        } else {
                            Falha::TempoEsgotado
                        };
                        self.encerrar_envio(id, EstadoTransf::Falhou(f));
                        mudou = true;
                    }
                }
                if mudou {
                    self.verificar_fila();
                }
            }
            E::Busca { usuario, token, termo } => self.pedido_de_busca(&usuario, token, &termo),
            E::Arquivo(a) => self.arquivo_chegou(a),
        }
    }

    fn ao_entrar(&mut self) {
        self.mandar_status();
        let nosso = self.nosso.clone();
        self.rede().servidor(envio::WatchUser { usuario: nosso });
        self.rede().servidor(envio::CheckPrivileges {});
        self.mandar_contagem();
        self.proxima_fila = Instant::now() + Duration::from_secs(10);
        self.verificar_fila();
        self.downloads_ao_entrar();
        self.social_ao_entrar();
    }

    fn do_servidor(&mut self, m: Recebe) {
        let Some(m) = self.do_servidor_social(m) else { return };
        match m {
            Recebe::WishlistInterval(w) => {
                self.intervalo_desejos = w.segundos;
                self.vez.trava().intervalo_s = w.segundos;
                self.emitir(Evento::IntervaloDesejos(w.segundos));
                if w.segundos > 0 {
                    self.proximo_desejo = Some(Instant::now() + Duration::from_secs(u64::from(w.segundos)));
                }
            }
            Recebe::ExcludedSearchPhrases(f) => {
                self.frases_excluidas = f.frases.iter().map(|x| x.to_lowercase()).collect();
            }
            Recebe::AdminMessage(a) => self.emitir(Evento::Aviso(a.texto)),
            Recebe::PrivilegedUsers(p) => {
                self.privilegiados = p.usuarios.into_iter().collect();
            }
            Recebe::GetUserStats(e) if e.usuario == self.nosso => {
                self.velocidade_envio = e.estatisticas.velocidade;
            }
            Recebe::WatchUser(w) if w.usuario == self.nosso => {
                if w.dados.is_none() {
                    tracing::warn!("o servidor diz que a conta {} não existe", self.nosso);
                }
                self.emitir(Evento::Conta {
                    ativa: w.dados.is_some(),
                });
                if let Some(d) = w.dados {
                    self.velocidade_envio = d.estatisticas.velocidade;
                }
            }
            Recebe::WatchUser(w) => {
                let st = w
                    .dados
                    .as_ref()
                    .map_or(slsk_net::proto::tipos::status::DESCONECTADO, |d| d.status);
                self.status_de(&w.usuario, st);
                self.emitir(Evento::Status {
                    usuario: w.usuario.clone(),
                    status: st,
                    privilegiado: self.privilegiados.contains(&w.usuario),
                });
                self.status_social(&w.usuario, st);
                if let Some(d) = w.dados {
                    self.emitir(Evento::Estatisticas {
                        usuario: w.usuario,
                        velocidade: d.estatisticas.velocidade,
                        arquivos: d.estatisticas.arquivos,
                        pastas: d.estatisticas.pastas,
                    });
                }
            }
            Recebe::GetUserStatus(g) => {
                if g.privilegiado {
                    self.privilegiados.insert(g.usuario.clone());
                }
                self.status_de(&g.usuario, g.status);
                self.emitir(Evento::Status {
                    usuario: g.usuario.clone(),
                    status: g.status,
                    privilegiado: g.privilegiado,
                });
                self.status_social(&g.usuario, g.status);
            }
            Recebe::GetUserStats(e) => self.emitir(Evento::Estatisticas {
                usuario: e.usuario,
                velocidade: e.estatisticas.velocidade,
                arquivos: e.estatisticas.arquivos,
                pastas: e.estatisticas.pastas,
            }),
            _ => {}
        }
    }

    fn relogio(&mut self) {
        let agora = Instant::now();
        if let Some(crate::vez::Veredito::Parou(vazias)) = self.vigia.conferir(agora) {
            self.vez.trava().pausada = true;
            info!("{vazias} buscas seguidas sem resultado: automáticas pausadas");
            self.emitir(Evento::BuscasPararam { vazias });
        }
        let tem = self.config.busca.desejos.iter().any(|d| d.automatico);
        self.vez.trava().pessoa_tem = tem;
        if self.logado() && self.intervalo_desejos > 0 && self.proximo_desejo.is_some_and(|t| t <= agora) {
            self.proximo_desejo = Some(agora + Duration::from_secs(u64::from(self.intervalo_desejos)));
            self.proximo_da_wishlist();
        }
        // pedidos de envio sem resposta
        let vencidos: Vec<IdTransf> = self
            .prazos
            .iter()
            .filter(|(_, t)| **t <= agora)
            .map(|(i, _)| *i)
            .collect();
        for id in &vencidos {
            self.encerrar_envio(*id, EstadoTransf::Falhou(Falha::TempoEsgotado));
            if self.repedidos.remove(id) {
                self.repetir_envio(*id);
            }
        }
        if !vencidos.is_empty() || agora >= self.proxima_fila {
            self.proxima_fila = agora + Duration::from_secs(10);
            self.verificar_fila();
        }
        if agora >= self.proxima_reposicao {
            self.proxima_reposicao = agora + Duration::from_secs(180);
            for id in self.envios.repor_esgotados() {
                self.emitir_envio(id);
            }
            self.verificar_fila();
        }
        self.varredura_do_dia();
        self.relogio_downloads(agora);
        if agora >= self.proxima_gravacao {
            self.proxima_gravacao = agora + Duration::from_secs(10);
            self.gravar_lista();
        }
    }
}

fn agora() -> u64 {
    transferencia::agora()
}
