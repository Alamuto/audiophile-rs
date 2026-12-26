//! O registro na interface (docs/REGISTRO.md). Tudo o que a pessoa faz passa por um destes pontos, e cada um deles
//! registra sozinho: [`Casca::executar`] (toda ação), [`Ouvir::ouvir`] (todo clique e tecla), [`Ouvir::tarefa`] (o
//! que uma ação deixa correndo) e [`Casca::observar`] (tela, diálogo, menu e janela, não importa quem mudou). As
//! formas diretas do GPUI (`cx.listener`, `cx.spawn`) são recusadas por `tools/dev/registro.py`.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::panic::Location;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use core_audio::player::EventoAudio;
use engine::codigo;
use engine::trilha::{self, Dentro, Tipo, Valor};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    App, AsyncApp, AsyncWindowContext, BackgroundExecutor, ClickEvent, Context, Entity, KeyDownEvent, MouseButton,
    MouseDownEvent, Subscription, Task, WeakEntity, Window,
};

use crate::app::{Acao, Casca, Detalhe};

// ------------------------------------------------------------------ de onde veio

/// A última entrada da pessoa.
#[derive(Clone, Copy)]
struct Entrada {
    como: &'static str,
    quando: Instant,
}

thread_local! {
    static ENTRADA: Cell<Option<Entrada>> = const { Cell::new(None) };
    /// Quem manda agora, quando não é a mão da pessoa na janela.
    static DE: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// Quantas ações já foram registradas nesta linha: um clique que não fez nenhuma aparece sozinho.
    static FEITAS: Cell<u64> = const { Cell::new(0) };
}

/// Enquanto vive, as ações vêm daqui (`bandeja`, `atalho_global`, `teclas_de_midia`, `celular`).
pub struct Vem(Option<&'static str>);

pub fn vem_de(quem: &'static str) -> Vem {
    Vem(DE.replace(Some(quem)))
}

impl Drop for Vem {
    fn drop(&mut self) {
        DE.set(self.0);
    }
}

const DO_SISTEMA: [&str; 6] = [
    "sistema",
    "bandeja",
    "atalho_global",
    "teclas_de_midia",
    "barra_de_tarefas",
    "aviso_do_sistema",
];
static SISTEMA: AtomicU8 = AtomicU8::new(0);

/// Chamado nas linhas do Windows, logo antes de mandar um comando.
#[cfg(windows)]
pub fn sistema_diz(quem: &'static str) {
    let i = DO_SISTEMA.iter().position(|x| *x == quem).unwrap_or(0);
    SISTEMA.store(i as u8, Ordering::Relaxed);
}

/// De qual parte do sistema veio o comando que chegou.
pub fn sistema_disse() -> &'static str {
    DO_SISTEMA[usize::from(SISTEMA.swap(0, Ordering::Relaxed)).min(DO_SISTEMA.len() - 1)]
}

/// Quem manda agora, fora da janela.
pub fn de_quem() -> &'static str {
    DE.get().unwrap_or("app")
}

fn entrada(como: &'static str) {
    ENTRADA.set(Some(Entrada {
        como,
        quando: Instant::now(),
    }));
}

/// O nome de uma tecla que não escreve nada, ou de um atalho. O que se digita nunca é registrado.
fn tecla(ev: &KeyDownEvent) -> Option<String> {
    let k = &ev.keystroke;
    let m = &k.modifiers;
    let atalho = m.control || m.alt || m.platform;
    // AltGr é Ctrl+Alt e escreve; e uma letra só com Shift também
    if (!atalho && k.key.chars().count() == 1) || k.key == "space" || (m.control && m.alt) {
        return None;
    }
    let mut s = String::new();
    for (sim, nome) in [
        (m.control, "ctrl+"),
        (m.alt, "alt+"),
        (m.platform, "win+"),
        (m.shift, "shift+"),
    ] {
        if sim {
            s.push_str(nome);
        }
    }
    s.extend(k.key.chars().filter(|c| c.is_ascii_graphic()).take(12));
    Some(s)
}

/// Toda tecla da janela, antes de quem a trata.
pub fn viu_tecla(ev: &KeyDownEvent) {
    entrada("tecla");
    if ev.is_held {
        return;
    }
    match tecla(ev) {
        Some(t) => trilha::evento("tecla", &[("qual", Valor::Limpo(t))]),
        None => trilha::continuo("teclado.escreve", "", &[]),
    }
}

