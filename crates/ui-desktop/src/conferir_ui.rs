//! Retorno R9, item 16: conferir se as músicas sem perda da coleção são de verdade (o detector de FLAC
//! falso da esteira, arquivo por arquivo, em segundo plano). O resultado fica na tela até fechar o app;
//! nada é mexido nos arquivos.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::Context;

use crate::app::Casca;
use crate::slsk_ui::{Laudinho, verificavel};

/// Uma conferência em andamento ou acabada.
pub struct Conferencia {
    pub feitos: usize,
    pub total: usize,
    /// FLAC falsos e suspeitos (o pior primeiro, na ordem da coleção)
    pub ruins: Vec<(String, Laudinho)>,
    pub ok: usize,
    pub rodando: bool,
    pub cancelar: Arc<AtomicBool>,
}

/// Quantos arquivos por vez entre uma atualização da tela e a próxima.
const LOTE: usize = 8;

impl Casca {
    pub fn conferir_sem_perda(&mut self, cx: &mut Context<Self>) {
        if self.conferencia.as_ref().is_some_and(|c| c.rodando) {
            return;
        }
        let arquivos: Vec<PathBuf> = self
            .colecao
            .as_ref()
            .map(|c| {
                c.faixas
                    .iter()
                    .filter(|f| f.copia_de.is_none() && verificavel(&f.caminho))
                    .map(|f| PathBuf::from(&f.caminho))
                    .collect()
            })
            .unwrap_or_default();
        if arquivos.is_empty() {
            self.avisar(tr!("Não há músicas sem perda na coleção para conferir"), false);
            return;
        }
        let cancelar = Arc::new(AtomicBool::new(false));
        self.conferencia = Some(Conferencia {
            feitos: 0,
            total: arquivos.len(),
            ruins: Vec::new(),
            ok: 0,
            rodando: true,
            cancelar: Arc::clone(&cancelar),
        });
        let tarefas = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
        cx.spawn(async move |this, cx| {
            for lote in arquivos.chunks(LOTE) {
                if cancelar.load(Ordering::Relaxed) {
                    break;
                }
                let lote = lote.to_vec();
                let c2 = Arc::clone(&cancelar);
                let laudo = cx
                    .background_executor()
                    .spawn(async move { core_pipeline::espectro::analisar(&lote, tarefas, &c2) })
                    .await;
                let vivo = this.update(cx, |me, cx| {
                    if let Some(c) = me.conferencia.as_mut() {
                        for a in &laudo.arquivos {
                            let l = Laudinho::de(a);
                            use core_pipeline::espectro::Veredito as V;
                            match l.veredito {
                                V::ComPerdas | V::Suspeito => c.ruins.push((a.caminho.to_string_lossy().into_owned(), l)),
                                V::Ok => c.ok += 1,
                                V::Indeterminado => {}
                            }
                        }
                        c.feitos = (c.feitos + LOTE).min(c.total);
                    }
                    cx.notify();
                });
                if vivo.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |me, cx| {
                if let Some(c) = me.conferencia.as_mut() {
                    c.rodando = false;
                    // FLAC falso antes de suspeito
                    c.ruins.sort_by_key(|(_, l)| l.veredito != core_pipeline::espectro::Veredito::ComPerdas);
                    let (falsos, suspeitos) = c.ruins.iter().fold((0, 0), |a, (_, l)| {
                        if l.veredito == core_pipeline::espectro::Veredito::ComPerdas { (a.0 + 1, a.1) } else { (a.0, a.1 + 1) }
                    });
                    let msg = if falsos + suspeitos == 0 {
                        trf!("Conferidas {a0}: todas sem perda de verdade", a0 = c.feitos)
                    } else {
                        trf!("Conferidas {a0}: {a1} FLAC falsos e {a2} suspeitos", a0 = c.feitos, a1 = falsos, a2 = suspeitos)
                    };
                    me.avisar(msg, falsos > 0);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn parar_conferencia(&mut self) {
        if let Some(c) = self.conferencia.as_ref() {
            c.cancelar.store(true, Ordering::Relaxed);
        }
    }
}
