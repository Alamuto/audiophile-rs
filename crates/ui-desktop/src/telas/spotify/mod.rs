//! "Trazer do Spotify" (AFAZERES §3): o estado da tela e as ações. Ler, comparar, aplicar e pedir são do motor
//! (`engine::spotify`); aqui nada muda na coleção antes do botão da prévia.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use gpui_kit::AppContext;
use gpui_kit::Entity;
use gpui_kit::Subscription;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::input::InputState;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use engine::spotify::{self, Andamento, Baixar, Conta, Decidido, Fila, ItemSpotify, LIMITES, Previa, Ritmo};
use gpui_kit::{Context, PathPromptOptions, ScrollHandle, Window};

use crate::app::{Acao, Casca, Tela};
use crate::dialogos::Dialogo;
use crate::sons::Som;
use crate::telas::slsk::plural;

/// De quanto em quanto tempo a tela olha a pasta Downloads (só enquanto está aberta).
const OLHAR: Duration = Duration::from_millis(1500);
/// A cada tantas olhadas, o andamento é relido.
const RELER_A_CADA: u32 = 4;
/// Quantas dúvidas aparecem de cada vez.
const A_CONFERIR: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoSpotify {
    /// Abre a tela (das Playlists).
    Abrir,
    /// Abre a tela no começo do YouTube; com um link, já lê a playlist.
    AbrirYouTube(Option<String>),
    /// Lê a playlist do link que está no campo.
    LerYouTube,
    Exportify,
    DadosDaConta,
    Escolher,
    Ler(PathBuf),
    /// Marca ou desmarca uma linha da prévia.
    Linha(String),
    Baixar(Baixar),
    Limite(usize),
    Cancelar,
    Aplicar,
    Pausar(bool),
    TentarDeNovo,
    /// A resposta a uma dúvida: a faixa certa, ou nenhuma (e aí, baixar ou não).
    Decidir {
        id: i64,
        caminho: Option<String>,
        baixar: bool,
    },
    /// Todas as dúvidas: com a primeira parecida (verdadeiro) ou nenhuma, baixar. Pergunta uma vez.
    DecidirTodas(bool),
    DecidirTodasJa(bool),
    /// A última resposta (ou o último lote) volta a ser dúvida.
    Desfazer,
    OutroArquivo,
    /// As configurações da Esteira, para ligar.
    ConfigEsteira,
}

/// Em que pé a tela está.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fase {
    Inicio,
    Lendo,
    Previa,
    Andamento,
}

/// O que a tela relê do banco.
pub struct Quadro {
    pub andamento: Andamento,
    pub conferir: Vec<ItemSpotify>,
    pub fila: Fila,
    pub ritmo: Ritmo,
}

pub struct SpotifyUi {
    /// o link da playlist do YouTube, na tela de trazer
    pub link_youtube: Entity<InputState>,
    pub _assinatura: Subscription,
    /// `None` até a primeira leitura.
    pub quadro: Option<Quadro>,
    pub sujo: bool,
    relendo: bool,
    /// Faixas cujas etiquetas já foram lidas, e o total.
    pub lendo: Option<Arc<(AtomicUsize, AtomicUsize)>>,
    pub previa: Option<Arc<Previa>>,
    pub trazer: HashSet<String>,
    pub baixar: Baixar,
    pub limite: usize,
    /// A conta do que está marcado na prévia.
    pub conta: Conta,
    pub aplicando: bool,
    /// Já trouxe antes e quer trazer outro arquivo.
    pub outro: bool,
    /// O começo é o do YouTube (o link de uma playlist), não o do Exportify.
    pub youtube: bool,
    pub erro: Option<String>,
    /// Os links do YouTube que esperam a vez, e quantos foram colados juntos.
    pub links: VecDeque<String>,
    pub links_total: usize,
    /// Respondendo a todas de uma vez.
    pub decidindo: bool,
    /// As respostas dadas, da mais velha para a mais nova.
    respostas: Vec<Decidido>,
    /// Muda quando a leitura é cancelada: o resultado dela não vale mais.
    leitura: u64,
    vigiando: bool,
    vistos: HashMap<PathBuf, (u64, bool)>,
    /// Só interessam arquivos gravados depois disto.
    desde: SystemTime,
    pub rolagem: ScrollHandle,
}

