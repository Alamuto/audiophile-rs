//! O Verificador: a coleção inteira, ao fundo, ou arquivos de qualquer lugar do computador, com o espectro
//! desenhado. O resultado de cada arquivo é um só e fica guardado ([`engine::conferencia`]). Só lê; o que se
//! pede (uma versão melhor, buscar à mão) está em [`crate::telas::verificador::conferir`].

pub(crate) mod conferir;
pub(crate) mod desenho;

use crate::registro_ui::{Ouvir as _, Rodar as _};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use core_pipeline::espectro;
use core_pipeline::espectrograma::{self, Espectrograma, LINHAS};
use engine::conferencia::Registro;
use gpui_kit::{Context, PathPromptOptions, RenderImage, ScrollHandle, Window};
use i18n::{tr, trf};

use crate::app::{Acao, Casca, Tela};
use crate::cor::{Cor, misturar};
use crate::mola::Mola;
use crate::telas::slsk::plural;

/// Colunas da imagem: o bastante para a janela larga, sem pesar.
const COLUNAS: usize = 1100;
/// Quantos arquivos uma pasta solta pode trazer de uma vez.
const MAXIMO: usize = 5000;

/// De onde vem a lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Modo {
    /// o que não passou na conferência da coleção
    #[default]
    Colecao,
    Arquivos,
}

/// O que a lista mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filtro {
    Todos,
    #[default]
    Problema,
    Falsos,
    Suspeitos,
    /// os que a pessoa disse que estão bons
    Bons,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoVerificador {
    Modo(Modo),
    /// Conferir (ou continuar) a coleção.
    ConferirColecao,
    PararColecao,
    /// Conferir sozinho as faixas novas.
    Novas,
    Filtrar(Filtro),
    Marcar(PathBuf),
    /// Todos os que a lista mostra; de novo: nenhum.
    MarcarTodos,
    /// O primeiro suspeito, com o espectro aberto.
    VerSuspeitos,
    Ouvir(PathBuf),
    /// Pedir à esteira uma versão sem perdas de verdade.
    Melhorar(Vec<PathBuf>),
    /// Buscar à mão no Soulseek.
    Buscar(PathBuf),
    /// "Está bom, não avisar de novo" (ou voltar atrás).
    Bom(Vec<PathBuf>, bool),
    Copiar,
    Escolher,
    EscolherPasta,
    /// Arquivos ou pastas escolhidos, soltos ou vindos do menu de uma faixa.
    Abrir(Vec<PathBuf>),
    Ver(usize),
    Tirar(usize),
    Limpar,
    /// A lista de antes do Limpar, com o que já tinha sido conferido.
    Desfazer,
    Parar,
    Continuar,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub caminho: PathBuf,
    pub resultado: Option<Registro>,
}

impl Item {
    pub fn com_problema(&self) -> bool {
        self.resultado.as_ref().is_some_and(Registro::com_problema)
    }

    pub fn no_filtro(&self, f: Filtro) -> bool {
        let r = self.resultado.as_ref();
        match f {
            Filtro::Todos => true,
            Filtro::Problema => self.com_problema(),
            Filtro::Falsos => r.is_some_and(|r| r.falso() && !r.bom),
            Filtro::Suspeitos => r.is_some_and(|r| r.suspeito() && !r.bom),
            Filtro::Bons => r.is_some_and(|r| r.bom),
        }
    }