/// Todo aperto do mouse, antes de quem o trata.
pub fn viu_mouse(ev: &MouseDownEvent) {
    let como = match ev.button {
        MouseButton::Left if ev.click_count > 1 => "clique_duplo",
        MouseButton::Left => "clique",
        MouseButton::Right => "clique_direito",
        MouseButton::Middle => "clique_do_meio",
        _ => "botao_do_mouse",
    };
    entrada(como);
    trilha::evento(
        "mouse",
        &[
            ("como", como.into()),
            ("x", (f32::from(ev.position.x) as i32).into()),
            ("y", (f32::from(ev.position.y) as i32).into()),
        ],
    );
}

// ------------------------------------------------------------------ cliques, teclas e tarefas

pub trait Ouvir<T: 'static> {
    /// O `cx.listener` deste app. Um clique ou uma tecla que muda algo sem passar por [`Casca::executar`] fica
    /// registrado pelo lugar do código.
    #[track_caller]
    fn ouvir<E: Any>(
        &self,
        f: impl Fn(&mut T, &E, &mut Window, &mut Context<T>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static;

    /// O `cx.spawn` deste app: a tarefa continua a ação que a começou, e o fim dela é registrado.
    #[track_caller]
    fn tarefa<F, R>(&self, f: F) -> Task<R>
    where
        F: AsyncFnOnce(WeakEntity<T>, &mut AsyncApp) -> R + 'static,
        R: 'static;

    /// O `cx.spawn_in`.
    #[track_caller]
    fn tarefa_em<F, R>(&self, window: &Window, f: F) -> Task<R>
    where
        F: AsyncFnOnce(WeakEntity<T>, &mut AsyncWindowContext) -> R + 'static,
        R: 'static;

    /// O `cx.subscribe_in` de um campo de texto: registra que se escreveu e o tamanho, nunca o texto.
    fn escuta_texto(
        &mut self,
        nome: &'static str,
        campo: &Entity<InputState>,
        window: &Window,
        f: impl FnMut(&mut T, &Entity<InputState>, &InputEvent, &mut Window, &mut Context<T>) + 'static,
    ) -> Subscription;
}

impl<T: 'static> Ouvir<T> for Context<'_, T> {
    #[track_caller]
    fn ouvir<E: Any>(
        &self,
        f: impl Fn(&mut T, &E, &mut Window, &mut Context<T>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let onde = Location::caller();
        // registro-direto: é este o invólucro
        self.listener(move |me, e: &E, w, cx| {
            // o que se soltou aqui (faixas, uma aba) é um tipo deste app
            let tipo = std::any::type_name::<E>();
            if tipo.starts_with("audiophile_desktop::") {
                trilha::passo(
                    "soltou",
                    &[
                        ("o_que", tipo.rsplit("::").next().unwrap_or("?").into()),
                        ("onde", trilha::onde(onde)),
                    ],
                );
            }
            let antes = FEITAS.get();
            let t = Instant::now();
            f(me, e, w, cx);
            depois(e, antes, t.elapsed(), onde);
        })
    }

    #[track_caller]
    fn tarefa<F, R>(&self, f: F) -> Task<R>
    where
        F: AsyncFnOnce(WeakEntity<T>, &mut AsyncApp) -> R + 'static,
        R: 'static,
    {
        let segue = trilha::segurar();
        // registro-direto: é este o invólucro
        self.spawn(async move |this, cx| {
            let r = trilha::na_op_de(segue.op(), f(this, cx)).await;
            drop(segue);
            r
        })
    }

    #[track_caller]
    fn tarefa_em<F, R>(&self, window: &Window, f: F) -> Task<R>
    where
        F: AsyncFnOnce(WeakEntity<T>, &mut AsyncWindowContext) -> R + 'static,
        R: 'static,
    {
        let segue = trilha::segurar();
        // registro-direto: é este o invólucro
        self.spawn_in(window, async move |this, cx| {
            let r = trilha::na_op_de(segue.op(), f(this, cx)).await;
            drop(segue);
            r
        })
    }

    fn escuta_texto(
        &mut self,
        nome: &'static str,
        campo: &Entity<InputState>,
        window: &Window,
        mut f: impl FnMut(&mut T, &Entity<InputState>, &InputEvent, &mut Window, &mut Context<T>) + 'static,
    ) -> Subscription {
        // registro-direto: é este o invólucro
        self.subscribe_in(campo, window, move |me, e, ev: &InputEvent, w, cx| {
            let tam = || Valor::tamanho(&e.read(cx).value());
            match ev {
                InputEvent::Change => trilha::continuo("texto.escreveu", nome, &[("tamanho", tam())]),
                InputEvent::PressEnter { .. } => {
                    trilha::passo("texto.confirmou", &[("campo", nome.into()), ("tamanho", tam())]);
                }
                InputEvent::Focus => trilha::evento("texto.entrou", &[("campo", nome.into())]),
                InputEvent::Blur => trilha::evento("texto.saiu", &[("campo", nome.into())]),
            }
            f(me, e, ev, w, cx);
        })
    }
}

/// Depois de um ouvinte: clique e tecla sem ação registrada, e o que demorou.
fn depois(e: &dyn Any, antes: u64, levou: Duration, onde: &'static Location<'static>) {
    if levou.as_millis() >= 100 {
        trilha::aviso("interface.lenta", &[("ms", levou.into()), ("onde", trilha::onde(onde))]);
    }
    if FEITAS.get() != antes {
        return;
    }
    if let Some(c) = e.downcast_ref::<ClickEvent>() {
        FEITAS.set(antes + 1);
        trilha::passo(
            "clique",
            &[
                ("onde", trilha::onde(onde)),
                ("de", if c.is_keyboard() { "tecla" } else { "clique" }.into()),
            ],
        );
    } else if e.is::<MouseDownEvent>() {
        // quase sempre é só o desenho do aperto: o clique vem depois
        trilha::evento("aperto", &[("onde", trilha::onde(onde))]);
    } else {
        let _ = levou;
    }
}

/// Uma tarefa de fundo que continua a ação de quem a começou; a que demora é registrada.
pub trait Rodar {
    #[track_caller]
    fn rodar<R: Send + 'static>(&self, f: impl Future<Output = R> + Send + 'static) -> Task<R>;
}

impl Rodar for BackgroundExecutor {
    #[track_caller]
    fn rodar<R: Send + 'static>(&self, f: impl Future<Output = R> + Send + 'static) -> Task<R> {
        let onde = Location::caller();
        let t = Instant::now();
        // registro-direto: é este o invólucro
        self.spawn(trilha::na_op(async move {
            let r = f.await;
            if t.elapsed().as_millis() >= 500 {
                trilha::evento(
                    "fundo.demorou",
                    &[("ms", t.elapsed().into()), ("onde", trilha::onde(onde))],
                );
            }
            r
        }))
    }
}

