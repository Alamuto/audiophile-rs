//! O tutorial (AFAZERES §4): a lista dos cinco passos com as dúvidas rápidas, o cartão que acompanha a pessoa nas
//! outras telas, o destaque do botão certo, as ajudas curtas e os convites (boas-vindas e Início).

use std::time::Duration;

use engine::guia::{Fatos, Passo, Situacao};

use super::playlists::{Estilo, l};
use super::slsk::AMBAR;
use super::*;
use crate::guia_ui::{AcaoGuia, BotaoGuia, Destino, TomGuia, Topico, equivalencias};
use crate::listas::AcaoLista;

/// Largura da coluna.
const LARGURA: f32 = 720.0;
/// Largura do cartão que acompanha.
const LARGURA_ACOMP: f32 = 340.0;
/// Altura que ele costuma ter, com folga.
const ALTURA_ACOMP: f32 = 200.0;
const ALTURA_CURTO: f32 = 72.0;
const N: usize = Passo::TODOS.len();

fn g(a: AcaoGuia) -> Acao {
    Acao::Guia(a)
}

fn titulo(p: Passo) -> &'static str {
    match p {
        Passo::Spotify => tr!("Trazer do Spotify"),
        Passo::Conta => tr!("De onde vem a música"),
        Passo::Compartilhar => tr!("Compartilhar no Soulseek"),
        Passo::Baixar => tr!("Primeiro download"),
        Passo::Celular => tr!("Ouvir no celular"),
    }
}

/// Por que vale a pena, em uma frase.
fn porque(p: Passo) -> &'static str {
    match p {
        Passo::Spotify => tr!("Assim você começa com as suas curtidas e playlists, e não do zero."),
        Passo::Conta => {
            tr!(
                "O app baixa por dois caminhos: os plugins que você instalar e o Soulseek. Basta um, e dá para usar os dois."
            )
        }
        Passo::Compartilhar => {
            tr!(
                "A rede só existe porque as pessoas compartilham, e muita gente só deixa baixar quem também compartilha."
            )
        }
        Passo::Baixar => tr!("Faça o caminho inteiro uma vez, do pedido até tocar, para ver como funciona."),
        Passo::Celular => tr!("O celular toca a sua coleção inteira, sem baixar, e guarda as que você mais ouve."),
    }
}

/// O que fazer quando não dá.
fn se_nao_der(p: Passo) -> &'static str {
    match p {
        Passo::Spotify => tr!("O arquivo não apareceu? Solte-o em cima da tela do Spotify."),
        Passo::Conta => {
            tr!(
                "O app não vem com plugins: instale só os de quem você confia. No Soulseek, o passo se marca quando alguém responde à busca."
            )
        }
        Passo::Compartilhar => {
            tr!("Uma pasta grande demora alguns minutos na primeira leitura. Pode seguir usando o app.")
        }
        Passo::Baixar => {
            tr!("Não sai do lugar? Tente outro resultado, ou o outro caminho: um plugin ou o Soulseek.")
        }
        Passo::Celular => {
            tr!("Não pareou? Deixe os dois no mesmo Wi-Fi, com o app aberto nos dois, e gere um código novo.")
        }
    }
}

fn topico_do(p: Passo) -> Topico {
    match p {
        Passo::Spotify => Topico::Equivalencias,
        Passo::Conta => Topico::Plugins,
        Passo::Compartilhar => Topico::Soulseek,
        Passo::Baixar => Topico::Resultados,
        Passo::Celular => Topico::Ouvir,
    }
}

fn cor_do_tom(tom: TomGuia, v: &V) -> Hsla {
    match tom {
        TomGuia::Bom => hsla(t().tom_ok),
        TomGuia::Andando => v.ac(),
        TomGuia::Atencao => hsla(AMBAR),
        TomGuia::Neutro => v.fraco(),
    }
}

impl Casca {
    // ------------------------------------------------------------------ a tela

