//! "Procurar letras" em massa (Configurações → Serviços): todas as faixas sem o tempo das palavras, ou só as
//! que não têm letra nenhuma. Roda por trás, com progresso, "Cancelar" e o resumo no fim. A procura é do
//! motor (`engine::letras`): plugins de letra primeiro, depois o LRCLIB; nada vai para os arquivos.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use engine::letras::Progresso;

use crate::render::*;
use crate::telas::config::desenho::Linha;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoLetras {
    /// Começa a procura (`true`: só as faixas sem letra nenhuma).
    Procurar(bool),
    Cancelar,
}

fn resumo(p: &Progresso) -> String {
    let n = |a: &std::sync::atomic::AtomicUsize| a.load(Ordering::Relaxed) as u64;
    let mut partes = vec![
        trf!("{a0} sincronizadas novas", a0 = formatar_num(n(&p.sincronizadas))),
        trf!("{a0} ganharam palavra por palavra", a0 = formatar_num(n(&p.palavras))),
        trf!("{a0} sem tempos", a0 = formatar_num(n(&p.simples))),
        trf!("{a0} sem letra melhor", a0 = formatar_num(n(&p.sem))),
    ];
    if n(&p.sugeridas) > 0 {
        partes.push(trf!(
            "{a0} para conferir em Verificações",
            a0 = formatar_num(n(&p.sugeridas))
        ));
    }
    if n(&p.ja_tinham) > 0 {
        partes.push(trf!("{a0} já tinham", a0 = formatar_num(n(&p.ja_tinham))));
    }
    partes.join(" · ")
}