    pub fn nome(&self) -> String {
        self.caminho
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// O espectro do arquivo aberto, pronto para mostrar.
pub struct Desenho {
    pub caminho: PathBuf,
    pub dados: Result<Arc<Espectrograma>, String>,
    /// a imagem e o tema em que foi pintada
    pub imagem: Option<(Arc<RenderImage>, bool)>,
}

/// A coleção conferida, como a tela a mostra.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resumo {
    pub total: usize,
    pub conferidas: usize,
    pub com_problema: usize,
}

#[derive(Default)]
pub struct VerificadorUi {
    pub modo: Modo,
    /// Os arquivos soltos.
    pub itens: Vec<Item>,
    pub sel: Option<usize>,
    /// Os da coleção que não passaram. Só entra gente no fim enquanto a tela está aberta: a lista não anda
    /// debaixo do mouse.
    pub colecao: Vec<Item>,
    pub sel_colecao: Option<usize>,
    pub filtro_colecao: Filtro,
    pub filtro_arquivos: Option<Filtro>,
    /// `None`: ainda não contou.
    pub resumo: Option<Resumo>,
    contando: bool,
    /// A coleção mudou: a conta é outra.
    pub recontar: bool,
    /// A conferência da coleção estava andando na última olhada.
    andava: bool,
    /// O mesmo, para a das novas, que anda sozinha.
    andava_sozinha: bool,
    /// O que está na coleção montada mudou (um falso a mais ou a menos)?
    falsos_vistos: Option<usize>,
    pub marcados: HashSet<PathBuf>,
    /// Já pedidos à esteira (não pede de novo).
    pub pedidos: HashSet<PathBuf>,
    pub desenho: Option<Desenho>,
    pub rolagem: ScrollHandle,
    /// A pessoa parou: os que faltam esperam o "Continuar".
    pub parado: bool,
    /// Lendo as pastas soltas.
    pub procurando: usize,
    /// O arquivo que está sendo conferido agora.
    pub conferindo: Option<PathBuf>,
    /// O que o Limpar tirou, para o "Desfazer".
    limpos: Option<(Vec<Item>, Option<usize>)>,
    rodando: bool,
    /// Para o trabalho em andamento (o arquivo saiu da lista ou outro foi aberto).
    cancelar: Option<Arc<AtomicBool>>,
    cancelar_desenho: Option<Arc<AtomicBool>>,
}

impl VerificadorUi {
    pub fn feitos(&self) -> usize {
        self.itens.iter().filter(|i| i.resultado.is_some()).count()
    }

    /// A lista do modo de agora.
    pub fn lista(&self) -> &[Item] {
        match self.modo {
            Modo::Colecao => &self.colecao,
            Modo::Arquivos => &self.itens,
        }
    }

    pub fn aberto(&self) -> Option<usize> {
        match self.modo {
            Modo::Colecao => self.sel_colecao,
            Modo::Arquivos => self.sel,
        }
    }

    fn abrir(&mut self, i: Option<usize>) {
        match self.modo {
            Modo::Colecao => self.sel_colecao = i,
            Modo::Arquivos => self.sel = i,
        }
    }

    pub fn filtro(&self) -> Filtro {
        match self.modo {
            Modo::Colecao => self.filtro_colecao,
            Modo::Arquivos => self.filtro_arquivos.unwrap_or(Filtro::Todos),
        }
    }

    /// As posições que a lista mostra, com o filtro.
    pub fn visiveis(&self) -> Vec<usize> {
        let f = self.filtro();
        let v = self.lista();
        (0..v.len()).filter(|i| v[*i].no_filtro(f)).collect()
    }

    pub fn quantos(&self, f: Filtro) -> usize {
        self.lista().iter().filter(|i| i.no_filtro(f)).count()
    }

    /// Os FLAC falsos que ainda não foram pedidos.
    pub fn falsos_a_pedir(&self) -> Vec<PathBuf> {
        self.lista()
            .iter()
            .filter(|i| i.no_filtro(Filtro::Falsos) && !self.pedidos.contains(&i.caminho))
            .map(|i| i.caminho.clone())
            .collect()
    }

    /// Os marcados desta lista que dá para pedir.
    pub fn marcados_a_pedir(&self) -> Vec<PathBuf> {
        self.lista()
            .iter()
            .filter(|i| self.marcados.contains(&i.caminho) && !self.pedidos.contains(&i.caminho))
            .map(|i| i.caminho.clone())
            .collect()
    }

