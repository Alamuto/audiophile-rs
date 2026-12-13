//! Retorno R9, item 16: conferir se as músicas sem perda da coleção são de verdade (o detector de FLAC
//! falso da esteira, arquivo por arquivo, em segundo plano). O resultado fica na tela até fechar o app;
//! a conferência não mexe nos arquivos. Depois dela, cada arquivo (ou todos) pode ser pedido à esteira numa
//! versão sem perdas de verdade, ou buscado à mão no Soulseek; a antiga só sai quando a nova chega e passa
//! na verificação.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use engine::esteira::Comando;
use gpui_kit::{Context, Window};

use crate::app::{Casca, Tela};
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
    /// os arquivos já pedidos à esteira (não pede de novo)
    pub pedidos: HashSet<String>,
    /// a lista inteira (senão só os primeiros [`MOSTRAR`])
    pub todos: bool,
}

/// Quantos arquivos ruins a lista mostra antes de "Mostrar todos".
pub const MOSTRAR: usize = 60;

impl Conferencia {
    /// Os FLAC falsos e os suspeitos que ainda não foram pedidos.
    pub fn a_pedir(&self, suspeitos: bool) -> Vec<String> {
        use core_pipeline::espectro::Veredito as V;
        self.ruins
            .iter()
            .filter(|(c, l)| {
                !self.pedidos.contains(c) && (l.veredito == V::ComPerdas || (suspeitos && l.veredito == V::Suspeito))
            })
            .map(|(c, _)| c.clone())
            .collect()
    }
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
            pedidos: HashSet::new(),
            todos: false,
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
                                V::ComPerdas | V::Suspeito => {
                                    c.ruins.push((a.caminho.to_string_lossy().into_owned(), l))
                                }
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
                    c.ruins
                        .sort_by_key(|(_, l)| l.veredito != core_pipeline::espectro::Veredito::ComPerdas);
                    let (falsos, suspeitos) = c.ruins.iter().fold((0, 0), |a, (_, l)| {
                        if l.veredito == core_pipeline::espectro::Veredito::ComPerdas {
                            (a.0 + 1, a.1)
                        } else {
                            (a.0, a.1 + 1)
                        }
                    });
                    let msg = if falsos + suspeitos == 0 {
                        trf!("Conferidas {a0}: todas sem perda de verdade", a0 = c.feitos)
                    } else {
                        trf!(
                            "Conferidas {a0}: {a1} FLAC falsos e {a2} suspeitos",
                            a0 = c.feitos,
                            a1 = falsos,
                            a2 = suspeitos
                        )
                    };
                    me.avisar(msg, falsos > 0);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// O que falta para a esteira pedir sozinha (None: pronta).
    fn falta_para_pedir(&self) -> Option<&'static str> {
        if !self.motor.esteira_ligada() {
            Some(tr!("A esteira está desligada"))
        } else if !self.slsk.conectado() {
            Some(tr!("O Soulseek não está conectado"))
        } else {
            None
        }
    }

    /// Pede à esteira uma versão sem perdas de verdade destes arquivos (os já pedidos ficam de fora). Com a
    /// esteira parada, um arquivo só abre a busca do Soulseek para escolher à mão.
    pub fn melhorar_conferidos(&mut self, caminhos: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let ja = self.conferencia.as_ref().map(|c| c.pedidos.clone()).unwrap_or_default();
        let novos: Vec<String> = caminhos.iter().filter(|c| !ja.contains(*c)).cloned().collect();
        if novos.is_empty() {
            self.avisar(tr!("Já pedido à esteira: acompanhe na tela Esteira"), false);
            return;
        }
        if let Some(falta) = self.falta_para_pedir() {
            if let [um] = &novos[..] {
                self.avisar(
                    trf!("{falta}: abrindo a busca do Soulseek para você escolher", falta = falta),
                    false,
                );
                self.buscar_conferido_no_slsk(um, window, cx);
            } else {
                self.avisar(
                    trf!("{falta}: ligue a esteira e conecte ao Soulseek", falta = falta),
                    true,
                );
            }
            return;
        }
        let arquivos: Vec<PathBuf> = novos.iter().map(PathBuf::from).collect();
        if !self.motor.esteira(Comando::MelhorarComPerdas(arquivos, false)) {
            self.avisar(tr!("A esteira não respondeu; tente de novo"), true);
            return;
        }
        if let Some(c) = self.conferencia.as_mut() {
            c.pedidos.extend(novos.iter().cloned());
        }
        self.avisar(
            trf!(
                "Procurando versão sem perdas de {a0}: a antiga só sai quando a nova chegar e passar na verificação (acompanhe na tela Esteira)",
                a0 = crate::slsk_ui::plural(novos.len(), tr!("arquivo"), tr!("arquivos"))
            ),
            false,
        );
        self.esteira.sujo = true;
        cx.notify();
    }

    /// Abre a busca do Soulseek com o artista e o título do arquivo, para escolher a fonte à mão.
    pub fn buscar_conferido_no_slsk(&mut self, caminho: &str, window: &mut Window, cx: &mut Context<Self>) {
        let f = core_pipeline::esteira::faixa_do_arquivo(std::path::Path::new(caminho));
        let artista = if f.artista_faixa.trim().is_empty() {
            &f.artista
        } else {
            &f.artista_faixa
        };
        let consulta = format!("{artista} {}", core_pipeline::esteira::titulo_de_busca(&f.titulo))
            .trim()
            .to_owned();
        self.ir(Tela::Soulseek);
        self.executar_slsk(&crate::slsk_ui::AcaoSlsk::BuscarTermo(consulta), window, cx);
    }

    /// Copia a lista dos arquivos ruins (veredito, motivo e caminho, um por linha).
    pub fn copiar_conferidos(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.conferencia.as_ref() else {
            return;
        };
        let texto = c
            .ruins
            .iter()
            .map(|(caminho, l)| {
                let (_, rotulo, porque, _) = l.selo();
                format!("{rotulo}\t{porque}\t{caminho}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let n = c.ruins.len();
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(texto));
        self.avisar(
            trf!(
                "Lista copiada: {a0}",
                a0 = crate::slsk_ui::plural(n, tr!("arquivo"), tr!("arquivos"))
            ),
            false,
        );
    }

    pub fn parar_conferencia(&mut self) {
        if let Some(c) = self.conferencia.as_ref() {
            c.cancelar.store(true, Ordering::Relaxed);
        }
    }
}