    pub(super) fn tela_guia(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        self.guia_ao_mostrar(cx);
        self.guia_rolar_ao_passo(cx);
        let f = self.guia_fatos();
        let pronto = f.completo();
        let topo = Self::cabecalho(
            tr!("Tutorial"),
            if pronto {
                tr!("Você já fez os cinco passos. Dá para rever qualquer um quando quiser.")
            } else {
                tr!("Cinco passos, feitos nas telas de verdade. O app marca sozinho o que deu certo.")
            },
            v,
        );
        let mut corpo = div().flex().flex_col();
        if self.guia.banco.is_some() {
            let aberto = self.guia_aberto(&f);
            let progresso = self.guia_progresso(&f, v);
            let mut passos = Self::guia_caixa(v);
            for (i, q) in Passo::TODOS.into_iter().enumerate() {
                let linha = self.guia_passo(i, q, &f, aberto == Some(q), v, cx);
                passos = passos.child(
                    div()
                        .when(i > 0, |d| d.border_t_1().border_color(v.borda()))
                        .child(linha),
                );
            }
            corpo = corpo
                .gap(px(20.0))
                .child(Self::entrar(progresso, 1, p))
                .child(Self::entrar(passos, 2, p));
        }
        let ajudas = self.guia_ajudas(v, cx);
        let opinar = self.guia_opinar(v, cx);
        div().size_full().flex().flex_col().child(
            div()
                .id("guia_rola")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .track_scroll(&self.guia.rolagem)
                .child(
                    div()
                        .w_full()
                        .max_w(px(LARGURA))
                        .flex()
                        .flex_col()
                        .gap(px(20.0))
                        .pb(px(48.0))
                        .child(Self::entrar(topo, 0, p))
                        .child(corpo)
                        .child(Self::entrar(ajudas, 3, p))
                        .child(Self::entrar(opinar, 4, p)),
                ),
        )
    }

    /// Numa janela baixa, o passo que se abriu pode ficar fora da vista: rola só o que falta.
    fn guia_rolar_ao_passo(&mut self, cx: &mut Context<Self>) {
        if !self.guia.mostrar_passo {
            return;
        }
        if let Some(b) = self.guia.caixa_passo.get()
            && self.v("guia_abre", 1.0) > 0.98
        {
            self.guia.mostrar_passo = false;
            let (r, folga) = (&self.guia.rolagem, 16.0);
            let area = r.bounds();
            let (topo, fim) = (
                f32::from(b.origin.y) - f32::from(area.origin.y) - folga,
                f32::from(b.origin.y + b.size.height) - f32::from(area.origin.y + area.size.height) + folga,
            );
            // o começo do passo manda, se ele for maior que a janela
            let anda = if topo < 0.0 { topo } else { fim.clamp(0.0, topo) };
            if anda != 0.0 {
                let max = f32::from(r.max_offset().y);
                r.set_offset(point(px(0.0), px((f32::from(r.offset().y) - anda).clamp(-max, 0.0))));
            }
        }
        cx.notify();
    }