    /// Põe o resultado novo de um arquivo nas duas listas.
    fn anotar(&mut self, r: &Registro) {
        for i in self.itens.iter_mut().chain(&mut self.colecao) {
            if i.caminho == r.caminho {
                i.resultado = Some(r.clone());
            }
        }
    }
}

/// Do silêncio ao máximo: o fundo do cartão, violeta, âmbar e quase branco (claro: papel, violeta, vinho).
fn paleta(escuro: bool) -> [(f32, Cor); 5] {
    let c = |r: u8, g: u8, b: u8| -> Cor { [r, g, b, 255].map(|x| f32::from(x) / 255.0) };
    if escuro {
        [
            (0.0, c(10, 9, 14)),
            (0.35, c(52, 28, 96)),
            (0.62, c(172, 48, 112)),
            (0.82, c(245, 150, 58)),
            (1.0, c(255, 244, 214)),
        ]
    } else {
        [
            (0.0, c(250, 248, 252)),
            (0.35, c(206, 192, 238)),
            (0.62, c(156, 92, 200)),
            (0.82, c(190, 44, 92)),
            (1.0, c(74, 12, 32)),
        ]
    }
}

fn cor_do_nivel(p: &[(f32, Cor); 5], n: u8) -> [u8; 4] {
    // abaixo de -110 dB é chão: some no fundo
    let x = ((f32::from(n) / 255.0 - 0.08) / 0.92).clamp(0.0, 1.0);
    let i = p.iter().rposition(|(k, _)| *k <= x).unwrap_or(0).min(p.len() - 2);
    let (a, b) = (p[i], p[i + 1]);
    let c = misturar(a.1, b.1, (x - a.0) / (b.0 - a.0));
    let q = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
    // o GPUI guarda as imagens em BGRA
    [q(c[2]), q(c[1]), q(c[0]), 255]
}

fn imagem(e: &Espectrograma, escuro: bool) -> Option<Arc<RenderImage>> {
    let p = paleta(escuro);
    let px = e.pintar(|n| cor_do_nivel(&p, n));
    let buf = image::RgbaImage::from_raw(e.colunas as u32, LINHAS as u32, px)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

/// Os arquivos de áudio do que foi solto (pastas inclusive), em ordem.
fn expandir(entradas: &[PathBuf]) -> Vec<PathBuf> {
    fn audio(p: &Path) -> bool {
        espectro::sem_perdas(p)
            || p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                ["mp3", "m4a", "aac", "ogg", "oga", "opus", "wma"]
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(e))
            })
    }
    fn andar(p: &Path, fundo: usize, v: &mut Vec<PathBuf>) {
        if v.len() >= MAXIMO {
            return;
        }
        if p.is_dir() {
            if fundo == 0 {
                return;
            }
            let mut dentro: Vec<PathBuf> = std::fs::read_dir(p)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .collect();
            dentro.sort();
            for d in dentro {
                andar(&d, fundo - 1, v);
            }
        } else if audio(p) {
            v.push(p.to_path_buf());
        }
    }
    let mut v = Vec::new();
    for e in entradas {
        andar(e, 6, &mut v);
    }
    v
}

