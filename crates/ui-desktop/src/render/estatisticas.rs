//! A tela Estatísticas: minutos ouvidos, os mais tocados do período e quando se ouve.

use std::rc::Rc;

use engine::estatisticas::Periodo;

use super::colecao::{VAO, plural};
use super::*;
use crate::estatisticas_ui::{AcaoEstatisticas, Destino, Linha};

/// Altura das colunas dos gráficos.
const COLUNA: f32 = 120.0;

impl Casca {
    pub(super) fn tela_estatisticas(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        self.estatisticas_reler(cx);
        let util = (largura - 72.0).max(320.0);
        let opcoes = [
            ("", tr!("4 semanas")),
            ("", tr!("6 meses")),
            ("", tr!("Este ano")),
            ("", tr!("Desde sempre")),
        ];
        let atual = Periodo::TODOS
            .iter()
            .position(|x| *x == self.estatisticas.periodo)
            .unwrap_or(0);
        let acoes = Periodo::TODOS
            .iter()
            .map(|x| Acao::Estatisticas(AcaoEstatisticas::Periodo(*x)))
            .collect();
        let periodos = self.segmentos("est_periodo", &opcoes, atual, 124.0, acoes, v, cx);
        let topo = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(px(12.0))
            .child(Self::cabecalho_flex(tr!("Suas estatísticas"), "", v))
            .child(periodos);

        let mut corpo = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(VAO))
            .pb(px(40.0))
            .child(Self::entrar(topo, 0, p));
        match self.estatisticas.vista.clone() {
            None if self.estatisticas.falhou => {
                let d = Self::estatisticas_aviso(
                    "circle-alert",
                    tr!("Não consegui ler o seu histórico agora"),
                    tr!("Feche o app e abra de novo para tentar outra vez."),
                    v,
                );
                corpo = corpo.child(Self::entrar(d, 1, p));
            }
            // a conta leva um instante: a tela espera sem piscar um "nada por aqui"
            None => {}
            Some(x) if x.painel.conta.reproducoes == 0 => {
                let d = Self::estatisticas_aviso(
                    "chart-no-axes-column",
                    tr!("Nada tocado neste período"),
                    tr!("Ouça algumas faixas até a metade e elas passam a contar aqui."),
                    v,
                );
                corpo = corpo.child(Self::entrar(d, 1, p)).child(Self::entrar(
                    Self::estatisticas_rodape(x.painel.celular_de_fora, v),
                    2,
                    p,
                ));
            }
            Some(x) => {
                let c = &x.painel.conta;
                corpo = corpo.child(Self::entrar(Self::estatisticas_numeros(c, util, v), 1, p));

                // três colunas na janela grande; na mínima, artistas e álbuns lado a lado e as faixas embaixo
                let colunas = if util >= 960.0 { 3 } else { 2 };
                let ar = self.estatisticas_ranking("ar", tr!("Seus artistas"), &x.artistas, v, cx);
                let al = self.estatisticas_ranking("al", tr!("Seus álbuns"), &x.albuns, v, cx);
                let fx = self.estatisticas_ranking("fx", tr!("Suas faixas"), &x.faixas, v, cx);
                let dupla = div()
                    .flex()
                    .gap(px(VAO))
                    .children(ar.map(Styled::flex_1))
                    .children(al.map(Styled::flex_1));
                if colunas == 3 {
                    corpo = corpo.child(Self::entrar(dupla.children(fx.map(Styled::flex_1)), 2, p));
                } else {
                    corpo = corpo
                        .child(Self::entrar(dupla, 2, p))
                        .children(fx.map(|d| Self::entrar(d, 3, p)));
                }

                let horas: Vec<(String, String)> = (0..24)
                    .map(|h| {
                        let t = format!("{h}h");
                        (if h % 6 == 0 { t.clone() } else { String::new() }, t)
                    })
                    .collect();
                let dias: Vec<(String, String)> = [
                    tr!("dom"),
                    tr!("seg"),
                    tr!("ter"),
                    tr!("qua"),
                    tr!("qui"),
                    tr!("sex"),
                    tr!("sáb"),
                ]
                .iter()
                .map(|d| ((*d).to_owned(), (*d).to_owned()))
                .collect();
                let wd = ((util - VAO) * 0.36).floor();
                let graficos = div()
                    .flex()
                    .gap(px(VAO))
                    .child(
                        self.estatisticas_grafico("h", tr!("Quando você ouve"), &c.por_hora, &horas, v)
                            .flex_1(),
                    )
                    .child(
                        self.estatisticas_grafico("d", tr!("Dias da semana"), &c.por_dia, &dias, v)
                            .flex_none()
                            .w(px(wd)),
                    );
                corpo = corpo.child(Self::entrar(graficos, 4, p)).child(Self::entrar(
                    Self::estatisticas_rodape(x.painel.celular_de_fora, v),
                    5,
                    p,
                ));
            }
        }
        div().size_full().image_cache(self.capas_lru.clone()).child(
            div()
                .id("estatisticas_rola")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.estatisticas.rolagem)
                .child(corpo),
        )
    }

    fn cartao_estatisticas(v: &V) -> Div {
        div()
            .p(px(16.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .flex_col()
            .min_w_0()
    }

    fn estatisticas_numeros(c: &core_store::estatisticas::Estatisticas, util: f32, v: &V) -> Div {
        let destaque = div()
            .flex()
            .flex_col()
            .justify_center()
            .child(
                tipo(div(), t().tipo.display)
                    .font_features(tnum())
                    .text_color(v.ac())
                    .child(formatar_num(c.ms / 60_000)),
            )
            .child(
                tipo(div(), t().tipo.callout)
                    .text_color(v.fraco())
                    .child(tr!("minutos ouvidos")),
            );
        let numero = |valor: u32, rotulo: &'static str| {
            Self::cartao_estatisticas(v)
                .flex_1()
                .justify_center()
                .child(
                    tipo(div(), t().tipo.title2)
                        .font_features(tnum())
                        .child(formatar_num(u64::from(valor))),
                )
                .child(
                    tipo(div(), t().tipo.caption)
                        .truncate()
                        .text_color(v.fraco())
                        .child(rotulo),
                )
        };
        let dias = if c.dias_seguidos == 1 {
            tr!("dia seguido")
        } else {
            tr!("dias seguidos")
        };
        div()
            .flex()
            .gap(px(VAO))
            .child(destaque.w(px((util * 0.28).max(160.0))).flex_none())
            .child(numero(c.reproducoes, tr!("reproduções")))
            .child(numero(c.faixas_distintas, tr!("faixas únicas")))
            .child(numero(c.dias_seguidos, dias))
    }

    fn estatisticas_ranking(
        &mut self,
        grupo: &'static str,
        titulo: &'static str,
        linhas: &[Linha],
        v: &V,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if linhas.is_empty() {
            return None;
        }
        // clicar numa faixa toca a lista a partir dela, como nas outras listas do app
        let ids: Rc<Vec<i64>> = Rc::new(
            linhas
                .iter()
                .filter_map(|l| match l.destino {
                    Destino::Faixa(id) => Some(id),
                    _ => None,
                })
                .collect(),
        );
        let mut d = Self::cartao_estatisticas(v)
            .px(px(8.0))
            .child(tipo(div(), t().tipo.headline).px(px(8.0)).pb(px(8.0)).child(titulo));
        for (i, l) in linhas.iter().enumerate() {
            let hk = format!("h_est_{grupo}{i}");
            let h = self.v(&hk, 0.0);
            let f = self.v(&format!("est_{grupo}{i}"), 0.0).clamp(0.0, 1.0);
            let capa = if grupo == "ar" {
                self.pedir_artista(&l.nome);
                self.avatar_de(&l.nome, 44.0)
            } else {
                self.capa_grade_el(l.capa.as_deref(), 44.0, t().raio.small, v, cx)
            };
            let vezes = plural(l.vezes as usize, tr!("vez"), tr!("vezes"));
            let minutos = format!("{} min", formatar_num(l.ms / 60_000));
            let rotulo = format!("{}: {vezes}, {minutos}", l.nome);
            let linha = div()
                .id(SharedString::from(format!("est_{grupo}{i}")))
                .h(px(60.0))
                .px(px(8.0))
                .rounded(px(t().raio.medium))
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    tipo(div(), t().tipo.callout)
                        .w(px(16.0))
                        .flex_none()
                        .text_center()
                        .font_features(tnum())
                        .font_weight(peso(650.0))
                        .text_color(if i == 0 { v.ac() } else { v.fraco() })
                        .child((i + 1).to_string()),
                )
                .child(div().flex_none().child(capa))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .truncate()
                                .font_weight(peso(600.0))
                                .child(l.nome.clone()),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.0))
                                .rounded_full()
                                .bg(hsla(com_alfa(v.p.text, 0.08)))
                                .child(div().h_full().w(relative(f)).rounded_full().bg(if i == 0 {
                                    v.ac()
                                } else {
                                    v.tenue()
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_col()
                        .items_end()
                        .font_features(tnum())
                        .child(tipo(div(), t().tipo.caption).child(vezes))
                        .child(tipo(div(), t().tipo.micro).text_color(v.tenue()).child(minutos)),
                );
            if l.destino == Destino::Nenhum {
                d = d.child(linha.com_papel(Role::ListItem, rotulo));
                continue;
            }
            let (destino, nome, ids) = (l.destino.clone(), l.nome.clone(), ids.clone());
            d = d.child(
                linha
                    .cursor_pointer()
                    .bg(hsla(com_alfa(v.p.text, 0.05 * h)))
                    .botao_a11y(rotulo)
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        let acao = match &destino {
                            Destino::Artista => Some(Acao::AbrirArtistaDoNome(nome.clone())),
                            // pela chave: a coleção pode ter mudado desde a conta
                            Destino::Album(k) => me
                                .colecao
                                .as_ref()
                                .and_then(|c| c.albuns.iter().position(|a| a.chave == *k))
                                .map(Acao::AbrirAlbum),
                            Destino::Faixa(id) => Some(Acao::TocarIds {
                                ids: ids.to_vec(),
                                inicio: ids.iter().position(|x| x == id).unwrap_or(0),
                                aleatorio: false,
                            }),
                            Destino::Nenhum => None,
                        };
                        if let Some(a) = acao {
                            me.executar(&a, w, cx);
                        }
                    })),
            );
        }
        Some(d)
    }

    /// Colunas com a mais alta no acento. `rotulos`: o texto embaixo e o da dica de cada uma.
    fn estatisticas_grafico(
        &mut self,
        grupo: &'static str,
        titulo: &'static str,
        valores: &[u32],
        rotulos: &[(String, String)],
        v: &V,
    ) -> Div {
        let max = valores.iter().copied().max().unwrap_or(0);
        let pico = valores.iter().position(|x| *x == max).unwrap_or(0);
        let dica = |i: usize| {
            let n = plural(valores[i] as usize, tr!("vez"), tr!("vezes"));
            format!("{}: {n}", rotulos[i].1)
        };
        let mut colunas = div()
            .id(SharedString::from(format!("est_graf_{grupo}")))
            .com_papel(Role::Image, format!("{titulo}. {}", dica(pico)))
            .h(px(COLUNA))
            .flex()
            .items_end()
            .gap(px(4.0));
        let mut base = div().flex().gap(px(4.0));
        for (i, (rotulo, _)) in rotulos.iter().enumerate() {
            let f = self.v(&format!("est_{grupo}{i}"), 0.0).clamp(0.0, 1.0);
            let texto = dica(i);
            colunas = colunas.child(
                // a coluna inteira mostra a dica, não só a parte pintada
                div()
                    .id(SharedString::from(format!("est_col_{grupo}{i}")))
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_end()
                    .tooltip(move |w, cx| Tooltip::new(texto.clone()).build(w, cx))
                    .child(
                        div()
                            .w_full()
                            .h(px((COLUNA * f).max(3.0)))
                            .rounded_t(px(4.0))
                            .bg(if i == pico {
                                v.ac()
                            } else {
                                hsla(com_alfa(v.p.text, 0.16))
                            }),
                    ),
            );
            // rótulo mais largo que a coluna (as horas) passa para o lado, sem empurrar as vizinhas
            base = base.child(
                tipo(div(), t().tipo.micro)
                    .flex_1()
                    .min_w_0()
                    .h(px(14.0))
                    .whitespace_nowrap()
                    .text_color(v.fraco())
                    .when(grupo == "d", |d| d.text_center())
                    .child(rotulo.clone()),
            );
        }
        Self::cartao_estatisticas(v)
            .gap(px(8.0))
            .child(tipo(div(), t().tipo.headline).pb(px(8.0)).child(titulo))
            .child(colunas)
            .child(base)
    }

    fn estatisticas_aviso(icone: &'static str, titulo: &'static str, texto: &'static str, v: &V) -> Div {
        div()
            .py(px(56.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(72.0))
                    .rounded_full()
                    .bg(v.ac_a(0.12))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico(icone, 30.0, v.ac())),
            )
            .child(tipo(div(), t().tipo.headline).child(titulo))
            .child(
                tipo(div(), t().tipo.body)
                    .text_center()
                    .text_color(v.fraco())
                    .child(texto),
            )
    }

    fn estatisticas_rodape(celular_de_fora: bool, v: &V) -> Div {
        let mut texto =
            tr!("Conta uma reprodução quando a faixa toca até a metade (ou 4 minutos). Tudo fica neste PC").to_owned();
        texto.push('.');
        if celular_de_fora {
            texto.push(' ');
            texto.push_str(tr!(
                "O que você ouviu no celular não entra: ele manda ao PC só quantas vezes cada faixa tocou, sem a data."
            ));
        }
        tipo(div(), t().tipo.caption)
            .max_w(px(720.0))
            .text_color(v.tenue())
            .child(texto)
    }
}
