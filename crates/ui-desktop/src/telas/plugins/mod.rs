//! Os plugins nas Configurações: instalar, ligar, escolher as opções e as regras.

pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine::plugins::regras::Regra;
use engine::plugins::servico::Saude;
use engine::plugins::{Efeito, Estado, Ficha, FichaNavegador, Plugin, Situacao, Tipo};
use gpui_kit::{Context, PathPromptOptions, Window};
use i18n::{tr, trf};

use crate::app::{Acao, Casca};
use crate::dialogos::{Dialogo, ItemSuspenso};
use crate::sons::Som;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoPlugins {
    Escolher,
    /// Um pacote escolhido ou solto: lê a ficha e pergunta.
    #[cfg(feature = "bancada")]
    Abrir(PathBuf),
    Instalar(PathBuf),
    /// Vários de uma vez: uma pergunta só, com a lista.
    AbrirVarios(Vec<PathBuf>),
    InstalarVarios(Vec<PathBuf>),
    Ligar(String, bool),
    /// O menu de uma opção (plugin, posição da opção).
    Opcao(String, usize),
    Escolha(String, String, String),
    Remover(String),
    /// Põe de volta o último removido (id, nome).
    Devolver(String, String),
    Regras,
    /// O arquivo do que o app não pode usar.
    Bloqueio,
    NavegadorEscolher,
    /// Um pacote de navegador escolhido: lê a ficha e pergunta.
    #[cfg(feature = "bancada")]
    NavegadorAbrir(PathBuf),
    NavegadorInstalar(PathBuf),
    NavegadorRemover,
    NavegadorRemoverJa,
    /// O menu dos programas do pacote, quando a ficha foi gerada pelo app.
    NavegadorProgramas,
    NavegadorPrograma(String),
    /// Os campos de compatibilidade da ficha do navegador, num diálogo.
    NavegadorFicha,
    /// Abre o `browser.json` instalado num editor.
    NavegadorFichaArquivo,
    /// Os plugins de baixar antes do Soulseek.
    Primeiro(bool),
    Juntos(usize),
    /// KB/s; 0: sem limite.
    Limite(u64),
    /// Pergunta ao plugin se o serviço funciona agora.
    Conferir(String),
    ConferirTodos,
    /// Abre o site do plugin.
    Site(String),
}

/// O que a tela mostra, lido do disco de tempos em tempos (as regras mudam num editor à parte).
#[derive(Debug, Clone)]
pub struct Quadro {
    pub plugins: Vec<Plugin>,
    pub estado: Estado,
    pub regras: Vec<Regra>,
    pub erro_regras: Option<String>,
    pub navegador: Situacao,
    pub erro_bloqueio: Option<String>,
    /// id → programa exigido que falta
    pub faltas: std::collections::HashMap<String, String>,
    lido: Instant,
}

impl Quadro {
    pub fn escolha(&self, id: &str, opcao: &str) -> Option<&str> {
        self.estado.opcoes.get(id)?.get(opcao).map(String::as_str)
    }
}

#[derive(Default)]
pub struct PluginsUi {
    pub quadro: Option<std::rc::Rc<Quadro>>,
    /// Lendo ou instalando um pacote.
    pub trabalhando: bool,
    /// Pacotes soltos enquanto outro era lido: abrem juntos quando ele terminar.
    fila: Vec<PathBuf>,
    /// id → o que o serviço respondeu (verdadeiro: funciona)
    pub saude: std::collections::HashMap<String, (bool, String)>,
    pub conferindo: std::collections::HashSet<String>,
}

/// O plugin declara como saber se o serviço está no ar.
pub fn pode_conferir(p: &Plugin) -> bool {
    p.decisao.efeito != Efeito::Recusar && (!p.ficha.status.is_empty() || p.ficha.endereco_status.is_some())
}

/// O endereço do site do plugin, se a descrição traz um.
pub fn site_de(descricao: &str) -> Option<String> {
    descricao
        .split_whitespace()
        .map(|p| p.trim_matches(|c: char| matches!(c, '(' | ')' | '<' | '>' | ',' | ';')))
        .find(|p| p.starts_with("https://") && p.len() > "https://".len())
        .map(str::to_owned)
}

