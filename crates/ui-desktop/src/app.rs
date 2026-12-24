//! A casca do app: estado, ligação com o motor e o player, navegação, tema, paleta de comandos.
//! O desenho fica em `render.rs`.

use crate::aparencia::ModoTema;
use crate::menu_ctx::MenuCtx;
use crate::telas::colecao::Vistas;
use crate::telas::paleta::ItemPaleta;
use crate::telas::tocando::LetraCarregada;
use crate::telas::tocando::Painel;
use std::cell::Cell;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use core_audio::dsp::ReplayGain;
use core_audio::fila::{Item, Repetir};
use core_audio::player::{Estado, EventoAudio, Instantaneo, Player};
use core_library::colecao::{Colecao, ColunaFaixa, OrdemAlbum, TipoArtista};
use core_store::{Contagens, ParaTocar};
use engine::Motor;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AnyWindowHandle, AppContext, Bounds, Context, Entity, FocusHandle, Pixels, ScrollHandle, Subscription, Window,
};

use crate::capas_lru::CapasLru;
use crate::cor::{self, Cor};
use crate::mola::Mola;
use crate::sessao::Sessao;
use crate::sons::{Som, Sons};
use crate::tokens::{Papeis, t};

/// Quantas bandas o visualizador mede (espelhadas no estilo "chamas").
pub const BANDAS_VIS: usize = 28;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tela {
    Inicio,
    Descobrir,
    Buscar,
    Albuns,
    Artistas,
    Generos,
    Faixas,
    Playlists,
    Soulseek,
    Comunidade,
    Pastas,
    Tocando,
    Esteira,
    Aparelhos,
    Estatisticas,
    Feedback,
    Spotify,
    Verificador,
    Plugins,
    Repetidas,
    Verificacoes,
    Notificacoes,
    Guia,
    Config,
}

impl Tela {
    /// Na ordem dos atalhos: Ctrl 1 a Ctrl 0 são as dez primeiras (as três abas fixas primeiro: Início,
    /// Soulseek e Buscar; o Descobrir saiu da barra a pedido do usuário e fica no Ctrl 9 e no Explorar).
    pub const TODAS: [Tela; 24] = [
        Tela::Inicio,
        Tela::Soulseek,
        Tela::Buscar,
        Tela::Albuns,
        Tela::Artistas,
        Tela::Generos,
        Tela::Faixas,
        Tela::Playlists,
        Tela::Descobrir,
        Tela::Comunidade,
        Tela::Pastas,
        Tela::Tocando,
        Tela::Esteira,
        Tela::Aparelhos,
        Tela::Estatisticas,
        Tela::Feedback,
        Tela::Spotify,
        Tela::Verificador,
        Tela::Plugins,
        Tela::Repetidas,
        Tela::Verificacoes,
        Tela::Notificacoes,
        Tela::Guia,
        Tela::Config,
    ];

    /// As telas da coleção, que têm filtro e voltam de um detalhe.
    pub fn e_colecao(self) -> bool {
        matches!(
            self,
            Tela::Albuns | Tela::Artistas | Tela::Generos | Tela::Faixas | Tela::Pastas
        )
    }

    /// As telas da Biblioteca em tela cheia (as fichas no topo trocam entre elas).
    pub fn e_biblioteca(self) -> bool {
        self.e_colecao() || self == Tela::Playlists
    }

    pub fn nome(self) -> &'static str {
        match self {
            Tela::Inicio => tr!("Início"),
            Tela::Descobrir => tr!("Descobrir"),
            Tela::Buscar => tr!("Buscar"),
            Tela::Albuns => tr!("Álbuns"),
            Tela::Artistas => tr!("Artistas"),
            Tela::Generos => tr!("Gêneros"),
            Tela::Faixas => tr!("Faixas"),
            Tela::Pastas => tr!("Pastas"),
            Tela::Playlists => tr!("Playlists"),
            Tela::Tocando => tr!("Tocando agora"),
            Tela::Soulseek => tr!("Soulseek"),
            Tela::Comunidade => tr!("Comunidade"),
            Tela::Esteira => tr!("Esteira"),
            Tela::Aparelhos => tr!("Aparelhos"),
            Tela::Estatisticas => tr!("Estatísticas"),
            Tela::Feedback => tr!("Feedback"),
            Tela::Spotify => tr!("Trazer do Spotify"),
            Tela::Verificador => tr!("Verificador"),
            Tela::Plugins => tr!("Plugins"),
            Tela::Repetidas => tr!("Repetidas"),
            Tela::Verificacoes => tr!("Verificações"),
            Tela::Notificacoes => tr!("Notificações"),
            Tela::Guia => tr!("Tutorial"),
            Tela::Config => tr!("Configurações"),
        }
    }

    pub fn chave(self) -> &'static str {
        match self {
            Tela::Inicio => "inicio",
            Tela::Descobrir => "descobrir",
            Tela::Buscar => "buscar",
            Tela::Albuns => "albuns",
            Tela::Artistas => "artistas",
            Tela::Generos => "generos",
            Tela::Faixas => "faixas",
            Tela::Pastas => "pastas",
            Tela::Playlists => "playlists",
            Tela::Tocando => "tocando",
            Tela::Soulseek => "soulseek",
            Tela::Comunidade => "comunidade",
            Tela::Esteira => "esteira",
            Tela::Aparelhos => "aparelhos",
            Tela::Estatisticas => "estatisticas",
            Tela::Feedback => "feedback",
            Tela::Spotify => "spotify",
            Tela::Verificador => "verificador",
            Tela::Plugins => "plugins",
            Tela::Repetidas => "repetidas",
            Tela::Verificacoes => "verificacoes",
            Tela::Notificacoes => "notificacoes",
            Tela::Guia => "guia",
            Tela::Config => "config",
        }
    }

    pub fn de_chave(s: &str) -> Option<Tela> {
        Self::TODAS.into_iter().find(|t| t.chave() == s)
    }

    pub fn icone(self) -> &'static str {
        match self {
            Tela::Inicio => "house",
            Tela::Descobrir => "compass",
            Tela::Buscar => "search",
            Tela::Albuns => "disc-3",
            Tela::Artistas => "mic-vocal",
            Tela::Generos => "tags",
            Tela::Faixas => "list-music",
            Tela::Pastas => "folder-open",
            Tela::Playlists => "library",
            Tela::Tocando => "audio-lines",
            Tela::Soulseek => "radio",
            Tela::Comunidade => "messages-square",
            Tela::Esteira => "workflow",
            Tela::Aparelhos => "smartphone",
            Tela::Estatisticas => "chart-no-axes-column",
            Tela::Feedback => "megaphone",
            Tela::Spotify => "inbox",
            Tela::Verificador => "scan-search",
            Tela::Plugins => "plug",
            Tela::Repetidas => "copy-check",
            Tela::Verificacoes => "shield-check",
            Tela::Notificacoes => "bell",
            Tela::Guia => "graduation-cap",
            Tela::Config => "settings",
        }
    }

    /// Atalho de teclado.
    pub fn atalho(self) -> &'static str {
        match self {
            Tela::Inicio => tr!("Ctrl 1"),
            Tela::Descobrir => tr!("Ctrl 9"),
            Tela::Buscar => tr!("Ctrl 3"),
            Tela::Albuns => tr!("Ctrl 4"),
            Tela::Artistas => tr!("Ctrl 5"),
            Tela::Generos => tr!("Ctrl 6"),
            Tela::Faixas => tr!("Ctrl 7"),
            Tela::Playlists => tr!("Ctrl 8"),
            Tela::Soulseek => tr!("Ctrl 2"),
            Tela::Comunidade => tr!("Ctrl 0"),
            Tela::Pastas
            | Tela::Estatisticas
            | Tela::Feedback
            | Tela::Spotify
            | Tela::Verificador
            | Tela::Plugins
            | Tela::Repetidas
            | Tela::Verificacoes
            | Tela::Guia => "",
            Tela::Notificacoes => tr!("Ctrl N"),
            Tela::Tocando => tr!("Ctrl J"),
            Tela::Esteira => tr!("Ctrl E"),
            Tela::Aparelhos => tr!("Ctrl D"),
            Tela::Config => tr!("Ctrl ,"),
        }
    }

    pub fn ordem(self) -> usize {
        Self::TODAS.iter().position(|t| *t == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    Ir(Tela),
    /// Os filtros da lista de faixas (artista, álbum, gênero, estrelas, qualidade).
    Facetas(crate::render::AcaoFacetas),
    /// "Procurar letras" em massa.
    Letras(crate::render::AcaoLetras),
    TocarPausar,
    Proxima,
    Anterior,
    Parar,
    /// Boas-vindas: vai ao passo (ou fecha com `None`, marcando como vistas).
    BoasVindas(Option<usize>),
    /// Ctrl+J: a lista de faixas rola até a que está tocando.
    IrParaTocando,
    AlternarAleatorio,
    CiclarRepetir,
    Tema(ModoTema),
    AlternarExclusivo,
    AlternarManterTaxa,
    AlternarMovimento,
    AlternarSons,
    AlternarCorDaCapa,
    TocarTudo,
    TestarSom(Som),
    TocarFaixa(i64),
    AbrirPaleta,
    AlternarMudo,
    AbrirAlbum(usize),
    AbrirArtista(TipoArtista, usize),
    AbrirGenero(usize),
    /// `None`: a lista das pastas vigiadas
    AbrirPasta(Option<String>),
    Voltar,
    TocarAlbum {
        album: usize,
        aleatorio: bool,
    },
    TocarIds {
        ids: Vec<i64>,
        inicio: usize,
        aleatorio: bool,
    },
    OrdemAlbuns(OrdemAlbum),
    MostrarArtistas(TipoArtista),
    OrdenarFaixas(ColunaFaixa),
    AlternarMenuOrdem,
    LimparFiltro,
    // R2.4: tocar
    Painel(Painel),
    IrNaFila(usize),
    RemoverDaFila(usize),
    MoverNaFila {
        de: usize,
        para: usize,
    },
    LimparFila,
    TocarEmSeguida(Vec<i64>),
    /// Ouvir um trecho só para conferir, sem mexer na fila (de novo: para). As outras cópias vão sendo analisadas.
    Trecho {
        caminho: PathBuf,
        vizinhas: Vec<PathBuf>,
    },
    AdicionarAFila(Vec<i64>),
    MostrarNaPasta(String),
    /// a esteira busca no Soulseek o álbum inteiro (índice em `Colecao::albuns`)
    /// Esteira sobre a coleção (menu de contexto): faixas que faltam nos álbuns dados.
    CompletarAlbuns(Vec<usize>),
    /// Esteira sobre a coleção: versão melhor dos álbuns dados.
    VersaoMelhor(Vec<usize>),
    /// Álbuns de estúdio do artista que a coleção não tem (MusicBrainz), num diálogo.
    AlbunsQueFaltam(String),
    AbrirAlbumDaFaixa(i64),
    AbrirArtistaDoNome(String),
    FecharMenu,
    BuscarPara(f64),
    AlternarCapaCheia,
    AlternarMini,
    SeguirLetra,
    /// R7.10: o timer para dormir (escolha) e o submenu dele, perto da barra
    Dormir(crate::telas::barra::dormir::EscolhaDormir),
    MenuDormir,
    /// R7.10: copia um texto (Compartilhar no menu de uma faixa)
    Copiar(String),
    // R2.5
    Lista(crate::telas::playlists::AcaoLista),
    // R2.6
    Servico(crate::telas::servicos::AcaoServico),
    Config(crate::telas::config::AcaoConfig),
    // R3.6
    Slsk(crate::telas::slsk::AcaoSlsk),
    Social(crate::telas::social::AcaoSocial),
    // R4.8
    Esteira(crate::telas::esteira::AcaoEsteira),
    Aparelhos(crate::telas::aparelhos::AcaoAparelhos),
    // R7.2
    Aba(AcaoAba),
    /// Fixa ou desafixa no topo da Biblioteca (`pl:ID`, `al:CHAVE`, `ar:NOME`, `ge:NOME`).
    Fixar(String),
    /// R7.9: fixa (ou muda de lugar entre os fixados) antes de outro fixado, ou no fim
    FixarEm {
        chave: String,
        antes: Option<String>,
    },
    /// Recolhe ou abre uma seção da Biblioteca na lateral.
    Secao(&'static str),
    /// A lista "Amei" (a inteligente com as faixas amadas; criada na primeira vez).
    AbrirAmei,
    /// Vai para um lugar na aba ativa.
    AbrirLugar(crate::abas::Lugar),
    // R7.3
    Barra(crate::telas::barra::AcaoBarra),
    // R7.4
    Inicio(crate::telas::inicio::AcaoInicio),
    // R7.5
    Descobrir(crate::telas::descobrir::AcaoDescobrir),
    Busca(crate::telas::buscar::AcaoBusca),
    Pagina(crate::telas::paginas::AcaoPagina),
    /// R7.8: os cabeçalhos dos blocos da fila
    Fila(crate::telas::tocando::AcaoFila),
    /// relatos ao desenvolvedor
    Feedback(crate::telas::feedback::AcaoFeedback),
    Spotify(crate::telas::spotify::AcaoSpotify),
    Plugins(crate::telas::plugins::AcaoPlugins),
    Verificador(crate::telas::verificador::AcaoVerificador),
    Procurar(crate::telas::procurar::AcaoProcurar),
    Editor(crate::telas::editor::AcaoEditor),
    Downloads(crate::telas::downloads::AcaoDownloads),
    Nomes(crate::telas::nomes::AcaoNomes),
    /// trocar a capa de um álbum ou a foto de um artista
    Imagens(crate::telas::imagens::AcaoImagens),
    Repetidas(crate::telas::repetidas::AcaoRepetidas),
    Verificacoes(crate::telas::verificacoes::AcaoVerif),
    Saidas(crate::telas::saidas::AcaoSaida),
    /// O sino.
    Notificacoes(crate::telas::notificacoes::AcaoNotif),
    Catalogo(crate::telas::catalogo::AcaoCatalogo),
    LetraDeNovo(String),
    /// Procura uma letra melhor (sincronizada > simples) para a faixa.
    LetraMelhor(String),
    LetraNoArquivo(String),
    Estatisticas(crate::telas::estatisticas::AcaoEstatisticas),
    Guia(crate::telas::guia::AcaoGuia),
}

/// Abas estilo navegador (R7.2).
#[derive(Debug, Clone, PartialEq)]
pub enum AcaoAba {
    Ativar(usize),
    Fechar(usize),
    Reabrir,
    Passo(isize),
    Nova(crate::abas::Lugar),
    Ferramenta(Tela),
}

/// O que está aberto por cima da lista de uma tela da coleção.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Detalhe {
    Album(usize),
    Artista(TipoArtista, usize),
    Genero(usize),
    /// R7.7: a página da faixa (Letra, Créditos, Parecidas)
    Faixa(usize),
}

pub fn chave_tipo(t: TipoArtista) -> &'static str {
    match t {
        TipoArtista::Faixa => "faixa",
        TipoArtista::Album => "album",
        TipoArtista::Todos => "todos",
    }
}