impl SpotifyUi {
    pub fn novo(window: &mut Window, cx: &mut Context<Casca>) -> Self {
        let link_youtube =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://music.youtube.com/playlist?list=…"));
        let assinatura_youtube = cx.escuta_texto(
            "link_de_playlist",
            &link_youtube,
            window,
            |this: &mut Casca, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.executar(
                        &crate::app::Acao::Spotify(crate::telas::spotify::AcaoSpotify::LerYouTube),
                        window,
                        cx,
                    );
                }
            },
        );
        Self {
            link_youtube,
            _assinatura: assinatura_youtube,
            quadro: None,
            sujo: true,
            relendo: false,
            lendo: None,
            previa: None,
            trazer: HashSet::new(),
            baixar: Baixar::Tudo,
            limite: LIMITES[1],
            conta: Conta::default(),
            aplicando: false,
            outro: false,
            youtube: false,
            erro: None,
            links: VecDeque::new(),
            links_total: 0,
            decidindo: false,
            respostas: Vec::new(),
            leitura: 0,
            vigiando: false,
            vistos: HashMap::new(),
            // quem exportou há pouco e só depois abriu a tela
            desde: SystemTime::now() - Duration::from_secs(3600),
            rolagem: ScrollHandle::new(),
        }
    }
}

impl SpotifyUi {
    /// Alguma coisa já foi trazida.
    pub fn trouxe(&self) -> bool {
        self.quadro.as_ref().is_some_and(|q| q.andamento.total > 0)
    }

    pub fn fase(&self) -> Fase {
        if self.lendo.is_some() {
            Fase::Lendo
        } else if self.previa.is_some() {
            Fase::Previa
        } else if self.trouxe() && !self.outro {
            Fase::Andamento
        } else {
            Fase::Inicio
        }
    }

    fn contar(&mut self) {
        if let Some(p) = &self.previa {
            self.conta = p.conta(&self.trazer, self.baixar);
        }
    }
}

/// Os erros do motor que esta tela mostra traduzidos.
const _: [&str; 4] = [
    tr_chave!("Este link não é de uma playlist do YouTube ou do YouTube Music."),
    tr_chave!("Não consegui ler esta playlist. Ela precisa ser pública ou não listada."),
    tr_chave!("Não reconheci este arquivo. Serve o .zip ou um .csv do Exportify, ou o .zip que o Spotify manda."),
    tr_chave!("o arquivo é grande demais"),
];

/// Os dois botões do Exportify ("Get Started" e "Export All") como aparecem no idioma da pessoa; o site só tem
/// estes, e nos outros fica em inglês.
pub fn botoes_do_exportify(idioma: &str) -> (&'static str, &'static str) {
    match idioma {
        "zh-TW" | "zh-Hant" => ("開始使用", "全部匯出"),
        _ => match idioma.split('-').next().unwrap_or("") {
            "zh" => ("开始使用", "全部导出"),
            "ar" => ("ابدأ الآن", "تصدير الكل"),
            "de" => ("Loslegen", "Alles exportieren"),
            "el" => ("Ξεκινήστε", "Εξαγωγή όλων"),
            "es" => ("Comenzar", "Exportar todo"),
            "fr" => ("Commencer", "Tout exporter"),
            "it" => ("Inizia", "Esporta tutto"),
            "ja" => ("開始する", "すべてエクスポート"),
            "nl" => ("Beginnen", "Alles exporteren"),
            "pt" => ("Começar", "Exportar tudo"),
            "sv" => ("Kom igång", "Exportera allt"),
            "tr" => ("Başlayın", "Tümünü Dışa Aktar"),
            _ => ("Get Started", "Export All"),
        },
    }
}