// ------------------------------------------------------------------ ações

/// O que se compara antes e depois de uma ação, e quadro a quadro.
#[derive(Clone, PartialEq, Default)]
pub struct Vista {
    tela: &'static str,
    detalhe: &'static str,
    dialogo: &'static str,
    menu: bool,
    paleta: bool,
    capa_cheia: bool,
    mini: bool,
    aviso: bool,
    foco: bool,
    largura: i32,
    altura: i32,
    escala: i32,
}

/// O estado do som, que uma ação pode mudar.
#[derive(Clone, PartialEq)]
struct Som {
    estado: &'static str,
    aleatorio: bool,
    repetir: String,
    mudo: bool,
    exclusivo: bool,
    fila: usize,
}

thread_local! {
    static ULTIMA: RefCell<Vista> = RefCell::new(Vista::default());
}

impl Casca {
    /// O código de uma faixa do banco: o mesmo do arquivo e, se ela está no catálogo dos celulares, o de lá.
    pub fn cod_faixa(&self, id: i64) -> Valor {
        match (&self.colecao, self.por_id.get(&id)) {
            (Some(c), Some(&i)) => codigo::faixa(&c.faixas[i].caminho).into(),
            _ => id.into(),
        }
    }

    fn cod_album(&self, i: usize) -> Valor {
        self.colecao
            .as_ref()
            .and_then(|c| c.albuns.get(i))
            .map_or(Valor::Fixo("?"), |a| trilha::cod("album", &a.chave).into())
    }

