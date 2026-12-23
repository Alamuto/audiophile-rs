//! O Verificador: arquivos de qualquer lugar do computador, um por vez, com o espectro desenhado.
//!
//! Só lê. A conferência da coleção inteira continua em Configurações → Esteira ([`crate::conferir_ui`]).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use core_pipeline::espectro::{self, LaudoArquivo};
use core_pipeline::espectrograma::{self, Espectrograma, LINHAS};
use core_pipeline::verificar::Conferido;
use gpui_kit::{Context, PathPromptOptions, RenderImage, ScrollHandle, Window};
use i18n::{tr, trf};

use crate::app::{Acao, Casca, Tela};
use crate::cor::{Cor, misturar};
use crate::mola::Mola;
use crate::slsk_ui::plural;

/// Colunas da imagem: o bastante para a janela larga, sem pesar.
const COLUNAS: usize = 1100;
/// Quantos arquivos uma pasta solta pode trazer de uma vez.
const MAXIMO: usize = 5000;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoVerificador {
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
    /// Só os que têm problema.
    SoProblemas(bool),
}

#[derive(Debug, Clone)]
pub struct Resultado {
    pub laudo: LaudoArquivo,
    pub conferido: Conferido,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub caminho: PathBuf,
    pub resultado: Option<Resultado>,
}

impl Item {
    /// Danificado, ou "sem perdas" que não é.
    pub fn com_problema(&self) -> bool {
        use core_pipeline::espectro::Veredito;
        self.resultado
            .as_ref()
            .is_some_and(|r| !r.conferido.ok || matches!(r.laudo.veredito, Veredito::ComPerdas | Veredito::Suspeito))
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

#[derive(Default)]
pub struct VerificadorUi {
    pub itens: Vec<Item>,
    pub sel: Option<usize>,
    pub desenho: Option<Desenho>,
    pub rolagem: ScrollHandle,
    pub so_problemas: bool,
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

    /// As posições que a lista mostra, com o filtro.
    pub fn visiveis(&self) -> Vec<usize> {
        (0..self.itens.len())
            .filter(|i| !self.so_problemas || self.itens[*i].com_problema())
            .collect()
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
                cx.spawn(async move |this, cx| {
                    let r = rx.await;
                    let _ = this.update(cx, |me, cx| {
                        me.escolhendo = false;
                        if let Ok(Ok(Some(v))) = r {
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
                self.verificador_por(v.clone(), cx);
            }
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
            AcaoVerificador::SoProblemas(sim) => self.verificador.so_problemas = *sim,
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
        ui.so_problemas = false;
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
        let atual = self.verificador.sel.and_then(|s| v.iter().position(|i| *i == s));
        let alvo = match tecla {
            "down" => atual.map_or(0, |p| p + 1),
            "up" => atual.map_or(0, |p| p.saturating_sub(1)),
            "delete" => {
                let Some(s) = self.verificador.sel else { return false };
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
        cx.spawn(async move |this, cx| {
            let v = cx.background_executor().spawn(async move { expandir(&entradas) }).await;
            let _ = this.update(cx, |me, cx| {
                me.verificador.procurando -= 1;
                let Some(primeiro) = v.first().cloned() else {
                    me.avisar(tr!("Nenhum arquivo de música aí"), true);
                    cx.notify();
                    return;
                };
                if v.len() == MAXIMO {
                    me.avisar(
                        trf!("Peguei os primeiros {a0} arquivos: é o limite de uma vez", a0 = MAXIMO),
                        false,
                    );
                }
                let mut ha: HashSet<PathBuf> = me.verificador.itens.iter().map(|i| i.caminho.clone()).collect();
                me.verificador.parado = false;
                me.verificador.so_problemas = false;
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
        let Some(item) = self.verificador.itens.get(i) else {
            return;
        };
        let caminho = item.caminho.clone();
        self.verificador.sel = Some(i);
        if self.verificador.desenho.as_ref().is_some_and(|d| d.caminho == caminho) {
            return;
        }
        if let Some(c) = self.verificador.cancelar_desenho.take() {
            c.store(true, Ordering::Relaxed);
        }
        let cancelar = Arc::new(AtomicBool::new(false));
        self.verificador.cancelar_desenho = Some(cancelar.clone());
        self.verificador.desenho = None;
        cx.spawn(async move |this, cx| {
            let (c2, k2) = (caminho.clone(), cancelar.clone());
            let r = cx
                .background_executor()
                .spawn(async move { espectrograma::desenhar(&c2, COLUNAS, &k2) })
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
        cx.spawn(async move |this, cx| {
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
                let (c2, k2) = (caminho.clone(), k.clone());
                let r = cx
                    .background_executor()
                    .spawn(async move {
                        Resultado {
                            laudo: espectro::analisar_arquivo(&c2, &k2),
                            conferido: core_pipeline::verificar::conferir(&c2, &k2),
                        }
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