fn frase_da_saude(s: Saude) -> (bool, String) {
    match s {
        Saude::Funciona => (true, tr!("Funcionando agora").to_owned()),
        Saude::Servicos(v) if v.is_empty() => (false, tr!("Nenhum serviço funcionando agora").to_owned()),
        Saude::Servicos(v) => (true, trf!("Funcionando agora: {s}", s = v.join(", "))),
        Saude::Fora(m) => (false, trf!("Fora do ar agora: {m}", m = m)),
    }
}

pub fn nome_do_tipo(t: Tipo) -> &'static str {
    match t {
        Tipo::Baixar => tr!("Baixar"),
        Tipo::Links => tr!("Links"),
        Tipo::Letras => tr!("Letras"),
        Tipo::Dados => tr!("Dados das músicas"),
    }
}

pub fn icone_do_tipo(t: Tipo) -> &'static str {
    match t {
        Tipo::Baixar => "download",
        Tipo::Links => "link",
        Tipo::Letras => "text-quote",
        Tipo::Dados => "tags",
    }
}

fn pergunta_do_navegador(f: &FichaNavegador) -> String {
    let gerada = f.gerada.then(|| {
        trf!(
            "O pacote não trazia a ficha (browser.json), então o app montou uma. Programa escolhido: {p}. Depois de instalar, você pode trocar o programa e editar a ficha nesta tela.",
            p = f.programa().unwrap_or_default()
        )
    });
    [trf!(
        "Versão {v}. Os plugins que precisam de um navegador passam a abrir este.",
        v = f.versao
    )]
    .into_iter()
    .chain(gerada)
    .chain([
        tr!("É um programa e roda no seu computador com as suas permissões: use só se você confia em quem fez.")
            .to_owned(),
    ])
    .collect::<Vec<_>>()
    .join("\n\n")
}

fn pergunta(f: &Ficha, aviso: Option<String>) -> String {
    let faz = match f.tipo {
        Tipo::Baixar => tr!("Ele baixa músicas dos sites que declara."),
        Tipo::Links => tr!("Ele diz em que outros lugares está a música de um link."),
        Tipo::Letras => tr!("Ele procura letras."),
        Tipo::Dados => tr!("Ele procura dados das músicas."),
    };
    let mut t = format!(
        "{faz} {}",
        tr!(
            "É um programa feito por outra pessoa e roda no seu computador com as suas permissões: instale só se \
             você confia em quem fez."
        )
    );
    if !f.sites.is_empty() {
        let mut s = f.sites.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
        if f.sites.len() > 4 {
            s.push('…');
        }
        t.push_str("\n\n");
        t.push_str(&trf!("Sites que ele declara: {s}", s = s));
    }
    if !f.requer.is_empty() {
        t.push_str("\n\n");
        t.push_str(&trf!(
            "Precisa destes programas instalados: {p}",
            p = f.requer.join(", ")
        ));
    }
    let novidades = f.novidades.trim();
    if !novidades.is_empty() {
        let mut n: String = novidades.chars().take(600).collect();
        if n.len() < novidades.len() {
            n.push('…');
        }
        t.push_str("\n\n");
        t.push_str(&trf!("Novidades: {n}", n = n));
    }
    if f.navegador {
        t.push_str("\n\n");
        t.push_str(tr!(
            "Ele precisa do navegador dos plugins, que você escolhe nesta mesma tela."
        ));
    }
    if let Some(a) = aviso {
        t.push_str("\n\n");
        t.push_str(&a);
    }
    t
}

/// A pergunta de vários de uma vez: os nomes por tipo, os avisos das regras e os que ficam de fora.
fn pergunta_de_varios(nomes: &[(Tipo, String)], avisos: &[String], fora: &[String]) -> String {
    let mut t = tr!(
        "São programas feitos por outras pessoas e rodam no seu computador com as suas permissões: instale só se \
         você confia em quem fez cada um."
    )
    .to_owned();
    let mut linhas = Vec::new();
    for tipo in [Tipo::Baixar, Tipo::Letras, Tipo::Dados, Tipo::Links] {
        let v: Vec<&str> = nomes.iter().filter(|x| x.0 == tipo).map(|x| x.1.as_str()).collect();
        if !v.is_empty() {
            linhas.push(format!("{}: {}", nome_do_tipo(tipo), v.join(", ")));
        }
    }
    linhas.extend(avisos.iter().cloned());
    if !linhas.is_empty() {
        t.push_str("\n\n");
        t.push_str(&linhas.join("\n"));
    }
    if !fora.is_empty() {
        t.push_str("\n\n");
        t.push_str(&trf!("Ficam de fora: {s}", s = fora.join("; ")));
    }
    t
}

