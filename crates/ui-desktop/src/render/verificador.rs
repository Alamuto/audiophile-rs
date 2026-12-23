//! A tela Verificador: solte um arquivo e veja se ele é sem perdas de verdade, com o espectro inteiro.

use core_pipeline::espectrograma::Espectrograma;

use super::colecao::plural;
use super::plugins::etiqueta;
use super::*;
use crate::slsk_ui::Laudinho;
use crate::verificador_ui::{AcaoVerificador, Item, Resultado};
use gpui_kit::uniform_list;

/// Altura do espectro desenhado.
const ALTO: f32 = 300.0;
/// Largura da coluna dos kHz.
const EIXO: f32 = 52.0;
/// Altura de uma linha da lista.
const LINHA: f32 = 44.0;
/// O que a tela gasta fora da lista com um arquivo aberto, e o mínimo da lista.
const FORA: f32 = 690.0;
const LISTA_MIN: f32 = LINHA * 5.0;
const TIQUE: std::time::Duration = std::time::Duration::from_millis(50);

fn a(x: AcaoVerificador) -> Acao {
    Acao::Verificador(x)
}

fn tom_do(l: &Laudinho, v: &V) -> Cor {
    match l.selo().3 {
        0 => t().tom_ok,
        1 => t().tom_aviso,
        2 => t().tom_erro,
        _ => v.p.text_muted,
    }
}

/// As linhas do eixo dos kHz que cabem até `nyquist`.
fn marcas_khz(nyquist: f32) -> Vec<f32> {
    let passo = if nyquist > 60_000.0 {
        20_000.0
    } else if nyquist > 30_000.0 {
        10_000.0
    } else {
        5_000.0
    };
    (0..)
        .map(|i| i as f32 * passo)
        .take_while(|f| *f <= nyquist * 0.97)
        .collect()
}

impl Casca {
    pub(super) fn tela_verificador(&mut self, p: f32, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let vazio = self.verificador.itens.is_empty();
        let escolher = self.botao(
            "verif_escolher",
            Some("folder-open"),
            tr!("Escolher arquivos"),
            vazio,
            v,
            cx,
            a(AcaoVerificador::Escolher),
        );
        let pasta = self.botao(
            "verif_pasta_toda",
            Some("folder-search"),
            tr!("Escolher pasta"),
            false,
            v,
            cx,
            a(AcaoVerificador::EscolherPasta),
        );
        let escolher = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .when(self.verificador.procurando > 0, |d| d.child(Self::girando(16.0, v)))
            .child(pasta)
            .child(escolher);
        let mut topo = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(px(12.0))
            .child(Self::cabecalho_flex(
                tr!("Verificador"),
                tr!("Veja se um arquivo é sem perdas de verdade, de qualquer pasta. Nada é alterado."),
                v,
            ));
        let mut corpo = div().w_full().flex().flex_col().gap(px(20.0)).pb(px(48.0));
        if vazio {
            let area = self.verificador_vazio(escolher.into_any_element(), v);
            corpo = corpo
                .child(Self::entrar(topo, 0, p))
                .child(Self::entrar(div().child(area), 1, p));
        } else {
            let limpar = self.botao(
                "verif_limpar",
                Some("x"),
                tr!("Limpar"),
                false,
                v,
                cx,
                a(AcaoVerificador::Limpar),
            );
            topo = topo.child(div().flex().flex_wrap().gap(px(8.0)).child(limpar).child(escolher));
            corpo = corpo
                .child(Self::entrar(topo, 0, p))
                .child(Self::entrar(self.verificador_lista(altura, v, cx), 1, p))
                // com uma pasta, a lista fica em cima: abrir outro arquivo não esconde o lugar dela
                .children(self.verificador_aberto(v, cx).map(|d| Self::entrar(d, 2, p)));
        }
        let acento = v.acento;
        div().size_full().child(
            div()
                .id("verif_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.verificador.rolagem)
                .child(corpo)
                .drag_over::<gpui_kit::ExternalPaths>(move |d, _, _, _| d.bg(hsla(com_alfa(acento, 0.05))))
                .on_drop(cx.listener(|me, p: &gpui_kit::ExternalPaths, w, cx| {
                    me.executar(&a(AcaoVerificador::Abrir(p.paths().to_vec())), w, cx);
                })),
        )
    }

    fn verificador_vazio(&mut self, botao: AnyElement, v: &V) -> Div {
        div()
            .w_full()
            .min_h(px(360.0))
            .rounded(px(t().raio.large))
            .border_1()
            .border_dashed()
            .border_color(hsla(v.p.outline))
            .child(Self::vazio_slsk(
                "scan-search",
                tr!("Solte músicas ou uma pasta aqui"),
                tr!(
                    "Um MP3 convertido para FLAC perde os agudos, e isso aparece no espectro como um corte reto no \
                     alto. O Verificador desenha a faixa inteira e diz o que achou."
                ),
                false,
                Some(botao),
                v,
            ))
    }

    fn cartao_verificador(v: &V) -> Div {
        div()
            .p(px(20.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .gap(px(14.0))
    }

    // ------------------------------------------------------------------ o arquivo aberto

    fn verificador_aberto(&mut self, v: &V, cx: &mut Context<Self>) -> Option<Div> {
        let item = self.verificador.itens.get(self.verificador.sel?)?.clone();
        let pasta = item
            .caminho
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mostrar = self.mini_botao(
            ("verif_pasta", 0),
            "folder-search",
            tr!("Mostrar na pasta"),
            false,
            v,
            cx,
            Acao::MostrarNaPasta(item.caminho.to_string_lossy().into_owned()),
        );
        let mut selos = div().flex().flex_wrap().items_center().gap(px(8.0));
        let mut explica = tr!("Lendo o arquivo inteiro…").to_owned();
        if let Some(r) = &item.resultado {
            let l = Laudinho::de(&r.laudo);
            let sem_perda = core_pipeline::espectro::sem_perdas(&item.caminho);
            if sem_perda {
                selos = selos.child(etiqueta(&l.selo().1, tom_do(&l, v)));
                explica = l.selo().2;
            } else {
                selos = selos.child(etiqueta(tr!("Com perdas"), v.p.text_muted));
                explica = tr!("Este formato já é com perdas: o corte nos agudos é normal nele.").to_owned();
            }
            selos = selos.child(Self::selo_integridade(r));
            for x in Self::detalhes_do_laudo(r) {
                selos = selos.child(etiqueta(&x, v.p.text_muted));
            }
            if let Some(n) = Self::nota_do_laudo(r) {
                explica = format!("{explica}. {n}");
            }
            if !r.conferido.ok && !r.conferido.problema.is_empty() {
                explica = format!("{explica}. {}", r.conferido.problema);
            }
        } else {
            selos = selos.child(Self::girando(16.0, v));
        }
        let titulo = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(tipo(div(), t().tipo.headline).truncate().child(item.nome()))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .text_color(v.tenue())
                            .truncate()
                            .child(pasta),
                    ),
            )
            .child(mostrar);
        let corte = item.resultado.as_ref().and_then(|r| r.laudo.corte_hz);
        Some(
            Self::cartao_verificador(v)
                .child(titulo)
                .child(selos)
                .child(self.verificador_espectro(corte, v, cx))
                .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(explica)),
        )
    }