    pub(crate) fn cod_atual(&self) -> Valor {
        self.atual
            .as_ref()
            .map_or(Valor::Fixo("nada"), |a| codigo::faixa(&a.caminho).into())
    }

    /// Em que a ação mexe: o código do item, a posição e o tamanho da lista.
    fn alvo_da(&self, a: &Acao, args: String) -> Vec<(&'static str, Valor)> {
        let da_fila = |i: usize| {
            let v = self.tocando.fila_itens.get(i);
            vec![
                (
                    "alvo",
                    v.map_or(Valor::Fixo("?"), |x| codigo::faixa(&x.caminho.to_string_lossy()).into()),
                ),
                ("pos", Valor::pos(i, self.tocando.fila_len)),
            ]
        };
        match a {
            Acao::TocarFaixa(id) | Acao::AbrirAlbumDaFaixa(id) => vec![("alvo", self.cod_faixa(*id))],
            Acao::TocarIds { ids, inicio, aleatorio } => vec![
                (
                    "alvo",
                    ids.get(*inicio).map_or(Valor::Fixo("?"), |i| self.cod_faixa(*i)),
                ),
                ("pos", Valor::pos(*inicio, ids.len())),
                ("aleatorio", (*aleatorio).into()),
            ],
            Acao::TocarEmSeguida(ids) | Acao::AdicionarAFila(ids) => vec![
                ("alvo", ids.first().map_or(Valor::Fixo("?"), |i| self.cod_faixa(*i))),
                ("quantas", ids.len().into()),
            ],
            Acao::AbrirAlbum(i) => vec![
                ("alvo", self.cod_album(*i)),
                ("de_quantos", self.colecao.as_ref().map(|c| c.albuns.len()).into()),
            ],
            Acao::TocarAlbum { album, aleatorio } => {
                vec![("alvo", self.cod_album(*album)), ("aleatorio", (*aleatorio).into())]
            }
            Acao::CompletarAlbuns(v) | Acao::VersaoMelhor(v) => vec![
                ("alvo", v.first().map_or(Valor::Fixo("?"), |i| self.cod_album(*i))),
                ("quantos", v.len().into()),
            ],
            Acao::IrNaFila(i) | Acao::RemoverDaFila(i) => da_fila(*i),
            Acao::MoverNaFila { de, para } => {
                let mut v = da_fila(*de);
                v.push(("para", (*para + 1).into()));
                v
            }
            Acao::MostrarNaPasta(c) | Acao::LetraDeNovo(c) | Acao::LetraMelhor(c) | Acao::LetraNoArquivo(c) => {
                vec![("alvo", codigo::faixa(c).into())]
            }
            Acao::Trecho { caminho, vizinhas } => vec![
                ("alvo", codigo::faixa(&caminho.to_string_lossy()).into()),
                ("vizinhas", vizinhas.len().into()),
            ],
            Acao::TocarPausar | Acao::Proxima | Acao::Anterior | Acao::Parar => vec![
                ("alvo", self.cod_atual()),
                ("em_s", (self.inst.posicao as i64).into()),
                (
                    "pos",
                    Valor::pos(self.tocando.fila_pos.unwrap_or(0), self.tocando.fila_len),
                ),
            ],
            Acao::BuscarPara(s) => vec![
                ("alvo", self.cod_atual()),
                ("em_s", (self.inst.posicao as i64).into()),
                ("para_s", (*s as i64).into()),
            ],
            Acao::Copiar(t) => vec![("tamanho", Valor::tamanho(t))],
            _ if args.is_empty() => Vec::new(),
            _ => vec![("dados", Valor::Limpo(args))],
        }
    }

    fn som(&self) -> Som {
        let i = &self.inst;
        Som {
            estado: match i.estado {
                core_audio::player::Estado::Tocando => "tocando",
                core_audio::player::Estado::Pausado => "pausado",
                _ => "parado",
            },
            aleatorio: i.aleatorio,
            repetir: trilha::acao(&i.repetir).0,
            mudo: i.mudo,
            exclusivo: i.exclusivo,
            fila: self.tocando.fila_len,
        }
    }