impl Casca {
    pub fn executar_verificador(&mut self, a: &AcaoVerificador, window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoVerificador::Escolher | AcaoVerificador::EscolherPasta => {
                let pasta = *a == AcaoVerificador::EscolherPasta;
                if std::mem::replace(&mut self.escolhendo, true) {
                    return;
                }
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: !pasta,
                    directories: pasta,
                    multiple: true,
                    prompt: Some(tr!("Abrir").into()),
                });
                cx.tarefa(async move |this, cx| {
                    let r = rx.await;
                    let _ = this.update(cx, |me, cx| {
                        me.escolhendo = false;
                        if let Ok(Ok(Some(v))) = r {
                            me.verificador.modo = Modo::Arquivos;
                            me.verificador_por(v, cx);
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            AcaoVerificador::Abrir(v) => {
                if self.tela != Tela::Verificador {
                    self.ir_pela_aba(Tela::Verificador, window, cx);
                }
                self.verificador.modo = Modo::Arquivos;
                self.verificador_por(v.clone(), cx);
            }
            AcaoVerificador::Modo(m) => {
                if self.tela != Tela::Verificador {
                    self.ir_pela_aba(Tela::Verificador, window, cx);
                }
                self.verificador.modo = *m;
                if let Some(i) = self.verificador.aberto() {
                    self.verificador_ver(i, cx);
                }
            }
            AcaoVerificador::ConferirColecao => self.conferir_colecao(cx),
            AcaoVerificador::PararColecao => self.motor.conferencia_parar(),
            AcaoVerificador::Novas => {
                let ligar = !self.motor.config().biblioteca.conferir_novas;
                if let Err(e) = self.motor.conferencia_novas(ligar) {
                    self.avisar(trf!("Não gravou a configuração: {e}", e = e), true);
                }
            }
            AcaoVerificador::Filtrar(f) => match self.verificador.modo {
                Modo::Colecao => self.verificador.filtro_colecao = *f,
                Modo::Arquivos => self.verificador.filtro_arquivos = Some(*f),
            },
            AcaoVerificador::Marcar(p) => {
                if !self.verificador.marcados.remove(p) {
                    self.verificador.marcados.insert(p.clone());
                }
            }
            AcaoVerificador::MarcarTodos => {
                let ui = &mut self.verificador;
                let v: Vec<PathBuf> = ui
                    .visiveis()
                    .into_iter()
                    .map(|i| ui.lista()[i].caminho.clone())
                    .collect();
                if v.iter().all(|p| ui.marcados.contains(p)) {
                    ui.marcados.clear();
                } else {
                    ui.marcados.extend(v);
                }
            }
            AcaoVerificador::VerSuspeitos => {
                let ui = &mut self.verificador;
                let f = Filtro::Suspeitos;
                match ui.modo {
                    Modo::Colecao => ui.filtro_colecao = f,
                    Modo::Arquivos => ui.filtro_arquivos = Some(f),
                }
                if let Some(i) = ui.visiveis().first() {
                    self.verificador_ver(*i, cx);
                }
            }
            AcaoVerificador::Ouvir(p) => self.ouvir_trecho(p, &[], cx),
            AcaoVerificador::Melhorar(v) => self.pedir_melhores(v, window, cx),
            AcaoVerificador::Buscar(p) => self.buscar_arquivo_no_slsk(p, window, cx),
            AcaoVerificador::Bom(v, bom) => self.verificador_bom(v, *bom, cx),
            AcaoVerificador::Copiar => self.copiar_conferidos(cx),
            AcaoVerificador::Ver(i) => self.verificador_ver(*i, cx),
            AcaoVerificador::Tirar(i) => {
                let ui = &mut self.verificador;
                if *i >= ui.itens.len() {
                    return;
                }
                ui.itens.remove(*i);
                let proximo = match ui.sel {
                    Some(s) if s == *i => {
                        ui.sel = None;
                        (!ui.itens.is_empty()).then(|| s.min(ui.itens.len() - 1))
                    }
                    Some(s) if s > *i => {
                        ui.sel = Some(s - 1);
                        None
                    }
                    _ => None,
                };
                if let Some(p) = proximo {
                    self.verificador_ver(p, cx);
                } else if self.verificador.itens.is_empty() {
                    self.verificador_limpar();
                }
            }
            AcaoVerificador::Limpar => {
                let ui = &mut self.verificador;
                let antes = (ui.itens.clone(), ui.sel);
                let n = antes.0.len();
                self.verificador_limpar();
                if n > 0 {
                    self.verificador.limpos = Some(antes);
                    self.avisar_com_desfazer(
                        trf!("{a0} fora da lista", a0 = plural(n, tr!("arquivo"), tr!("arquivos"))),
                        Acao::Verificador(AcaoVerificador::Desfazer),
                    );
                }
            }
            AcaoVerificador::Desfazer => {
                let Some((mut itens, sel)) = self.verificador.limpos.take() else {
                    return;
                };
                // o que entrou depois de limpar continua, no fim
                let ha: HashSet<PathBuf> = itens.iter().map(|i| i.caminho.clone()).collect();
                let novos = std::mem::take(&mut self.verificador.itens);
                itens.extend(novos.into_iter().filter(|i| !ha.contains(&i.caminho)));
                self.verificador.itens = itens;
                self.verificador_ver(sel.unwrap_or(0), cx);
                self.verificador_andar(cx);
            }
            AcaoVerificador::Parar => {
                let ui = &mut self.verificador;
                ui.parado = true;
                if let Some(c) = &ui.cancelar {
                    c.store(true, Ordering::Relaxed);
                }
            }
            AcaoVerificador::Continuar => {
                self.verificador.parado = false;
                self.verificador_andar(cx);
            }
        }
        cx.notify();
    }

    fn verificador_limpar(&mut self) {
        let ui = &mut self.verificador;
        for c in [ui.cancelar.take(), ui.cancelar_desenho.take()].into_iter().flatten() {
            c.store(true, Ordering::Relaxed);
        }
        ui.itens.clear();
        ui.sel = None;
        ui.desenho = None;
        ui.filtro_arquivos = None;
        ui.parado = false;
    }

    /// ↑ ↓ andam pela lista, Delete tira o aberto e Ctrl Z desfaz o Limpar.
    pub fn verificador_tecla(&mut self, tecla: &str, ctrl: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.tela != Tela::Verificador {
            return false;
        }
        if ctrl {
            let da = tecla == "z" && self.verificador.limpos.is_some();
            if da {
                self.executar(&Acao::Verificador(AcaoVerificador::Desfazer), window, cx);
            }
            return da;
        }
        let v = self.verificador.visiveis();
        let atual = self.verificador.aberto().and_then(|s| v.iter().position(|i| *i == s));
        let alvo = match tecla {
            "down" => atual.map_or(0, |p| p + 1),
            "up" => atual.map_or(0, |p| p.saturating_sub(1)),
            "delete" => {
                let Some(s) = self.verificador.sel.filter(|_| self.verificador.modo == Modo::Arquivos) else {
                    return false;
                };
                self.executar(&Acao::Verificador(AcaoVerificador::Tirar(s)), window, cx);
                return true;
            }
            _ => return false,
        };
        let Some(i) = v.get(alvo.min(v.len().saturating_sub(1))) else {
            return false;
        };
        self.verificador_ver(*i, cx);
        self.rolagem("verificador")
            .scroll_to_item(alvo.min(v.len() - 1), gpui_kit::ScrollStrategy::Nearest);
        cx.notify();
        true
    }

    /// Põe os arquivos na lista (sem repetir), abre o primeiro novo e começa a conferir.
    fn verificador_por(&mut self, entradas: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.verificador.procurando += 1;
        cx.tarefa(async move |this, cx| {
            let v = cx.background_executor().rodar(async move { expandir(&entradas) }).await;
            let _ = this.update(cx, |me, cx| {
                me.verificador.procurando -= 1;
                let Some(primeiro) = v.first().cloned() else {
                    me.recusar(tr!("Nenhum arquivo de música aí"));
                    cx.notify();
                    return;
                };
                if v.len() == MAXIMO {
                    me.avisar(
                        trf!("Peguei os primeiros {a0} arquivos: é o limite de uma vez", a0 = MAXIMO),
                        false,
                    );
                }
                me.verificador.modo = Modo::Arquivos;
                let mut ha: HashSet<PathBuf> = me.verificador.itens.iter().map(|i| i.caminho.clone()).collect();
                me.verificador.parado = false;
                me.verificador.filtro_arquivos = None;
                for c in v {
                    if ha.insert(c.clone()) {
                        me.verificador.itens.push(Item {
                            caminho: c,
                            resultado: None,
                        });
                    }
                }
                if let Some(i) = me.verificador.itens.iter().position(|i| i.caminho == primeiro) {
                    me.verificador_ver(i, cx);
                }
                me.verificador_andar(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn verificador_ver(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(item) = self.verificador.lista().get(i) else {
            return;
        };
        let caminho = item.caminho.clone();
        // a coleção só passa pelo espectro; aberto, o arquivo é lido inteiro
        let ler_inteiro =
            self.verificador.modo == Modo::Colecao && item.resultado.as_ref().is_some_and(|r| r.integridade.is_none());
        self.verificador.abrir(Some(i));
        if self.verificador.desenho.as_ref().is_some_and(|d| d.caminho == caminho) {
            return;
        }
        if let Some(c) = self.verificador.cancelar_desenho.take() {
            c.store(true, Ordering::Relaxed);
        }
        let cancelar = Arc::new(AtomicBool::new(false));
        self.verificador.cancelar_desenho = Some(cancelar.clone());
        self.verificador.desenho = None;
        if ler_inteiro {
            self.verificador_ler_inteiro(caminho.clone(), cancelar.clone(), cx);
        }
        cx.tarefa(async move |this, cx| {
            let (c2, k2) = (caminho.clone(), cancelar.clone());
            let r = cx
                .background_executor()
                .rodar(async move { espectrograma::desenhar(&c2, COLUNAS, &k2) })
                .await;
            let _ = this.update(cx, |me, cx| {
                if cancelar.load(Ordering::Relaxed) {
                    return;
                }
                me.verificador.desenho = Some(Desenho {
                    caminho,
                    dados: r.map(Arc::new),
                    imagem: None,
                });
                me.mola("verif_img", || Mola::de("smooth", 0.0)).saltar_para(0.0);
                me.alvo("verif_img", "smooth", 1.0);
                cx.notify();
            });
        })
        .detach();
    }

    /// A imagem no tema de agora; repinta quando o tema muda.
    pub fn verificador_imagem(&mut self) -> Option<Arc<RenderImage>> {
        let escuro = self.escuro();
        let d = self.verificador.desenho.as_mut()?;
        if d.imagem.as_ref().is_none_or(|(_, e)| *e != escuro) {
            d.imagem = d
                .dados
                .as_ref()
                .ok()
                .and_then(|e| imagem(e, escuro))
                .map(|i| (i, escuro));
        }
        d.imagem.as_ref().map(|(i, _)| i.clone())
    }

    /// Decodifica o arquivo aberto até o fim, para dizer se está danificado.
    fn verificador_ler_inteiro(&mut self, p: PathBuf, parar: Arc<AtomicBool>, cx: &mut Context<Self>) {
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            let r = cx
                .background_executor()
                .rodar(async move { motor.conferir_arquivo(&p, true, &parar) })
                .await;
            let _ = this.update(cx, |me, cx| {
                if let Some(r) = r {
                    me.verificador.anotar(&r);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn conferir_colecao(&mut self, cx: &mut Context<Self>) {
        if self.verificador.resumo.is_some_and(|r| r.total == 0) {
            self.avisar(tr!("Não há músicas sem perda na coleção para conferir"), false);
            return;
        }
        self.verificador.andava = true;
        self.motor.conferencia_comecar();
        cx.notify();
    }

    fn verificador_bom(&mut self, v: &[PathBuf], bom: bool, cx: &mut Context<Self>) {
        self.motor.conferencia_bom(v, bom);
        for p in v {
            if let Some(r) = self.motor.conferido(p) {
                self.verificador.anotar(&r);
            }
            self.verificador.marcados.remove(p);
        }
        self.verificador_puxar(cx);
        if bom {
            self.avisar_com_desfazer(
                trf!(
                    "Não avisa de novo: {a0}",
                    a0 = plural(v.len(), tr!("arquivo"), tr!("arquivos"))
                ),
                Acao::Verificador(AcaoVerificador::Bom(v.to_vec(), false)),
            );
        }
    }

    /// Traz do motor a conta e os que não passaram. Quem já está na lista não muda de lugar.
    fn verificador_puxar(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.motor.conferencia_conta() else {
            return;
        };
        let ui = &mut self.verificador;
        let nova = ui.colecao.is_empty();
        ui.resumo = Some(Resumo {
            total: c.total,
            conferidas: c.conferidas,
            com_problema: c.com_problema(),
        });
        let falsos = c.ruins.iter().filter(|r| r.falso() && !r.bom).count();
        // com a conferência andando, a coleção espera o fim para se montar de novo
        let mudou = self.motor.conferencia_andamento().is_none()
            && ui.falsos_vistos.replace(falsos).is_some_and(|n| n != falsos);
        let aberto = ui
            .sel_colecao
            .and_then(|i| ui.colecao.get(i))
            .map(|i| i.caminho.clone());
        let mut por: std::collections::HashMap<PathBuf, Registro> =
            c.ruins.into_iter().map(|r| (r.caminho.clone(), r)).collect();
        ui.colecao.retain_mut(|i| match por.remove(&i.caminho) {
            Some(r) => {
                i.resultado = Some(r);
                true
            }
            None => false,
        });
        let mut novos: Vec<Registro> = por.into_values().collect();
        // FLAC falso antes de suspeito, e na ordem das pastas
        novos.sort_by(|a, b| (!a.falso(), &a.caminho).cmp(&(!b.falso(), &b.caminho)));
        ui.colecao.extend(novos.into_iter().map(|r| Item {
            caminho: r.caminho.clone(),
            resultado: Some(r),
        }));
        ui.sel_colecao = aberto.and_then(|p| ui.colecao.iter().position(|i| i.caminho == p));
        if nova && ui.modo == Modo::Colecao && self.tela == Tela::Verificador && ui.sel_colecao.is_none() {
            let primeiro = ui.visiveis().first().copied();
            if let Some(i) = primeiro {
                self.verificador_ver(i, cx);
            }
        }
        if mudou {
            self.carregar_colecao(cx);
        }
    }

    /// O relógio de 1 s: a conta da coleção com a tela aberta, e o fim da conferência em qualquer tela.
    pub fn verificador_tique(&mut self, cx: &mut Context<Self>) -> bool {
        let anda = self.motor.conferencia_andamento();
        let na_tela = self.tela == Tela::Verificador || self.tela == Tela::Config;
        if let Some(a) = anda {
            // as novas, sozinhas, avisam pelo motor
            self.verificador.andava |= !a.sozinha;
            self.verificador.andava_sozinha |= a.sozinha;
            if na_tela {
                self.verificador_puxar(cx);
            }
            return na_tela;
        }
        // contando antes de começar: ainda não acabou
        if self.verificador.andava && self.motor.conferencia_esperando() {
            return false;
        }
        let sozinha = std::mem::take(&mut self.verificador.andava_sozinha);
        if std::mem::take(&mut self.verificador.andava) || sozinha {
            // os falsos que apareceram mudam a coleção montada
            let antes = self.verificador.falsos_vistos;
            self.verificador_puxar(cx);
            if antes.is_none() && self.verificador.falsos_vistos.is_some_and(|n| n > 0) {
                self.carregar_colecao(cx);
            }
            if !sozinha {
                self.conferencia_acabou();
            }
            return true;
        }
        if na_tela && !self.verificador.contando && (self.verificador.resumo.is_none() || self.verificador.recontar) {
            self.verificador_contar(cx);
        }
        false
    }

    /// Conta a coleção de novo, fora da linha da tela.
    pub fn verificador_contar(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.verificador.contando, true) {
            return;
        }
        self.verificador.recontar = false;
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            cx.background_executor()
                .rodar(async move { drop(motor.conferencia_contar()) })
                .await;
            let _ = this.update(cx, |me, cx| {
                me.verificador.contando = false;
                me.verificador_puxar(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn conferencia_acabou(&mut self) {
        let Some(r) = self.verificador.resumo else { return };
        // parada pela pessoa: a tela já diz quantas faltam
        if r.conferidas < r.total {
            return;
        }
        let conta = |f| self.verificador.colecao.iter().filter(|i| i.no_filtro(f)).count();
        let (falsos, suspeitos) = (conta(Filtro::Falsos), conta(Filtro::Suspeitos));
        let msg = if falsos + suspeitos == 0 {
            trf!("Conferidas {a0}: todas sem perda de verdade", a0 = r.conferidas)
        } else {
            trf!(
                "Conferidas {a0}: {a1} FLAC falsos e {a2} suspeitos",
                a0 = r.conferidas,
                a1 = falsos,
                a2 = suspeitos
            )
        };
        self.notificar_fim(&msg, Tela::Verificador, falsos + suspeitos > 0);
        self.mostrar_aviso(msg, None, falsos > 0);
    }

    /// Quem saiu da tela durante uma pasta grande fica sabendo do fim.
    fn verificador_acabou(&mut self) {
        let n = self.verificador.itens.len();
        if n < 2 || self.tela == Tela::Verificador {
            return;
        }
        let ruins = self.verificador.itens.iter().filter(|i| i.com_problema()).count();
        self.avisar(
            trf!(
                "Verificador: {a0} · {a1} com problema",
                a0 = plural(n, tr!("arquivo"), tr!("arquivos")),
                a1 = ruins
            ),
            false,
        );
    }

    /// Confere os que faltam, um de cada vez, na ordem da lista (o aberto primeiro).
    fn verificador_andar(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.verificador.rodando, true) {
            return;
        }
        let motor = self.motor.clone();
        cx.tarefa(async move |this, cx| {
            loop {
                let Ok(vez) = this.update(cx, |me, _| {
                    let ui = &mut me.verificador;
                    ui.conferindo = None;
                    let acabou = ui.itens.iter().all(|i| i.resultado.is_some());
                    if ui.parado || acabou {
                        ui.rodando = false;
                        if acabou {
                            me.verificador_acabou();
                        }
                        return None;
                    }
                    let aberto = ui.sel.and_then(|s| ui.itens.get(s)).filter(|i| i.resultado.is_none());
                    let vez = aberto
                        .or_else(|| ui.itens.iter().find(|i| i.resultado.is_none()))
                        .map(|i| i.caminho.clone());
                    let k = Arc::new(AtomicBool::new(false));
                    ui.cancelar = Some(k.clone());
                    ui.conferindo = vez.clone();
                    vez.map(|c| (c, k))
                }) else {
                    return;
                };
                let Some((caminho, k)) = vez else { return };
                let (c2, k2, motor) = (caminho.clone(), k.clone(), motor.clone());
                let r = cx
                    .background_executor()
                    .rodar(async move {
                        motor
                            .conferir_arquivo(&c2, true, &k2)
                            // sumiu: diz isso, em vez de tentar para sempre
                            .unwrap_or_else(|| Registro::que_sumiu(&c2))
                    })
                    .await;
                let vivo = this.update(cx, |me, cx| {
                    // parado no meio, o arquivo volta para a fila: meio laudo não vale
                    if !k.load(Ordering::Relaxed)
                        && let Some(i) = me.verificador.itens.iter_mut().find(|i| i.caminho == caminho)
                    {
                        i.resultado = Some(r);
                    }
                    cx.notify();
                });
                if vivo.is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_paleta_vai_do_fundo_ao_brilho_nos_dois_temas() {
        for escuro in [true, false] {
            let p = paleta(escuro);
            let soma = |n| cor_do_nivel(&p, n)[..3].iter().map(|v| u32::from(*v)).sum::<u32>();
            let (chao, topo) = (soma(0), soma(255));
            assert!(if escuro { topo > chao + 500 } else { chao > topo + 500 });
            assert_eq!(cor_do_nivel(&p, 0), cor_do_nivel(&p, 20), "o chão é liso");
        }
    }

    #[test]
    fn soltar_uma_pasta_traz_so_as_musicas_em_ordem() {
        let d = std::env::temp_dir().join(format!("verif-{}", std::process::id()));
        std::fs::create_dir_all(d.join("b")).unwrap();
        for n in ["b/2.FLAC", "a.mp3", "capa.jpg"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let v = expandir(std::slice::from_ref(&d));
        assert_eq!(v, [d.join("a.mp3"), d.join("b/2.FLAC")]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
