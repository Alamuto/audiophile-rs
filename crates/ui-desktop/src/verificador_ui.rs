//! O Verificador: arquivos de qualquer lugar do computador, um por vez, com o espectro desenhado.
//!
//! Só lê. A conferência da coleção inteira continua em Configurações → Esteira ([`crate::conferir_ui`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use core_pipeline::espectro::{self, LaudoArquivo};
use core_pipeline::espectrograma::{self, Espectrograma, LINHAS};
use core_pipeline::verificar::Conferido;
use gpui_kit::{Context, PathPromptOptions, RenderImage, ScrollHandle, Window};
use i18n::{tr, trf};

use crate::app::{Casca, Tela};
use crate::cor::{Cor, misturar};
use crate::mola::Mola;

/// Colunas da imagem: o bastante para a janela larga, sem pesar.
const COLUNAS: usize = 1100;
/// Quantos arquivos uma pasta solta pode trazer de uma vez.
const MAXIMO: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoVerificador {
    Escolher,
    /// Arquivos ou pastas escolhidos, soltos ou vindos do menu de uma faixa.
    Abrir(Vec<PathBuf>),
    Ver(usize),
    Tirar(usize),
    Limpar,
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
    rodando: bool,
    /// Para o trabalho em andamento (o arquivo saiu da lista ou outro foi aberto).
    cancelar: Option<Arc<AtomicBool>>,
    cancelar_desenho: Option<Arc<AtomicBool>>,
}

impl VerificadorUi {
    pub fn feitos(&self) -> usize {
        self.itens.iter().filter(|i| i.resultado.is_some()).count()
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
            AcaoVerificador::Escolher => {
                if std::mem::replace(&mut self.escolhendo, true) {
                    return;
                }
                let rx = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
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
            AcaoVerificador::Limpar => self.verificador_limpar(),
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
    }

    /// Põe os arquivos na lista (sem repetir), abre o primeiro novo e começa a conferir.
    fn verificador_por(&mut self, entradas: Vec<PathBuf>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let v = cx.background_executor().spawn(async move { expandir(&entradas) }).await;
            let _ = this.update(cx, |me, cx| {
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
                for c in v {
                    if !me.verificador.itens.iter().any(|i| i.caminho == c) {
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

    /// Confere os que faltam, um de cada vez, na ordem da lista (o aberto primeiro).
    fn verificador_andar(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.verificador.rodando, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(vez) = this.update(cx, |me, _| {
                    let ui = &mut me.verificador;
                    let aberto = ui.sel.and_then(|s| ui.itens.get(s)).filter(|i| i.resultado.is_none());
                    let vez = aberto
                        .or_else(|| ui.itens.iter().find(|i| i.resultado.is_none()))
                        .map(|i| i.caminho.clone());
                    let k = Arc::new(AtomicBool::new(false));
                    ui.cancelar = Some(k.clone());
                    ui.rodando = vez.is_some();
                    vez.map(|c| (c, k))
                }) else {
                    return;
                };
                let Some((caminho, k)) = vez else { return };
                let c2 = caminho.clone();
                let r = cx
                    .background_executor()
                    .spawn(async move {
                        Resultado {
                            laudo: espectro::analisar_arquivo(&c2, &k),
                            conferido: core_pipeline::verificar::conferir(&c2, &k),
                        }
                    })
                    .await;
                let vivo = this.update(cx, |me, cx| {
                    if let Some(i) = me.verificador.itens.iter_mut().find(|i| i.caminho == caminho) {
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