    fn vista(&self) -> Vista {
        Vista {
            tela: self.tela.chave(),
            detalhe: match self.detalhe {
                None => "",
                Some(Detalhe::Album(_)) => "album",
                Some(Detalhe::Artista(..)) => "artista",
                Some(Detalhe::Genero(_)) => "genero",
                Some(Detalhe::Faixa(_)) => "faixa",
            },
            dialogo: self
                .dialogos
                .dialogo
                .as_ref()
                .filter(|_| !self.dialogos.dialogo_fechando)
                .map_or("", |d| d.regra().0),
            menu: self.menu.is_some() || self.dialogos.suspenso.is_some(),
            paleta: self.paleta.aberta,
            capa_cheia: self.tocando.capa_cheia,
            mini: self.mini.janela.is_some(),
            aviso: self.aviso.is_some(),
            ..Vista::default()
        }
    }

    fn origem(&self) -> &'static str {
        if let Some(d) = DE.get() {
            return d;
        }
        if self.paleta.aberta {
            return "paleta";
        }
        let Some(e) = ENTRADA
            .get()
            .filter(|e| e.quando.elapsed() < Duration::from_millis(1500))
        else {
            // ninguém tocou em nada há pouco: foi o app (um relógio, a sessão restaurada)
            return "app";
        };
        if self.dialogos.dialogo.is_some() {
            return "dialogo";
        }
        if self.menu.is_some() || self.dialogos.suspenso.is_some() {
            return "menu";
        }
        e.como
    }

    /// Toda ação do app passa por aqui: quem fez, em quê, no que deu e em quanto tempo.
    pub fn executar(&mut self, a: &Acao, window: &mut Window, cx: &mut Context<Self>) {
        FEITAS.set(FEITAS.get() + 1);
        let (nome, args) = trilha::acao(a);
        let mut campos = vec![("tela", self.tela.chave().into()), ("de", self.origem().into())];
        campos.extend(self.alvo_da(a, args));
        let op = if trilha::op().is_some() {
            trilha::comecar_dentro(&nome, &campos)
        } else {
            trilha::comecar_acao(&nome, &campos)
        };
        #[cfg(feature = "bancada")]
        crate::bancada::anotar_acao(a);
        let (vista, som) = (self.vista(), self.som());
        {
            let _d = Dentro::de(Some(op));
            self.executar_ja(a, window, cx);
        }
        let mut mudou = diferenca(&vista, &self.vista());
        let agora = self.som();
        for (n, x, y) in [
            ("som", som.estado.to_owned(), agora.estado.to_owned()),
            ("aleatorio", som.aleatorio.to_string(), agora.aleatorio.to_string()),
            ("repetir", som.repetir.clone(), agora.repetir.clone()),
            ("mudo", som.mudo.to_string(), agora.mudo.to_string()),
            ("exclusivo", som.exclusivo.to_string(), agora.exclusivo.to_string()),
            ("fila", som.fila.to_string(), agora.fila.to_string()),
        ] {
            if x != y {
                mudou.push(format!("{n}:{x}>{y}"));
            }
        }
        // o que `observar` veria no próximo quadro já está dito aqui
        ULTIMA.with_borrow_mut(|u| {
            let v = self.vista();
            *u = Vista {
                foco: u.foco,
                largura: u.largura,
                altura: u.altura,
                escala: u.escala,
                ..v
            };
        });
        let mut c = Vec::new();
        if !mudou.is_empty() {
            c.push(("mudou", Valor::Limpo(mudou.join(","))));
        }
        trilha::terminar(op, "", &c);
    }

    /// A cada quadro: o que mudou na tela sem uma ação dizer (um diálogo que o app abriu, a janela, o foco).
    pub fn observar(&mut self, window: &Window) {
        let tam = window.viewport_size();
        let v = Vista {
            foco: window.is_window_active(),
            largura: f32::from(tam.width) as i32,
            altura: f32::from(tam.height) as i32,
            escala: (window.scale_factor() * 100.0) as i32,
            ..self.vista()
        };
        ULTIMA.with_borrow_mut(|u| {
            if *u == v {
                return;
            }
            let mudou = diferenca(u, &v);
            if !mudou.is_empty() {
                trilha::passo(
                    "tela.mudou",
                    &[("mudou", Valor::Limpo(mudou.join(","))), ("de", self.origem().into())],
                );
            }
            if u.foco != v.foco {
                trilha::evento("janela.foco", &[("tem", v.foco.into())]);
            }
            if (u.largura, u.altura, u.escala) != (v.largura, v.altura, v.escala) {
                trilha::continuo(
                    "janela.tamanho",
                    "",
                    &[
                        ("largura", v.largura.into()),
                        ("altura", v.altura.into()),
                        ("escala", v.escala.into()),
                    ],
                );
            }
            *u = v;
        });
    }

    /// Uma vez por segundo: a interface respondeu na hora? E o momento, que vai junto numa queda.
    pub fn pulso(&self, atraso: Duration) {
        engine::vigia::pulso();
        // muito mais que isso é o computador que dormiu (a vigia diz)
        if (300..60_000).contains(&atraso.as_millis()) {
            trilha::aviso("interface.atrasou", &[("ms", atraso.into())]);
        }
        let s = self.som();
        trilha::momento(&[
            ("tela", self.tela.chave().into()),
            ("detalhe", self.vista().detalhe.into()),
            ("dialogo", self.vista().dialogo.into()),
            ("som", s.estado.into()),
            ("tocando", self.cod_atual()),
            ("em_s", (self.inst.posicao as i64).into()),
            ("fila", s.fila.into()),
            ("faixas", self.contagens.faixas.into()),
            ("carregando", self.carregando.into()),
            (
                "aberto_min",
                (crate::render::segundos_desde_inicio() as i64 / 60).into(),
            ),
        ]);
    }

    /// O que o som contou.
    pub fn viu_audio(&self, e: &EventoAudio) {
        match e {
            EventoAudio::Posicao { .. } => {}
            EventoAudio::Faixa(None) => trilha::evento("audio.faixa", &[("alvo", "nada".into())]),
            EventoAudio::Faixa(Some(i)) => {
                trilha::evento(
                    "audio.faixa",
                    &[
                        ("alvo", codigo::faixa(&i.item.caminho.to_string_lossy()).into()),
                        (
                            "pos",
                            Valor::pos(self.tocando.fila_pos.unwrap_or(0), self.tocando.fila_len),
                        ),
                        ("taxa", i.taxa.into()),
                        ("bits", i.bits.into()),
                        ("canais", i.canais.into()),
                        // de dez em dez segundos: a duração exata diria a música
                        ("dura_s", i.duracao.map(|d| (d / 10.0).round() as i64 * 10).into()),
                    ],
                );
            }
            EventoAudio::Erro { caminho, mensagem } => trilha::aviso(
                "audio.erro",
                &[
                    (
                        "alvo",
                        caminho.as_ref().map(|c| codigo::faixa(&c.to_string_lossy())).into(),
                    ),
                    ("motivo", Valor::de_fora(mensagem)),
                ],
            ),
            outro => {
                let (nome, dados) = trilha::acao(outro);
                trilha::registrar(
                    Tipo::App,
                    "audio.evento",
                    &[("qual", Valor::Limpo(nome)), ("dados", Valor::Limpo(dados))],
                );
            }
        }
    }
}

