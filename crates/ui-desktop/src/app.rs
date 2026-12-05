//! A casca do app: estado, ligação com o motor e o player, navegação, tema, paleta de comandos.
//! O desenho fica em `render.rs`.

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
use gpui_kit::{App, AppContext, Bounds, Context, Entity, FocusHandle, Pixels, Subscription, Window};

use crate::capas_lru::CapasLru;
use crate::cor::{self, Cor};
use crate::mola::Mola;
use crate::sessao::Sessao;
use crate::sons::{Som, Sons};
use crate::tokens::{Papeis, t};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tela {
    Inicio,
    Albuns,
    Artistas,
    Generos,
    Faixas,
    Pastas,
    Tocando,
    Config,
}

impl Tela {
    pub const TODAS: [Tela; 8] = [
        Tela::Inicio,
        Tela::Albuns,
        Tela::Artistas,
        Tela::Generos,
        Tela::Faixas,
        Tela::Pastas,
        Tela::Tocando,
        Tela::Config,
    ];

    /// As telas da coleção, que têm filtro e voltam de um detalhe.
    pub fn e_colecao(self) -> bool {
        matches!(
            self,
            Tela::Albuns | Tela::Artistas | Tela::Generos | Tela::Faixas | Tela::Pastas
        )
    }

    pub fn nome(self) -> &'static str {
        match self {
            Tela::Inicio => "Início",
            Tela::Albuns => "Álbuns",
            Tela::Artistas => "Artistas",
            Tela::Generos => "Gêneros",
            Tela::Faixas => "Faixas",
            Tela::Pastas => "Pastas",
            Tela::Tocando => "Tocando agora",
            Tela::Config => "Configurações",
        }
    }

    pub fn chave(self) -> &'static str {
        match self {
            Tela::Inicio => "inicio",
            Tela::Albuns => "albuns",
            Tela::Artistas => "artistas",
            Tela::Generos => "generos",
            Tela::Faixas => "faixas",
            Tela::Pastas => "pastas",
            Tela::Tocando => "tocando",
            Tela::Config => "config",
        }
    }

    pub fn de_chave(s: &str) -> Option<Tela> {
        Self::TODAS.into_iter().find(|t| t.chave() == s)
    }

    pub fn icone(self) -> &'static str {
        match self {
            Tela::Inicio => "house",
            Tela::Albuns => "disc-3",
            Tela::Artistas => "mic-vocal",
            Tela::Generos => "tags",
            Tela::Faixas => "list-music",
            Tela::Pastas => "folder-open",
            Tela::Tocando => "audio-lines",
            Tela::Config => "settings",
        }
    }

    /// Atalho Ctrl+número.
    pub fn atalho(self) -> &'static str {
        match self {
            Tela::Inicio => "Ctrl 1",
            Tela::Albuns => "Ctrl 2",
            Tela::Artistas => "Ctrl 3",
            Tela::Generos => "Ctrl 4",
            Tela::Faixas => "Ctrl 5",
            Tela::Pastas => "Ctrl 6",
            Tela::Tocando => "Ctrl 7",
            Tela::Config => "Ctrl ,",
        }
    }

    pub fn ordem(self) -> usize {
        Self::TODAS.iter().position(|t| *t == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoTema {
    Sistema,
    Escuro,
    Claro,
    Preto,
}

impl ModoTema {
    pub const TODOS: [ModoTema; 4] = [ModoTema::Sistema, ModoTema::Escuro, ModoTema::Claro, ModoTema::Preto];

    pub fn nome(self) -> &'static str {
        match self {
            ModoTema::Sistema => "Sistema",
            ModoTema::Escuro => "Escuro",
            ModoTema::Claro => "Claro",
            ModoTema::Preto => "Preto",
        }
    }

    pub fn chave(self) -> &'static str {
        match self {
            ModoTema::Sistema => "sistema",
            ModoTema::Escuro => "escuro",
            ModoTema::Claro => "claro",
            ModoTema::Preto => "preto",
        }
    }

    pub fn de_chave(s: &str) -> ModoTema {
        Self::TODOS
            .into_iter()
            .find(|m| m.chave() == s)
            .unwrap_or(ModoTema::Sistema)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Acao {
    Ir(Tela),
    TocarPausar,
    Proxima,
    Anterior,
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
}

/// O que está aberto por cima da lista de uma tela da coleção.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Detalhe {
    Album(usize),
    Artista(TipoArtista, usize),
    Genero(usize),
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

/// Listas já ordenadas e filtradas, refeitas só quando a ordem ou o filtro mudam.
#[derive(Default)]
pub struct Vistas {
    pub albuns: Option<(OrdemAlbum, String, Rc<Vec<usize>>)>,
    pub artistas: Option<(TipoArtista, String, Rc<Vec<usize>>)>,
    pub generos: Option<(String, Rc<Vec<usize>>)>,
    pub faixas: Option<(ColunaFaixa, bool, String, Rc<Vec<usize>>)>,
}

#[derive(Debug, Clone)]
pub struct ItemPaleta {
    pub secao: &'static str,
    pub icone: &'static str,
    pub titulo: String,
    pub detalhe: String,
    pub atalho: Option<&'static str>,
    pub acao: Acao,
}

/// Aviso passageiro (canto inferior direito).
pub struct Aviso {
    pub texto: String,
    pub erro: bool,
    pub desde: Instant,
    pub mola: Mola,
}

pub struct Casca {
    pub foco: FocusHandle,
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

    pub modo_tema: ModoTema,
    pub papeis_de: Papeis,
    pub papeis_para: Papeis,
    pub cor_da_capa: bool,
    pub sons_ligados: bool,
    pub movimento: String,
    pub reduzido: bool,
    acento_alvo: Cor,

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
    pub volume_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub arrastando_busca: Option<f32>,
    pub arrastando_volume: bool,

    pub aviso: Option<Aviso>,
    pub titulo_anterior: Option<(String, String)>,
    salvo_em: Instant,
    sessao_mudou: bool,
    pub demo: Option<(Instant, usize)>,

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
    pub detalhe: Option<Detalhe>,
    pub pasta_atual: Option<String>,
    pub menu_ordem: bool,
    pub vistas: Vistas,
    pub rolagens: HashMap<&'static str, gpui_kit::UniformListScrollHandle>,
    pub capas_lru: Entity<CapasLru>,
    pub grades: HashMap<String, Option<PathBuf>>,
    grades_pendentes: HashSet<String>,
    /// Para capturas: posição na grade de álbuns a abrir quando a coleção ficar pronta.
    pub album_inicial: Option<usize>,
}

pub fn dobrar(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            outro => outro,
        })
        .collect()
}