pub fn tipo_de_chave(s: &str) -> TipoArtista {
    match s {
        "album" => TipoArtista::Album,
        "todos" => TipoArtista::Todos,
        _ => TipoArtista::Faixa,
    }
}

/// Aviso passageiro (canto inferior direito).
pub struct Aviso {
    pub texto: String,
    /// o detalhe técnico de um erro (o código do sistema, o caminho): não vai na tela, só no "Relatar isso"
    pub detalhe: Option<String>,
    /// a tela em que apareceu: trocar de tela tira o aviso
    pub tela: Tela,
    pub erro: bool,
    /// a ação que volta atrás o que o aviso conta (o botão "Desfazer")
    pub desfazer: Option<Acao>,
    pub desde: Instant,
    pub mola: Mola,
}

pub struct Casca {
    pub feedback: crate::telas::feedback::FeedbackUi,
    pub spotify: crate::telas::spotify::SpotifyUi,
    pub plugins: crate::telas::plugins::PluginsUi,
    pub verificador: crate::telas::verificador::VerificadorUi,
    pub procurar: crate::telas::procurar::ProcurarUi,
    pub editor: Option<crate::telas::editor::EditorTags>,
    pub imagens: Option<crate::telas::imagens::EditorImagens>,
    pub downloads_ui: crate::telas::downloads::DownloadsUi,
    pub nomes_ui: crate::telas::nomes::NomesUi,
    pub repetidas_ui: crate::telas::repetidas::RepetidasUi,
    pub verificacoes_ui: crate::telas::verificacoes::VerificacoesUi,
    pub notificacoes: crate::telas::notificacoes::Central,
    pub saidas_ui: crate::telas::saidas::SaidasUi,
    pub catalogo_ui: crate::telas::catalogo::CatalogoUi,
    pub estatisticas: crate::telas::estatisticas::EstatisticasUi,
    pub guia: crate::telas::guia::GuiaUi,
    pub foco: FocusHandle,
    /// O título "Sua biblioteca" da lateral (um botão que leva ao Início, alcançável pelo Tab).
    pub foco_biblioteca: FocusHandle,
    pub motor: Motor,
    pub player: Player,
    rx: async_channel::Receiver<EventoAudio>,
    pub sons: Sons,

    pub inst: Instantaneo,
    pub atual: Option<ParaTocar>,
    pub contagens: Contagens,
    pub fila_len: usize,
    pub dir_capas: PathBuf,
    pub derivados: HashMap<String, crate::capa::Derivados>,
    pub fundo_atual: Option<PathBuf>,
    pub fundo_anterior: Option<PathBuf>,

    pub tela: Tela,
    pub tela_anterior: Option<Tela>,
    pub direcao: f32,
    /// Abas estilo navegador (R7.2).
    pub abas: crate::abas::Abas,
    /// Ctrl apertado no último clique (e quando): a navegação que ele causar abre numa aba nova.
    pub ctrl_clique: Option<Instant>,

    pub modo_tema: ModoTema,
    pub papeis_de: Papeis,
    pub papeis_para: Papeis,
    pub cor_da_capa: bool,
    /// A cor de destaque do Windows (relida quando a janela volta ao foco ou o tema do sistema muda).
    pub cor_windows: Option<Cor>,
    /// Impressão digital do pacote de tema; mudou, o app relê (edição ao vivo).
    pub pacote_assinatura: Option<(std::time::SystemTime, usize)>,
    pub pacote_pendente: bool,
    /// Pacotes instalados (relidos a cada 2 s com a tela de configurações aberta).
    pub pacotes_vistos: (Option<std::time::Instant>, Vec<crate::pacote::Info>),
    _aparencia: Vec<Subscription>,
    pub sons_ligados: bool,
    pub movimento: String,
    pub reduzido: bool,
    pub acento_alvo: Cor,

    pub molas: HashMap<String, Mola>,
    pub ultimo_quadro: Option<Instant>,
    pub animando: bool,
    pub quadros: Vec<f32>,

    pub paleta_aberta: bool,
    pub paleta: Entity<InputState>,
    pub itens_paleta: Vec<ItemPaleta>,
    pub sel: usize,
    _assinatura: Subscription,

    pub busca_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// A altura da faixa do aviso no quadro anterior (a página desconta dela)
    pub aviso_altura: Rc<Cell<f32>>,
    pub volume_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// onde a capa estava no último quadro, na barra e no "Tocando agora" (para a capa voar entre elas)
    pub caixa_capa_barra: Rc<Cell<Bounds<Pixels>>>,
    pub caixa_capa_toc: Rc<Cell<Bounds<Pixels>>>,
    /// capa voando: `Some(true)` da barra para o "Tocando agora", `Some(false)` de volta
    pub voo: Option<bool>,
    pub arrastando_busca: Option<f32>,
    pub arrastando_volume: bool,

    pub aviso: Option<Aviso>,
    pub titulo_anterior: Option<(String, String)>,
    salvo_em: Instant,
    pub(crate) sessao_mudou: bool,
    /// Último redesenho pedido só por posição (o player avisa a 10 Hz; a barra se interpola).
    pos_redesenho: Instant,
    pub demo: Option<(Instant, usize)>,
    /// `--estresse`: o roteiro do `--demo` em volta sem fim (R7.15, caça a vazamentos)
    pub estresse: Option<u32>,

    // coleção (R2.3)
    pub colecao: Option<Arc<Colecao>>,
    pub colecao_ms: Option<f32>,
    pub carregando: bool,
    pub ordem_albuns: OrdemAlbum,
    pub tipo_artista: TipoArtista,
    pub coluna_faixas: ColunaFaixa,
    pub faixas_desc: bool,
    pub filtro: Entity<InputState>,
    pub filtros: HashMap<Tela, String>,
    _assinatura_filtro: Subscription,
    _assinatura_nome: Subscription,
    _assinatura_youtube: Subscription,
    /// O campo da aba Buscar (R7.2): a aba vira este campo quando está ativa.
    pub busca: Entity<InputState>,
    _assinatura_busca: Subscription,
    pub detalhe: Option<Detalhe>,
    pub pasta_atual: Option<String>,
    pub menu_ordem: bool,
    pub vistas: Vistas,
    /// Só mudam com a coleção (as estrelas e o "amei" não mexem nelas), ao contrário de `vistas`.
    pub ordens_lateral: Option<Arc<crate::telas::lateral::desenho::OrdensLateral>>,
    /// A largura da tabela de faixas desenhada agora: diz quantas colunas cabem.
    pub largura_tabela: f32,
    /// A página é baixa (a janela mínima): os cabeçalhos das listas encolhem para sobrar lugar para as linhas.
    pub pagina_baixa: bool,
    /// A largura que cada seletor de segmentos teve no último quadro.
    pub larguras_seg: HashMap<&'static str, Rc<Cell<f32>>>,
    /// Onde está cada fixado na coleção: (tipo de artista, os fixados, índices).
    pub fixados_lateral: Option<(TipoArtista, Vec<String>, Vec<Option<usize>>)>,
    pub rolagens: HashMap<&'static str, gpui_kit::UniformListScrollHandle>,
    /// Modo toque, alto contraste e teclado na tela (acesso_ui.rs).
    pub acesso: crate::acesso_ui::Estado,
    /// prateleiras da página Início (refeitas quando a coleção muda ou vira o dia)
    pub prateleiras: Option<Rc<crate::render::Prateleiras>>,
    /// rolagens lidas da sessão, aplicadas quando cada lista aparece pela primeira vez
    pub rolagens_salvas: HashMap<String, f32>,
    /// rolar a lista até a faixa tocando no próximo quadro
    pub pular_pendente: bool,
    /// Faixas selecionadas na lista de faixas (índices da coleção) e a âncora do Shift (posição na lista).
    pub sel_faixas: std::collections::BTreeSet<usize>,
    pub ancora_sel: Option<usize>,
    pub capas_lru: Entity<CapasLru>,
    pub grades: HashMap<String, Option<PathBuf>>,
    pub grades_pendentes: HashSet<String>,
    /// Para capturas: posição na grade de álbuns a abrir quando a coleção ficar pronta.
    pub album_inicial: Option<usize>,
    /// capturas: abre o menu de contexto do primeiro álbum quando a coleção chega
    pub menu_inicial: bool,