/// A janela como foi vista no último quadro.
pub fn janela_agora() -> Vec<(String, String)> {
    ULTIMA.with_borrow(|v| {
        vec![(
            "janela".to_owned(),
            format!("{}x{} em {} %, em foco: {}", v.largura, v.altura, v.escala, v.foco),
        )]
    })
}

fn diferenca(a: &Vista, b: &Vista) -> Vec<String> {
    let nome = |t: &'static str| if t.is_empty() { "nada" } else { t };
    let sim = |v: bool| if v { "aberto" } else { "fechado" };
    [
        ("tela", nome(a.tela), nome(b.tela)),
        ("detalhe", nome(a.detalhe), nome(b.detalhe)),
        ("dialogo", nome(a.dialogo), nome(b.dialogo)),
        ("menu", sim(a.menu), sim(b.menu)),
        ("paleta", sim(a.paleta), sim(b.paleta)),
        ("capa_cheia", sim(a.capa_cheia), sim(b.capa_cheia)),
        ("mini", sim(a.mini), sim(b.mini)),
        ("aviso", sim(a.aviso), sim(b.aviso)),
    ]
    .into_iter()
    .filter(|(_, x, y)| x != y)
    .map(|(n, x, y)| format!("{n}:{x}>{y}"))
    .collect()
}