/// Todas as letras da consulta aparecem na ordem (busca aproximada da paleta). Devolve uma nota:
/// menor é melhor (começo de palavra e letras juntas pesam).
/// Ordem de uma faixa achada pela busca: 0 título igual, 1 começa com, 2 uma palavra começa com, 3 o resto.
pub fn ordem_do_titulo(consulta: &str, titulo: &str) -> u8 {
    let (q, t) = (dobrar(consulta), dobrar(titulo));
    if t == q {
        0
    } else if t.starts_with(&q) {
        1
    } else if t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
        2
    } else {
        3
    }
}

pub fn casar(consulta: &str, alvo: &str) -> Option<usize> {
    let alvo = dobrar(alvo);
    let mut nota = 0;
    let mut pos = 0;
    let bytes: Vec<char> = alvo.chars().collect();
    for c in dobrar(consulta).chars().filter(|c| !c.is_whitespace()) {
        let achou = bytes[pos..].iter().position(|x| *x == c)?;
        nota += achou;
        pos += achou + 1;
    }
    Some(nota)
}

fn item_de(f: &ParaTocar) -> Item {
    Item {
        id: f.id,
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
        let (tx, rx) = async_channel::unbounded();
        let player = Player::novo(engine::audio::abridor_padrao(), move |e| {
            let _ = tx.try_send(e);
        });
        let cfg = motor.config();
        player.definir_volume(f32::from(cfg.audio.volume.min(100)) / 100.0);
        player.definir_exclusivo(cfg.audio.exclusivo);
        player.definir_manter_taxa(cfg.audio.manter_taxa);
        if !cfg.audio.dispositivo.is_empty() {
            player.definir_dispositivo(Some(cfg.audio.dispositivo.clone()));
        }
        player.definir_crossfade(cfg.audio.crossfade_s);
        if cfg.audio.equalizador.len() == 10 {
            let mut g = [0.0; 10];
            g.copy_from_slice(&cfg.audio.equalizador);
            player.definir_equalizador(g);
        }

        let paleta = cx.new(|cx| InputState::new(window, cx).placeholder("Buscar ações, telas e faixas…"));
        let assinatura = cx.subscribe_in(&paleta, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.atualizar_paleta(cx);
                cx.notify();
            }
        });

        let filtro = cx.new(|cx| InputState::new(window, cx).placeholder("Filtrar"));
        let assinatura_filtro = cx.subscribe_in(&filtro, window, |this: &mut Self, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                let q = this.filtro.read(cx).value().to_string();
                this.filtros.insert(this.tela, q);
                cx.notify();
            }
        });
        let capas_lru = cx.new(|_| CapasLru::novo(320));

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
        let lab = cor::oklab(acento);
        let mut molas = HashMap::new();
        for (i, v) in lab.iter().enumerate() {
            molas.insert(format!("acento{i}"), Mola::de("gentle", *v));
        }
        molas.insert("tela".into(), Mola::de("smooth", 1.0));
        molas.insert("tema".into(), Mola::de("gentle", 1.0));
        molas.insert("indicador".into(), Mola::de("smooth", tela.ordem() as f32));
        molas.insert("paleta".into(), Mola::de("smooth", 0.0));
        molas.insert("titulo".into(), Mola::de("smooth", 1.0));
        molas.insert("fundo".into(), Mola::de("gentle", 1.0));
        molas.insert("detalhe".into(), Mola::de("smooth", 1.0));
        molas.insert("menu_ordem".into(), Mola::de("snappy", 0.0));

        let mut me = Self {
            foco: cx.focus_handle(),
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
            busca_bounds: Rc::default(),
            volume_bounds: Rc::default(),
            arrastando_busca: None,
            arrastando_volume: false,
            aviso: None,
            titulo_anterior: None,
            salvo_em: Instant::now(),
            sessao_mudou: false,
            demo: None,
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
            detalhe: None,
            pasta_atual: None,
            menu_ordem: false,
            vistas: Vistas::default(),
            rolagens: HashMap::new(),
            capas_lru,
            grades: HashMap::new(),
            grades_pendentes: HashSet::new(),
            album_inicial: None,
        };
        me.reduzido = me.calcular_reduzido(cx);
        me.restaurar(&sessao);
        me.bombear(cx);
        me.carregar_colecao(cx);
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
        cx.spawn(async move |this, cx| {
            let ini = Instant::now();
            let c = cx.background_executor().spawn(async move { motor.colecao() }).await;
            let ms = ini.elapsed().as_secs_f32() * 1000.0;
            let _ = this.update(cx, |me, cx| {
                me.carregando = false;
                match c {
                    Ok(c) => {
                        me.colecao = Some(Arc::new(c));
                        me.colecao_ms = Some(ms);
                        me.vistas = Vistas::default();
                        if let Some(n) = me.album_inicial.take()
                            && let Some(&a) = me.vista_albuns().get(n)
                        {
                            me.abrir_detalhe(Detalhe::Album(a));
                        }
                    }
                    Err(e) => me.avisar(format!("Não consegui montar a coleção: {e}"), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn filtro_de(&self, tela: Tela) -> String {
        self.filtros.get(&tela).cloned().unwrap_or_default()
    }

    pub fn vista_albuns(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Albuns);
        if let Some((o, q, v)) = &self.vistas.albuns
            && *o == self.ordem_albuns
            && *q == f
        {
            return v.clone();
        }
        let v = Rc::new(c.albuns_em(self.ordem_albuns, &f));
        self.vistas.albuns = Some((self.ordem_albuns, f, v.clone()));
        v
    }

    pub fn vista_artistas(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Artistas);
        if let Some((tp, q, v)) = &self.vistas.artistas
            && *tp == self.tipo_artista
            && *q == f
        {
            return v.clone();
        }
        let v = Rc::new(c.artistas_em(self.tipo_artista, &f));
        self.vistas.artistas = Some((self.tipo_artista, f, v.clone()));
        v
    }

    pub fn vista_generos(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Generos);
        if let Some((q, v)) = &self.vistas.generos
            && *q == f
        {
            return v.clone();
        }
        let v = Rc::new(c.generos_em(&f));
        self.vistas.generos = Some((f, v.clone()));
        v
    }

    pub fn vista_faixas(&mut self) -> Rc<Vec<usize>> {
        let Some(c) = self.colecao.clone() else {
            return Rc::default();
        };
        let f = self.filtro_de(Tela::Faixas);
        if let Some((col, d, q, v)) = &self.vistas.faixas
            && *col == self.coluna_faixas
            && *d == self.faixas_desc
            && *q == f
        {
            return v.clone();
        }
        let v = Rc::new(c.faixas_em(self.coluna_faixas, self.faixas_desc, &f));
        self.vistas.faixas = Some((self.coluna_faixas, self.faixas_desc, f, v.clone()));
        v
    }

    pub fn rolagem(&mut self, nome: &'static str) -> gpui_kit::UniformListScrollHandle {
        self.rolagens.entry(nome).or_default().clone()
    }

    /// A miniatura de grade de uma capa. Na primeira vez gera em segundo plano e devolve `None` (o
    /// cartão mostra o esqueleto); quando fica pronta, a tela se redesenha.
    pub fn capa_grade(&mut self, hash: &str, cx: &mut Context<Self>) -> Option<PathBuf> {
        if let Some(r) = self.grades.get(hash) {
            return r.clone();
        }
        let p = core_library::capas::miniatura_grade(&self.dir_capas, hash);
        if p.exists() {
            self.grades.insert(hash.to_owned(), Some(p.clone()));
            return Some(p);
        }
        if self.grades_pendentes.insert(hash.to_owned()) {
            let dir = self.dir_capas.clone();
            let h = hash.to_owned();
            cx.spawn(async move |this, cx| {
                let h2 = h.clone();
                let r = cx
                    .background_executor()
                    .spawn(async move { core_library::capas::garantir_grade(&dir, &h2) })
                    .await;
                let _ = this.update(cx, |me, cx| {
                    me.grades_pendentes.remove(&h);
                    me.grades.insert(h, r);
                    cx.notify();
                });
            })
            .detach();
        }
        None
    }

    pub fn abrir_detalhe(&mut self, d: Detalhe) {
        self.detalhe = Some(d);
        self.menu_ordem = false;
        if let Some(m) = self.molas.get_mut("detalhe") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(1.0);
            if self.reduzido {
                m.saltar();
            }
        }
        self.rolagens.remove("detalhe");
    }

    pub fn voltar(&mut self) -> bool {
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
        self.player.tocar_fila(v.iter().map(item_de).collect(), inicio);
        if aleatorio != self.inst.aleatorio {
            self.player.definir_aleatorio(aleatorio);
        }
        self.tocar_som(Som::Enviado);
    }

    fn calcular_reduzido(&self, cx: &App) -> bool {
        match self.movimento.as_str() {
            "sim" => true,
            "nao" => false,
            _ => cx.reduce_motion(),
        }
    }

    pub fn papeis_do_modo(m: ModoTema, window: &Window) -> Papeis {
        let tk = t();
        match m {
            ModoTema::Escuro => tk.escuro,
            ModoTema::Claro => tk.claro,
            ModoTema::Preto => tk.preto,
            ModoTema::Sistema => match window.appearance() {
                gpui_kit::WindowAppearance::Light | gpui_kit::WindowAppearance::VibrantLight => tk.claro,
                _ => tk.escuro,
            },
        }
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

    pub fn acento(&self) -> Cor {
        cor::de_oklab(
            [self.v("acento0", 0.6), self.v("acento1", 0.0), self.v("acento2", 0.0)],
            1.0,
        )
    }

    pub fn papeis(&self) -> Papeis {
        self.papeis_de.misturar(&self.papeis_para, self.v("tema", 1.0))
    }

    fn mudar_acento(&mut self, base: Cor) {
        // legível sobre a superfície do tema de destino (WCAG AA para texto)
        let alvo = cor::legivel(base, self.papeis_para.surface, t().contraste_texto);
        self.acento_alvo = base;
        let lab = cor::oklab(alvo);
        for (i, v) in lab.iter().enumerate() {
            self.alvo(&format!("acento{i}"), "gentle", *v);
        }
    }

    pub fn mudar_tema(&mut self, m: ModoTema, window: &Window) {
        self.papeis_de = self.papeis();
        self.papeis_para = Self::papeis_do_modo(m, window);
        self.modo_tema = m;
        if let Some(mm) = self.molas.get_mut("tema") {
            mm.pos = 0.0;
            mm.vel = 0.0;
            mm.ir(1.0);
        }
        let base = self.acento_alvo;
        self.mudar_acento(base);
        let _ = self.motor.mudar_config(|c| c.interface.tema = m.chave().into());
    }

    // ------------------------------------------------------------------ navegação

    pub fn ir(&mut self, tela: Tela) {
        if tela == self.tela {
            return;
        }
        self.direcao = if tela.ordem() > self.tela.ordem() { 1.0 } else { -1.0 };
        self.tela_anterior = Some(self.tela);
        self.tela = tela;
        if let Some(m) = self.molas.get_mut("tela") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(1.0);
            if self.reduzido {
                m.saltar();
            }
        }
        self.alvo("indicador", "smooth", tela.ordem() as f32);
        self.sessao_mudou = true;
        self.detalhe = None;
        self.menu_ordem = false;
    }

    /// Põe no campo de filtro o texto lembrado da tela atual.
    pub fn sincronizar_filtro(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.filtro_de(self.tela);
        let ph = match self.tela {
            Tela::Albuns => "Filtrar álbuns",
            Tela::Artistas => "Filtrar artistas",
            Tela::Generos => "Filtrar gêneros",
            Tela::Faixas => "Filtrar faixas",
            _ => "Filtrar",
        };
        self.filtro.update(cx, |s, cx| {
            s.set_placeholder(ph, window, cx);
            s.set_value(q, window, cx);
        });
    }

    // ------------------------------------------------------------------ player

    pub fn executar(&mut self, a: &Acao, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            Acao::Ir(tl) => {
                self.ir(*tl);
                self.sincronizar_filtro(window, cx);
            }
            Acao::AbrirAlbum(a) => self.abrir_detalhe(Detalhe::Album(*a)),
            Acao::AbrirArtista(tp, a) => self.abrir_detalhe(Detalhe::Artista(*tp, *a)),
            Acao::AbrirGenero(g) => self.abrir_detalhe(Detalhe::Genero(*g)),
            Acao::AbrirPasta(p) => {
                self.pasta_atual = p.clone();
                self.rolagens.remove("pastas");
            }
            Acao::Voltar => {
                self.voltar();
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
            Acao::LimparFiltro => {
                self.filtros.remove(&self.tela);
                self.sincronizar_filtro(window, cx);
            }
            Acao::TocarPausar => self.player.alternar(),
            Acao::Proxima => self.player.proxima(),
            Acao::Anterior => self.player.anterior(),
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
                        "Modo exclusivo: o app fala direto com a placa. Os sons da interface ficam mudos."
                    } else {
                        "Modo compartilhado: o Windows mistura o som dos apps."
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
            Acao::TestarSom(s) => self.tocar_som(*s),
            Acao::TocarFaixa(id) => {
                if let Ok(v) = self.motor.com_banco(|b| b.para_tocar(&[*id])) {
                    let itens: Vec<Item> = v.iter().map(item_de).collect();
                    if !itens.is_empty() {
                        self.player.tocar_fila(itens, 0);
                    }
                }
            }
        }
        self.inst = self.player.instantaneo();
        cx.notify();
    }

    pub fn tocar_som(&mut self, s: Som) {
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
            self.avisar("A coleção está vazia. Adicione uma pasta em Configurações.", true);
            return;
        }
        self.player.tocar_fila(v.iter().map(item_de).collect(), 0);
    }

    pub fn definir_volume(&mut self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        self.player.definir_volume(v);
        if self.inst.mudo && v > 0.0 {
            self.player.definir_mudo(false);
        }
        self.inst.volume = v;
    }

    pub fn avisar(&mut self, texto: impl Into<String>, erro: bool) {
        let mut mola = Mola::de("smooth", 0.0);
        mola.ir(1.0);
        if self.reduzido {
            mola.saltar();
        }
        self.aviso = Some(Aviso {
            texto: texto.into(),
            erro,
            desde: Instant::now(),
            mola,
        });
        if erro {
            self.tocar_som(Som::Erro);
        }
    }

    fn meta_de(&self, caminho: &std::path::Path) -> ParaTocar {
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

    fn trocar_atual(&mut self, nova: Option<ParaTocar>, cx: &mut Context<Self>) {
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
    }

    /// Acento e fundo da capa atual, calculados fora da linha da interface (com cache por capa).
    pub fn recalcular_acento(&mut self, cx: &mut Context<Self>) {
        let hash = self.atual.as_ref().and_then(|a| a.capa.clone());
        let Some(hash) = hash else {
            self.mudar_acento(t().acento_padrao);
            self.trocar_fundo(None);
            return;
        };
        if let Some(d) = self.derivados.get(&hash).cloned() {
            self.aplicar_derivados(&d);
            return;
        }
        let dir = self.dir_capas.clone();
        let croma = t().croma_min;
        cx.spawn(async move |this, cx| {
            let h = hash.clone();
            let d = cx
                .background_executor()
                .spawn(async move { crate::capa::derivar(&dir, &h, croma) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.derivados.insert(hash.clone(), d.clone());
                if me.atual.as_ref().and_then(|a| a.capa.as_ref()) == Some(&hash) {
                    me.aplicar_derivados(&d);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn aplicar_derivados(&mut self, d: &crate::capa::Derivados) {
        let base = match (self.cor_da_capa, d.acento) {
            (true, Some(a)) => a,
            _ => t().acento_padrao,
        };
        self.mudar_acento(base);
        self.trocar_fundo(d.fundo.clone());
    }

    fn trocar_fundo(&mut self, novo: Option<PathBuf>) {
        if self.fundo_atual == novo {
            return;
        }
        self.fundo_anterior = self.fundo_atual.take();
        self.fundo_atual = novo;
        if let Some(m) = self.molas.get_mut("fundo") {
            m.pos = 0.0;
            m.vel = 0.0;
            m.ir(1.0);
        }
    }

    /// Duas tarefas: uma dorme até o player mandar um evento (parado, nada acorda); a outra, a cada
    /// meio segundo, grava a sessão e recolhe o aviso.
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
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let vivo = this.update(cx, |me, cx| {
                    if me.sessao_mudou && me.salvo_em.elapsed() > Duration::from_secs(5) {
                        me.salvar();
                    }
                    if let Some(a) = me.aviso.as_mut()
                        && a.desde.elapsed() > Duration::from_secs(6)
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
        let mut erros = Vec::new();
        let eventos: Vec<EventoAudio> = primeiro
            .into_iter()
            .chain(std::iter::from_fn(|| self.rx.try_recv().ok()))
            .collect();
        for e in eventos {
            mudou = true;
            match e {
                EventoAudio::Faixa(Some(info)) => {
                    let m = self.meta_de(&info.item.caminho);
                    self.trocar_atual(Some(m), cx);
                    self.sessao_mudou = true;
                }
                EventoAudio::Fila => {
                    self.fila_len = self.player.fila().0.len();
                    self.sessao_mudou = true;
                }
                EventoAudio::Erro { caminho, mensagem } => {
                    let onde = caminho
                        .and_then(|c| c.file_name().map(|n| n.to_string_lossy().to_string()))
                        .map(|n| format!("{n}: "))
                        .unwrap_or_default();
                    erros.push(format!("{onde}{mensagem}"));
                }
                EventoAudio::Posicao { .. } => self.sessao_mudou = true,
                _ => {}
            }
        }
        if mudou {
            self.inst = self.player.instantaneo();
            if self.inst.faixa.is_none() && self.atual.is_none() {
                self.mostrar_da_fila(cx);
            }
        }
        if let Some(e) = erros.pop() {
            self.avisar(e, true);
        }
        mudou
    }

    /// Parado com fila (sessão restaurada): mostra o item da posição atual.
    fn mostrar_da_fila(&mut self, cx: &mut Context<Self>) {
        let (itens, pos) = self.player.fila();
        if let Some(it) = pos.and_then(|p| itens.get(p)) {
            let m = self.meta_de(&it.caminho);
            self.trocar_atual(Some(m), cx);
        }
    }

    fn restaurar(&mut self, s: &Sessao) {
        if s.itens.is_empty() {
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
        self.fila_len = self.player.fila().0.len();
    }

    pub fn salvar(&mut self) {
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
        };
        let _ = s.gravar(&self.motor.locais().dados);
        let vol = (i.volume * 100.0).round() as u8;
        let _ = self.motor.mudar_config(|c| c.audio.volume = vol);
        self.salvo_em = Instant::now();
        self.sessao_mudou = false;
    }

    // ------------------------------------------------------------------ paleta

    pub fn abrir_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paleta_aberta = true;
        // vindo de um filtro sem resultado, a busca já começa com o que foi digitado
        let q = if self.tela.e_colecao() {
            self.filtro_de(self.tela)
        } else {
            String::new()
        };
        self.paleta.update(cx, |s, cx| {
            s.set_value(q, window, cx);
            s.focus(window, cx);
        });
        self.sel = 0;
        self.atualizar_paleta(cx);
        self.alvo("paleta", "smooth", 1.0);
        self.alvo("paleta_sel", "snappy", 0.0);
    }

    pub fn acoes(&self) -> Vec<ItemPaleta> {
        let mut v = Vec::new();
        let tocando = self.inst.estado == Estado::Tocando;
        v.push(ItemPaleta {
            secao: "Tocar",
            icone: if tocando { "pause" } else { "play" },
            titulo: if tocando { "Pausar".into() } else { "Tocar".into() },
            detalhe: String::new(),
            atalho: Some("Espaço"),
            acao: Acao::TocarPausar,
        });
        v.push(ItemPaleta {
            secao: "Tocar",
            icone: "skip-forward",
            titulo: "Próxima faixa".into(),
            detalhe: String::new(),
            atalho: Some("Ctrl →"),
            acao: Acao::Proxima,
        });
        v.push(ItemPaleta {
            secao: "Tocar",
            icone: "skip-back",
            titulo: "Faixa anterior".into(),
            detalhe: String::new(),
            atalho: Some("Ctrl ←"),
            acao: Acao::Anterior,
        });
        v.push(ItemPaleta {
            secao: "Tocar",
            icone: "shuffle",
            titulo: "Tocar a coleção no aleatório".into(),
            detalhe: format!("{} faixas", self.contagens.faixas),
            atalho: None,
            acao: Acao::TocarTudo,
        });
        v.push(ItemPaleta {
            secao: "Tocar",
            icone: "shuffle",
            titulo: if self.inst.aleatorio {
                "Desligar o aleatório".into()
            } else {
                "Ligar o aleatório".into()
            },
            detalhe: String::new(),
            atalho: Some("Ctrl S"),
            acao: Acao::AlternarAleatorio,
        });
        v.push(ItemPaleta {
            secao: "Tocar",
            icone: "repeat",
            titulo: "Mudar a repetição".into(),
            detalhe: match self.inst.repetir {
                Repetir::Desligado => "agora: desligada".into(),
                Repetir::Tudo => "agora: a fila toda".into(),
                Repetir::Uma => "agora: uma faixa".into(),
            },
            atalho: Some("Ctrl R"),
            acao: Acao::CiclarRepetir,
        });
        for tl in Tela::TODAS {
            v.push(ItemPaleta {
                secao: "Ir para",
                icone: tl.icone(),
                titulo: tl.nome().into(),
                detalhe: String::new(),
                atalho: Some(tl.atalho()),
                acao: Acao::Ir(tl),
            });
        }
        for m in ModoTema::TODOS {
            v.push(ItemPaleta {
                secao: "Aparência",
                icone: match m {
                    ModoTema::Claro => "sun",
                    ModoTema::Sistema => "contrast",
                    _ => "moon",
                },
                titulo: format!("Tema: {}", m.nome()),
                detalhe: if m == self.modo_tema {
                    "em uso".into()
                } else {
                    String::new()
                },
                atalho: None,
                acao: Acao::Tema(m),
            });
        }
        let liga = |b: bool| if b { "ligado" } else { "desligado" };
        v.push(ItemPaleta {
            secao: "Aparência",
            icone: "palette",
            titulo: "Cor da capa no app".into(),
            detalhe: liga(self.cor_da_capa).into(),
            atalho: None,
            acao: Acao::AlternarCorDaCapa,
        });
        v.push(ItemPaleta {
            secao: "Aparência",
            icone: "sparkles",
            titulo: "Reduzir movimento".into(),
            detalhe: liga(self.reduzido).into(),
            atalho: None,
            acao: Acao::AlternarMovimento,
        });
        v.push(ItemPaleta {
            secao: "Aparência",
            icone: if self.sons_ligados { "bell" } else { "bell-off" },
            titulo: "Sons da interface".into(),
            detalhe: liga(self.sons_ligados).into(),
            atalho: None,
            acao: Acao::AlternarSons,
        });
        v.push(ItemPaleta {
            secao: "Saída de áudio",
            icone: "shield-check",
            titulo: "Modo exclusivo (bit-perfect)".into(),
            detalhe: liga(self.inst.exclusivo).into(),
            atalho: None,
            acao: Acao::AlternarExclusivo,
        });
        v.push(ItemPaleta {
            secao: "Saída de áudio",
            icone: "audio-waveform",
            titulo: "Manter a taxa entre faixas".into(),
            detalhe: liga(self.inst.manter_taxa).into(),
            atalho: None,
            acao: Acao::AlternarManterTaxa,
        });
        for s in Som::TODOS {
            v.push(ItemPaleta {
                secao: "Sons",
                icone: "bell",
                titulo: format!("Ouvir o som \u{201c}{}\u{201d}", s.nome()),
                detalhe: String::new(),
                atalho: None,
                acao: Acao::TestarSom(s),
            });
        }
        v
    }

    pub fn atualizar_paleta(&mut self, cx: &mut Context<Self>) {
        let q = self.paleta.read(cx).value().to_string();
        let q = q.trim();
        let mut v: Vec<(usize, ItemPaleta)> = self
            .acoes()
            .into_iter()
            .filter_map(|it| {
                if q.is_empty() {
                    return Some((0, it));
                }
                let alvo = format!("{} {}", it.titulo, it.secao);
                casar(q, &alvo).map(|n| (n, it))
            })
            .collect();
        if !q.is_empty() {
            v.sort_by_key(|(n, _)| *n);
            v.truncate(8);
        } else {
            v.truncate(9);
        }
        let mut itens: Vec<ItemPaleta> = v.into_iter().map(|x| x.1).collect();
        if q.chars().count() >= 2
            && let Ok(achados) = self.motor.buscar(q, 30)
        {
            // o FTS acha; a ordem vem do título: igual, começa com, contém palavra, o resto
            let mut achados = achados;
            achados.sort_by_key(|a| ordem_do_titulo(q, &a.titulo));
            for a in achados {
                let artistas = core_library::delimitado::de_delimitado(&a.artistas).join(", ");
                let detalhe = [artistas.as_str(), a.album.as_str()]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" · ");
                itens.push(ItemPaleta {
                    secao: "Faixas",
                    icone: "list-music",
                    titulo: if a.titulo.is_empty() {
                        a.caminho.rsplit(['/', '\\']).next().unwrap_or("").to_owned()
                    } else {
                        a.titulo
                    },
                    detalhe,
                    atalho: None,
                    acao: Acao::TocarFaixa(a.id),
                });
            }
        }
        self.itens_paleta = itens;
        self.sel = self.sel.min(self.itens_paleta.len().saturating_sub(1));
        let s = self.sel as f32;
        self.alvo("paleta_sel", "snappy", s);
    }

    pub fn mover_sel(&mut self, d: isize) {
        let n = self.itens_paleta.len();
        if n == 0 {
            return;
        }
        self.sel = (self.sel as isize + d).rem_euclid(n as isize) as usize;
        let s = self.sel as f32;
        self.alvo("paleta_sel", "snappy", s);
    }

    pub fn confirmar_paleta(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(it) = self.itens_paleta.get(self.sel).cloned() {
            self.fechar_paleta_com(window, cx);
            self.executar(&it.acao, window, cx);
        }
    }

    pub fn fechar_paleta_com(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.paleta_aberta = false;
        self.alvo("paleta", "smooth", 0.0);
        window.focus(&self.foco, cx);
    }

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
    #[test]
    fn busca_ordena_pelo_titulo() {
        let mut v = vec![
            "Weird Fishes/Arpeggi",
            "Alone Together",
            "Pegasus",
            "Peg",
            "The Peg Leg",
        ];
        v.sort_by_key(|t| ordem_do_titulo("peg", t));
        assert_eq!(
            v,
            [
                "Peg",
                "Pegasus",
                "The Peg Leg",
                "Weird Fishes/Arpeggi",
                "Alone Together"
            ]
        );
        assert_eq!(ordem_do_titulo("pego", "Pêgo"), 0, "sem acento");
    }

    use super::*;

    #[test]
    fn busca_aproximada_da_paleta() {
        assert!(casar("cfg", "Configurações").is_some());
        assert!(casar("tocando", "Tocando agora").is_some());
        assert!(casar("xyz", "Tocando agora").is_none());
        assert!(casar("generos", "Gêneros").is_some(), "sem acento");
        assert!(casar("alb", "Álbuns").unwrap() < casar("alb", "Tocar a coleção no aleatório").unwrap_or(99));
    }

    #[test]
    fn tempo_formatado() {
        assert_eq!(tempo(65.4), "1:05");
        assert_eq!(tempo(3725.0), "1:02:05");
        assert_eq!(tempo(-3.0), "0:00");
    }
}