    // R2.4
    pub painel: Painel,
    /// caminho da faixa a que a letra pertence, e a letra (se houver)
    pub letra: Option<(String, LetraCarregada)>,
    pub rolagem_letra: ScrollHandle,
    /// rolou a letra na mão: para de seguir até este instante
    pub letra_manual_ate: Option<Instant>,
    /// última posição conhecida do player e quando chegou (a interface interpola entre eventos)
    pub pos_ref: (f64, Instant),
    pub fila_itens: Vec<Item>,
    pub fila_pos: Option<usize>,
    /// R7.8: o nome de cada bloco da fila, o último número dado e as linhas do painel
    pub blocos: HashMap<u32, crate::telas::tocando::Bloco>,
    pub bloco_seq: u32,
    pub linhas_fila: Vec<crate::telas::tocando::LinhaFila>,
    pub menu: Option<MenuCtx>,
    pub capa_cheia: bool,
    /// último movimento do mouse na capa cheia (os controles somem depois de um tempo parado)
    pub capa_cheia_mov: std::time::Instant,
    pub mini: Option<AnyWindowHandle>,
    /// a janela principal (para voltar a ela ao fechar o mini)
    pub principal: Option<AnyWindowHandle>,
    /// id da faixa → índice em `colecao.faixas`
    pub por_id: HashMap<i64, usize>,
    /// item com o cursor do teclado, por tela da coleção
    pub cursor: HashMap<Tela, usize>,
    /// o cursor só aparece depois de usar o teclado (some ao mexer o mouse)
    pub cursor_visivel: bool,
    /// colunas das grades no último quadro (para as setas para cima e para baixo)
    pub colunas: HashMap<Tela, usize>,
    pub tique_agendado: bool,
    /// Passo das boas-vindas abertas (0 a 2), ou fechadas.
    pub boas_vindas: Option<usize>,
    /// R9: arquivos que outras cópias mandaram ("Abrir com"), juntados por um instante (vários de uma vez).
    pub abrir_pendentes: Vec<PathBuf>,
    pub boas_vindas_fechando: bool,
    /// Uma janela de escolher pasta ou arquivo do Windows já está aberta: o clique repetido não abre outra.
    pub escolhendo: bool,
    /// A pasta da coleção mudou com a leitura em andamento: lê de novo quando ela acabar.
    pub reler_colecao: bool,
    /// O painel que desliza de trás do mini (`mini::Gaveta`), enquanto o mini está aberto.
    pub mini_gaveta: Option<crate::telas::mini::Gaveta>,
    /// Onde o botão desceu na capa do mini: vira arrasto da janela quando o mouse anda.
    pub mini_pega: Option<gpui_kit::Point<gpui_kit::Pixels>>,
    /// A linha do tempo do mini sendo arrastada (0 a 1) e onde ela está na janela.
    pub mini_arrasto: Option<f32>,
    pub mini_trilha: Rc<std::cell::Cell<gpui_kit::Bounds<gpui_kit::Pixels>>>,
    /// A opção do mini sob o mouse (a gaveta escreve o nome dela).
    pub mini_dica: Option<&'static str>,
    /// O "por cima" já aplicado à janela do mini (None: ainda não, logo depois de abrir).
    pub mini_topo: Option<bool>,
    /// Formato do mini já aplicado à janela (true: capa).
    pub mini_formato: Option<(bool, bool)>,
    /// Bandas do visualizador já suavizadas (sobem rápido, descem devagar) e quando mediram.
    /// R8.9: o visualizador é uma ilha (`ilhas::Visualizador`); a casca só diz onde e como
    pub vis_estado: crate::ilhas::VisCompartilhado,
    pub vis: Option<gpui_kit::WeakEntity<crate::ilhas::Visualizador>>,
    /// R8.9: a parte tocada da linha do tempo e o relógio (`ilhas::Progresso`)
    pub prog_estado: crate::ilhas::ProgCompartilhado,
    pub prog: Option<gpui_kit::WeakEntity<crate::ilhas::Progresso>>,

    // R2.5
    pub listas: crate::telas::playlists::Listas,
    pub dialogos: crate::dialogos::Dialogos,
    /// o campo de nome dos diálogos de playlist (e do editor de regras)
    pub nome_lista: Entity<InputState>,
    /// o link da playlist do YouTube, na tela de trazer
    pub link_youtube: Entity<InputState>,
    pub ouvindo: Option<crate::telas::playlists::Ouvindo>,
    /// a seção das configurações em que o app abre (depois de migrar, instalar ou atualizar)
    pub secao_inicial: Option<crate::telas::config::Secao>,
    /// capturas: o que abrir quando a coleção chegar (`--abrir`)
    #[cfg(feature = "bancada")]
    pub abrir_inicial: Option<String>,

    // R2.6
    pub sistema: Option<crate::sistema::Sistema>,
    /// a janela principal no Windows (esconder na bandeja, mostrar de volta)
    pub hwnd: isize,
    /// Há faixas sendo arrastadas (mostra o painel de soltar numa playlist).
    pub arrasto_faixas: Rc<std::cell::Cell<bool>>,
    /// A janela abriu com a barra de título do Windows (a opção só vale ao reabrir).
    pub barra_sistema: bool,
    /// A capa posta no ícone da janela agora (hash; os hashes do mosaico juntos), para não refazer à toa.
    pub icone_capa: Option<String>,
    /// A fila nasceu de uma playlist: as capas do mosaico dela e os caminhos das faixas. Enquanto toca uma
    /// faixa dela, o ícone da janela é o mosaico da playlist; qualquer outra fila apaga.
    pub icone_playlist: Option<(Vec<String>, HashSet<String>)>,
    /// A playlist de onde veio a fila que está tocando (a lateral e o cabeçalho dela mostram isso).
    pub lista_tocando: Option<i64>,
    /// foto e resumo dos artistas, pela chave (nome dobrado)
    pub artistas_info: HashMap<String, Rc<core_store::servicos::ArtistaInfo>>,
    /// letra pedida ao LRCLIB para esta faixa (a tela diz "procurando")
    pub letra_pedida: Option<(String, std::time::Instant)>,
    /// o LRCLIB disse que esta faixa é instrumental
    pub letra_instrumental: Option<String>,
    /// R7.3: a rádio local, a forma de onda da faixa atual (caminho, picos) e a letra flutuante
    pub radio: Option<crate::telas::barra::Radio>,
    /// R7.10: o timer para dormir ligado
    pub dormir: Option<crate::telas::barra::dormir::Dormir>,
    pub onda: Option<(String, Option<Arc<core_audio::onda::Onda>>)>,
    pub letra_flutuante: bool,
    /// R7.4: Início (modo personalizar, pílula ativa, carrosséis) e o último clique (para menus)
    pub inicio_editando: bool,
    pub inicio_filtro: &'static str,
    /// Filtros da lista de faixas além do texto (artista, álbum, gênero, estrelas, qualidade).
    pub facetas: core_library::facetas::Facetas,
    /// A procura de letras em massa em curso (e o resumo da última).
    pub letras_massa: Option<std::sync::Arc<engine::letras::Progresso>>,
    /// "Mais tocadas" das páginas de artista (popularidade guardada, pedidos à esteira)
    pub populares: crate::telas::paginas::populares::Populares,
    pub letras_resumo: Option<String>,
    pub rolagens_inicio: HashMap<String, ScrollHandle>,
    pub rolagem_inicio_v: ScrollHandle,
    pub mouse: (f32, f32),
    /// R7.5: o feed de prévias e as faixas já salvas (caminhos)
    pub descobrir: crate::telas::descobrir::Descobrir,
    pub trecho: crate::trecho_ui::Trecho,
    pub descobrir_salvas: std::collections::HashSet<String>,
    /// R7.6: a aba de resultado aberta e a categoria do Explorar
    pub busca_aba: usize,
    /// histórico da busca, a mais recente primeiro; `buscas_todas` abre a lista inteira
    pub buscas: Vec<String>,
    /// retorno R9, item 22: a lateral arrastada (largura) e o arrasto em curso (x e largura no começo)
    pub largura_lateral: Option<f32>,
    /// os últimos comandos escolhidos na paleta (a chave de cada um), o mais recente primeiro
    pub paleta_recentes: Vec<String>,
    pub arrastando_lateral: Option<(f32, f32)>,
    pub buscas_todas: bool,
    pub busca_categoria: Option<crate::telas::buscar::Categoria>,
    pub rolagem_busca: ScrollHandle,
    /// R7.7: as páginas
    pub artista_aba: usize,
    pub faixa_aba: usize,
    pub rolagem_pagina: ScrollHandle,
    pub busca_artista: Entity<InputState>,
    pub cache_artista: Option<crate::telas::paginas::CachePagina>,
    pub info_faixa: Option<Rc<crate::telas::paginas::InfoFaixa>>,
    pub ocultas: std::collections::HashSet<String>,
    /// a faixa escondida que o usuário mandou tocar (essa não é pulada)
    pub tocar_explicito: Option<String>,
    pub faixa_servicos: Option<engine::servicos::FaixaTocando>,
    pub midia_estado: Option<Estado>,
    pub midia_pos: Option<(f64, Instant)>,
    /// campos dos diálogos de serviço (chave, segredo, token, ID)
    pub campos_servico: Vec<Entity<InputState>>,
    /// login do Last.fm em andamento: token e quando começou
    pub lastfm_espera: Option<(String, String, Instant)>,
    /// artistas já pedidos com prioridade nesta sessão
    pub artistas_pedidos: HashSet<String>,
    /// `Path::exists` lembrado para as fotos (a tela pergunta a cada quadro)
    pub existe: HashMap<PathBuf, bool>,
    /// atalhos globais que outro programa já registrou (o painel de serviços mostra)
    pub atalhos_ocupados: Vec<String>,
    /// R8.7: a última simulação da migração (ou o erro) e se há uma rodando.
    pub migracao_rel: Option<Result<engine::migracao::Relatorio, String>>,
    pub migracao_rodando: bool,
    pub migracao_origens: Option<Vec<engine::migracao::OrigemAchada>>,
    pub migracao_ultimo: Option<String>,
    /// R8.8: procurar e baixar versões novas
    pub atualizacao: crate::instalar_ui::Atualizacao,
    // R2.7: tela de configurações
    pub secao_config: crate::telas::config::Secao,
    /// As linhas das Configurações que o mouse já abriu: ficam abertas até trocar de seção ou de tela. Se
    /// encolhessem quando ele sai, puxariam o que a pessoa ia clicar.
    pub linhas_abertas: std::collections::HashSet<&'static str>,
    pub config_rolagem: ScrollHandle,
    /// a lista das seções rola numa janela baixa; a seção mostrada da última vez (para rolar até a nova)
    pub nav_cfg_rolagem: ScrollHandle,
    pub nav_cfg_vista: Option<usize>,
    /// a faixa das abas no topo: mede o espaço do quadro anterior para saber quantas abas cabem
    pub abas_rolagem: ScrollHandle,
    /// capturas: quadros que faltam para rolar a configuração até o fim
    pub rolar_config_fim: u8,
    pub busca_config: Entity<InputState>,
    /// onde o último botão de menu foi clicado (os menus suspensos abrem ali)
    pub ponto_menu: (f32, f32),
    /// configuração mudando enquanto um deslizador é arrastado (grava ao soltar)
    pub config_em_edicao: Option<engine::config::Config>,
    pub arrastando_ajuste: Option<crate::telas::config::Ajuste>,
    /// Equalizador paramétrico: o filtro escolhido, o que está sendo arrastado (com a escala em dB do
    /// gráfico no começo do arrasto) e a caixa do gráfico na tela.
    pub eq_sel: usize,
    /// o mini travado foi puxado: o cadeado acende por um instante, mostrando por que não andou
    pub mini_pisca_trava: bool,
    pub eq_arrasto: Option<(usize, f64)>,
    pub eq_caixa: Rc<Cell<Bounds<Pixels>>>,
    pub ajuste_bounds: HashMap<crate::telas::config::Ajuste, Rc<Cell<Bounds<Pixels>>>>,
    /// varredura da coleção andando: (pasta, feitos, total)
    pub varredura: Option<(String, u64, u64)>,
    /// retorno R9, item 16: a conferência de sem perda da coleção
    /// retorno R9, item 24: histórias dos álbuns ("artista\u{1f}álbum"; `None`: buscando)
    pub historias: std::collections::HashMap<String, Option<std::rc::Rc<engine::historia::Historia>>>,
    /// As que a rede não deixou buscar: pedidas de novo quando uma página abrir.
    pub historias_sem_rede: Vec<String>,
    /// "Atualizar agora" rodando (as revisões do observador não contam)
    pub atualizando: bool,
    pub observador: Option<core_library::observar::Observador>,
    /// o usuário acabou de ligar os atalhos: se algum estiver ocupado, avisa
    pub avisar_atalhos: bool,
    /// A cópia do banco com o primeiro clique em "Voltar" dado: o segundo fecha o app e volta.
    pub volta_armada: Option<PathBuf>,
    /// Quanto o cache das conversões ocupava, e quando foi lido (a tela não relê a pasta a cada quadro).
    pub cache_ouvir: Option<(Instant, u64)>,
    /// O IPv6 deste PC, e quando foi visto.
    pub ipv6: Option<(Instant, sync::ipv6::Estado)>,
    /// O pedido de administrador para ligar o IPv6 está aberto.
    pub ipv6_ligando: bool,
    // R3.6: Soulseek
    pub slsk: crate::telas::slsk::Slsk,
    pub social: crate::telas::social::Social,
    pub esteira: crate::telas::esteira::EsteiraUi,
    pub aparelhos: crate::telas::aparelhos::AparelhosUi,
}

pub use core_model::texto::dobrar;

/// Abre o gerenciador de arquivos com o arquivo selecionado.
pub(crate) fn mostrar_na_pasta(caminho: &str) {
    if crate::sistema::bancada_bloqueia(&format!("mostrar na pasta {caminho}")) {
        return;
    }
    // O Explorer só entende `/select,"C:\a b\c.flac"`: o `arg` normal põe as aspas em volta de tudo
    // (`"/select,C:\a b\c.flac"`) e ele abre a pasta Documentos. Barras normais também o confundem.
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        let c = caminho.replace('/', "\\");
        if std::path::Path::new(&c).exists() {
            std::process::Command::new("explorer")
                .raw_arg(format!("/select,\"{c}\""))
                .spawn()
        } else {
            // o arquivo sumiu: abre ao menos a pasta, se ela existir
            let pai = std::path::Path::new(&c)
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_default();
            std::process::Command::new("explorer").arg(pai).spawn()
        }
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").args(["-R", caminho]).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open")
        .arg(
            std::path::Path::new(caminho)
                .parent()
                .unwrap_or(std::path::Path::new(".")),
        )
        .spawn();
    let _ = r;
}