impl Casca {
    pub(crate) fn executar_letras(&mut self, a: &AcaoLetras, cx: &mut Context<Self>) {
        match a {
            AcaoLetras::Procurar(so_sem_letra) => {
                if self
                    .servicos
                    .letras_massa
                    .as_ref()
                    .is_some_and(|p| !p.fim.load(Ordering::Relaxed))
                {
                    return;
                }
                let p = Arc::new(Progresso::default());
                self.servicos.letras_massa = Some(p.clone());
                self.servicos.letras_resumo = None;
                let motor = self.motor.clone();
                let so = *so_sem_letra;
                let p2 = p.clone();
                std::thread::Builder::new()
                    .name("letras".into())
                    .spawn(move || motor.procurar_letras(so, &p2))
                    .ok();
                // a tela acompanha o andamento até acabar
                cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_millis(400)).await;
                        let fim = p.fim.load(Ordering::Relaxed);
                        let ok = this
                            .update(cx, |me, cx| {
                                if fim {
                                    me.fim_das_letras(&p);
                                }
                                cx.notify();
                            })
                            .is_ok();
                        if fim || !ok {
                            break;
                        }
                    }
                })
                .detach();
            }
            AcaoLetras::Cancelar => {
                if let Some(p) = &self.servicos.letras_massa {
                    p.cancelar.store(true, Ordering::Relaxed);
                }
            }
        }
        cx.notify();
    }

    fn fim_das_letras(&mut self, p: &Progresso) {
        let parou = p.parou.trava().clone();
        let r = resumo(p);
        let texto = if let Some(e) = parou {
            trf!("Parou sem internet ({e}). {r}", e = e, r = r)
        } else if p.cancelar.load(Ordering::Relaxed) {
            trf!("Cancelada. {r}", r = r)
        } else {
            r
        };
        let ganharam = std::mem::take(&mut *p.ganharam.trava());
        if ganharam.is_empty() {
            self.avisar(texto.clone(), false);
        } else {
            self.avisar_com_desfazer(texto.clone(), Acao::LetraPorLinha(ganharam));
        }
        self.servicos.letras_resumo = Some(texto);
        self.servicos.letras_massa = None;
        // a letra da faixa tocando pode ter mudado
        self.letra.atual = None;
    }

    /// A linha do bloco "Letras" nas Configurações → Serviços.
    pub(crate) fn linha_letras_massa(&mut self, ds: &mut Desenho) -> Linha {
        let v = ds.v;
        let lrclib = self.motor.config().servicos.baixar_letras;
        let plugins = !self.motor.plugins().ativos(engine::plugins::Tipo::Letras).is_empty();
        let fontes = match (plugins, lrclib) {
            (true, true) => tr!("Plugins de letra primeiro, depois o LRCLIB"),
            (true, false) => tr!("Só os plugins de letra (a busca no LRCLIB está desligada)"),
            (false, true) => tr!("No LRCLIB (instale um plugin de letra para procurar nele antes)"),
            (false, false) => tr!("Ligue as letras da internet ou instale um plugin de letra"),
        };
        let rodando = self
            .servicos
            .letras_massa
            .clone()
            .filter(|p| !p.fim.load(Ordering::Relaxed));
        let el: AnyElement = match rodando {
            Some(p) => {
                let total = p.total.load(Ordering::Relaxed);
                let feitas = p.feitas.load(Ordering::Relaxed);
                let frac = if total == 0 { 0.0 } else { feitas as f32 / total as f32 };
                let cancelado = p.cancelar.load(Ordering::Relaxed);
                let cancelar = self.botao(
                    "letras_cancelar",
                    Some("x"),
                    if cancelado {
                        tr!("Cancelando…")
                    } else {
                        tr!("Cancelar")
                    },
                    false,
                    ds,
                    Acao::Letras(AcaoLetras::Cancelar),
                );
                div()
                    .id("letras_progresso")
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_features(tnum())
                                    .child(trf!(
                                        "Procurando {a0} de {a1} · {a2}",
                                        a0 = formatar_num(feitas as u64),
                                        a1 = formatar_num(total as u64),
                                        a2 = resumo(&p)
                                    )),
                            )
                            .child(cancelar),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(hsla(com_alfa(v.p.text, 0.10)))
                            .child(div().h_full().w(relative(frac)).rounded_full().bg(v.ac())),
                    )
                    .into_any_element()
            }
            None => {
                let pode = lrclib || plugins;
                let todas = self.botao(
                    "letras_todas",
                    Some("text-search"),
                    tr!("Todas as que podem melhorar"),
                    true,
                    ds,
                    Acao::Letras(AcaoLetras::Procurar(false)),
                );
                let faltam = self.botao(
                    "letras_faltam",
                    None,
                    tr!("Só as que faltam"),
                    false,
                    ds,
                    Acao::Letras(AcaoLetras::Procurar(true)),
                );
                let (todas, faltam) = if pode {
                    (todas.into_any_element(), faltam.into_any_element())
                } else {
                    let porque = tr!("Ligue as letras da internet ou instale um plugin de letra");
                    (
                        Self::desligado("letras_todas_off", todas, porque).into_any_element(),
                        Self::desligado("letras_faltam_off", faltam, porque).into_any_element(),
                    )
                };
                div()
                    .id("letras_botoes")
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(div().flex().flex_wrap().gap(px(8.0)).child(todas).child(faltam))
                    .when_some(self.servicos.letras_resumo.clone(), |d, r| {
                        d.child(
                            tipo(div(), t().tipo.caption)
                                .font_features(tnum())
                                .text_color(v.fraco())
                                .child(trf!("Última procura: {r}", r = r)),
                        )
                    })
                    .into_any_element()
            }
        };
        // o cabeçalho é o de qualquer linha das configurações; os botões (ou o andamento) vêm embaixo
        let cab = self.linha_cfg(
            Rotulo::novo("letras_massa", "text-search", tr!("Procurar letras"), fontes),
            None,
            None,
            ds,
        );
        Linha {
            titulo: cab.titulo,
            sub: cab.sub,
            el: div()
                .flex()
                .flex_col()
                .child(cab.el)
                .child(div().pl(px(50.0)).pr(px(10.0)).pb(px(8.0)).child(el))
                .into_any_element(),
        }
    }
}
