//! Início: com música tocando, a lateral leva ao "Tocando agora"; sem nada, esta página mistura o
//! que se ouviu há pouco, os artistas mais ouvidos, o gênero favorito, o que chegou e o que está
//! esquecido na coleção. As prateleiras são calculadas uma vez por coleção (e por dia, para o
//! sorteio de "redescobrir" mudar de um dia para o outro).

use std::collections::HashMap;
use std::rc::Rc;

use super::colecao::VAO;
use super::*;

/// Itens candidatos de cada prateleira, já na ordem; a tela tira quantos couberem numa linha.
#[derive(Default)]
pub struct Prateleiras {
    chave: (usize, i64),
    faixas_recentes: Vec<usize>,
    albuns_recentes: Vec<usize>,
    artistas: Vec<String>,
    genero: Option<(usize, Vec<usize>)>,
    chegaram: Vec<usize>,
    mais_tocados: Vec<usize>,
    redescobrir: Vec<usize>,
}

/// Mistura determinística (o mesmo dia dá a mesma ordem).
fn sorteio(i: usize, dia: i64) -> u64 {
    let mut x = (i as u64) ^ (dia as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x
}

impl Prateleiras {
    fn montar(c: &core_library::colecao::Colecao, dia: i64) -> Self {
        const N: usize = 24;
        let mut p = Prateleiras::default();

        let mut fx: Vec<usize> = (0..c.faixas.len()).filter(|&i| c.faixas[i].tocada_em > 0).collect();
        fx.sort_by_key(|&i| std::cmp::Reverse(c.faixas[i].tocada_em));
        // uma faixa por álbum, para a lista não virar um disco só
        let mut vistos = std::collections::HashSet::new();
        p.faixas_recentes = fx
            .into_iter()
            .filter(|&i| vistos.insert(c.faixas[i].album_idx))
            .take(12)
            .collect();

        let mut al: Vec<usize> = (0..c.albuns.len()).filter(|&a| c.albuns[a].tocado_em > 0).collect();
        al.sort_by_key(|&a| std::cmp::Reverse(c.albuns[a].tocado_em));
        al.truncate(N);
        p.albuns_recentes = al;

        let mut mt: Vec<usize> = (0..c.albuns.len()).filter(|&a| c.albuns[a].tocadas > 0).collect();
        mt.sort_by_key(|&a| std::cmp::Reverse(c.albuns[a].tocadas));
        mt.truncate(N);
        p.mais_tocados = mt;

        let mut ch: Vec<usize> = (0..c.albuns.len()).collect();
        ch.sort_by_key(|&a| std::cmp::Reverse(c.albuns[a].adicionado));
        ch.truncate(N);
        p.chegaram = ch;

        // artistas pelas vezes que tocaram; sem histórico, os que têm mais álbuns
        let mut por_artista: HashMap<&str, u64> = HashMap::new();
        for f in &c.faixas {
            if f.tocada_vezes > 0 {
                for a in &f.artistas {
                    *por_artista.entry(a.as_str()).or_default() += u64::from(f.tocada_vezes);
                }
            }
        }
        if por_artista.is_empty() {
            for a in &c.albuns {
                *por_artista.entry(a.artista.as_str()).or_default() += 1;
            }
        }
        let mut ar: Vec<(&str, u64)> = por_artista
            .into_iter()
            .filter(|(n, _)| !n.trim().is_empty() && !n.eq_ignore_ascii_case("Vários artistas"))
            .collect();
        ar.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        p.artistas = ar.into_iter().take(N).map(|(n, _)| n.to_owned()).collect();

        // o gênero mais ouvido (ou o com mais álbuns): álbuns dele, os menos tocados antes
        let peso = |g: &core_library::colecao::Genero| -> u64 {
            g.faixas.iter().map(|&i| u64::from(c.faixas[i].tocada_vezes)).sum()
        };
        let melhor = (0..c.generos.len())
            .filter(|&g| c.generos[g].albuns.len() >= 3 && !c.generos[g].nome.trim().is_empty())
            .max_by_key(|&g| (peso(&c.generos[g]), c.generos[g].albuns.len()));
        if let Some(g) = melhor {
            let mut l = c.generos[g].albuns.clone();
            l.sort_by_key(|&a| (c.albuns[a].tocadas.min(3), sorteio(a, dia)));
            l.truncate(N);
            p.genero = Some((g, l));
        }

        // nunca tocados (ou os há mais tempo sem tocar), sorteados pelo dia
        let mut rd: Vec<usize> = (0..c.albuns.len()).filter(|&a| c.albuns[a].tocadas == 0).collect();
        if rd.len() < 8 {
            rd = (0..c.albuns.len()).collect();
            rd.sort_by_key(|&a| c.albuns[a].tocado_em);
            rd.truncate(N * 2);
        }
        rd.sort_by_key(|&a| sorteio(a, dia));
        rd.truncate(N);
        p.redescobrir = rd;
        p
    }
}

impl Casca {
    fn prateleiras(&mut self) -> Option<Rc<Prateleiras>> {
        let c = self.colecao.clone()?;
        let dia = crate::listas::agora_s() / 86_400;
        let chave = (Arc::as_ptr(&c) as usize, dia);
        if let Some(p) = &self.prateleiras
            && p.chave == chave
        {
            return Some(p.clone());
        }
        let mut p = Prateleiras::montar(&c, dia);
        p.chave = chave;
        let p = Rc::new(p);
        self.prateleiras = Some(p.clone());
        Some(p)
    }

    pub(super) fn tela_inicio(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        let hora = chrono_hora();
        let saudacao = match hora {
            5..=11 => "Bom dia",
            12..=17 => "Boa tarde",
            _ => "Boa noite",
        };
        let util = (largura - 72.0 - 16.0).max(320.0);
        let botao = self.botao(
            "tocar_tudo",
            Some("shuffle"),
            "Tocar tudo no aleatório",
            true,
            v,
            cx,
            Acao::TocarTudo,
        );
        let topo = div()
            .flex()
            .items_end()
            .justify_between()
            .gap(px(16.0))
            .child(Self::cabecalho(
                saudacao,
                if self.atual.is_some() {
                    "Continue de onde parou, ou escolha outra coisa."
                } else {
                    "O que tocou há pouco, o que você mais ouve e o que está esquecido."
                },
                v,
            ))
            .child(botao);
        let mut corpo = div().flex().flex_col().gap(px(34.0)).pb(px(40.0));
        corpo = corpo.child(Self::entrar(topo, 0, p));
        let mut n = 1;

        if let Some(cn) = self.cartao_continuar(v, cx) {
            corpo = corpo.child(Self::entrar(div().child(cn), n, p));
            n += 1;
        }

        let Some(pr) = self.prateleiras() else {
            return corpo.child(Self::entrar(self.numeros_colecao(v), n, p));
        };

        let cols = ((util + VAO) / (self.cartao_min() + VAO)).floor().max(3.0) as usize;
        let w = (util - VAO * (cols as f32 - 1.0)) / cols as f32;
        // um álbum aparece numa prateleira só (o hover e o id do cartão são por álbum)
        let mut usados = std::collections::HashSet::new();
        let mut tirar = |l: &[usize]| -> Vec<usize> {
            l.iter().copied().filter(|a| usados.insert(*a)).take(cols).collect()
        };

        if !pr.faixas_recentes.is_empty() {
            let el = self.faixas_recentes(&pr.faixas_recentes, util, v, cx);
            corpo = corpo.child(Self::entrar(Self::prateleira("Tocadas há pouco", None, el, v), n, p));
            n += 1;
        }
        let recentes = tirar(&pr.albuns_recentes);
        if !recentes.is_empty() {
            let el = self.linha_albuns(&recentes, w, v, cx);
            corpo = corpo.child(Self::entrar(Self::prateleira("Álbuns que você ouviu", None, el, v), n, p));
            n += 1;
        }
        if !pr.artistas.is_empty() {
            let el = self.linha_artistas(&pr.artistas, cols, w, v, cx);
            let titulo = if self.colecao.as_ref().is_some_and(|c| c.faixas.iter().any(|f| f.tocada_vezes > 0)) {
                "Artistas que você mais ouve"
            } else {
                "Artistas da sua coleção"
            };
            corpo = corpo.child(Self::entrar(Self::prateleira(titulo, None, el, v), n, p));
            n += 1;
        }
        if let Some((g, l)) = &pr.genero {
            let l = tirar(l);
            if !l.is_empty() {
                let nome = self.colecao.as_ref().map(|c| c.generos[*g].nome.clone()).unwrap_or_default();
                let el = self.linha_albuns(&l, w, v, cx);
                corpo = corpo.child(Self::entrar(
                    Self::prateleira(
                        &format!("Porque você ouve {nome}"),
                        Some("Do seu gênero favorito, os que menos tocaram"),
                        el,
                        v,
                    ),
                    n,
                    p,
                ));
                n += 1;
            }
        }
        let chegaram = tirar(&pr.chegaram);
        if !chegaram.is_empty() {
            let el = self.linha_albuns(&chegaram, w, v, cx);
            corpo = corpo.child(Self::entrar(Self::prateleira("Chegaram há pouco", None, el, v), n, p));
            n += 1;
        }
        let mais = tirar(&pr.mais_tocados);
        if !mais.is_empty() {
            let el = self.linha_albuns(&mais, w, v, cx);
            corpo = corpo.child(Self::entrar(Self::prateleira("Seus mais tocados", None, el, v), n, p));
            n += 1;
        }
        let rd = tirar(&pr.redescobrir);
        if !rd.is_empty() {
            let el = self.linha_albuns(&rd, w, v, cx);
            corpo = corpo.child(Self::entrar(
                Self::prateleira("Para redescobrir", Some("Na coleção, mas quase nunca tocados · muda a cada dia"), el, v),
                n,
                p,
            ));
            n += 1;
        }
        corpo = corpo.child(Self::entrar(self.numeros_colecao(v), n, p));
        div().size_full().image_cache(self.capas_lru.clone()).child(
            div()
                .id("inicio_rolagem")
                .size_full()
                .overflow_y_scroll()
                .child(corpo),
        )
    }

    pub(super) fn prateleira(titulo: &str, sub: Option<&str>, conteudo: impl IntoElement, v: &V) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(10.0))
                    .child(tipo(div(), t().tipo.title2).child(titulo.to_owned()))
                    .when_some(sub, |d, s| {
                        d.child(tipo(div(), t().tipo.caption).text_color(v.tenue()).child(s.to_owned()))
                    }),
            )
            .child(conteudo)
    }

    pub(super) fn linha_albuns(&mut self, albuns: &[usize], w: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let mut d = div().flex().gap(px(VAO));
        for &a in albuns {
            d = d.child(self.cartao_album(a, w, v, cx));
        }
        d
    }

    pub(super) fn linha_artistas(&mut self, nomes: &[String], cols: usize, w: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let lado = (w - 24.0).clamp(72.0, 148.0);
        let mut d = div().flex().gap(px(VAO));
        for (i, nome) in nomes.iter().take(cols).enumerate() {
            self.pedir_artista(nome);
            let chave = format!("h_ini_art{i}");
            let h = self.v(&chave, 0.0);
            let foto = self.avatar_de(nome, lado);
            let n = nome.clone();
            d = d.child(
                div()
                    .id(("ini_art", i))
                    .w(px(w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .top(px(-4.0 * h))
                            .rounded_full()
                            .shadow(sombra(if h > 0.3 { 3 } else { 1 }, self.escuro()))
                            .child(foto),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .w_full()
                            .text_center()
                            .truncate()
                            .font_weight(peso(600.0))
                            .text_color(hsla(cor::misturar(v.p.text, v.acento, 0.6 * h)))
                            .child(nome.clone()),
                    )
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&Acao::AbrirArtistaDoNome(n.clone()), w, cx);
                    })),
            );
        }
        d
    }

    /// Faixas tocadas há pouco em colunas de linhas compactas; o clique toca a lista a partir dali.
    pub(super) fn faixas_recentes(&mut self, fis: &[usize], util: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let Some(c) = self.colecao.clone() else { return div() };
        let colunas = if util > 1100.0 { 3 } else { 2 };
        let linhas = 2;
        let fis: Vec<usize> = fis.iter().copied().take(colunas * linhas).collect();
        let ids: Rc<Vec<i64>> = Rc::new(fis.iter().map(|&i| c.faixas[i].id).collect());
        let wl = (util - 12.0 * (colunas as f32 - 1.0)) / colunas as f32;
        let mut grade = div().flex().flex_wrap().gap(px(12.0));
        for (pos, &fi) in fis.iter().enumerate() {
            let f = &c.faixas[fi];
            let chave = format!("h_ini_fx{pos}");
            let h = self.v(&chave, 0.0);
            let esta = self.atual.as_ref().is_some_and(|a| a.id == f.id);
            let capa = self.capa_grade_el(f.capa.as_deref(), 48.0, t().raio.small, v, cx);
            let ids = ids.clone();
            grade = grade.child(
                div()
                    .id(("ini_fx", pos))
                    .w(px(wl))
                    .h(px(64.0))
                    .px(px(8.0))
                    .rounded(px(t().raio.medium))
                    .bg(if esta {
                        v.ac_a(0.12 + 0.04 * h)
                    } else {
                        hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.04 * h))
                    })
                    .border_1()
                    .border_color(hsla(com_alfa(v.p.outline, 0.5)))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .child(capa)
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .size(px(48.0))
                                    .rounded(px(t().raio.small))
                                    .bg(gpui_kit::black().opacity(0.45 * h))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .opacity(h)
                                    .child(ico("play", 18.0, gpui_kit::white())),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                tipo(div(), t().tipo.callout)
                                    .truncate()
                                    .font_weight(peso(600.0))
                                    .text_color(if esta { v.ac() } else { v.texto() })
                                    .child(f.titulo_ou_arquivo().to_owned()),
                            )
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .truncate()
                                    .text_color(v.fraco())
                                    .child(f.artistas_texto()),
                            ),
                    )
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |me, e: &MouseDownEvent, _, cx| {
                            me.menu_da_faixa(fi, Vec::new(), f32::from(e.position.x), f32::from(e.position.y));
                            cx.notify();
                        }),
                    )
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(
                            &Acao::TocarIds {
                                ids: ids.to_vec(),
                                inicio: pos,
                                aleatorio: false,
                            },
                            w,
                            cx,
                        );
                    })),
            );
        }
        grade
    }

    /// "Continue de onde parou": a faixa carregada (pausada ou tocando); o clique abre o Tocando agora.
    fn cartao_continuar(&mut self, v: &V, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let a = self.atual.clone()?;
        let tocando = self.inst.estado == Estado::Tocando;
        let h = self.v("h_continuar", 0.0);
        Some(
            div()
                .id("continuar")
                .max_w(px(560.0))
                .p(px(16.0))
                .rounded(px(t().raio.large))
                .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.06 + 0.06 * h)))
                .border_1()
                .border_color(v.ac_a(0.2 + 0.2 * h))
                .flex()
                .items_center()
                .gap(px(16.0))
                .cursor_pointer()
                .child(self.capa(a.capa.as_deref(), 72.0, t().raio.medium, v))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(tipo(div(), t().tipo.micro).text_color(v.ac()).child(if tocando {
                            "Tocando agora"
                        } else {
                            "Continue de onde parou"
                        }))
                        .child(tipo(div(), t().tipo.headline).truncate().child(a.titulo.clone()))
                        .child(
                            tipo(div(), t().tipo.callout)
                                .text_color(v.fraco())
                                .truncate()
                                .child(artistas(&a.artistas)),
                        ),
                )
                .child(ico("chevron-right", 18.0, v.fraco()))
                .on_hover(cx.listener(|me, e: &bool, _, cx| {
                    me.alvo("h_continuar", "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(|me, _, _, cx| {
                    me.ir(Tela::Tocando);
                    cx.notify();
                })),
        )
    }

    /// Os números da coleção, discretos, no fim da página.
    fn numeros_colecao(&self, v: &V) -> Div {
        let c = self.contagens.clone();
        let horas = c.duracao_ms as f64 / 3_600_000.0;
        let gb = c.bytes as f64 / 1e9;
        let itens = [
            ("list-music", formatar_num(c.faixas), "faixas"),
            ("disc-3", formatar_num(c.albuns), "álbuns"),
            ("mic-vocal", formatar_num(c.artistas), "artistas"),
            ("audio-waveform", formatar_num(horas.round() as u64), "horas de música"),
            ("library", format!("{gb:.0} GB").replace('.', ","), "no disco"),
        ];
        let mut linha = div().flex().flex_wrap().gap(px(10.0));
        for (icone_n, valor, rotulo) in itens {
            linha = linha.child(
                div()
                    .h(px(40.0))
                    .px(px(14.0))
                    .rounded_full()
                    .bg(hsla(v.p.surface_raised))
                    .border_1()
                    .border_color(hsla(com_alfa(v.p.outline, 0.6)))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(ico(icone_n, 15.0, v.ac()))
                    .child(
                        tipo(div(), t().tipo.callout)
                            .font_weight(peso(600.0))
                            .font_features(tnum())
                            .child(valor),
                    )
                    .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(rotulo)),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(tipo(div(), t().tipo.title2).child("Sua coleção"))
            .child(linha)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(v.tenue())
                    .child(Self::kbd("Ctrl K", v))
                    .child(tipo(div(), t().tipo.caption).child("busca qualquer coisa")),
            )
    }
}