pub(crate) fn nome_do_arquivo(caminho: Option<&std::path::Path>) -> String {
    caminho
        .and_then(|c| c.file_stem())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Por que não tocou, em palavras; o caminho e o código do sistema ficam no detalhe do aviso.
pub(crate) fn erro_ao_tocar(caminho: Option<&std::path::Path>) -> String {
    let nome = caminho
        .as_ref()
        .and_then(|c| c.file_stem().map(|n| n.to_string_lossy().to_string()));
    // o caminho do motor pode vir com "#id" no fim (a faixa dentro do arquivo)
    let sumiu = caminho.as_ref().is_some_and(|c| {
        let s = c.to_string_lossy();
        let s = s.rsplit_once('#').map_or(&*s, |(a, b)| {
            if b.chars().all(|ch| ch.is_ascii_digit()) {
                a
            } else {
                &*s
            }
        });
        !std::path::Path::new(s).exists()
    });
    match (&nome, sumiu) {
        (Some(n), true) => trf!(
            "Não achei o arquivo de “{nome}”. Ele foi movido ou apagado?",
            nome = n.rsplit_once('#').map_or(n.as_str(), |(a, _)| a)
        ),
        (Some(n), false) => trf!(
            "Não deu para tocar “{nome}”. O arquivo pode estar danificado.",
            nome = n.rsplit_once('#').map_or(n.as_str(), |(a, _)| a)
        ),
        (None, _) => tr!("Não deu para tocar esta música.").to_owned(),
    }
}

fn item_de(f: &ParaTocar) -> Item {
    Item {
        id: f.id,
        bloco: 0,
        caminho: PathBuf::from(&f.caminho),
        rg: ReplayGain {
            faixa_ganho: f.rg_faixa_ganho,
            faixa_pico: f.rg_faixa_pico,
            album_ganho: f.rg_album_ganho,
            album_pico: f.rg_album_pico,
        },
    }
}

impl Casca {
    pub fn new(motor: Motor, tela_inicial: Option<Tela>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let motor_barra_sistema = motor.config().interface.barra_do_sistema;
        let (tx, rx) = async_channel::unbounded();
        let (saida_da_fila, saida_do_trecho) = crate::trecho_ui::abridores();
        let player = Player::novo(saida_da_fila, move |e| {
            let _ = tx.try_send(e);
        });
        let cfg = motor.config();
        let abrir_boas_vindas = !cfg.interface.boas_vindas
            && cfg.biblioteca.pastas.is_empty()
            && motor.contagens().is_ok_and(|c| c.faixas == 0);
        player.definir_volume(f32::from(cfg.audio.volume.min(100)) / 100.0);
        player.definir_exclusivo(cfg.audio.exclusivo);
        player.definir_manter_taxa(cfg.audio.manter_taxa);
        if !cfg.audio.dispositivo.is_empty() {
            player.definir_dispositivo(Some(cfg.audio.dispositivo.clone()));
        }
        crate::telas::config::aplicar_audio(&player, &cfg.audio);
        let busca_config = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar")));
        let slsk = crate::telas::slsk::Slsk::novo(window, cx);
        let social = crate::telas::social::Social::novo(window, cx);
        let procurar = crate::telas::procurar::ProcurarUi::novo(window, cx);
        let esteira = crate::telas::esteira::EsteiraUi::novo();
        let guia = crate::telas::guia::GuiaUi::novo(&motor);
        let feedback = crate::telas::feedback::FeedbackUi::novo(&motor.correio(), window, cx);

        let paleta = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar ações, telas e faixas…")));
        let assinatura = cx.subscribe_in(&paleta, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.atualizar_paleta(cx);
                cx.notify();
            }
        });

        let filtro = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Filtrar")));
        let busca = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("O que você quer ouvir?")));
        let ocultas_cfg: std::collections::HashSet<String> =
            motor.config().interface.faixas_ocultas.iter().cloned().collect();
        let busca_artista = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Buscar neste artista")));
        let assinatura_busca = cx.subscribe_in(&busca, window, |this: &mut Self, campo, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                let q = campo.read(cx).value().to_string();
                this.lembrar_busca(&q);
            }
            if matches!(ev, InputEvent::Change | InputEvent::PressEnter { .. }) {
                cx.notify();
            }
        });
        let assinatura_filtro = cx.subscribe_in(&filtro, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                let q = this.filtro.read(cx).value().to_string();
                this.filtros.insert(this.tela_do_filtro(), q);
                cx.notify();
            }
        });
        let capas_lru = cx.new(|_| CapasLru::novo(320));
        let nome_lista = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Nome")));
        // R7.10: Enter no campo de nova playlist dentro do menu cria na hora
        let assinatura_nome = cx.subscribe_in(
            &nome_lista,
            window,
            |this: &mut Self, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) && this.listas.nova_no_menu {
                    this.executar_lista(&crate::telas::playlists::AcaoLista::CriarNoMenu, window, cx);
                    cx.notify();
                }
            },
        );

        let link_youtube =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://music.youtube.com/playlist?list=…"));
        let assinatura_youtube = cx.subscribe_in(
            &link_youtube,
            window,
            |this: &mut Self, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.executar_spotify(&crate::telas::spotify::AcaoSpotify::LerYouTube, window, cx);
                }
            },
        );

        let modo_tema = ModoTema::de_chave(&cfg.interface.tema);
        let papeis = Self::papeis_do_modo(modo_tema, window);
        let dir_capas = motor.locais().capas();
        let sessao = Sessao::ler(&motor.locais().dados);
        let tela = tela_inicial
            .or_else(|| Tela::de_chave(&sessao.tela))
            .unwrap_or(Tela::Inicio);
        let contagens = motor.contagens().unwrap_or_default();
        let inst = player.instantaneo();
        let acento = t().acento_padrao;
        // já legível no tema em que o app abre
        let lab = cor::oklab(cor::legivel(
            acento,
            crate::acesso_ui::pior_superficie(&papeis),
            crate::acesso_ui::minimo_do_texto(),
        ));
        let mut molas = HashMap::new();
        for (i, v) in lab.iter().enumerate() {
            molas.insert(format!("acento{i}"), Mola::de("gentle", *v));
        }
        molas.insert("tela".into(), Mola::de("smooth", 1.0));
        molas.insert("tema".into(), Mola::de("gentle", 1.0));
        molas.insert("paleta".into(), Mola::de("smooth", 0.0));
        molas.insert("titulo".into(), Mola::de("smooth", 1.0));
        molas.insert("fundo".into(), Mola::de("gentle", 1.0));
        molas.insert("detalhe".into(), Mola::de("smooth", 1.0));
        molas.insert("menu_ordem".into(), Mola::de("snappy", 0.0));
        molas.insert("menu_ctx".into(), Mola::de("snappy", 0.0));
        molas.insert("capa_cheia".into(), Mola::de("smooth", 0.0));
        molas.insert("letra_y".into(), Mola::de("smooth", 0.0).em_pixels());
        molas.insert("voo".into(), Mola::de("smooth", 1.0));

        let mut me = Self {
            feedback,
            spotify: Default::default(),
            plugins: Default::default(),
            verificador: Default::default(),
            procurar,
            editor: None,
            imagens: None,
            downloads_ui: Default::default(),
            nomes_ui: Default::default(),
            repetidas_ui: Default::default(),
            verificacoes_ui: Default::default(),
            notificacoes: Default::default(),
            saidas_ui: Default::default(),
            catalogo_ui: Default::default(),
            estatisticas: Default::default(),
            guia,
            foco: cx.focus_handle(),
            foco_biblioteca: cx.focus_handle(),
            motor,
            player,
            rx,
            sons: Sons::novo(),
            inst,
            atual: None,
            contagens,
            fila_len: 0,
            dir_capas,
            derivados: HashMap::new(),
            fundo_atual: None,
            fundo_anterior: None,
            tela,
            tela_anterior: None,
            abas: crate::abas::Abas::da_sessao(&sessao.abas, sessao.aba_ativa, tela),
            ctrl_clique: None,
            direcao: 1.0,
            modo_tema,
            papeis_de: papeis,
            papeis_para: papeis,
            cor_da_capa: cfg.interface.cor_da_capa,
            sons_ligados: cfg.interface.sons,
            movimento: cfg.interface.reduzir_movimento.clone(),
            reduzido: false,
            acento_alvo: acento,
            molas,
            ultimo_quadro: None,
            animando: false,
            quadros: Vec::new(),
            paleta_aberta: false,
            paleta,
            itens_paleta: Vec::new(),
            sel: 0,
            _assinatura: assinatura,
            cor_windows: crate::sistema::cor_do_windows(),
            pacote_assinatura: crate::pacote::assinatura(),
            pacote_pendente: false,
            pacotes_vistos: (None, Vec::new()),
            _aparencia: vec![
                cx.observe_window_appearance(window, |me: &mut Self, window, cx| {
                    me.cor_windows = crate::sistema::cor_do_windows();
                    if me.modo_tema == ModoTema::Sistema {
                        let m = me.modo_tema;
                        me.mudar_tema(m, window);
                    }
                    me.recalcular_acento(cx);
                    cx.notify();
                }),
                cx.observe_window_activation(window, |me: &mut Self, window, cx| {
                    if !window.is_window_active() {
                        return;
                    }
                    let c = crate::sistema::cor_do_windows();
                    if c != me.cor_windows {
                        me.cor_windows = c;
                        me.recalcular_acento(cx);
                        cx.notify();
                    }
                }),
            ],
            busca_bounds: Rc::default(),
            aviso_altura: Rc::default(),
            volume_bounds: Rc::default(),
            caixa_capa_barra: Rc::default(),
            caixa_capa_toc: Rc::default(),
            voo: None,
            arrastando_busca: None,
            arrastando_volume: false,
            aviso: None,
            titulo_anterior: None,
            salvo_em: Instant::now(),
            sessao_mudou: false,
            pos_redesenho: Instant::now(),
            demo: None,
            estresse: None,
            colecao: None,
            colecao_ms: None,
            carregando: false,
            ordem_albuns: OrdemAlbum::de_chave(&sessao.ordem_albuns).unwrap_or(OrdemAlbum::Recentes),
            tipo_artista: tipo_de_chave(&sessao.tipo_artista),
            coluna_faixas: ColunaFaixa::de_chave(&sessao.coluna_faixas).unwrap_or(ColunaFaixa::Titulo),
            faixas_desc: sessao.faixas_desc,
            filtro,
            filtros: HashMap::new(),
            _assinatura_filtro: assinatura_filtro,
            _assinatura_nome: assinatura_nome,
            _assinatura_youtube: assinatura_youtube,
            busca,
            _assinatura_busca: assinatura_busca,
            detalhe: None,
            pasta_atual: None,
            menu_ordem: false,
            vistas: Vistas::default(),
            ordens_lateral: None,
            largura_tabela: f32::MAX,
            pagina_baixa: false,
            larguras_seg: HashMap::new(),
            fixados_lateral: None,
            rolagens_salvas: if cfg.vista.lembrar_rolagem {
                sessao.rolagens.clone()
            } else {
                HashMap::new()
            },
            pular_pendente: false,
            sel_faixas: std::collections::BTreeSet::new(),
            ancora_sel: None,
            rolagens: HashMap::new(),
            acesso: crate::acesso_ui::Estado::novo(cx),
            prateleiras: None,
            capas_lru,
            grades: HashMap::new(),
            grades_pendentes: HashSet::new(),
            album_inicial: None,
            menu_inicial: false,
            painel: Painel::de_chave(&sessao.painel),
            letra: None,
            rolagem_letra: ScrollHandle::new(),
            letra_manual_ate: None,
            pos_ref: (0.0, Instant::now()),
            fila_itens: Vec::new(),
            fila_pos: None,
            blocos: HashMap::new(),
            bloco_seq: 0,
            linhas_fila: Vec::new(),
            menu: None,
            capa_cheia: false,
            capa_cheia_mov: std::time::Instant::now(),
            mini: None,
            principal: None,
            por_id: HashMap::new(),
            cursor: HashMap::new(),
            cursor_visivel: false,
            colunas: HashMap::new(),
            tique_agendado: false,
            // só para quem chega de mãos vazias: sem pastas e sem nada no banco
            boas_vindas: abrir_boas_vindas.then_some(0),
            abrir_pendentes: Vec::new(),
            boas_vindas_fechando: false,
            escolhendo: false,
            reler_colecao: false,
            mini_gaveta: None,
            mini_pega: None,
            mini_arrasto: None,
            mini_trilha: Rc::default(),
            mini_dica: None,
            mini_topo: None,
            mini_formato: None,
            vis_estado: Default::default(),
            vis: None,
            prog_estado: Default::default(),
            prog: None,
            listas: crate::telas::playlists::Listas {
                sel: (sessao.playlist > 0).then_some(sessao.playlist),
                semente: crate::telas::playlists::agora_s() as u64 ^ 0x9e37_79b9_7f4a_7c15,
                ..Default::default()
            },
            dialogos: Default::default(),
            nome_lista,
            link_youtube,
            ouvindo: None,
            secao_inicial: None,
            #[cfg(feature = "bancada")]
            abrir_inicial: None,
            sistema: None,
            hwnd: 0,
            arrasto_faixas: Rc::default(),
            barra_sistema: motor_barra_sistema,
            icone_capa: None,
            icone_playlist: None,
            lista_tocando: None,
            artistas_info: HashMap::new(),
            letra_pedida: None,
            letra_instrumental: None,
            radio: None,
            dormir: None,
            onda: None,
            letra_flutuante: false,
            inicio_editando: false,
            inicio_filtro: "tudo",
            facetas: Default::default(),
            letras_massa: None,
            populares: Default::default(),
            letras_resumo: None,
            rolagens_inicio: HashMap::new(),
            rolagem_inicio_v: ScrollHandle::new(),
            mouse: (0.0, 0.0),
            descobrir: Default::default(),
            trecho: crate::trecho_ui::Trecho::novo(saida_do_trecho),
            descobrir_salvas: Default::default(),
            busca_aba: 0,
            buscas: sessao.buscas.clone(),
            paleta_recentes: sessao.paleta_recentes.clone(),
            largura_lateral: sessao.largura_lateral,
            arrastando_lateral: None,
            buscas_todas: false,
            busca_categoria: None,
            rolagem_busca: ScrollHandle::new(),
            artista_aba: 0,
            faixa_aba: 0,
            rolagem_pagina: ScrollHandle::new(),
            busca_artista,
            cache_artista: None,
            info_faixa: None,
            ocultas: ocultas_cfg,
            tocar_explicito: None,
            faixa_servicos: None,
            midia_estado: None,
            midia_pos: None,
            campos_servico: Vec::new(),
            lastfm_espera: None,
            artistas_pedidos: HashSet::new(),
            existe: HashMap::new(),
            atalhos_ocupados: Vec::new(),
            migracao_rel: None,
            migracao_rodando: false,
            migracao_origens: None,
            migracao_ultimo: None,
            atualizacao: Default::default(),
            secao_config: Default::default(),
            linhas_abertas: Default::default(),
            config_rolagem: ScrollHandle::new(),
            nav_cfg_rolagem: ScrollHandle::new(),
            nav_cfg_vista: None,
            abas_rolagem: ScrollHandle::new(),
            rolar_config_fim: 0,
            busca_config,
            ponto_menu: (0.0, 0.0),
            config_em_edicao: None,
            arrastando_ajuste: None,
            eq_sel: 0,
            mini_pisca_trava: false,
            eq_arrasto: None,
            eq_caixa: Rc::default(),
            ajuste_bounds: HashMap::new(),
            varredura: None,
            historias: Default::default(),
            historias_sem_rede: Vec::new(),
            atualizando: false,
            observador: None,
            avisar_atalhos: false,
            volta_armada: None,
            cache_ouvir: None,
            ipv6: None,
            ipv6_ligando: false,
            slsk,
            social,
            esteira,
            aparelhos: Default::default(),
        };
        me.reduzido = me.calcular_reduzido(cx);
        me.restaurar(&sessao);
        me.bombear(cx);
        // as playlists já aparecem na lateral enquanto a coleção é montada
        me.recarregar_listas();
        me.notificacoes_iniciar(cx);
        me.carregar_colecao(cx);
        me.iniciar_integracao(window, cx);
        me.slsk_ao_abrir(cx);
        me.slsk_criar_campos(window, cx);
        me
    }

    // ------------------------------------------------------------------ coleção

    /// Monta a coleção fora da linha da interface; as telas mostram esqueletos até chegar.
    pub fn carregar_colecao(&mut self, cx: &mut Context<Self>) {
        if self.carregando {
            return;
        }
        self.carregando = true;
        let motor = self.motor.clone();
        let tipo = self.tipo_artista;
        cx.spawn(async move |this, cx| {
            let ini = Instant::now();
            let c = cx
                .background_executor()
                .spawn(async move {
                    let c = motor.colecao()?;
                    let por_id = c.faixas.iter().enumerate().map(|(i, f)| (f.id, i)).collect();
                    let ordens = crate::telas::lateral::desenho::OrdensLateral::novas(&c, tipo);
                    Ok::<_, engine::Erro>((c, por_id, ordens))
                })
                .await;
            let ms = ini.elapsed().as_secs_f32() * 1000.0;
            let _ = this.update(cx, |me, cx| {
                me.carregando = false;
                match c {
                    Ok((c, por_id, ordens)) => {
                        if let Some(velha) = me.colecao.take() {
                            // o que está aberto por posição segue a mesma música na coleção nova
                            let m = crate::reindexar::Mapa::novo(&velha, &c, &por_id);
                            me.detalhe = me.detalhe.and_then(|d| m.detalhe(d));
                            m.abas(&mut me.abas);
                            me.sel_faixas = me.sel_faixas.iter().filter_map(|f| m.faixa(*f)).collect();
                            me.ancora_sel = None;
                        }
                        me.por_id = por_id;
                        me.colecao = Some(Arc::new(c));
                        me.ordens_lateral = Some(Arc::new(ordens));
                        me.fixados_lateral = None;
                        // a chave destes é o endereço da coleção, e a memória de uma que se foi pode voltar com
                        // outra: os índices velhos passavam do fim (pânico no Início)
                        me.prateleiras = None;
                        me.cache_artista = None;
                        me.estatisticas.feita = None;
                        me.colecao_ms = Some(ms);
                        me.verificador.recontar = true;
                        me.vistas = Vistas::default();
                        me.recarregar_listas();
                        // a paleta aberta antes da coleção ganha agora as faixas da busca aproximada
                        if me.paleta_aberta {
                            me.atualizar_paleta(cx);
                        }
                        if let Some(n) = me.album_inicial.take()
                            && let Some(&a) = me.vista_albuns().get(n)
                        {
                            me.abrir_detalhe(Detalhe::Album(a));
                        }
                        if std::mem::take(&mut me.menu_inicial)
                            && let Some(&a) = me.vista_albuns().first()
                        {
                            me.menu_do_album(a, 330.0, 250.0);
                        }
                    }
                    Err(e) => me.avisar(trf!("Não consegui montar a coleção: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn rolagem(&mut self, nome: &'static str) -> gpui_kit::UniformListScrollHandle {
        let salva = self.rolagens_salvas.remove(nome);
        self.rolagens
            .entry(nome)
            .or_insert_with(|| {
                let h = gpui_kit::UniformListScrollHandle::default();
                if let Some(y) = salva {
                    h.0.borrow()
                        .base_handle
                        .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(-y)));
                }
                h
            })
            .clone()
    }

    pub fn voltar(&mut self) -> bool {
        if self.menu.is_some() {
            self.fechar_menu();
            return true;
        }
        if self.sel_faixas.len() > 1 {
            self.sel_faixas.clear();
            return true;
        }
        if self.capa_cheia {
            self.capa_cheia = false;
            self.alvo("capa_cheia", "smooth", 0.0);
            return true;
        }
        if self.menu_ordem {
            self.menu_ordem = false;
            self.alvo("menu_ordem", "snappy", 0.0);
            return true;
        }
        if self.detalhe.take().is_some() {
            if let Some(m) = self.molas.get_mut("detalhe") {
                m.pos = 0.0;
                m.ir(1.0);
                if self.reduzido {
                    m.saltar();
                }
            }
            return true;
        }
        if self.tela == Tela::Pastas
            && let Some(atual) = self.pasta_atual.clone()
        {
            let raizes = self
                .colecao
                .as_ref()
                .map(|c| c.pastas.raizes.clone())
                .unwrap_or_default();
            self.pasta_atual = if raizes.contains(&atual) {
                None
            } else {
                std::path::Path::new(&atual)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
            };
            self.rolagens.remove("pastas");
            return true;
        }
        false
    }

    pub fn tocar_ids(&mut self, ids: &[i64], inicio: usize, aleatorio: bool) {
        let Ok(v) = self.motor.com_banco(|b| b.para_tocar(ids)) else {
            return;
        };
        if v.is_empty() {
            return;
        }
        let inicio = if aleatorio {
            let n = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.subsec_nanos() as usize);
            n % v.len()
        } else {
            inicio.min(v.len() - 1)
        };
        // a escondida que você escolheu tocar não é pulada
        self.tocar_explicito = Some(v[inicio].caminho.clone());
        self.icone_playlist = None;
        self.lista_tocando = None;
        let bloco = self.bloco_daqui();
        self.player
            .tocar_fila(Self::no_bloco(v.iter().map(item_de).collect(), bloco), inicio);
        if aleatorio != self.inst.aleatorio {
            self.player.definir_aleatorio(aleatorio);
        }
        self.tocar_som(Som::Enviado);
    }

    // ------------------------------------------------------------------ molas

    pub fn mola(&mut self, nome: &str, criar: impl FnOnce() -> Mola) -> &mut Mola {
        self.molas.entry(nome.to_owned()).or_insert_with(criar)
    }

    pub fn v(&self, nome: &str, padrao: f32) -> f32 {
        self.molas.get(nome).map_or(padrao, |m| m.pos)
    }

    /// Muda o alvo de uma mola (criando-a com `tipo` se não existe). No movimento reduzido, molas de
    /// espaço saltam; as de cor continuam.
    pub fn alvo(&mut self, nome: &str, tipo: &str, valor: f32) {
        let reduzido = self.reduzido;
        let m = self.mola(nome, || Mola::de(tipo, valor));
        m.ir(valor);
        if reduzido && !nome.starts_with("acento") && nome != "tema" && nome != "fundo" {
            m.saltar();
        }
    }

    /// Avança todas as molas; devolve se alguma ainda se mexe.
    pub fn avancar(&mut self, dt: f32) -> bool {
        let mut movendo = false;
        for m in self.molas.values_mut() {
            m.avancar(dt);
            movendo |= !m.repousou();
        }
        movendo
    }

    /// Alguma mola longe do alvo (sem avançar nada).
    pub fn molas_andando(&self) -> bool {
        self.molas.values().any(|m| !m.repousou())
    }

    // ------------------------------------------------------------------ navegação

    /// Vai para as configurações, já na seção.
    pub fn abrir_config_na(&mut self, s: crate::telas::config::Secao, window: &mut Window, cx: &mut Context<Self>) {
        self.ir(Tela::Config);
        self.executar(&Acao::Config(crate::telas::config::AcaoConfig::Secao(s)), window, cx);
    }

    pub fn ir(&mut self, tela: Tela) {
        if tela == self.tela {
            return;
        }
        self.direcao = if tela.ordem() > self.tela.ordem() { 1.0 } else { -1.0 };
        // a capa voa entre a barra e o "Tocando agora" (só se as duas pontas já foram desenhadas)
        let ida = tela == Tela::Tocando;
        let volta = self.tela == Tela::Tocando;
        let pontas = f32::from(self.caixa_capa_toc.get().size.width) > 1.0
            && f32::from(self.caixa_capa_barra.get().size.width) > 1.0;
        if (ida || volta) && pontas && self.atual.is_some() && !self.reduzido {
            self.voo = Some(ida);
            if let Some(m) = self.molas.get_mut("voo") {
                m.pos = 0.0;
                m.vel = 0.0;
                m.ir(1.0);
            }
        }
        engine::trilha::passo(&format!("tela {}", tela.chave()));
        if self.tela == Tela::Notificacoes {
            self.notificacoes.novas.clear();
        }
        self.tela_anterior = Some(self.tela);
        self.tela = tela;
        if tela == Tela::Notificacoes {
            self.notificacoes.ver();
        }
        self.linhas_abertas.clear();
        self.ao_ver_social();
        self.sel_faixas.clear();
        self.ancora_sel = None;
        let vista = self.motor.config().vista.clone();
        if !vista.lembrar_rolagem {
            let nome = tela.chave();
            self.rolagens.retain(|k, _| *k != nome);
        }
        if vista.pular_para_tocando && tela == Tela::Faixas {
            self.pular_pendente = true;
        }
        if let Some(m) = self.molas.get_mut("tela") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(1.0);
            if self.reduzido {
                m.saltar();
            }
        }
        self.sessao_mudou = true;
        self.detalhe = None;
        self.menu_ordem = false;
    }

    // ------------------------------------------------------------------ player

    pub fn executar(&mut self, a: &Acao, window: &mut Window, cx: &mut Context<Self>) {
        // a trilha dos relatos: só o nome da ação, nunca o conteúdo
        engine::trilha::passo(&engine::trilha::nome_da_acao(a));
        #[cfg(feature = "bancada")]
        crate::bancada::anotar_acao(a);
        match a {
            Acao::Feedback(a) => self.executar_feedback(a, window, cx),
            Acao::Spotify(a) => self.executar_spotify(a, window, cx),
            Acao::Plugins(a) => self.executar_plugins(a, window, cx),
            Acao::Repetidas(a) => self.executar_repetidas(a, window, cx),
            Acao::Verificacoes(a) => self.executar_verificacoes(a, cx),
            Acao::Saidas(a) => self.executar_saidas(a, window, cx),
            Acao::Notificacoes(a) => self.executar_notificacoes(a, window, cx),
            Acao::Catalogo(a) => {
                if matches!(a, crate::telas::catalogo::AcaoCatalogo::PedirPlaylist(_)) {
                    self.fechar_dialogo(window, cx);
                }
                self.executar_catalogo(a, cx)
            }
            Acao::LetraDeNovo(c) => self.letra_de_novo(c, cx),
            Acao::LetraMelhor(c) => self.letra_melhor(c, cx),
            Acao::LetraNoArquivo(c) => self.letra_no_arquivo(c, cx),
            Acao::Downloads(a) => self.executar_downloads(a, window, cx),
            Acao::Nomes(a) => self.executar_nomes(a, window, cx),
            Acao::Imagens(a) => self.executar_imagens(a, cx),
            Acao::Editor(a) => self.executar_editor(a, window, cx),
            Acao::Verificador(a) => self.executar_verificador(a, window, cx),
            Acao::Procurar(crate::telas::procurar::AcaoProcurar::Instalar) => {
                self.ir_pela_aba(Tela::Config, window, cx);
                self.secao_config = crate::telas::config::Secao::Plugins;
            }
            Acao::Procurar(a) => {
                use crate::telas::procurar::AcaoProcurar::{Letras, OndeMais};
                if matches!(a, Letras(_) | OndeMais(_)) {
                    self.fechar_menu();
                    self.ir_pela_aba(Tela::Plugins, window, cx);
                }
                self.executar_procurar(a, cx);
            }
            Acao::Estatisticas(a) => self.executar_estatisticas(*a, cx),
            Acao::Guia(a) => self.executar_guia(a, window, cx),
            Acao::Ir(tl) => self.ir_pela_aba(*tl, window, cx),
            Acao::Aba(a) => self.executar_aba(a, window, cx),
            Acao::AbrirLugar(l) => self.ir_lugar(*l, window, cx),
            Acao::Descobrir(a) => {
                self.fechar_menu();
                self.executar_descobrir(a, window, cx);
            }
            Acao::Busca(a) => {
                self.fechar_menu();
                self.executar_busca(a, window, cx);
            }
            Acao::Pagina(a) => {
                self.fechar_menu();
                self.executar_pagina(a, window, cx);
            }
            Acao::Fila(a) => {
                self.fechar_menu();
                self.executar_fila(a, window, cx);
            }
            Acao::Facetas(a) => self.executar_facetas(a, window, cx),
            Acao::Letras(a) => self.executar_letras(a, cx),
            Acao::Inicio(a) => {
                self.fechar_menu();
                self.executar_inicio(a, window, cx);
            }
            Acao::Barra(a) => {
                self.fechar_menu();
                self.executar_barra(a, window, cx);
            }
            Acao::Fixar(k) => {
                let k = k.clone();
                let _ = self.motor.mudar_config(|c| {
                    let f = &mut c.interface.fixados;
                    if let Some(i) = f.iter().position(|x| *x == k) {
                        f.remove(i);
                    } else {
                        f.insert(0, k);
                    }
                });
            }
            Acao::FixarEm { chave, antes } => self.fixar_em(chave, antes.as_deref()),
            Acao::Secao(s) => {
                let s = (*s).to_owned();
                let _ = self.motor.mudar_config(|c| {
                    let r = &mut c.interface.secoes_recolhidas;
                    if let Some(i) = r.iter().position(|x| *x == s) {
                        r.remove(i);
                    } else {
                        r.push(s);
                    }
                });
            }
            Acao::AbrirAmei => self.abrir_amei(window, cx),
            Acao::AbrirAlbum(a) => {
                // da página Início (ou de outra fora da coleção): abre na tela de álbuns
                if !self.tela.e_colecao() {
                    self.ir(Tela::Albuns);
                    self.sincronizar_filtro(window, cx);
                }
                self.abrir_detalhe(Detalhe::Album(*a));
            }
            Acao::AbrirArtista(tp, a) => self.abrir_detalhe(Detalhe::Artista(*tp, *a)),
            Acao::AbrirGenero(g) => self.abrir_detalhe(Detalhe::Genero(*g)),
            Acao::AbrirPasta(p) => {
                self.pasta_atual = p.clone();
                self.rolagens.remove("pastas");
            }
            Acao::Voltar => {
                self.voltar_completo(window, cx);
            }
            Acao::TocarAlbum { album, aleatorio } => {
                if let Some(c) = self.colecao.clone()
                    && let Some(a) = c.albuns.get(*album)
                {
                    let ids: Vec<i64> = a.faixas.iter().map(|&i| c.faixas[i].id).collect();
                    self.tocar_ids(&ids, 0, *aleatorio);
                }
            }
            Acao::TocarIds { ids, inicio, aleatorio } => self.tocar_ids(ids, *inicio, *aleatorio),
            Acao::OrdemAlbuns(o) => {
                self.ordem_albuns = *o;
                self.menu_ordem = false;
                self.alvo("menu_ordem", "snappy", 0.0);
                self.rolagens.remove("albuns");
                self.sessao_mudou = true;
            }
            Acao::MostrarArtistas(tp) => {
                self.tipo_artista = *tp;
                self.rolagens.remove("artistas");
                self.sessao_mudou = true;
            }
            Acao::OrdenarFaixas(col) => {
                if self.coluna_faixas == *col {
                    self.faixas_desc = !self.faixas_desc;
                } else {
                    self.coluna_faixas = *col;
                    self.faixas_desc = false;
                }
                self.sessao_mudou = true;
            }
            Acao::AlternarMenuOrdem => {
                self.menu_ordem = !self.menu_ordem;
                let alvo = if self.menu_ordem { 1.0 } else { 0.0 };
                self.alvo("menu_ordem", "snappy", alvo);
            }
            Acao::Painel(p) => {
                self.painel = *p;
                self.sessao_mudou = true;
                if self.tela != Tela::Tocando {
                    self.ir(Tela::Tocando);
                }
                match p {
                    Painel::Letra => self.letra_manual_ate = None,
                    Painel::Fila => {
                        if let Some(pos) = self.fila_pos {
                            let l = crate::telas::tocando::linha_do_item(&self.linhas_fila, pos);
                            self.rolagem("fila")
                                .scroll_to_item(l.saturating_sub(1), gpui_kit::ScrollStrategy::Top);
                        }
                    }
                }
            }
            Acao::IrNaFila(pos) => self.player.ir_para(*pos),
            Acao::RemoverDaFila(pos) => {
                let item = self.fila_itens.get(*pos).cloned();
                self.player.remover_da_fila(*pos);
                if let Some(it) = item {
                    let (nome, ..) = self.rotulo_do_item(&it);
                    self.avisar_com_desfazer(
                        trf!("“{nome}” fora da fila", nome = nome),
                        Acao::Fila(crate::telas::tocando::AcaoFila::Devolver(vec![(*pos, it)], None)),
                    );
                }
            }
            Acao::MoverNaFila { de, para } => self.player.mover_na_fila(*de, *para),
            Acao::LimparFila => {
                self.player.limpar_fila();
                self.tocar_som(Som::Atencao);
            }
            Acao::TocarEmSeguida(ids) => {
                let bloco = self.novo_bloco(tr!("Tocar a seguir"), "list-start");
                let it = Self::no_bloco(self.itens_de_ids(ids), bloco);
                let n = it.len();
                if self.fila_itens.is_empty() {
                    self.icone_playlist = None;
                    self.lista_tocando = None;
                    self.player.tocar_fila(it, 0);
                } else {
                    self.player.tocar_em_seguida(it);
                }
                self.fechar_menu();
                self.avisar(
                    format!(
                        "{n} {} a seguir",
                        if n == 1 { tr!("faixa toca") } else { tr!("faixas tocam") }
                    ),
                    false,
                );
                self.tocar_som(Som::Enviado);
            }
            Acao::Trecho { caminho, vizinhas } => self.ouvir_trecho(caminho, vizinhas, cx),
            Acao::AdicionarAFila(ids) => {
                let bloco = self.novo_bloco(tr!("Postas na fila"), "list-end");
                let it = Self::no_bloco(self.itens_de_ids(ids), bloco);
                let n = it.len();
                if self.fila_itens.is_empty() {
                    self.icone_playlist = None;
                    self.lista_tocando = None;
                    self.player.tocar_fila(it, 0);
                } else {
                    self.player.adicionar(it);
                }
                self.fechar_menu();
                self.avisar(
                    trf!(
                        "{n} {a0} no fim da fila",
                        n = n,
                        a0 = if n == 1 { tr!("faixa") } else { tr!("faixas") }
                    ),
                    false,
                );
                self.tocar_som(Som::Enviado);
            }
            Acao::MostrarNaPasta(c) => {
                self.fechar_menu();
                mostrar_na_pasta(c);
            }
            Acao::CompletarAlbuns(ais) => {
                self.fechar_menu();
                self.completar_albuns(ais, window, cx);
            }
            Acao::VersaoMelhor(ais) => {
                self.fechar_menu();
                self.melhorar_albuns(ais, window, cx);
            }
            Acao::AlbunsQueFaltam(artista) => {
                self.fechar_menu();
                self.albuns_que_faltam(artista.clone(), window, cx);
            }
            Acao::AbrirAlbumDaFaixa(id) => {
                self.fechar_menu();
                self.capa_cheia = false;
                if let Some(c) = self.colecao.clone()
                    && let Some(&i) = self.por_id.get(id)
                {
                    self.ir(Tela::Albuns);
                    self.sincronizar_filtro(window, cx);
                    self.abrir_detalhe(Detalhe::Album(c.faixas[i].album_idx));
                }
            }
            Acao::AbrirArtistaDoNome(nome) => {
                self.fechar_menu();
                self.capa_cheia = false;
                if let Some(c) = self.colecao.clone() {
                    // sem caixa nem acento ("Vinicius" acha "Vinícius")
                    let alvo = crate::telas::playlists::dobrar_busca(nome.trim());
                    let achar = |t: TipoArtista| {
                        c.artistas(t)
                            .iter()
                            .position(|a| crate::telas::playlists::dobrar_busca(&a.nome) == alvo)
                    };
                    let (tipo, i) = match achar(TipoArtista::Album) {
                        Some(i) => (TipoArtista::Album, Some(i)),
                        None => (TipoArtista::Faixa, achar(TipoArtista::Faixa)),
                    };
                    if let Some(i) = i {
                        self.ir(Tela::Artistas);
                        self.sincronizar_filtro(window, cx);
                        self.abrir_detalhe(Detalhe::Artista(tipo, i));
                    }
                }
            }
            Acao::FecharMenu => self.fechar_menu(),
            Acao::BuscarPara(s) => {
                self.player.buscar(*s);
                self.inst.posicao = *s;
                self.pos_ref = (*s, Instant::now());
                self.letra_manual_ate = None;
            }
            Acao::AlternarCapaCheia => {
                self.capa_cheia = !self.capa_cheia;
                self.capa_cheia_mov = std::time::Instant::now();
                let alvo = if self.capa_cheia { 1.0 } else { 0.0 };
                self.alvo("capa_cheia", "smooth", alvo);
            }
            Acao::AlternarMini => crate::telas::mini::alternar(self, window, cx),
            Acao::Dormir(e) => {
                self.fechar_menu();
                self.escolher_dormir(*e);
            }
            Acao::MenuDormir => {
                self.fechar_menu();
                self.menu_dormir(window);
            }
            Acao::Copiar(texto) => {
                self.fechar_menu();
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(texto.clone()));
                self.avisar(tr!("Copiado: cole onde quiser compartilhar"), false);
            }
            Acao::SeguirLetra => self.letra_manual_ate = None,
            Acao::Lista(l) => self.executar_lista(l, window, cx),
            Acao::Servico(a) => self.executar_servico(a, window, cx),
            Acao::Config(a) => self.executar_config(a, window, cx),
            Acao::Slsk(a) => self.executar_slsk(a, window, cx),
            Acao::Social(a) => self.executar_social(a, window, cx),
            Acao::Esteira(a) => self.executar_esteira(a, window, cx),
            Acao::Aparelhos(a) => self.executar_aparelhos(a, window, cx),
            Acao::LimparFiltro => {
                self.filtros.remove(&self.tela_do_filtro());
                self.sincronizar_filtro(window, cx);
            }
            Acao::TocarPausar => self.player.alternar(),
            Acao::Proxima => {
                self.contar_pulo_se_preciso();
                self.player.proxima();
            }
            Acao::Anterior => self.player.anterior(),
            Acao::Parar => {
                self.parar_trecho(false);
                self.player.parar();
            }
            Acao::BoasVindas(passo) => self.passo_boas_vindas(*passo),
            Acao::IrParaTocando => {
                if self.atual.is_none() {
                    self.avisar(tr!("Nada tocando agora."), false);
                } else if !self.pular_para_tocando() {
                    // fora da lista de faixas, ou filtrada sem ela: vai para a lista inteira
                    self.detalhe = None;
                    self.filtros.remove(&Tela::Faixas);
                    self.ir(Tela::Faixas);
                    self.sincronizar_filtro(window, cx);
                    self.pular_pendente = true;
                }
            }
            Acao::AlternarAleatorio => {
                let a = !self.inst.aleatorio;
                self.player.definir_aleatorio(a);
            }
            Acao::CiclarRepetir => {
                let r = match self.inst.repetir {
                    Repetir::Desligado => Repetir::Tudo,
                    Repetir::Tudo => Repetir::Uma,
                    Repetir::Uma => Repetir::Desligado,
                };
                self.player.definir_repetir(r);
            }
            Acao::Tema(m) => self.mudar_tema(*m, window),
            Acao::AlternarExclusivo => {
                let e = !self.inst.exclusivo;
                self.player.definir_exclusivo(e);
                let _ = self.motor.mudar_config(|c| c.audio.exclusivo = e);
                self.avisar(
                    if e {
                        tr!("Modo exclusivo: o app fala direto com a placa. Os sons da interface ficam mudos.")
                    } else {
                        tr!("Modo compartilhado: o Windows mistura o som dos apps.")
                    },
                    false,
                );
            }
            Acao::AlternarManterTaxa => {
                let m = !self.inst.manter_taxa;
                self.player.definir_manter_taxa(m);
                let _ = self.motor.mudar_config(|c| c.audio.manter_taxa = m);
            }
            Acao::AlternarMovimento => {
                self.movimento = if self.reduzido { "nao".into() } else { "sim".into() };
                self.reduzido = self.calcular_reduzido(cx);
                let m = self.movimento.clone();
                let _ = self.motor.mudar_config(|c| c.interface.reduzir_movimento = m);
            }
            Acao::AlternarSons => {
                self.sons_ligados = !self.sons_ligados;
                let s = self.sons_ligados;
                let _ = self.motor.mudar_config(|c| c.interface.sons = s);
            }
            Acao::AlternarCorDaCapa => {
                self.cor_da_capa = !self.cor_da_capa;
                let c = self.cor_da_capa;
                let _ = self.motor.mudar_config(|cf| cf.interface.cor_da_capa = c);
                self.recalcular_acento(cx);
            }
            Acao::TocarTudo => self.tocar_tudo(),
            Acao::AbrirPaleta => self.abrir_paleta(window, cx),
            Acao::AlternarMudo => {
                let m = !self.inst.mudo;
                self.player.definir_mudo(m);
            }
            Acao::TestarSom(s) => self.som_agora(*s),
            Acao::TocarFaixa(id) => {
                if let Ok(v) = self.motor.com_banco(|b| b.para_tocar(&[*id])) {
                    let itens: Vec<Item> = v.iter().map(item_de).collect();
                    if !itens.is_empty() {
                        self.icone_playlist = None;
                        self.lista_tocando = None;
                        self.player.tocar_fila(itens, 0);
                    }
                }
            }
        }
        self.inst = self.player.instantaneo();
        self.trecho_seguir_player();
        cx.notify();
    }

    /// Som de aviso: só nas telas do Soulseek e da Comunidade, e nunca com música tocando (o som
    /// atrapalhava a música e soava a cada clique no resto do app).
    pub fn tocar_som(&mut self, s: Som) {
        let tela_social = matches!(self.tela, Tela::Soulseek | Tela::Comunidade | Tela::Esteira);
        if !tela_social || self.inst.estado == Estado::Tocando {
            return;
        }
        self.som_agora(s);
    }

    /// Toca o som já (a prévia das configurações), abaixando a música se ela estiver tocando.
    pub fn som_agora(&mut self, s: Som) {
        let exclusivo = self.inst.exclusivo || self.inst.saida.as_ref().is_some_and(|x| x.formato.exclusivo);
        let volume = if self.inst.mudo { 0.0 } else { self.inst.volume };
        let tocando = self.inst.estado == Estado::Tocando;
        if let Some(d) = self.sons.tocar(s, volume.max(0.6), self.sons_ligados, exclusivo)
            && tocando
        {
            self.player.abaixar(d);
        }
    }

    pub fn tocar_tudo(&mut self) {
        let Ok(ids) = self.motor.com_banco(|b| b.ids_sorteados(500)) else {
            return;
        };
        let Ok(v) = self.motor.com_banco(|b| b.para_tocar(&ids)) else {
            return;
        };
        if v.is_empty() {
            self.recusar(tr!(
                "A coleção está vazia. Baixe alguma música ou escolha a pasta da coleção em Configurações › Coleção."
            ));
            return;
        }
        let bloco = self.novo_bloco(tr!("Embaralhando a coleção"), "shuffle");
        self.icone_playlist = None;
        self.lista_tocando = None;
        self.player
            .tocar_fila(Self::no_bloco(v.iter().map(item_de).collect(), bloco), 0);
    }

    pub fn definir_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.player.definir_volume(v);
        if self.inst.mudo && v > 0.0 {
            self.player.definir_mudo(false);
        }
        self.inst.volume = v;
        self.trecho_seguir_player();
    }

    /// O aviso rápido. Um erro também entra nas notificações; o que foi feito na hora, não.
    #[track_caller]
    pub fn avisar(&mut self, texto: impl Into<String>, erro: bool) {
        self.avisar_com_detalhe(texto, None, erro);
    }

    /// O app não fez porque falta algo da pessoa ("Digite um pouco mais"): responde ao clique dela e não fica guardado.
    pub fn recusar(&mut self, texto: impl Into<String>) {
        self.mostrar_aviso(texto, None, true);
    }

    /// Um aviso de algo feito na hora, com "Desfazer" (no lugar de pedir confirmação antes).
    pub fn avisar_com_desfazer(&mut self, texto: impl Into<String>, desfazer: Acao) {
        self.avisar_com_detalhe(texto, None, false);
        if let Some(a) = self.aviso.as_mut() {
            a.desfazer = Some(desfazer);
        }
    }

    /// Um aviso com texto humano na tela e o detalhe técnico guardado para o "Relatar isso".
    #[track_caller]
    pub fn avisar_com_detalhe(&mut self, texto: impl Into<String>, detalhe: Option<String>, erro: bool) {
        let texto = texto.into();
        if erro {
            self.notificar_erro(&texto, std::panic::Location::caller().file());
        }
        self.mostrar_aviso(texto, detalhe, erro);
    }

    /// Só o aviso na tela: quem chama já pôs (ou não quer) isto nas notificações.
    pub fn mostrar_aviso(&mut self, texto: impl Into<String>, detalhe: Option<String>, erro: bool) {
        let texto = texto.into();
        if erro {
            match &detalhe {
                Some(d) => tracing::warn!("aviso na tela: {texto} ({d})"),
                None => tracing::warn!("aviso na tela: {texto}"),
            }
        }
        let mut mola = Mola::de("smooth", 0.0);
        mola.ir(1.0);
        if self.reduzido {
            mola.saltar();
        }
        self.aviso = Some(Aviso {
            texto,
            detalhe,
            tela: self.tela,
            erro,
            desfazer: None,
            desde: Instant::now(),
            mola,
        });
        if erro {
            self.tocar_som(Som::Erro);
        }
    }

    pub(crate) fn meta_de(&self, caminho: &std::path::Path) -> ParaTocar {
        let s = caminho.to_string_lossy();
        self.motor
            .com_banco(|b| b.para_tocar_caminho(&s))
            .ok()
            .flatten()
            .unwrap_or_else(|| ParaTocar {
                id: 0,
                caminho: s.to_string(),
                titulo: caminho
                    .file_stem()
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_default(),
                artistas: String::new(),
                album: String::new(),
                ano: 0,
                formato: String::new(),
                duracao_ms: 0,
                taxa: 0,
                bits: 0,
                capa: None,
                rg_faixa_ganho: None,
                rg_faixa_pico: None,
                rg_album_ganho: None,
                rg_album_pico: None,
            })
    }

    /// Uma música na barra sem tocar nada, para as capturas.
    #[cfg(feature = "bancada")]
    pub(crate) fn atual_de_captura(&mut self) {
        let c = self
            .colecao
            .as_ref()
            .and_then(|c| c.faixas.first())
            .map(|f| f.caminho.clone());
        self.atual = Some(self.meta_de(std::path::Path::new(c.as_deref().unwrap_or("Música de exemplo.flac"))));
    }

    pub(crate) fn trocar_atual(&mut self, nova: Option<ParaTocar>, cx: &mut Context<Self>) {
        if self.atual.as_ref().map(|a| &a.caminho) == nova.as_ref().map(|a| &a.caminho) {
            return;
        }
        self.titulo_anterior = self.atual.as_ref().map(|a| (a.titulo.clone(), a.artistas.clone()));
        if let Some(m) = self.molas.get_mut("titulo") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(1.0);
            if self.reduzido {
                m.saltar();
            }
        }
        self.atual = nova;
        self.recalcular_acento(cx);
        self.letra_pedida = None;
        self.letra_instrumental = None;
        self.carregar_letra(cx);
        self.carregar_onda(cx);
        self.renovar_radio();
        self.atualizar_midia_faixa();
        self.pular_se_oculta();
    }

    /// Posição da música agora, interpolada entre os eventos do player (que chegam a cada ~250 ms).
    pub fn posicao_agora(&self) -> f64 {
        if self.inst.estado == Estado::Tocando {
            let d = self.duracao().unwrap_or(f64::MAX);
            (self.pos_ref.0 + self.pos_ref.1.elapsed().as_secs_f64()).min(d)
        } else {
            self.inst.posicao
        }
    }

    /// Para capturas: põe na fila as músicas da pasta de `arquivo` e para nele, em `segundos`.
    pub fn preparar_arquivo(&mut self, arquivo: &std::path::Path, segundos: f64) {
        let pasta = arquivo.parent().unwrap_or(std::path::Path::new("."));
        let mut v: Vec<PathBuf> = std::fs::read_dir(pasta)
            .map(|d| {
                d.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                            matches!(
                                e.to_ascii_lowercase().as_str(),
                                "flac" | "mp3" | "m4a" | "ogg" | "opus" | "wav"
                            )
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        let inicio = v.iter().position(|p| p == arquivo).unwrap_or(0);
        let itens: Vec<Item> = v.iter().map(|p| item_de(&self.meta_de(p))).collect();
        self.player.preparar(itens, inicio, segundos);
        self.pos_ref = (segundos, Instant::now());
    }

    /// R9 (questionário R9, item 4): "Abrir com" com o app aberto. Os arquivos que chegam juntos (vários
    /// selecionados no Explorer abrem várias cópias) esperam 0,6 s: um só toca com a pasta na fila; vários
    /// viram a fila, em ordem de nome, começando pelo primeiro.
    pub fn abrir_de_fora(&mut self, arquivo: PathBuf, cx: &mut Context<Self>) {
        self.abrir_pendentes.push(arquivo);
        if self.abrir_pendentes.len() > 1 {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = this.update(cx, |me, cx| {
                let mut v = std::mem::take(&mut me.abrir_pendentes);
                v.sort();
                v.dedup();
                if v.len() == 1 {
                    me.preparar_arquivo(&v[0], 0.0);
                } else {
                    let itens: Vec<Item> = v.iter().map(|p| item_de(&me.meta_de(p))).collect();
                    me.player.preparar(itens, 0, 0.0);
                    me.pos_ref = (0.0, Instant::now());
                }
                me.player.tocar();
                cx.notify();
            });
        })
        .detach();
    }

    /// Ids → itens da fila, na ordem pedida.
    pub(crate) fn itens_de_ids(&self, ids: &[i64]) -> Vec<Item> {
        let v = self.motor.com_banco(|b| b.para_tocar(ids)).unwrap_or_default();
        let por: HashMap<i64, &ParaTocar> = v.iter().map(|f| (f.id, f)).collect();
        ids.iter().filter_map(|id| por.get(id).map(|f| item_de(f))).collect()
    }

    /// Título e artista de um item da fila (pela coleção; o nome do arquivo quando não está nela).
    pub fn rotulo_do_item(&self, it: &Item) -> (String, String, Option<String>, u64) {
        if let Some(c) = &self.colecao
            && let Some(&i) = self.por_id.get(&it.id)
        {
            let f = &c.faixas[i];
            return (
                f.titulo_ou_arquivo().to_owned(),
                f.artistas_texto(),
                f.capa.clone(),
                f.duracao_ms,
            );
        }
        let nome = it
            .caminho
            .file_stem()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or_default();
        (nome, String::new(), None, 0)
    }

    /// Duas tarefas: uma dorme até o player mandar um evento (parado, nada acorda); a outra, a cada
    /// segundo, grava a sessão e recolhe o aviso.
    fn bombear(&mut self, cx: &mut Context<Self>) {
        let rx = self.rx.clone();
        cx.spawn(async move |this, cx| {
            while let Ok(primeiro) = rx.recv().await {
                let vivo = this.update(cx, |me, cx| {
                    if me.drenar(Some(primeiro), cx) {
                        cx.notify();
                    }
                });
                if vivo.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(1000)).await;
                let vivo = this.update(cx, |me, cx| {
                    if me.sessao_mudou && me.salvo_em.elapsed() > Duration::from_secs(5) {
                        me.salvar_em_fundo();
                    }
                    // pacote de tema editado com o app aberto: relê no próximo quadro
                    if crate::pacote::dir().is_some() {
                        let a = crate::pacote::assinatura();
                        if a != me.pacote_assinatura {
                            me.pacote_assinatura = a;
                            crate::pacote::tocar_icones();
                            me.pacote_pendente = true;
                            cx.notify();
                        }
                    }
                    if me.slsk_tique(cx) {
                        cx.notify();
                    }
                    if me.dormir_tique() {
                        cx.notify();
                    }
                    if me.notificacoes_tique(cx) {
                        cx.notify();
                    }
                    if me.verificacoes_tique(cx) {
                        cx.notify();
                    }
                    if me.saidas_tique(cx) {
                        cx.notify();
                    }
                    if me.verificador_tique(cx) {
                        cx.notify();
                    }
                    if me.repetidas_tique(cx) {
                        cx.notify();
                    }
                    if let Some(a) = me.aviso.as_mut()
                        && a.desde.elapsed() > Duration::from_millis(u64::from(t().ms("toast")))
                        && a.mola.alvo > 0.0
                    {
                        a.mola.ir(0.0);
                        cx.notify();
                    }
                });
                if vivo.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn drenar(&mut self, primeiro: Option<EventoAudio>, cx: &mut Context<Self>) -> bool {
        let mut mudou = false;
        let mut fila_mudou = self.fila_itens.is_empty() && self.fila_len > 0;
        let mut erros = Vec::new();
        let eventos: Vec<EventoAudio> = primeiro
            .into_iter()
            .chain(std::iter::from_fn(|| self.rx.try_recv().ok()))
            .collect();
        let mut so_posicao = !eventos.is_empty();
        for e in eventos {
            mudou = true;
            so_posicao &= matches!(e, EventoAudio::Posicao { .. });
            match e {
                EventoAudio::Faixa(Some(info)) => {
                    fila_mudou = true;
                    let m = self.meta_de(&info.item.caminho);
                    self.trocar_atual(Some(m), cx);
                    self.sessao_mudou = true;
                }
                EventoAudio::Fila => {
                    fila_mudou = true;
                    self.sessao_mudou = true;
                }
                EventoAudio::Erro { caminho, mensagem } => {
                    let texto = erro_ao_tocar(caminho.as_deref());
                    let nome = nome_do_arquivo(caminho.as_deref());
                    let onde = caminho.map(|c| c.to_string_lossy().to_string()).unwrap_or_default();
                    erros.push((texto, format!("{onde}: {mensagem}"), nome));
                }
                EventoAudio::Posicao { .. } => self.sessao_mudou = true,
                _ => {}
            }
        }
        if mudou {
            self.inst = self.player.instantaneo();
            self.pos_ref = (self.inst.posicao, Instant::now());
            self.trecho_seguir_player();
            if fila_mudou {
                let (itens, pos) = self.player.fila();
                self.fila_len = itens.len();
                self.fila_itens = itens;
                self.fila_pos = pos;
                self.refazer_linhas_fila();
            }
            if self.inst.faixa.is_none() && self.atual.is_none() {
                self.mostrar_da_fila(cx);
            }
            if self.inst.estado == Estado::Tocando {
                self.acompanhar_ouvida(cx);
            }
            self.atualizar_midia_estado();
        }
        for (_, _, nome) in &erros {
            self.notificar_nao_tocou(nome.clone());
        }
        if let Some((texto, detalhe, _)) = erros.pop() {
            self.mostrar_aviso(texto, Some(detalhe), true);
        }
        // só posição: a barra e o relógio se interpolam de `pos_ref`; 4 redesenhos/s bastam
        if mudou && so_posicao && self.pos_redesenho.elapsed() < Duration::from_millis(250) {
            return false;
        }
        // R8.9: se a posição só aparece na barra, só a ilha do progresso redesenha (não a casca)
        if mudou && so_posicao && self.posicao_so_na_barra() {
            self.pos_redesenho = Instant::now();
            let dur = self.duracao();
            let pos = self.inst.posicao;
            let frac = dur.map_or(0.0, |d| (pos / d).clamp(0.0, 1.0)) as f32;
            let mudou_ilha = {
                let mut e = self.prog_estado.borrow_mut();
                let texto = tempo(pos);
                let m = e.frac.to_bits() != frac.to_bits() || e.texto != texto;
                e.frac = frac;
                e.texto = texto;
                m
            };
            if mudou_ilha && let Some(p) = self.prog.clone() {
                let _ = p.update(cx, |_, cx| cx.notify());
            }
            return false;
        }
        if mudou {
            self.pos_redesenho = Instant::now();
        }
        mudou
    }

    /// R8.9: nada além da barra mostra a posição agora (sem Tocando, capa cheia, miniplayer, letra
    /// flutuante, Descobrir ou Buscar, que tocam trechos)? Então a casca não precisa redesenhar por ela.
    fn posicao_so_na_barra(&self) -> bool {
        self.prog.is_some()
            && self.prog_estado.borrow().ativo
            && !matches!(self.tela, Tela::Tocando | Tela::Descobrir | Tela::Buscar)
            && !self.capa_cheia
            && !self.letra_flutuante
            && self.mini.is_none()
            && self.arrastando_busca.is_none()
    }

    fn restaurar(&mut self, s: &Sessao) {
        if s.itens.is_empty() || !self.motor.config().audio.lembrar_sessao {
            return;
        }
        let ids: Vec<i64> = s.itens.iter().map(|x| x.0).filter(|id| *id > 0).collect();
        let do_banco: HashMap<i64, ParaTocar> = self
            .motor
            .com_banco(|b| b.para_tocar(&ids))
            .unwrap_or_default()
            .into_iter()
            .map(|f| (f.id, f))
            .collect();
        let mut itens = Vec::new();
        let mut pos = 0;
        for (i, (id, caminho)) in s.itens.iter().enumerate() {
            let item = match do_banco.get(id) {
                Some(f) => item_de(f),
                None if std::path::Path::new(caminho).exists() => {
                    engine::audio::item_do_arquivo(std::path::Path::new(caminho))
                }
                None => continue,
            };
            if i == s.pos {
                pos = itens.len();
            }
            itens.push(item);
        }
        if itens.is_empty() {
            return;
        }
        self.player.definir_repetir(match s.repetir.as_str() {
            "tudo" => Repetir::Tudo,
            "uma" => Repetir::Uma,
            _ => Repetir::Desligado,
        });
        self.player.preparar(itens, pos, s.segundos);
        if s.aleatorio {
            self.player.definir_aleatorio(true);
        }
        let (itens, pos) = self.player.fila();
        self.fila_len = itens.len();
        self.fila_itens = itens;
        self.fila_pos = pos;
        self.refazer_linhas_fila();
    }

    /// Grava a sessão agora (ao fechar o app).
    pub fn salvar(&mut self) {
        self.notificacoes_salvar();
        let s = self.sessao_atual();
        let _ = s.gravar(&self.motor.locais().dados);
    }

    /// A gravação periódica, com o app tocando: fora da linha da interface.
    fn salvar_em_fundo(&mut self) {
        let s = self.sessao_atual();
        s.gravar_em_fundo(self.motor.locais().dados.clone());
    }

    fn sessao_atual(&mut self) -> Sessao {
        let (itens, pos) = self.player.fila();
        let i = self.player.instantaneo();
        let s = Sessao {
            itens: itens
                .iter()
                .map(|x| (x.id, x.caminho.to_string_lossy().to_string()))
                .collect(),
            pos: pos.unwrap_or(0),
            segundos: if i.faixa.is_some() {
                i.posicao
            } else {
                i.posicao.max(0.0)
            },
            repetir: match i.repetir {
                Repetir::Desligado => "desligado",
                Repetir::Tudo => "tudo",
                Repetir::Uma => "uma",
            }
            .into(),
            aleatorio: i.aleatorio,
            tela: self.tela.chave().into(),
            ordem_albuns: self.ordem_albuns.chave().into(),
            tipo_artista: chave_tipo(self.tipo_artista).into(),
            coluna_faixas: self.coluna_faixas.chave().into(),
            faixas_desc: self.faixas_desc,
            painel: self.painel.chave().into(),
            playlist: self.listas.sel.unwrap_or(0),
            abas: self
                .abas
                .abertas()
                .map(|a| (a.lugar.tela.chave().to_owned(), a.lugar.playlist.unwrap_or(0)))
                .collect(),
            aba_ativa: self.abas.ativa,
            buscas: self.buscas.clone(),
            largura_lateral: self.largura_lateral,
            paleta_recentes: self.paleta_recentes.clone(),
            rolagens: if self.motor.config().vista.lembrar_rolagem {
                self.rolagens
                    .iter()
                    .filter(|(k, _)| **k != "detalhe" && **k != "fila")
                    .map(|(k, h)| ((*k).to_owned(), -f32::from(h.0.borrow().base_handle.offset().y)))
                    .filter(|(_, y)| *y > 0.0)
                    .collect()
            } else {
                HashMap::new()
            },
        };
        // o volume vai na configuração, só quando mudou (antes a configuração era regravada a cada 5 s)
        let vol = (i.volume * 100.0).round() as u8;
        if self.motor.config().audio.volume != vol {
            let _ = self.motor.mudar_config(|c| c.audio.volume = vol);
        }
        self.salvo_em = Instant::now();
        self.sessao_mudou = false;
        s
    }

    // ------------------------------------------------------------------ paleta

    pub fn duracao(&self) -> Option<f64> {
        self.inst
            .faixa
            .as_ref()
            .and_then(|f| f.duracao)
            .or_else(|| self.atual.as_ref().map(|a| a.duracao_ms as f64 / 1000.0))
            .filter(|d| *d > 0.0)
    }
}

pub fn tempo(seg: f64) -> String {
    let s = seg.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tempo_formatado() {
        assert_eq!(tempo(65.4), "1:05");
        assert_eq!(tempo(3725.0), "1:02:05");
        assert_eq!(tempo(-3.0), "0:00");
    }
}