impl Casca {
    pub fn plugins_quadro(&mut self) -> std::rc::Rc<Quadro> {
        if let Some(q) = self
            .plugins
            .quadro
            .as_ref()
            .filter(|q| q.lido.elapsed() < Duration::from_secs(2))
        {
            return q.clone();
        }
        let casa = self.motor.plugins();
        let (regras, erro_regras) = casa.regras();
        let q = std::rc::Rc::new(Quadro {
            plugins: casa.listar(),
            estado: casa.estado(),
            regras: regras.todas().to_vec(),
            erro_regras,
            navegador: casa.navegador(),
            erro_bloqueio: casa.bloqueios().erro,
            faltas: casa
                .listar()
                .iter()
                .filter_map(|p| Some((p.ficha.id.clone(), casa.falta_programa(&p.ficha)?)))
                .collect(),
            lido: Instant::now(),
        });
        self.plugins.quadro = Some(q.clone());
        q
    }

    pub fn executar_plugins(&mut self, a: &AcaoPlugins, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoPlugins::Escolher => {
                if std::mem::replace(&mut self.escolhendo, true) {
                    return;
                }
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: true,
                    prompt: Some(tr!("Abrir").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let r = rx.await;
                    let _ = this.update(cx, |me, cx| {
                        me.escolhendo = false;
                        if let Ok(Ok(Some(v))) = r {
                            me.plugins_abrir(v, cx);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            #[cfg(feature = "bancada")]
            AcaoPlugins::Abrir(p) => self.plugins_abrir(vec![p.clone()], cx),
            AcaoPlugins::Instalar(p) => self.plugin_instalar(p, cx),
            AcaoPlugins::AbrirVarios(v) => self.plugins_abrir(v.clone(), cx),
            AcaoPlugins::InstalarVarios(v) => self.plugins_instalar(v.clone(), cx),
            AcaoPlugins::Ligar(id, sim) => {
                let r = self.motor.plugins().ligar(id, *sim);
                self.plugin_gravou(r);
            }
            AcaoPlugins::Opcao(id, i) => {
                let q = self.plugins_quadro();
                let achado = q.plugins.iter().find(|p| &p.ficha.id == id);
                let Some(o) = achado.and_then(|p| p.ficha.opcoes.get(*i)) else {
                    return;
                };
                let atual = q.escolha(id, &o.chave).unwrap_or(&o.padrao).to_owned();
                let itens = o
                    .escolhas
                    .iter()
                    .map(|e| {
                        let rotulo = if e.rotulo.is_empty() { &e.valor } else { &e.rotulo };
                        let acao = AcaoPlugins::Escolha(id.clone(), o.chave.clone(), e.valor.clone());
                        ItemSuspenso::novo("sliders-horizontal", rotulo.clone(), Acao::Plugins(acao))
                            .marcado(e.valor == atual)
                    })
                    .collect();
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x, y, 260.0);
            }
            AcaoPlugins::Escolha(id, k, valor) => {
                let r = self.motor.plugins().escolher(id, k, valor);
                self.plugin_gravou(r);
            }
            AcaoPlugins::Primeiro(sim) => {
                let r = self.motor.plugins().preferir(*sim);
                self.plugin_gravou(r);
            }
            AcaoPlugins::Juntos(n) => {
                let r = self.motor.plugins().juntos(*n);
                self.plugin_gravou(r);
            }
            AcaoPlugins::Limite(n) => {
                let r = self.motor.plugins().limitar(*n);
                self.plugin_gravou(r);
            }
            AcaoPlugins::Site(u) => crate::telas::config::abrir_no_sistema(std::path::Path::new(u)),
            AcaoPlugins::ConferirTodos => {
                let q = self.plugins_quadro();
                for p in q.plugins.iter().filter(|p| pode_conferir(p)) {
                    self.executar(
                        &crate::app::Acao::Plugins(AcaoPlugins::Conferir(p.ficha.id.clone())),
                        window,
                        cx,
                    );
                }
            }
            AcaoPlugins::Conferir(id) => {
                let q = self.plugins_quadro();
                let Some(p) = q.plugins.iter().find(|p| &p.ficha.id == id).cloned() else {
                    return;
                };
                if !self.plugins.conferindo.insert(id.clone()) {
                    return;
                }
                let (casa, id) = (self.motor.plugins(), id.clone());
                cx.tarefa(async move |this, cx| {
                    let r = cx
                        .background_executor()
                        .rodar(async move { casa.conferir(&p, &std::sync::atomic::AtomicBool::new(false)) })
                        .await;
                    let _ = this.update(cx, |me, cx| {
                        me.plugins.conferindo.remove(&id);
                        if let Some(s) = r {
                            me.plugins.saude.insert(id, frase_da_saude(s));
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoPlugins::Remover(id) => {
                let q = self.plugins_quadro();
                let nome = q
                    .plugins
                    .iter()
                    .find(|p| &p.ficha.id == id)
                    .map_or_else(|| id.clone(), |p| p.ficha.nome.clone());
                self.plugins.quadro = None;
                match self.motor.plugins().remover(id) {
                    Ok(()) => self.avisar_com_desfazer(
                        trf!("{nome} removido", nome = nome),
                        Acao::Plugins(AcaoPlugins::Devolver(id.clone(), nome)),
                    ),
                    Err(e) => self.avisar(trf!("Não deu para remover: {e}", e = e), true),
                }
            }
            AcaoPlugins::Devolver(id, nome) => {
                self.plugins.quadro = None;
                match self.motor.plugins().devolver(id) {
                    Ok(()) => self.avisar(trf!("{nome} de volta", nome = nome), false),
                    Err(e) => self.avisar(trf!("Não deu para desfazer: {e}", e = e), true),
                }
            }
            AcaoPlugins::Regras => match self.motor.plugins().criar_regras() {
                Ok(f) => crate::telas::config::abrir_no_sistema(&f),
                Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
            },
            AcaoPlugins::Bloqueio => match self.motor.plugins().criar_bloqueio() {
                Ok(f) => crate::telas::config::abrir_no_sistema(&f),
                Err(e) => self.avisar(trf!("Não deu para gravar: {e}", e = e), true),
            },
            AcaoPlugins::NavegadorEscolher => {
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
                            && let Some(p) = v.into_iter().next()
                        {
                            me.navegador_pacote(p, false, cx);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            #[cfg(feature = "bancada")]
            AcaoPlugins::NavegadorAbrir(p) => self.navegador_pacote(p.clone(), false, cx),
            AcaoPlugins::NavegadorInstalar(p) => self.navegador_pacote(p.clone(), true, cx),
            AcaoPlugins::NavegadorRemover => self.abrir_dialogo_simples(Dialogo::Fazer {
                icone: "trash-2",
                titulo: tr!("Remover o navegador dos plugins?").into(),
                texto: tr!("Os plugins que precisam dele deixam de abrir até você escolher outro.").into(),
                botao: tr!("Remover").into(),
                acao: Box::new(Acao::Plugins(AcaoPlugins::NavegadorRemoverJa)),
            }),
            AcaoPlugins::NavegadorProgramas => {
                let atual = match &self.plugins_quadro().navegador {
                    Situacao::Pronto(n) => n.ficha.programa().unwrap_or_default().to_owned(),
                    _ => return,
                };
                let itens = self
                    .motor
                    .plugins()
                    .programas_do_navegador()
                    .into_iter()
                    .map(|c| {
                        let marcado = c == atual;
                        ItemSuspenso::novo(
                            "app-window",
                            c.clone(),
                            Acao::Plugins(AcaoPlugins::NavegadorPrograma(c)),
                        )
                        .marcado(marcado)
                    })
                    .collect();
                let (x, y) = self.ponto_menu;
                self.abrir_suspenso(itens, x, y, 320.0);
            }
            AcaoPlugins::NavegadorPrograma(c) => {
                self.plugins.quadro = None;
                match self.motor.plugins().trocar_programa_do_navegador(c) {
                    Ok(f) => self.avisar(trf!("{nome} agora abre {p}", nome = f.nome, p = c), false),
                    Err(e) => self.avisar(trf!("Não deu para trocar: {e}", e = e), true),
                }
            }
            AcaoPlugins::NavegadorFicha => {
                if matches!(self.plugins_quadro().navegador, Situacao::Pronto(_)) {
                    self.abrir_dialogo_servico(Dialogo::FichaNavegador, window, cx);
                }
            }
            AcaoPlugins::NavegadorFichaArquivo => {
                crate::telas::config::abrir_no_sistema(&self.motor.plugins().ficha_do_navegador())
            }
            AcaoPlugins::NavegadorRemoverJa => {
                self.plugins.quadro = None;
                if let Err(e) = self.motor.plugins().remover_navegador() {
                    self.avisar(trf!("Não deu para remover: {e}", e = e), true);
                }
            }
        }
        cx.notify();
    }

    /// Lê o pacote e pergunta; com `instalar`, a pessoa já disse sim.
    fn navegador_pacote(&mut self, p: PathBuf, instalar: bool, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.plugins.trabalhando, true) {
            return;
        }
        let casa = self.motor.plugins();
        cx.tarefa(async move |this, cx| {
            let p2 = p.clone();
            let r = cx
                .background_executor()
                .rodar(async move {
                    if instalar {
                        casa.instalar_navegador(&p2)
                    } else {
                        casa.espiar_navegador(&p2)
                    }
                })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.plugins.trabalhando = false;
                match r {
                    Ok(f) if instalar => {
                        me.plugins.quadro = None;
                        me.tocar_som(Som::Chegou);
                        me.avisar(trf!("{nome} instalado", nome = f.nome), false);
                    }
                    Ok(f) => me.abrir_dialogo_simples(Dialogo::Fazer {
                        icone: "globe",
                        titulo: trf!("Usar {nome} como navegador dos plugins?", nome = f.nome),
                        texto: pergunta_do_navegador(&f),
                        botao: tr!("Usar este").into(),
                        acao: Box::new(Acao::Plugins(AcaoPlugins::NavegadorInstalar(p))),
                    }),
                    Err(e) => me.avisar(trf!("Não deu para instalar: {e}", e = e), true),
                }
                me.plugins_da_fila(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// O que foi solto durante a leitura ou a instalação de outro.
    fn plugins_da_fila(&mut self, cx: &mut Context<Self>) {
        let v = std::mem::take(&mut self.plugins.fila);
        if !v.is_empty() {
            self.plugins_abrir(v, cx);
        }
    }

    fn plugin_gravou(&mut self, r: std::io::Result<()>) {
        self.plugins.quadro = None;
        if let Err(e) = r {
            self.avisar(trf!("Não deu para gravar: {e}", e = e), true);
        }
    }

    /// Lê a ficha de todos e pergunta uma vez só, mostrando o que cada um é e os que não servem.
    fn plugins_abrir(&mut self, mut v: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.plugins.trabalhando {
            self.plugins.fila.extend(v);
            return;
        }
        // soltos com a pergunta de outros aberta: a pergunta passa a ser de todos
        if let Some(Dialogo::Fazer { acao, .. }) = self
            .dialogos
            .dialogo
            .as_ref()
            .filter(|_| !self.dialogos.dialogo_fechando)
        {
            let antes = match &**acao {
                Acao::Plugins(AcaoPlugins::Instalar(p)) => vec![p.clone()],
                Acao::Plugins(AcaoPlugins::InstalarVarios(v)) => v.clone(),
                _ => Vec::new(),
            };
            v.splice(0..0, antes);
        }
        let mut vistos = std::collections::HashSet::new();
        v.retain(|p| vistos.insert(p.clone()));
        if let [p] = v.as_slice() {
            return self.plugin_abrir(p, cx);
        }
        if v.is_empty() || std::mem::replace(&mut self.plugins.trabalhando, true) {
            return;
        }
        let casa = self.motor.plugins();
        cx.tarefa(async move |this, cx| {
            let lidos = cx.background_executor().rodar(async move {
                v.into_iter()
                    .map(|p| {
                        let r = casa.espiar(&p).map_err(|e| e.to_string());
                        (p, r)
                    })
                    .collect::<Vec<_>>()
            });
            let lidos = lidos.await;
            let _ = this.update(cx, |me, cx| {
                me.plugins.trabalhando = false;
                let (mut bons, mut nomes, mut avisos, mut fora) = (vec![], vec![], vec![], vec![]);
                for (p, r) in lidos {
                    match r {
                        Ok((f, d)) if d.efeito == Efeito::Recusar => fora.push(format!("{}: {}", f.nome, d.frase())),
                        Ok((f, d)) => {
                            if d.efeito > Efeito::Permitir {
                                avisos.push(format!("{}: {}", f.nome, d.frase()));
                            }
                            nomes.push((f.tipo, f.nome));
                            bons.push(p);
                        }
                        Err(e) => {
                            let nome = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                            fora.push(format!("{nome}: {e}"));
                        }
                    }
                }
                if bons.is_empty() {
                    me.avisar(trf!("Não deu para instalar: {e}", e = fora.join("; ")), true);
                } else {
                    me.abrir_dialogo_simples(Dialogo::Fazer {
                        icone: "plug",
                        titulo: trf!("Instalar {n} plugins?", n = bons.len()),
                        texto: pergunta_de_varios(&nomes, &avisos, &fora),
                        botao: tr!("Instalar todos").into(),
                        acao: Box::new(Acao::Plugins(AcaoPlugins::InstalarVarios(bons))),
                    });
                }
                me.plugins_da_fila(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn plugins_instalar(&mut self, v: Vec<PathBuf>, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.plugins.trabalhando, true) {
            return;
        }
        let casa = self.motor.plugins();
        cx.tarefa(async move |this, cx| {
            // um por vez: a instalação usa a mesma pasta de passagem
            let r = cx.background_executor().rodar(async move {
                v.iter()
                    .map(|p| {
                        let nome = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        casa.instalar(p, true).map(|_| ()).map_err(|e| format!("{nome}: {e}"))
                    })
                    .collect::<Vec<_>>()
            });
            let r = r.await;
            let _ = this.update(cx, |me, cx| {
                me.plugins.trabalhando = false;
                me.plugins.quadro = None;
                let foram = r.iter().filter(|x| x.is_ok()).count();
                let erros: Vec<String> = r.into_iter().filter_map(Result::err).collect();
                if foram > 0 {
                    me.tocar_som(Som::Chegou);
                    me.avisar(trf!("{n} plugins instalados", n = foram), false);
                }
                if !erros.is_empty() {
                    me.avisar(trf!("Não deu para instalar: {e}", e = erros.join("; ")), true);
                }
                me.plugins_da_fila(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn plugin_abrir(&mut self, p: &Path, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.plugins.trabalhando, true) {
            return;
        }
        let (casa, p) = (self.motor.plugins(), p.to_path_buf());
        cx.tarefa(async move |this, cx| {
            let p2 = p.clone();
            let r = cx.background_executor().rodar(async move { casa.espiar(&p2) }).await;
            let _ = this.update(cx, |me, cx| {
                me.plugins.trabalhando = false;
                match r {
                    Ok((f, d)) => {
                        let aviso = (d.efeito > Efeito::Permitir).then(|| d.frase());
                        me.abrir_dialogo_simples(Dialogo::Fazer {
                            icone: "plug",
                            titulo: trf!("Instalar {nome}?", nome = f.nome),
                            texto: pergunta(&f, aviso),
                            botao: tr!("Instalar").into(),
                            acao: Box::new(Acao::Plugins(AcaoPlugins::Instalar(p))),
                        });
                    }
                    Err(e) => me.avisar(trf!("Não deu para instalar: {e}", e = e), true),
                }
                me.plugins_da_fila(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn plugin_instalar(&mut self, p: &Path, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.plugins.trabalhando, true) {
            return;
        }
        let (casa, p) = (self.motor.plugins(), p.to_path_buf());
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { casa.instalar(&p, true) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.plugins.trabalhando = false;
                me.plugins.quadro = None;
                match r {
                    Ok(p) => {
                        me.tocar_som(Som::Chegou);
                        me.avisar(trf!("{nome} instalado", nome = p.ficha.nome), false);
                    }
                    Err(e) => me.avisar(trf!("Não deu para instalar: {e}", e = e), true),
                }
                me.plugins_da_fila(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_pergunta_de_varios_mostra_todos() {
        let nomes = [
            (Tipo::Letras, "L1".to_owned()),
            (Tipo::Baixar, "B".into()),
            (Tipo::Letras, "L2".into()),
        ];
        let t = pergunta_de_varios(&nomes, &["B: cuidado".into()], &["x.zip: quebrado".into()]);
        for parte in ["L1, L2", "B: cuidado", "x.zip: quebrado"] {
            assert!(t.contains(parte), "{t}");
        }
    }
}