/// Os links num texto colado, na ordem e sem repetir. O campo tira as quebras de linha, então dois links
/// podem vir grudados.
fn links_colados(texto: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let separado = texto.replace("https://", " https://").replace("http://", " http://");
    for l in separado
        .split([' ', '\n', '\r', '\t', ',', ';'])
        .filter(|l| l.starts_with("http"))
    {
        if !v.iter().any(|x| x == l) {
            v.push(l.to_owned());
        }
    }
    v
}

impl Casca {
    /// Ctrl Z na tela: a última resposta volta a ser dúvida.
    pub fn spotify_tecla(&mut self, tecla: &str, ctrl: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let da = self.tela == Tela::Spotify && ctrl && tecla == "z" && !self.spotify.respostas.is_empty();
        if da {
            self.executar(&Acao::Spotify(AcaoSpotify::Desfazer), window, cx);
        }
        da
    }

    /// Relê o andamento se algo mudou. Chamado ao desenhar (o Início também precisa saber).
    pub fn spotify_reler(&mut self, cx: &mut Context<Self>) {
        if !self.spotify.sujo || self.spotify.relendo {
            return;
        }
        self.spotify.sujo = false;
        self.spotify.relendo = true;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let q = cx
                .background_executor()
                .rodar(async move {
                    let andamento = motor.spotify_andamento().ok()?;
                    Some(Quadro {
                        conferir: motor.spotify_a_conferir(A_CONFERIR).ok()?,
                        fila: motor.spotify_fila(),
                        ritmo: motor.spotify_ritmo(&andamento),
                        andamento,
                    })
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.spotify.relendo = false;
                if q.is_some() {
                    me.spotify.quadro = q;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Enquanto a tela está aberta: olha a pasta Downloads à espera do arquivo, ou relê o andamento.
    pub fn spotify_ao_mostrar(&mut self, cx: &mut Context<Self>) {
        self.spotify_reler(cx);
        if self.spotify.vigiando {
            return;
        }
        self.spotify.vigiando = true;
        cx.tarefa(async move |this, cx| {
            let mut volta = 0u32;
            loop {
                cx.background_executor().timer(OLHAR).await;
                volta = volta.wrapping_add(1);
                let olhar = this.update(cx, |me, cx| {
                    if me.tela != Tela::Spotify {
                        me.spotify.vigiando = false;
                        return None;
                    }
                    if me.spotify.fase() == Fase::Andamento && volta.is_multiple_of(RELER_A_CADA) {
                        me.spotify.sujo = true;
                        cx.notify();
                    }
                    let esperando = me.spotify.fase() == Fase::Inicio && me.spotify.quadro.is_some();
                    Some(esperando.then(|| (me.spotify.desde, std::mem::take(&mut me.spotify.vistos))))
                });
                let (desde, mut vistos) = match olhar {
                    Ok(Some(Some(x))) => x,
                    Ok(Some(None)) => continue,
                    _ => return,
                };
                let (vistos, achado) = cx
                    .background_executor()
                    .rodar(async move {
                        let a = spotify::pasta_downloads().and_then(|p| spotify::procurar_em(&p, desde, &mut vistos));
                        (vistos, a)
                    })
                    .await;
                let _ = this.update(cx, |me, cx| {
                    me.spotify.vistos = vistos;
                    if let Some(a) = achado
                        && me.tela == Tela::Spotify
                        && me.spotify.fase() == Fase::Inicio
                    {
                        me.tocar_som(Som::Chegou);
                        me.spotify_ler(&a, cx);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// Lê o arquivo e monta a prévia. Não muda nada.
    pub fn spotify_ler(&mut self, arquivo: &Path, cx: &mut Context<Self>) {
        let arquivo = arquivo.to_owned();
        self.spotify.youtube = false;
        self.previa_com(cx, move |motor, andar| motor.spotify_previa(&arquivo, andar));
    }

    /// Lê um link ou vários colados juntos: cada playlist tem a sua prévia, uma depois da outra.
    pub fn youtube_ler_varios(&mut self, texto: &str, cx: &mut Context<Self>) {
        let mut v = links_colados(texto);
        if v.is_empty() {
            v.push(texto.trim().to_owned());
        }
        self.spotify.links_total = v.len();
        self.spotify.links = v.into();
        self.youtube_proximo(cx);
    }

    fn youtube_proximo(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(l) = self.spotify.links.pop_front() else {
            return false;
        };
        self.youtube_ler(&l, cx);
        true
    }

    /// Lê a playlist do YouTube (pelos plugins de links ou pela página pública) e monta a prévia. Não muda nada.
    pub fn youtube_ler(&mut self, link: &str, cx: &mut Context<Self>) {
        let link = link.trim().to_owned();
        self.spotify.youtube = true;
        if !core_meta::youtube::e_playlist(&link) {
            self.spotify.erro = Some(tr!("Este link não é de uma playlist do YouTube ou do YouTube Music.").to_owned());
            self.tocar_som(Som::Erro);
            return;
        }
        self.previa_com(cx, move |motor, andar| motor.youtube_previa(&link, andar));
    }

    fn previa_com(
        &mut self,
        cx: &mut Context<Self>,
        fazer: impl FnOnce(&engine::Motor, &dyn Fn(usize, usize)) -> engine::Res<Previa> + Send + 'static,
    ) {
        if self.spotify.lendo.is_some() || self.spotify.aplicando {
            return;
        }
        let passos = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        self.spotify.lendo = Some(passos.clone());
        self.spotify.erro = None;
        self.spotify.leitura += 1;
        let leitura = self.spotify.leitura;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    fazer(&motor, &|feitos, total| {
                        passos.0.store(feitos, Ordering::Relaxed);
                        passos.1.store(total, Ordering::Relaxed);
                    })
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                if me.spotify.leitura != leitura {
                    return;
                }
                me.spotify.lendo = None;
                match r {
                    Ok(p) => {
                        me.spotify.trazer = p.marcadas();
                        me.spotify.previa = Some(Arc::new(p));
                        me.spotify.limite = me.motor.spotify_fila().limite;
                        me.spotify.contar();
                    }
                    // um link ruim no meio de vários não segura os outros
                    Err(e) if !me.spotify.links.is_empty() => {
                        me.avisar(i18n::traduzir(&e.to_string()), true);
                        me.youtube_proximo(cx);
                    }
                    Err(e) => {
                        me.spotify.erro = Some(i18n::traduzir(&e.to_string()));
                        me.tocar_som(Som::Erro);
                    }
                }
                me.spotify_nova_fase();
                cx.notify();
            });
        })
        .detach();
    }

    /// Volta ao topo e recomeça a animação de entrada.
    fn spotify_nova_fase(&mut self) {
        self.spotify.rolagem = ScrollHandle::new();
        self.mola("spotify_fase", || crate::mola::Mola::de("smooth", 0.0))
            .saltar_para(0.0);
        self.alvo("spotify_fase", "smooth", 1.0);
    }

    fn spotify_aplicar(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.spotify.previa.clone() else { return };
        if self.spotify.aplicando || self.spotify.trazer.is_empty() {
            return;
        }
        self.spotify.aplicando = true;
        let (motor, trazer) = (self.motor.clone(), self.spotify.trazer.clone());
        let (baixar, limite) = (self.spotify.baixar, self.spotify.limite);
        let youtube = p.fonte == spotify::Fonte::YouTube;
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move {
                    motor.spotify_mudar_fila(Fila { pausada: false, limite })?;
                    motor.spotify_aplicar(&p, &trazer, baixar)
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.spotify.aplicando = false;
                // o histórico de lá entra nas estatísticas
                me.estatisticas_mudaram();
                match r {
                    Ok(_) => {
                        me.spotify.previa = None;
                        me.spotify.outro = false;
                        me.spotify.sujo = true;
                        me.spotify.desde = SystemTime::now();
                        me.spotify_nova_fase();
                        me.tocar_som(Som::Chegou);
                        me.avisar(tr!("Pronto: o que você marcou já está aqui."), false);
                        me.spotify_abrir_pasta(youtube);
                        me.carregar_colecao(cx);
                        me.youtube_proximo(cx);
                    }
                    Err(e) if youtube => me.avisar(trf!("Não consegui trazer do YouTube: {e}", e = e), true),
                    Err(e) => me.avisar(trf!("Não consegui trazer do Spotify: {e}", e = e), true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Para as capturas (`--abrir spotify_andamento:ARQUIVO`): lê e aplica sem perguntar.
    #[cfg(feature = "bancada")]
    pub fn spotify_demo(&mut self, arquivo: &Path, cx: &mut Context<Self>) {
        let r = self
            .motor
            .spotify_previa(arquivo, |_, _| {})
            .and_then(|p| self.motor.spotify_aplicar(&p, &p.marcadas(), Baixar::Tudo));
        if let Err(e) = r {
            self.avisar(e.to_string(), true);
        }
        self.spotify.sujo = true;
        self.spotify_abrir_pasta(false);
        self.carregar_colecao(cx);
    }

    /// Para as capturas (`--abrir youtube_andamento:PAGINA`): a página salva da playlist, lida e aplicada sem
    /// perguntar e sem rede.
    #[cfg(feature = "bancada")]
    pub fn youtube_demo(&mut self, html: &str, cx: &mut Context<Self>) {
        let r = self
            .motor
            .youtube_previa_html(html, "demo")
            .and_then(|p| self.motor.spotify_aplicar(&p, &p.marcadas(), Baixar::Tudo));
        if let Err(e) = r {
            self.avisar(e.to_string(), true);
        }
        self.spotify.youtube = true;
        self.spotify.sujo = true;
        self.spotify_abrir_pasta(true);
        self.carregar_colecao(cx);
    }

    /// Para as capturas (`--abrir youtube:PAGINA`): a prévia de uma página salva, sem rede.
    #[cfg(feature = "bancada")]
    pub fn youtube_previa_demo(&mut self, html: String, cx: &mut Context<Self>) {
        self.spotify.youtube = true;
        self.spotify.outro = true;
        self.previa_com(cx, move |motor, _| motor.youtube_previa_html(&html, "demo"));
    }

    /// As playlists trazidas ficam numa pasta: ela já aparece aberta, com a primeira escolhida.
    fn spotify_abrir_pasta(&mut self, youtube: bool) {
        self.recarregar_listas();
        let nome = if youtube {
            spotify::PASTA_YOUTUBE
        } else {
            spotify::PASTA
        };
        let id = self.listas.pastas.iter().find(|p| p.nome == nome).map(|p| p.id);
        if id.is_some_and(|id| self.listas.abertas.insert(id)) {
            self.recarregar_listas();
        }
    }

    /// Algo do Spotify mudou no motor: o andamento relê e, se as listas ou as "Amei" mudaram, a coleção também.
    pub fn spotify_mudou(&mut self, colecao: bool, cx: &mut Context<Self>) {
        self.spotify.sujo = true;
        if colecao {
            self.carregar_colecao(cx);
        } else if self.tela == Tela::Playlists {
            self.recalcular_itens();
        }
        cx.notify();
    }

    pub fn executar_spotify(&mut self, a: &AcaoSpotify, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoSpotify::Abrir => {
                if self.guia.boas_vindas.is_some() && !self.guia.boas_vindas_fechando {
                    self.passo_boas_vindas(None);
                }
                self.spotify.youtube = false;
                self.ir_pela_aba(Tela::Spotify, window, cx);
            }
            AcaoSpotify::AbrirYouTube(link) => {
                self.spotify.youtube = true;
                self.spotify.outro = true;
                self.spotify.erro = None;
                self.spotify_nova_fase();
                if let Some(l) = link {
                    self.spotify
                        .link_youtube
                        .update(cx, |c, cx| c.set_value(l.clone(), window, cx));
                }
                self.ir_pela_aba(Tela::Spotify, window, cx);
                if let Some(l) = link {
                    self.youtube_ler_varios(l, cx);
                }
            }
            AcaoSpotify::LerYouTube => {
                let l = self.spotify.link_youtube.read(cx).value().to_string();
                self.youtube_ler_varios(&l, cx);
            }
            AcaoSpotify::Exportify => cx.open_url(spotify::EXPORTIFY),
            AcaoSpotify::DadosDaConta => cx.open_url(spotify::DADOS_DA_CONTA),
            AcaoSpotify::Escolher => {
                if std::mem::replace(&mut self.escolhendo, true) {
                    return;
                }
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(tr!("Abrir").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let r = rx.await;
                    let _ = this.update(cx, |me, cx| {
                        me.escolhendo = false;
                        if let Ok(Ok(Some(v))) = r
                            && let Some(a) = v.first()
                        {
                            me.spotify_ler(a, cx);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoSpotify::Ler(p) => self.spotify_ler(p, cx),
            AcaoSpotify::Linha(chave) => {
                if !self.spotify.trazer.remove(chave) {
                    self.spotify.trazer.insert(chave.clone());
                }
                self.spotify.contar();
            }
            AcaoSpotify::Baixar(b) => {
                self.spotify.baixar = *b;
                self.spotify.contar();
            }
            AcaoSpotify::Limite(n) => {
                self.spotify.limite = *n;
                if self.spotify.fase() == Fase::Andamento {
                    self.mudar_fila(|f| f.limite = *n);
                }
            }
            AcaoSpotify::Cancelar => {
                self.spotify.leitura += 1;
                self.spotify.lendo = None;
                self.spotify.links.clear();
                self.spotify.previa = None;
                self.spotify.outro = false;
                self.spotify.desde = SystemTime::now();
                self.spotify_nova_fase();
            }
            AcaoSpotify::Aplicar => self.spotify_aplicar(cx),
            AcaoSpotify::Pausar(p) => self.mudar_fila(|f| f.pausada = *p),
            AcaoSpotify::TentarDeNovo => {
                if let Err(e) = self.motor.spotify_tentar_de_novo() {
                    self.avisar(e.to_string(), true);
                }
            }
            AcaoSpotify::Decidir { id, caminho, baixar } => {
                let r = self.motor.spotify_decidir(*id, caminho.as_deref(), *baixar);
                match r {
                    Ok(d) => {
                        self.spotify.respostas.push(d);
                        let mut nome = String::new();
                        if let Some(q) = self.spotify.quadro.as_mut() {
                            nome = q
                                .conferir
                                .iter()
                                .find(|i| i.id == *id)
                                .map_or(nome, |i| i.titulo.clone());
                            q.conferir.retain(|i| i.id != *id);
                            q.andamento.conferir = q.andamento.conferir.saturating_sub(1);
                        }
                        // uma curtida confirmada vira "Amei": o evento do motor já faz a coleção reler
                        let texto = match (caminho, baixar) {
                            (Some(_), _) => trf!("“{nome}”: ficou com a da sua coleção", nome = nome),
                            (None, true) => trf!("“{nome}” vai para a fila de baixar", nome = nome),
                            (None, false) => trf!("“{nome}” ficou de fora", nome = nome),
                        };
                        self.avisar_com_desfazer(texto, Acao::Spotify(AcaoSpotify::Desfazer));
                    }
                    Err(e) => self.avisar(e.to_string(), true),
                }
            }
            AcaoSpotify::DecidirTodas(sugeridas) => {
                let n = self.spotify.quadro.as_ref().map_or(0, |q| q.andamento.conferir);
                if n == 0 || self.spotify.decidindo {
                    return;
                }
                let n = plural(n, tr!("música"), tr!("músicas"));
                let (icone, titulo, texto, botao) = if *sugeridas {
                    (
                        "check",
                        trf!("Ficar com a sugerida em {a0}?", a0 = n),
                        tr!("Cada dúvida fica com a primeira parecida da sua coleção. Dá para desfazer depois."),
                        tr!("Ficar com as sugeridas"),
                    )
                } else {
                    (
                        "download",
                        trf!("Baixar {n}?", n = n),
                        tr!("Nenhuma das parecidas serve, e todas entram na fila de baixar. Dá para desfazer depois."),
                        tr!("Baixar todas"),
                    )
                };
                self.abrir_dialogo_simples(Dialogo::Fazer {
                    icone,
                    titulo,
                    texto: texto.into(),
                    botao: botao.into(),
                    acao: Box::new(Acao::Spotify(AcaoSpotify::DecidirTodasJa(*sugeridas))),
                });
            }
            AcaoSpotify::DecidirTodasJa(sugeridas) => {
                if std::mem::replace(&mut self.spotify.decidindo, true) {
                    return;
                }
                let (motor, sugeridas) = (self.motor.clone(), *sugeridas);
                cx.tarefa(async move |this, cx| {
                    let r = cx
                        .background_executor()
                        .rodar(async move { motor.spotify_decidir_todas(sugeridas) })
                        .await;
                    let _ = this.update(cx, |me, cx| {
                        me.spotify.decidindo = false;
                        me.spotify.sujo = true;
                        match r {
                            Ok(d) => {
                                let n = d.quantas();
                                me.spotify.respostas.push(d);
                                me.avisar_com_desfazer(
                                    trf!(
                                        "{a0} resolvidas de uma vez",
                                        a0 = plural(n, tr!("dúvida"), tr!("dúvidas"))
                                    ),
                                    Acao::Spotify(AcaoSpotify::Desfazer),
                                );
                            }
                            Err(e) => me.avisar(e.to_string(), true),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoSpotify::Desfazer => {
                let Some(d) = self.spotify.respostas.pop() else { return };
                match self.motor.spotify_desdecidir(&d) {
                    Ok(()) => self.avisar(tr!("De volta às dúvidas"), false),
                    Err(e) => {
                        self.spotify.respostas.push(d);
                        self.avisar(trf!("Não deu para desfazer: {e}", e = e), true);
                    }
                }
                self.spotify.sujo = true;
            }
            AcaoSpotify::ConfigEsteira => {
                use crate::telas::config::{AcaoConfig, Secao};
                self.ir_pela_aba(Tela::Config, window, cx);
                self.executar(&Acao::Config(AcaoConfig::Secao(Secao::Esteira)), window, cx);
            }
            AcaoSpotify::OutroArquivo => {
                self.spotify.outro = true;
                self.spotify.youtube = false;
                self.spotify.erro = None;
                self.spotify.desde = SystemTime::now();
                self.spotify_nova_fase();
            }
        }
        cx.notify();
    }

    fn mudar_fila(&mut self, muda: impl FnOnce(&mut Fila)) {
        let mut f = self.motor.spotify_fila();
        muda(&mut f);
        // o botão responde na hora; o resto vem na releitura
        if let Some(q) = self.spotify.quadro.as_mut() {
            q.fila = f;
        }
        if let Err(e) = self.motor.spotify_mudar_fila(f) {
            self.avisar(e.to_string(), true);
        }
        self.spotify.sujo = true;
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn varios_links_colados_viram_uma_fila() {
        let (a, b) = (
            "https://www.youtube.com/playlist?list=A",
            "https://music.youtube.com/playlist?list=B",
        );
        for t in [format!("{a}\n{b}"), format!("{a}{b}"), format!(" {a}, {b} {a}")] {
            assert_eq!(super::links_colados(&t), [a, b], "{t}");
        }
        assert!(super::links_colados("minha playlist").is_empty());
    }
}