    fn selo_integridade(r: &Resultado) -> Div {
        if !r.conferido.ok {
            etiqueta(tr!("Arquivo danificado"), t().tom_erro)
        } else if r.conferido.sem_verificar {
            etiqueta(tr!("Integridade não conferida"), t().tom_aviso)
        } else {
            etiqueta(tr!("Arquivo íntegro"), t().tom_ok)
        }
    }

    fn detalhes_do_laudo(r: &Resultado) -> Vec<String> {
        let khz = |hz: u32| format!("{} kHz", f64::from(hz) / 1000.0);
        [
            r.laudo.bits.map(|b| format!("{b} bits")),
            r.laudo.taxa.map(khz),
            r.laudo
                .corte_hz
                .map(|c| trf!("corte em {a0_f} kHz", a0_f = format!("{:.1}", f64::from(c) / 1000.0))),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Bits que o arquivo diz ter e não usa.
    fn nota_do_laudo(r: &Resultado) -> Option<String> {
        let (b, u) = (r.laudo.bits?, r.laudo.bits_usados?);
        (b > 16 && u > 0 && u <= 16).then(|| trf!("Diz ter {b} bits, mas só usa {u}", b = b, u = u))
    }

    fn verificador_espectro(&mut self, corte: Option<u32>, v: &V, cx: &mut Context<Self>) -> Div {
        let imagem = self.verificador_imagem();
        let k = self.v("verif_img", 1.0).clamp(0.0, 1.0);
        let dados = self.verificador.desenho.as_ref().map(|d| d.dados.clone());
        let caixa = div()
            .h(px(ALTO))
            .w_full()
            .rounded(px(t().raio.medium))
            .overflow_hidden()
            .bg(hsla(v.p.surface));
        match (dados, imagem) {
            (Some(Ok(e)), Some(i)) => Self::espectro_com_eixos(&e, i, corte, k, v),
            (Some(Err(e)), _) => {
                let motivo = trf!("Não deu para desenhar o espectro: {e}", e = i18n::traduzir(&e));
                div().child(
                    caixa
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(10.0))
                        .child(ico("circle-alert", 18.0, hsla(t().tom_erro)))
                        .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(motivo)),
                )
            }
            _ => {
                // o brilho corre pela área enquanto o arquivo é lido
                let pulso = if self.reduzido {
                    0.5
                } else {
                    self.agendar_tique(TIQUE, cx);
                    pulso_lento()
                };
                div().child(
                    caixa
                        .bg(v.ac_a(0.04 + 0.06 * pulso))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(10.0))
                        .child(ico("audio-waveform", 18.0, v.ac_a(0.4 + 0.6 * pulso)))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .text_color(v.fraco())
                                .child(tr!("Desenhando o espectro…")),
                        ),
                )
            }
        }
    }

    fn espectro_com_eixos(e: &Espectrograma, i: Arc<gpui_kit::RenderImage>, corte: Option<u32>, k: f32, v: &V) -> Div {
        let nyquist = e.taxa as f32 / 2.0;
        let y = |hz: f32| ALTO * (1.0 - hz / nyquist);
        let mut eixo = div().relative().w(px(EIXO)).h(px(ALTO)).flex_none();
        let mut quadro = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(ALTO))
            .rounded(px(t().raio.medium))
            .overflow_hidden()
            .child(img(i).size_full().object_fit(ObjectFit::Fill).opacity(k));
        for hz in marcas_khz(nyquist) {
            eixo = eixo.child(
                tipo(div(), t().tipo.micro)
                    .absolute()
                    .right(px(8.0))
                    .top(px((y(hz) - 7.0).clamp(0.0, ALTO - 14.0)))
                    .text_color(v.tenue())
                    .child(format!("{} kHz", hz / 1000.0)),
            );
            if hz > 0.0 {
                quadro = quadro.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(y(hz)))
                        .h(px(1.0))
                        .bg(hsla(com_alfa(v.p.text, 0.08))),
                );
            }
        }
        if let Some(c) = corte.map(|c| c as f32).filter(|c| *c < nyquist) {
            let tom = hsla(t().tom_erro);
            quadro = quadro
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(y(c)))
                        .h(px(2.0))
                        .w(relative(k))
                        .bg(tom),
                )
                .child(
                    tipo(div(), t().tipo.micro)
                        .absolute()
                        .right(px(8.0))
                        .top(px((y(c) - 22.0).max(4.0)))
                        .px(px(7.0))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(tom)
                        .text_color(gpui_kit::white())
                        .font_weight(peso(600.0))
                        .opacity(k)
                        .child(trf!("corte em {a0_f} kHz", a0_f = format!("{:.1}", c / 1000.0))),
                );
        }
        let tempos = (0..5).map(|n| {
            tipo(div(), t().tipo.micro)
                .text_color(v.tenue())
                .child(tempo(e.duracao * f64::from(n) / 4.0))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().flex().child(eixo).child(quadro))
            .child(div().pl(px(EIXO)).flex().justify_between().children(tempos))
    }

    // ------------------------------------------------------------------ a lista

    fn verificador_lista(&mut self, altura: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let (feitos, total) = (self.verificador.feitos(), self.verificador.itens.len());
        let ruins = self.verificador.itens.iter().filter(|i| i.com_problema()).count();
        let conta = if feitos < total {
            let c = trf!("{a0} de {a1} conferidos", a0 = feitos, a1 = total);
            if ruins == 0 {
                c
            } else {
                format!("{c} · {}", trf!("{n} com problema", n = ruins))
            }
        } else if ruins == 0 {
            trf!(
                "{a0} · nenhum problema",
                a0 = plural(total, tr!("arquivo"), tr!("arquivos"))
            )
        } else {
            trf!(
                "{a0} · {a1} com problema",
                a0 = plural(total, tr!("arquivo"), tr!("arquivos")),
                a1 = ruins
            )
        };
        let mut lista = div()
            .w_full()
            .p(px(6.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)));
        let visiveis = self.verificador.visiveis();
        if visiveis.is_empty() {
            let nada = if feitos < total {
                tr!("Nenhum problema até agora")
            } else {
                tr!("Nenhum arquivo com problema")
            };
            lista = lista.child(
                tipo(div(), t().tipo.callout)
                    .p(px(18.0))
                    .text_color(v.fraco())
                    .child(nada),
            );
        } else {
            let alto = (visiveis.len() as f32 * LINHA).min((altura - FORA).max(LISTA_MIN));
            let vv = *v;
            let linhas = uniform_list(
                "verif_lista",
                visiveis.len(),
                cx.processor(move |me, r: std::ops::Range<usize>, _w, cx| {
                    r.filter_map(|n| {
                        let i = visiveis[n];
                        let item = me.verificador.itens.get(i)?.clone();
                        Some(me.verificador_linha(i, &item, &vv, cx))
                    })
                    .collect()
                }),
            )
            .track_scroll(&self.rolagem("verificador"))
            .size_full();
            lista = lista.child(div().h(px(alto)).child(linhas));
        }
        let mut linha = div().flex().flex_wrap().items_center().gap(px(12.0)).child(
            tipo(div(), t().tipo.callout)
                .flex_1()
                .text_color(v.fraco())
                .child(conta),
        );
        if ruins > 0 || self.verificador.so_problemas {
            let so = self.verificador.so_problemas;
            linha = linha.child(self.segmentos(
                "verif_quais",
                &[("", "Todos"), ("", "Com problema")],
                usize::from(so),
                90.0,
                vec![
                    a(AcaoVerificador::SoProblemas(false)),
                    a(AcaoVerificador::SoProblemas(true)),
                ],
                v,
                cx,
            ));
        }
        if feitos < total && total > 1 {
            let (icone, rotulo, acao) = if self.verificador.parado {
                ("play", tr!("Continuar"), AcaoVerificador::Continuar)
            } else {
                ("pause", tr!("Parar"), AcaoVerificador::Parar)
            };
            linha = linha.child(self.botao("verif_parar", Some(icone), rotulo, false, v, cx, a(acao)));
        }
        let barra = (feitos < total && total > 1).then(|| {
            div().h(px(4.0)).w_full().rounded_full().bg(v.ac_a(0.14)).child(
                div()
                    .h_full()
                    .w(relative(feitos as f32 / total as f32))
                    .rounded_full()
                    .bg(v.ac()),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(linha)
            .children(barra)
            .child(lista)
    }

    fn verificador_linha(&mut self, i: usize, item: &Item, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let sel = self.verificador.sel == Some(i);
        let hk = format!("h_verif{i}");
        let h = self.v(&hk, 0.0);
        let sem_perda = core_pipeline::espectro::sem_perdas(&item.caminho);
        let (simbolo, texto) = match &item.resultado {
            None if self.verificador.conferindo.as_ref() == Some(&item.caminho) => {
                (Self::girando(16.0, v).into_any_element(), tr!("Conferindo…").to_owned())
            }
            None => (
                ico("clock", 16.0, v.tenue()).into_any_element(),
                tr!("Na fila").to_owned(),
            ),
            Some(r) if !r.conferido.ok => (
                ico("shield-x", 16.0, hsla(t().tom_erro)).into_any_element(),
                tr!("Arquivo danificado").to_owned(),
            ),
            Some(_) if !sem_perda => (
                ico("music", 16.0, v.fraco()).into_any_element(),
                tr!("Com perdas").to_owned(),
            ),
            Some(r) => {
                let l = Laudinho::de(&r.laudo);
                let (icone, rotulo, ..) = l.selo();
                (ico(icone, 16.0, hsla(tom_do(&l, v))).into_any_element(), rotulo)
            }
        };
        let tirar = self
            .mini_botao(
                ("verif_tirar", i),
                "x",
                tr!("Tirar da lista"),
                false,
                v,
                cx,
                a(AcaoVerificador::Tirar(i)),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        div()
            .id(("verif_linha", i))
            .w_full()
            .h(px(LINHA))
            .px(px(12.0))
            .rounded(px(t().raio.medium))
            .flex()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .bg(if sel {
                v.ac_a(0.12)
            } else {
                hsla(com_alfa(v.p.text, 0.045 * h))
            })
            .botao_a11y(item.nome())
            .child(simbolo)
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(item.nome()),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .flex_none()
                    .text_color(v.tenue())
                    .child(texto),
            )
            .child(tirar)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&a(AcaoVerificador::Ver(i)), w, cx)))
    }
}

#[cfg(test)]
mod testes {
    use super::marcas_khz;

    #[test]
    fn o_eixo_tem_poucas_marcas_em_qualquer_amostragem() {
        assert_eq!(marcas_khz(22_050.0), [0.0, 5_000.0, 10_000.0, 15_000.0, 20_000.0]);
        for n in [24_000.0, 48_000.0, 96_000.0, 192_000.0] {
            assert!((4..=10).contains(&marcas_khz(n).len()), "{n}");
        }
    }
}