    fn guia_caixa(v: &V) -> Div {
        div()
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface))
            .border_1()
            .border_color(v.borda())
            .overflow_hidden()
            .flex()
            .flex_col()
    }

    /// Cinco traços que se enchem, e quantos já foram.
    fn guia_progresso(&mut self, f: &Fatos, v: &V) -> Div {
        let mut tracos = div().flex_1().flex().gap(px(6.0));
        for (i, q) in Passo::TODOS.into_iter().enumerate() {
            let k = format!("guia_tr{i}");
            self.alvo(&k, "smooth", if f.situacao(q).resolvido() { 1.0 } else { 0.0 });
            let a = self.v(&k, 0.0).clamp(0.0, 1.0);
            tracos = tracos.child(
                div()
                    .flex_1()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(hsla(com_alfa(v.p.text, 0.10)))
                    .child(div().h_full().rounded_full().bg(v.ac()).w(gpui_kit::relative(a))),
            );
        }
        div().flex().items_center().gap(px(14.0)).child(tracos).child(
            tipo(div(), t().tipo.callout)
                .flex_none()
                .text_color(v.fraco())
                .font_weight(peso(600.0))
                .child(trf!("{a} de {b}", a = f.resolvidos(), b = N)),
        )
    }

    /// O círculo do passo: número, feito, pulado ou atenção.
    fn guia_bola(&mut self, i: usize, sit: Situacao, v: &V) -> Div {
        let ok = self.v(&format!("guia_ok{i}"), 1.0);
        let (fundo, borda, dentro) = match sit {
            Situacao::Feito => (
                hsla(com_alfa(t().tom_ok, 0.16)),
                hsla(com_alfa(t().tom_ok, 0.0)),
                ico("check", 16.0 * ok.clamp(0.2, 1.3), hsla(t().tom_ok)).into_any_element(),
            ),
            Situacao::Atencao => (
                hsla(com_alfa(AMBAR, 0.16)),
                hsla(com_alfa(AMBAR, 0.0)),
                ico("circle-alert", 16.0, hsla(AMBAR)).into_any_element(),
            ),
            Situacao::Pulado => (
                hsla(com_alfa(v.p.text, 0.06)),
                v.borda(),
                ico("minus", 14.0, v.tenue()).into_any_element(),
            ),
            Situacao::Falta => (
                hsla(com_alfa(v.p.text, 0.0)),
                v.borda(),
                tipo(div(), t().tipo.callout)
                    .font_weight(peso(700.0))
                    .text_color(v.fraco())
                    .child((i + 1).to_string())
                    .into_any_element(),
            ),
        };
        div()
            .size(px(30.0))
            .flex_none()
            .rounded_full()
            .bg(fundo)
            .border_1()
            .border_color(borda)
            .flex()
            .items_center()
            .justify_center()
            .child(dentro)
    }

    fn guia_passo(&mut self, i: usize, q: Passo, f: &Fatos, aberto: bool, v: &V, cx: &mut Context<Self>) -> Div {
        let sit = f.situacao(q);
        let (tom, frase) = self.guia_frase(q, f);
        let bola = self.guia_bola(i, sit, v);
        let hk = format!("h_guia_p{i}");
        let h = self.v(&hk, 0.0);
        let resumo = match sit {
            Situacao::Feito => tr!("Feito"),
            Situacao::Pulado => tr!("Pulado"),
            Situacao::Atencao => tr!("Precisa de atenção"),
            Situacao::Falta => "",
        };
        let cabeca = div()
            .id(("guia_passo", i))
            .px(px(18.0))
            .py(px(14.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .cursor_pointer()
            .bg(hsla(com_alfa(v.p.text, 0.03 * h)))
            .botao_a11y(titulo(q))
            .child(bola)
            .child(
                tipo(div(), t().tipo.body)
                    .flex_1()
                    .min_w_0()
                    .font_weight(peso(600.0))
                    .text_color(if sit.resolvido() && !aberto {
                        v.fraco()
                    } else {
                        v.texto()
                    })
                    .child(titulo(q)),
            )
            .when(!resumo.is_empty(), |d| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .flex_none()
                        .text_color(if sit == Situacao::Atencao { v.texto() } else { v.tenue() })
                        .child(resumo),
                )
            })
            .child(ico(
                if aberto { "chevron-down" } else { "chevron-right" },
                16.0,
                v.tenue(),
            ))
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&g(AcaoGuia::Passo(q)), w, cx)));
        let mut d = div().flex().flex_col().child(cabeca);
        if aberto {
            let k = self.v("guia_abre", 1.0).clamp(0.0, 1.0);
            let dentro = self.guia_passo_dentro(q, f, sit, (tom, frase), v, cx);
            let caixa = self.guia.caixa_passo.clone();
            d = d.relative().child(
                canvas(move |b, _, _| caixa.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            );
            d = d.child(
                dentro
                    .pl(px(62.0))
                    .pr(px(18.0))
                    .pb(px(18.0))
                    .opacity(k)
                    .mt(px(-6.0 * (1.0 - k))),
            );
        }
        d
    }

    fn guia_passo_dentro(
        &mut self,
        q: Passo,
        f: &Fatos,
        sit: Situacao,
        (tom, frase): (TomGuia, String),
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut acoes = div().flex().flex_wrap().items_center().gap(px(10.0));
        const IDS: [&str; 3] = ["guia_b0", "guia_b1", "guia_b2"];
        let n_botoes = self.guia_botoes(q, f).len();
        for (i, b) in self.guia_botoes(q, f).into_iter().take(3).enumerate() {
            let BotaoGuia { icone, rotulo, acao } = b;
            let principal = i == 0 && !sit.resolvido();
            acoes = acoes.child(self.botao(IDS[i], Some(icone), rotulo, principal, v, cx, acao));
        }
        let top = topico_do(q);
        let saiba = self.guia_link(
            "guia_saiba",
            "circle-question-mark",
            top.titulo(),
            g(AcaoGuia::Ver(top)),
            v,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(tipo(div(), t().tipo.body).text_color(v.fraco()).child(porque(q)))
            .when(q == Passo::Baixar, |d| d.child(self.guia_caminho(f, v)))
            .child(self.guia_estado(tom, &frase, v, cx))
            .when(n_botoes > 0, |d| d.child(acoes))
            .when(!sit.resolvido() && !(q == Passo::Celular && f.do_banco.pareados > 0), |d| {
                d.child(
                    tipo(div(), t().tipo.caption)
                        .text_color(v.tenue())
                        .child(se_nao_der(q)),
                )
            })
            .when(q == Passo::Celular && f.do_banco.pareados > 0, |d| {
                d.child(Self::guia_dica(
                    "list-checks",
                    tr!(
                        "No celular, toque em qualquer música: ela vem do PC na hora. Em “Baixado no celular” você escolhe o que fica guardado."
                    ),
                    v,
                ))
                .child(Self::guia_dica(
                    "wifi-off",
                    tr!(
                        "Depois, experimente sair do Wi-Fi e tocar uma música. O resultado aparece lá, no tutorial do app."
                    ),
                    v,
                ))
            })
            .child(div().flex().child(saiba))
    }

    fn guia_dica(icone: &'static str, texto: &str, v: &V) -> Div {
        div()
            .flex()
            .items_start()
            .gap(px(10.0))
            .child(div().pt(px(2.0)).child(ico(icone, 15.0, v.ac())))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .text_color(v.fraco())
                    .child(texto.to_owned()),
            )
    }

    /// O que o app está vendo agora, ao vivo.
    fn guia_estado(&mut self, tom: TomGuia, frase: &str, v: &V, cx: &mut Context<Self>) -> Div {
        let c = cor_do_tom(tom, v);
        let simbolo = match tom {
            TomGuia::Andando if self.reduzido => ico("loader-circle", 16.0, c),
            TomGuia::Andando => {
                self.agendar_tique(Duration::from_millis(33), cx);
                Self::girando(16.0, v)
            }
            TomGuia::Bom => ico("circle-check", 16.0, c),
            TomGuia::Atencao => ico("circle-alert", 16.0, c),
            TomGuia::Neutro => ico("arrow-right", 16.0, c),
        };
        div()
            .flex()
            .items_start()
            .gap(px(10.0))
            .child(div().pt(px(2.0)).child(simbolo))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w_0()
                    .text_color(v.texto())
                    .child(frase.to_owned()),
            )
    }

    /// Pedir → Baixar → Arrumar → Tocar, com o trecho atual aceso.
    fn guia_caminho(&mut self, f: &Fatos, v: &V) -> Div {
        let atual = self.guia_estagio(f).trecho();
        let trechos = [
            ("search", tr!("Pedir")),
            ("download", tr!("Baixar")),
            ("workflow", tr!("Arrumar")),
            ("play", tr!("Tocar")),
        ];
        let mut d = div().flex().items_center().gap(px(8.0)).flex_wrap();
        for (i, (icone, nome)) in trechos.into_iter().enumerate() {
            let k = format!("guia_cam{i}");
            self.alvo(&k, "smooth", if i <= atual { 1.0 } else { 0.0 });
            let a = self.v(&k, 0.0).clamp(0.0, 1.0);
            let feito = i < atual;
            if i > 0 {
                d = d.child(div().w(px(18.0)).h(px(2.0)).rounded_full().bg(hsla(cor::misturar(
                    com_alfa(v.p.text, 0.14),
                    v.acento,
                    a,
                ))));
            }
            let c = if i == atual {
                v.ac()
            } else if feito {
                v.fraco()
            } else {
                v.tenue()
            };
            d = d.child(
                div()
                    .h(px(28.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .bg(if i == atual {
                        v.ac_a(0.14 * a)
                    } else {
                        hsla(com_alfa(v.p.text, 0.05))
                    })
                    .child(ico(if feito { "check" } else { icone }, 13.0, c))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .font_weight(peso(600.0))
                            .text_color(if i == atual { v.texto() } else { c })
                            .child(nome),
                    ),
            );
        }
        d
    }

    /// Um texto que leva a algum lugar, sem peso de botão.
    pub(super) fn guia_link(
        &mut self,
        id: &'static str,
        icone: &'static str,
        rotulo: &str,
        acao: Acao,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hk = format!("h_{id}");
        let h = self.v(&hk, 0.0);
        // sem ícone, é um "não" discreto
        let c = if icone.is_empty() {
            hsla(cor::misturar(v.p.text_muted, v.p.text, h))
        } else {
            hsla(cor::misturar(v.p.text_muted, v.acento, 0.5 + 0.5 * h))
        };
        tipo(div(), t().tipo.callout)
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .font_weight(peso(560.0))
            .text_color(c)
            .when(!icone.is_empty(), |d| d.child(ico(icone, 15.0, c)))
            .botao_a11y(rotulo.to_owned())
            .child(rotulo.to_owned())
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&acao, w, cx)))
    }

    /// A ajuda curta no lugar da dúvida.
    pub(super) fn link_ajuda(
        &mut self,
        id: &'static str,
        topico: Topico,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        self.guia_link(
            id,
            "circle-question-mark",
            topico.titulo(),
            g(AcaoGuia::Ver(topico)),
            v,
            cx,
        )
    }

    // ------------------------------------------------------------------ dúvidas

    fn guia_texto_topico(topico: Topico, v: &V) -> Div {
        if topico != Topico::Equivalencias {
            return div().flex().flex_col().gap(px(8.0)).children(
                topico
                    .textos()
                    .into_iter()
                    .map(|x| tipo(div(), t().tipo.callout).text_color(v.fraco()).child(x.to_owned())),
            );
        }
        let mut d = div().flex().flex_col();
        for (i, (la, ca)) in equivalencias().into_iter().enumerate() {
            d = d.child(
                div()
                    .py(px(8.0))
                    .when(i > 0, |d| d.border_t_1().border_color(v.borda()))
                    .flex()
                    .gap(px(16.0))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .w(px(150.0))
                            .flex_none()
                            .text_color(v.tenue())
                            .child(la),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .flex_1()
                            .min_w_0()
                            .text_color(v.texto())
                            .child(ca),
                    ),
            );
        }
        d
    }

    fn guia_ajudas(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let mut caixa = Self::guia_caixa(v);
        for (i, topico) in Topico::TODOS.into_iter().enumerate() {
            let aberto = self.guia.topico == Some(topico);
            let hk = format!("h_guia_t{i}");
            let h = self.v(&hk, 0.0);
            let cabeca = div()
                .id(("guia_topico", i))
                .px(px(18.0))
                .py(px(12.0))
                .flex()
                .items_center()
                .gap(px(14.0))
                .cursor_pointer()
                .bg(hsla(com_alfa(v.p.text, 0.03 * h)))
                .botao_a11y(topico.titulo())
                .child(ico(
                    topico.icone(),
                    16.0,
                    if aberto || h > 0.5 { v.ac() } else { v.fraco() },
                ))
                .child(
                    tipo(div(), t().tipo.body)
                        .flex_1()
                        .min_w_0()
                        .font_weight(peso(560.0))
                        .child(topico.titulo()),
                )
                .child(ico(
                    if aberto { "chevron-down" } else { "chevron-right" },
                    16.0,
                    v.tenue(),
                ))
                .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                    me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(move |me, _, w, cx| me.executar(&g(AcaoGuia::Topico(topico)), w, cx)));
            let mut item = div()
                .when(i > 0, |d| d.border_t_1().border_color(v.borda()))
                .child(cabeca);
            if aberto {
                let k = self.v("guia_topico", 1.0).clamp(0.0, 1.0);
                item = item.child(
                    Self::guia_texto_topico(topico, v)
                        .pl(px(48.0))
                        .pr(px(18.0))
                        .pb(px(16.0))
                        .opacity(k)
                        .mt(px(-6.0 * (1.0 - k))),
                );
            }
            caixa = caixa.child(item);
        }
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(tipo(div(), t().tipo.headline).child(tr!("Dúvidas rápidas")))
            .child(caixa)
    }

    /// O convite leve para contar onde travou.
    fn guia_opinar(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let contar = self.botao(
            "guia_opinar",
            Some("megaphone"),
            tr!("Contar"),
            false,
            v,
            cx,
            Acao::Ir(Tela::Feedback),
        );
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(12.0))
            .child(
                tipo(div(), t().tipo.callout)
                    .flex_1()
                    .min_w(px(220.0))
                    .text_color(v.fraco())
                    .child(tr!(
                        "Travou em algum passo? Conte onde foi: ajuda a arrumar para quem vem depois."
                    )),
            )
            .child(contar)
    }

    pub(super) fn dialogo_ajuda(&mut self, topico: Topico, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let ver = (self.tela != Tela::Guia).then(|| {
            self.botao_dialogo(
                "guia_dlg_ver",
                tr!("Abrir o tutorial"),
                Estilo::Secundario,
                v,
                cx,
                g(AcaoGuia::Abrir),
            )
        });
        let fechar = self.botao_dialogo(
            "guia_dlg_ok",
            tr!("Entendi"),
            Estilo::Primario,
            v,
            cx,
            l(AcaoLista::Fechar),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(36.0))
                            .flex_none()
                            .rounded(px(t().raio.medium))
                            .bg(v.ac_a(0.12))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(ico(topico.icone(), 18.0, v.ac())),
                    )
                    .child(tipo(div(), t().tipo.title2).flex_1().min_w_0().child(topico.titulo())),
            )
            .child(
                div()
                    .id("guia_dlg_rola")
                    .max_h(px((altura - 260.0).max(120.0)))
                    .overflow_y_scroll()
                    .child(Self::guia_texto_topico(topico, v)),
            )
            .child(div().flex().justify_end().gap(px(10.0)).children(ver).child(fechar))
    }

    // ------------------------------------------------------------------ o cartão que acompanha

    /// Enquanto a pessoa faz um passo noutra tela: o que o app vê, e a volta.
    pub(super) fn guia_acomp_vista(
        &mut self,
        v: &V,
        (largura, altura): (f32, f32),
        esquerda: f32,
        barra_em_cima: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let q = self.guia.acompanhando?;
        if self.tela == Tela::Guia || self.capa_cheia || self.boas_vindas.is_some() {
            return None;
        }
        self.guia_ao_mostrar(cx);
        let f = self.guia_fatos();
        let sit = f.situacao(q);
        let i = Passo::TODOS.iter().position(|x| *x == q).unwrap_or(0);
        let (tom, frase) = self.guia_frase(q, &f);
        let bola = self.guia_bola(i, sit, v);
        let estado = self.guia_estado(tom, &frase, v, cx);
        // só o que se faz noutro lugar: o botão desta tela já está à vista
        let aqui = self.tela;
        let acao = self
            .guia_botoes(q, &f)
            .into_iter()
            .take(1)
            .find(|b| !matches!(&b.acao, Acao::Guia(AcaoGuia::Ir(_, d)) if d.tela() == aqui));
        let mut pe = div().flex().flex_wrap().items_center().gap(px(12.0));
        if sit == Situacao::Feito {
            let rotulo = if f.completo() {
                tr!("Ver o tutorial")
            } else {
                tr!("Próximo passo")
            };
            pe = pe.child(self.botao(
                "guia_a_seguir",
                Some("arrow-right"),
                rotulo,
                true,
                v,
                cx,
                g(AcaoGuia::Abrir),
            ));
        } else {
            if let Some(b) = acao {
                pe = pe.child(self.botao("guia_a_fazer", Some(b.icone), b.rotulo, true, v, cx, b.acao));
            }
            pe = pe.child(self.guia_link(
                "guia_a_volta",
                "arrow-left",
                tr!("Voltar ao tutorial"),
                g(AcaoGuia::Abrir),
                v,
                cx,
            ));
        }
        let hx = self.v("h_guia_a_x", 0.0);
        let fechar = div()
            .id("guia_a_x")
            .size(px(26.0))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(hsla(com_alfa(v.p.text, 0.08 * hx)))
            .botao_a11y(tr!("Fechar"))
            .child(ico("x", 14.0, v.fraco()))
            .on_hover(cx.listener(|me, e: &bool, _, cx| {
                me.alvo("h_guia_a_x", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(|me, _, w, cx| me.executar(&g(AcaoGuia::Largar), w, cx)));
        // numa janela estreita, o aviso do canto direito não fica por cima
        let aviso = self.aviso.as_ref().is_some_and(|a| a.mola.alvo > 0.0);
        let lado = LARGURA_ACOMP.min(largura - esquerda - 40.0);
        let base = if barra_em_cima { 16.0 } else { ALTURA_BARRA + 16.0 };
        // nunca por cima do botão para onde o passo apontou
        let caixa = self.guia.caixa.get();
        let tapa = |h: f32| {
            caixa.is_some_and(|b| {
                let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
                x < esquerda + 20.0 + lado
                    && x + f32::from(b.size.width) > esquerda + 20.0
                    && y + f32::from(b.size.height) > altura - base - h
            })
        };
        // encolhe para uma linha; se nem assim couber, muda de lado
        let curto = sit == Situacao::Falta && matches!(tom, TomGuia::Neutro) && tapa(ALTURA_ACOMP);
        let direita = tapa(if curto { ALTURA_CURTO } else { ALTURA_ACOMP });
        let apertado = direita || largura - esquerda < LARGURA_ACOMP + 440.0 + 60.0;
        self.alvo("guia_sobe", "smooth", if aviso && apertado { 1.0 } else { 0.0 });
        let sobe = self.v("guia_sobe", 0.0).clamp(0.0, 1.0);
        let k = self.v("guia_acomp", 1.0).clamp(0.0, 1.0);
        Some(
            div()
                .id("guia_acomp")
                .absolute()
                .map(|d| {
                    if direita {
                        d.right(px(20.0))
                    } else {
                        d.left(px(esquerda + 20.0))
                    }
                })
                .bottom(px(base + 96.0 * sobe - 12.0 * (1.0 - k)))
                .w(px(lado))
                .opacity(k)
                .p(px(14.0))
                .rounded(px(t().raio.card))
                .bg(hsla(v.p.surface_overlay))
                .border_1()
                .border_color(v.ac_a(0.35))
                .shadow(sombra(3, self.escuro()))
                .occlude()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(bola)
                        .child(
                            div()
                                .id("guia_a_titulo")
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .cursor_pointer()
                                .botao_a11y(tr!("Voltar ao tutorial"))
                                .on_click(cx.listener(|me, _, w, cx| me.executar(&g(AcaoGuia::Abrir), w, cx)))
                                .child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(trf!(
                                    "Passo {a} de {b}",
                                    a = i + 1,
                                    b = N
                                )))
                                .child(
                                    tipo(div(), t().tipo.body)
                                        .font_weight(peso(600.0))
                                        .truncate()
                                        .child(titulo(q)),
                                ),
                        )
                        .child(fechar),
                )
                .when(!curto, |d| d.child(estado).child(pe))
                .into_any_element(),
        )
    }

    // ------------------------------------------------------------------ o destaque

    /// O anel em volta do alvo: pulsa devagar (parado no movimento reduzido).
    pub(super) fn guia_anel(&mut self, v: &V, cx: &mut Context<Self>) -> Vec<BoxShadow> {
        let a = if self.reduzido {
            // sem animação, só confere de vez em quando se o destaque já venceu
            self.agendar_tique(Duration::from_secs(2), cx);
            0.6
        } else {
            self.agendar_tique(Duration::from_millis(33), cx);
            pulso_lento()
        };
        let camada = |raio: f32, c: Hsla| BoxShadow::new(px(0.0), px(0.0), c).spread_radius(px(raio));
        vec![
            camada(6.0 + 4.0 * a, v.ac_a(0.16 + 0.10 * a)),
            camada(4.5, v.ac()),
            camada(2.5, v.bg()),
        ]
    }

    /// Mede onde o alvo foi desenhado.
    pub(super) fn guia_medir(&self) -> impl IntoElement + use<> {
        let caixa = self.guia.caixa.clone();
        canvas(move |b, _, _| caixa.set(Some(b)), |_, _, _, _| {})
            .absolute()
            .top_0()
            .left_0()
            .size_full()
    }

    /// O mesmo destaque para um pedaço da tela que não é botão.
    pub(super) fn guia_alvo(&mut self, id: &str, el: Div, v: &V, cx: &mut Context<Self>) -> Div {
        if self.guia_destaca(id) {
            let anel = self.guia_anel(v, cx);
            el.relative().shadow(anel).child(self.guia_medir())
        } else {
            el
        }
    }

    // ------------------------------------------------------------------ convites

    /// O lembrete único do Início.
    pub(super) fn cartao_guia_inicio(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let f = self.guia_fatos();
        let (feitos, total) = (f.resolvidos(), N);
        let nao = self.botao(
            "guia_lemb_nao",
            None,
            tr!("Agora não"),
            false,
            v,
            cx,
            g(AcaoGuia::LembreteNao),
        );
        let sim = self.botao(
            "guia_lemb_sim",
            Some("graduation-cap"),
            if feitos > 0 { tr!("Continuar") } else { tr!("Começar") },
            true,
            v,
            cx,
            g(AcaoGuia::Abrir),
        );
        let texto = if feitos > 0 {
            trf!("Você já fez {a} de {b} passos do tutorial.", a = feitos, b = total)
        } else {
            tr!("O tutorial leva você da primeira busca até a música no celular.").to_owned()
        };
        div()
            .p(px(18.0))
            .rounded(px(t().raio.card))
            .bg(v.ac_a(0.08))
            .border_1()
            .border_color(v.ac_a(0.25))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(240.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(tipo(div(), t().tipo.headline).child(tr!("Quer uma mão para começar?")))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .child(texto + " " + tr!("Depois, ele fica no menu do perfil, no topo, em Ajuda.")),
                    ),
            )
            .child(div().flex().flex_none().gap(px(8.0)).child(nao).child(sim))
    }

    /// O último passo das boas-vindas: o convite.
    pub(super) fn bv_guia(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let mut lista = div().flex().flex_col().gap(px(10.0));
        for (i, q) in Passo::TODOS.into_iter().enumerate() {
            lista = lista.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        tipo(div(), t().tipo.caption)
                            .size(px(24.0))
                            .flex_none()
                            .rounded_full()
                            .bg(v.ac_a(0.14))
                            .text_color(v.ac())
                            .font_weight(peso(700.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child((i + 1).to_string()),
                    )
                    .child(tipo(div(), t().tipo.body).child(titulo(q))),
            );
        }
        let nao = self.guia_link("bv_guia_nao", "", tr!("Agora não"), Acao::BoasVindas(None), v, cx);
        let sim = self.botao(
            "bv_guia_sim",
            Some("graduation-cap"),
            tr!("Começar o tutorial"),
            true,
            v,
            cx,
            g(AcaoGuia::Abrir),
        );
        let voltar = self.botao(
            "bv_voltar",
            Some("arrow-left"),
            tr!("Voltar"),
            false,
            v,
            cx,
            Acao::BoasVindas(Some(3)),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(Self::bv_cabeca(
                "graduation-cap",
                tr!("Vamos fazer juntos?"),
                tr!(
                    "Recomendo muito o tutorial: são cinco passos nas telas de verdade, da primeira busca até a música \
                     no celular. Se preferir deixar para depois, ele fica no menu do perfil, no topo, em Ajuda."
                ),
                v,
            ))
            .child(lista)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(18.0))
                    .mt(px(6.0))
                    .child(voltar)
                    .child(div().flex_1())
                    .child(nao)
                    .child(sim),
            )
    }
}

impl Destino {
    fn tela(self) -> Tela {
        match self {
            Destino::Spotify => Tela::Spotify,
            Destino::Conta | Destino::Buscar => Tela::Soulseek,
            Destino::Compartilhar | Destino::Plugins => Tela::Config,
            Destino::Musicas => Tela::Plugins,
            Destino::Esteira => Tela::Esteira,
            Destino::Aparelhos => Tela::Aparelhos,
        }
    }
}
