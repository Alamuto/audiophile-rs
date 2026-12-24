//! Início: com música tocando, a lateral leva ao "Tocando agora"; sem nada, esta página mistura o
//! que se ouviu há pouco, os artistas mais ouvidos, o gênero favorito, o que chegou e o que está
//! esquecido na coleção. As prateleiras são calculadas uma vez por coleção (e por dia, para o
//! sorteio de "redescobrir" mudar de um dia para o outro).

use std::collections::HashMap;
use std::rc::Rc;

use crate::render::*;
use crate::telas::colecao::desenho::VAO;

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
            .filter(|(n, _)| !n.trim().is_empty() && !n.eq_ignore_ascii_case(core_library::colecao::varios_artistas()))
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
        let dia = crate::telas::playlists::agora_s() / 86_400;
        let chave = (Arc::as_ptr(&c) as usize, dia);
        if let Some(p) = &self.inicio.prateleiras
            && p.chave == chave
        {
            return Some(p.clone());
        }
        let mut p = Prateleiras::montar(&c, dia);
        p.chave = chave;
        let p = Rc::new(p);
        self.inicio.prateleiras = Some(p.clone());
        Some(p)
    }

    pub(crate) fn tela_inicio(&mut self, p: f32, v: &V, largura: f32, cx: &mut Context<Self>) -> Div {
        use crate::telas::inicio::{AcaoInicio, FILTROS, filtro_aceita};
        let hora = chrono_hora();
        let saudacao = match hora {
            5..=11 => tr!("Bom dia"),
            12..=17 => tr!("Boa tarde"),
            _ => tr!("Boa noite"),
        };
        let util = (largura - 72.0 - 16.0).max(320.0);
        let editando = self.inicio.editando;
        // coleção vazia: não há o que tocar; o botão leva ao tutorial, que diz como começar
        let botao = if self.contagens.faixas == 0 && self.varredura.is_none() {
            self.botao(
                "tocar_tudo",
                Some("graduation-cap"),
                tr!("Como começar"),
                true,
                v,
                cx,
                Acao::Guia(crate::telas::guia::AcaoGuia::Abrir),
            )
        } else {
            self.botao(
                "tocar_tudo",
                Some("shuffle"),
                tr!("Tocar tudo no aleatório"),
                true,
                v,
                cx,
                Acao::TocarTudo,
            )
        };
        let b_editar = self.botao(
            "inicio_editar",
            Some(if editando { "check" } else { "sliders-horizontal" }),
            if editando { tr!("Pronto") } else { tr!("Personalizar") },
            false,
            v,
            cx,
            Acao::Inicio(AcaoInicio::Editar),
        );
        let topo = div()
            .flex()
            .items_end()
            .justify_between()
            .flex_wrap()
            .gap(px(16.0))
            .child(Self::cabecalho_flex(
                saudacao,
                if editando {
                    tr!("Mude a ordem com as setas, esconda o que não quer ver e adicione da sua biblioteca.")
                } else if self.atual.is_some() {
                    tr!("Continue de onde parou, ou escolha outra coisa.")
                } else {
                    tr!("O que tocou há pouco, o que você mais ouve e o que está esquecido.")
                },
                v,
            ))
            .child(div().flex().flex_wrap().gap(px(8.0)).child(b_editar).child(botao));

        // pílulas de filtro
        let filtro = self.inicio.filtro;
        let mut pilulas = div().flex().flex_wrap().gap(px(8.0));
        for (i, (chave, nome, icone)) in FILTROS.iter().enumerate() {
            let ativa = *chave == filtro;
            let hk = format!("h_ini_f{i}");
            let h = self.v(&hk, 0.0);
            pilulas = pilulas.child(
                tipo(div(), t().tipo.callout)
                    .id(("ini_filtro", i))
                    .h(px(32.0))
                    .px(px(14.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .font_weight(peso(if ativa { 600.0 } else { 500.0 }))
                    .bg(if ativa {
                        v.ac()
                    } else {
                        hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.05 * h))
                    })
                    .text_color(if ativa { V::h(v.sobre) } else { v.texto() })
                    .when(!icone.is_empty(), |d| {
                        d.child(ico(icone, 14.0, if ativa { V::h(v.sobre) } else { v.fraco() }))
                    })
                    .child(i18n::tr(nome))
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        me.executar(&Acao::Inicio(AcaoInicio::Filtro(chave)), w, cx);
                    })),
            );
        }

        // chip "Faixas": a tela Faixas da biblioteca (a mesma, com os filtros dela) no lugar das prateleiras
        if filtro == "faixas" && !editando {
            let faixas = if self.colecao.as_ref().is_some_and(|c| !c.faixas.is_empty()) {
                self.tela_faixas(p, v, largura - 74.0, cx)
            } else {
                self.colecao_vazia(Tela::Faixas, p, v, cx)
            };
            return div()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(18.0))
                .child(Self::entrar(
                    div().flex().flex_col().gap(px(18.0)).child(topo).child(pilulas),
                    0,
                    p,
                ))
                .child(div().flex_1().min_h_0().child(faixas));
        }
        self.spotify_reler(cx);
        let mut corpo = div().flex().flex_col().gap(px(30.0)).pb(px(40.0));
        corpo = corpo.child(Self::entrar(
            div().flex().flex_col().gap(px(18.0)).child(topo).child(pilulas),
            0,
            p,
        ));
        let mut n = 1;
        if self.cartao_feedback() && !editando {
            let c = self.cartao_opiniao(v, cx);
            corpo = corpo.child(Self::entrar(c, n, p));
            n += 1;
        } else if self.guia.lembrete && !editando {
            let c = self.cartao_guia_inicio(v, cx);
            corpo = corpo.child(Self::entrar(c, n, p));
            n += 1;
        }

        let pr = self.prateleiras();
        let cols = ((util + VAO) / (self.cartao_min() + VAO)).floor().max(3.0) as usize;
        let w = (util - VAO * (cols as f32 - 1.0)) / cols as f32;
        let mut usados = std::collections::HashSet::new();
        let ocultas = self.motor.config().interface.inicio_ocultas.clone();
        let ordem = self.ordem_inicio();
        let total = ordem.len();
        for (pos, chave) in ordem.into_iter().enumerate() {
            let oculta = ocultas.contains(&chave);
            if (oculta && !editando) || !filtro_aceita(filtro, &chave) {
                continue;
            }
            let Some((titulo, sub, el, rola)) =
                self.secao_inicio(&chave, pr.as_deref(), &mut usados, cols, w, util, v, cx)
            else {
                continue;
            };
            // o cartão "continue" já diz o que é: fora do modo personalizar, sem título
            let s = if chave == "continuar" && !editando {
                el
            } else {
                self.prateleira_inicio(
                    &chave,
                    &titulo,
                    sub.as_deref(),
                    el,
                    rola,
                    oculta,
                    editando,
                    pos,
                    total,
                    v,
                    cx,
                )
            };
            corpo = corpo.child(Self::entrar(s, n, p));
            n += 1;
        }
        if editando {
            let b = self.botao(
                "inicio_adicionar",
                Some("plus"),
                tr!("Adicionar da biblioteca"),
                false,
                v,
                cx,
                Acao::Inicio(AcaoInicio::MenuAdicionar),
            );
            corpo = corpo.child(Self::entrar(div().flex().child(b), n, p));
        }
        div().size_full().image_cache(self.capas_lru.clone()).child(
            div()
                .id("inicio_rolagem")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.inicio.rolagem)
                .child(corpo),
        )
    }

    /// Monta uma seção do Início: título, subtítulo, conteúdo e se rola de lado (carrossel).
    #[allow(clippy::too_many_arguments)]
    fn secao_inicio(
        &mut self,
        chave: &str,
        pr: Option<&Prateleiras>,
        usados: &mut std::collections::HashSet<usize>,
        cols: usize,
        w: f32,
        util: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Option<(String, Option<String>, Div, bool)> {
        const NO_CARROSSEL: usize = 18;
        let mut tirar = |l: &[usize]| -> Vec<usize> {
            l.iter()
                .copied()
                .filter(|a| usados.insert(*a))
                .take(NO_CARROSSEL)
                .collect()
        };
        let album_linha = |me: &mut Self, l: Vec<usize>, cx: &mut Context<Self>| -> Option<Div> {
            (!l.is_empty()).then(|| me.linha_albuns(&l, w, v, cx))
        };
        let s = |x: &str| x.to_owned();
        match chave {
            "continuar" => {
                let c = self.cartao_continuar(v, cx)?;
                Some((s(tr!("Continue de onde parou")), None, div().child(c), false))
            }
            "numeros" => Some((s(tr!("Sua coleção")), None, self.numeros_colecao(v), false)),
            "recentes" => {
                let pr = pr?;
                (!pr.faixas_recentes.is_empty()).then(|| {
                    let l = pr.faixas_recentes.clone();
                    (
                        s(tr!("Tocadas há pouco")),
                        None,
                        self.faixas_recentes(&l, util, v, cx),
                        false,
                    )
                })
            }
            "albuns_ouvidos" => {
                let l = tirar(&pr?.albuns_recentes);
                album_linha(self, l, cx).map(|e| (s(tr!("Álbuns que você ouviu")), None, e, true))
            }
            "artistas" => {
                let pr = pr?;
                (!pr.artistas.is_empty()).then(|| {
                    let titulo = if self
                        .colecao
                        .as_ref()
                        .is_some_and(|c| c.faixas.iter().any(|f| f.tocada_vezes > 0))
                    {
                        tr!("Artistas que você mais ouve")
                    } else {
                        tr!("Artistas da sua coleção")
                    };
                    let nomes = pr.artistas.clone();
                    (
                        s(titulo),
                        None,
                        self.linha_artistas(&nomes, NO_CARROSSEL, w, v, cx),
                        true,
                    )
                })
            }
            "genero" => {
                let (g, l) = pr?.genero.clone()?;
                let l = tirar(&l);
                let nome = self
                    .colecao
                    .as_ref()
                    .map(|c| c.generos[g].nome.clone())
                    .unwrap_or_default();
                album_linha(self, l, cx).map(|e| {
                    (
                        trf!("Porque você ouve {nome}", nome = nome),
                        Some(s(tr!("Do seu gênero favorito, os que menos tocaram"))),
                        e,
                        true,
                    )
                })
            }
            "chegaram" => {
                let l = tirar(&pr?.chegaram);
                album_linha(self, l, cx).map(|e| (s(tr!("Chegaram há pouco")), None, e, true))
            }
            "mais_tocados" => {
                let l = tirar(&pr?.mais_tocados);
                album_linha(self, l, cx).map(|e| (s(tr!("Seus mais tocados")), None, e, true))
            }
            "redescobrir" => {
                let l = tirar(&pr?.redescobrir);
                album_linha(self, l, cx).map(|e| {
                    (
                        s(tr!("Para redescobrir")),
                        Some(s(tr!("Na coleção, mas quase nunca tocados · muda a cada dia"))),
                        e,
                        true,
                    )
                })
            }
            "playlists" => {
                let ids: Vec<i64> = self.listas.playlists.iter().map(|p| p.id).take(NO_CARROSSEL).collect();
                (!ids.is_empty()).then(|| {
                    (
                        s(tr!("Suas playlists")),
                        None,
                        self.linha_playlists(&ids, w, v, cx),
                        true,
                    )
                })
            }
            k if k.starts_with("pl:") => {
                let id: i64 = k[3..].parse().ok()?;
                let nome = self.listas.playlist(id)?.nome.clone();
                let caminhos = self.motor.com_banco(|b| b.faixas_da_playlist(id)).ok()?;
                let mut vistos = std::collections::HashSet::new();
                let c = self.colecao.clone()?;
                let albuns: Vec<usize> = caminhos
                    .iter()
                    .filter_map(|cm| c.indice_do_caminho(cm))
                    .map(|fi| c.faixas[fi].album_idx)
                    .filter(|a| vistos.insert(*a))
                    .take(NO_CARROSSEL)
                    .collect();
                album_linha(self, albuns, cx).map(|e| (nome, Some(s(tr!("Da sua playlist"))), e, true))
            }
            k if k.starts_with("ge:") => {
                let c = self.colecao.clone()?;
                let g = c.generos.iter().find(|g| g.nome == k[3..])?;
                let l: Vec<usize> = g.albuns.iter().copied().take(NO_CARROSSEL).collect();
                album_linha(self, l, cx).map(|e| (g.nome.clone(), Some(s(tr!("Gênero"))), e, true))
            }
            k if k.starts_with("ar:") => {
                let c = self.colecao.clone()?;
                let nome = &k[3..];
                let l: Vec<usize> = (0..c.albuns.len())
                    .filter(|&a| c.albuns[a].artista.eq_ignore_ascii_case(nome))
                    .take(NO_CARROSSEL)
                    .collect();
                album_linha(self, l, cx).map(|e| (nome.to_owned(), Some(s(tr!("Artista"))), e, true))
            }
            _ => {
                let _ = cols;
                None
            }
        }
    }

    /// Cartões de playlist (capa empilhada com o mosaico, nome, quantas faixas).
    pub(crate) fn linha_playlists(&mut self, ids: &[i64], w: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let mut d = div().flex().gap(px(VAO));
        for &id in ids {
            let Some(pl) = self.listas.playlist(id).cloned() else {
                continue;
            };
            let capas = self.listas.capas.get(&id).cloned().unwrap_or_default();
            let inteligente = !pl.regras.trim().is_empty();
            let chave = format!("h_ini_pl{id}");
            let h = self.v(&chave, 0.0);
            let mosaico = self.mosaico_capas(capas, inteligente, w, v, cx);
            let sub = if inteligente {
                tr!("Playlist inteligente").to_owned()
            } else {
                trf!(
                    "Playlist · {a0}",
                    a0 = crate::telas::playlists::plural_faixas(pl.faixas)
                )
            };
            d = d.child(
                div()
                    .id(("ini_pl", id as usize))
                    .w(px(w))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .child(div().relative().top(px(-4.0 * h)).child(mosaico))
                    .child(
                        tipo(div(), t().tipo.body)
                            .font_weight(peso(600.0))
                            .truncate()
                            .text_color(hsla(cor::misturar(v.p.text, v.acento, 0.6 * h)))
                            .child(pl.nome.clone()),
                    )
                    .child(
                        tipo(div(), t().tipo.callout)
                            .text_color(v.fraco())
                            .truncate()
                            .child(sub),
                    )
                    .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                        me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |me, _, w, cx| {
                        let lugar = crate::abas::Lugar {
                            tela: Tela::Playlists,
                            detalhe: None,
                            playlist: Some(id),
                        };
                        me.executar(&Acao::AbrirLugar(lugar), w, cx);
                    })),
            );
        }
        d
    }

    /// O cabeçalho de uma seção do Início com as setas do carrossel e, no modo de personalizar, os
    /// controles de subir, descer, esconder e tirar.
    #[allow(clippy::too_many_arguments)]
    fn prateleira_inicio(
        &mut self,
        chave: &str,
        titulo: &str,
        sub: Option<&str>,
        conteudo: Div,
        rola: bool,
        oculta: bool,
        editando: bool,
        pos: usize,
        total: usize,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        use crate::telas::inicio::AcaoInicio;
        let k = chave.to_owned();
        let mut acoes = div().flex().items_center().gap(px(4.0));
        let botao = |me: &mut Self,
                     id: String,
                     icone: &'static str,
                     dica: &'static str,
                     a: AcaoInicio,
                     cx: &mut Context<Self>| {
            let hk = format!("h_{id}");
            let h = me.v(&hk, 0.0);
            div()
                .id(SharedString::from(id))
                .size(px(32.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(hsla(cor::misturar(v.p.surface_raised, v.p.text, 0.06 + 0.06 * h)))
                .child(ico(icone, 16.0, v.texto()))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
                .botao_a11y(dica)
                .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                    me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.listener(move |me, _, w, cx| me.executar(&Acao::Inicio(a.clone()), w, cx)))
        };
        if editando {
            if pos > 0 {
                acoes = acoes.child(botao(
                    self,
                    format!("ini_sobe_{k}"),
                    "chevron-up",
                    tr!("Subir"),
                    AcaoInicio::Mover(k.clone(), -1),
                    cx,
                ));
            }
            if pos + 1 < total {
                acoes = acoes.child(botao(
                    self,
                    format!("ini_desce_{k}"),
                    "chevron-down",
                    tr!("Descer"),
                    AcaoInicio::Mover(k.clone(), 1),
                    cx,
                ));
            }
            acoes = acoes.child(botao(
                self,
                format!("ini_olho_{k}"),
                if oculta { "eye" } else { "eye-off" },
                if oculta {
                    tr!("Mostrar no Início")
                } else {
                    tr!("Esconder do Início")
                },
                AcaoInicio::Alternar(k.clone()),
                cx,
            ));
            if k.contains(':') {
                acoes = acoes.child(botao(
                    self,
                    format!("ini_tirar_{k}"),
                    "x",
                    tr!("Tirar do Início"),
                    AcaoInicio::Tirar(k.clone()),
                    cx,
                ));
            }
        } else {
            if rola {
                acoes = acoes
                    .child(botao(
                        self,
                        format!("ini_esq_{k}"),
                        "chevron-left",
                        tr!("Voltar"),
                        AcaoInicio::Rolar(k.clone(), -1),
                        cx,
                    ))
                    .child(botao(
                        self,
                        format!("ini_dir_{k}"),
                        "chevron-right",
                        tr!("Avançar"),
                        AcaoInicio::Rolar(k.clone(), 1),
                        cx,
                    ));
            }
            acoes = acoes.child(botao(
                self,
                format!("ini_mais_{k}"),
                "ellipsis",
                tr!("Opções da seção"),
                AcaoInicio::MenuSecao(k.clone()),
                cx,
            ));
        }
        let corpo: AnyElement = if rola && !editando {
            let alca = self.rolagem_inicio(&k);
            div()
                .id(SharedString::from(format!("ini_car_{k}")))
                .w_full()
                .overflow_x_scroll()
                .track_scroll(&alca)
                .child(conteudo)
                .into_any_element()
        } else if editando {
            div()
                .w_full()
                .overflow_hidden()
                .h(px(96.0))
                .opacity(if oculta { 0.35 } else { 0.8 })
                .child(conteudo)
                .into_any_element()
        } else {
            div().w_full().overflow_hidden().child(conteudo).into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .when(editando, |d| {
                d.p(px(16.0))
                    .rounded(px(t().raio.card))
                    .border_1()
                    .border_color(if oculta { v.borda() } else { v.ac_a(0.35) })
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            // sem espaço, o subtítulo desce para a linha de baixo (e quebra), nunca passa da borda
                            .flex_wrap()
                            .items_baseline()
                            .gap(px(10.0))
                            .child(
                                tipo(div(), t().tipo.title2)
                                    .text_color(if oculta { v.tenue() } else { v.texto() })
                                    .child(titulo.to_owned()),
                            )
                            .when_some(sub, |d, s| {
                                d.child(
                                    tipo(div(), t().tipo.caption)
                                        .min_w_0()
                                        .text_color(v.tenue())
                                        .child(s.to_owned()),
                                )
                            })
                            .when(oculta, |d| {
                                d.child(
                                    tipo(div(), t().tipo.caption)
                                        .text_color(v.tenue())
                                        .child(tr!("escondida")),
                                )
                            }),
                    )
                    .child(acoes),
            )
            .child(corpo)
    }

    pub(crate) fn prateleira(titulo: &str, sub: Option<&str>, conteudo: impl IntoElement, v: &V) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                // sem espaço, o subtítulo desce para a linha de baixo (e quebra), nunca passa da borda
                div()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap(px(10.0))
                    .child(tipo(div(), t().tipo.title2).child(titulo.to_owned()))
                    .when_some(sub, |d, s| {
                        d.child(
                            tipo(div(), t().tipo.caption)
                                .min_w_0()
                                .text_color(v.tenue())
                                .child(s.to_owned()),
                        )
                    }),
            )
            .child(conteudo)
    }

    pub(crate) fn linha_albuns(&mut self, albuns: &[usize], w: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let mut d = div().flex().gap(px(VAO));
        for &a in albuns {
            d = d.child(self.cartao_album(a, w, v, cx).flex_none());
        }
        d
    }

    pub(crate) fn linha_artistas(
        &mut self,
        nomes: &[String],
        cols: usize,
        w: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        self.linha_artistas_de(nomes, 0, cols, w, v, cx)
    }

    /// Como `linha_artistas`, com os ids começando em `base` (para empilhar várias linhas numa grade).
    pub(crate) fn linha_artistas_de(
        &mut self,
        nomes: &[String],
        base: usize,
        cols: usize,
        w: f32,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let lado = (w - 24.0).clamp(72.0, 148.0);
        let mut d = div().flex().gap(px(VAO));
        for (i, nome) in nomes.iter().take(cols).enumerate() {
            let i = base + i;
            self.pedir_artista(nome);
            let chave = format!("h_ini_art{i}");
            let h = self.v(&chave, 0.0);
            let foto = self.avatar_de(nome, lado);
            let n = nome.clone();
            d = d.child(
                div()
                    .id(("ini_art", i))
                    .w(px(w))
                    .flex_none()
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
    pub(crate) fn faixas_recentes(&mut self, fis: &[usize], util: f32, v: &V, cx: &mut Context<Self>) -> Div {
        self.faixas_grade(fis, util, 2, v, cx)
    }

    /// As faixas em colunas de linhas compactas, até `linhas` linhas (a aba Faixas da busca usa muitas).
    pub(crate) fn faixas_grade(
        &mut self,
        fis: &[usize],
        util: f32,
        linhas: usize,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(c) = self.colecao.clone() else { return div() };
        let colunas = if util > 1100.0 { 3 } else { 2 };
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
            // o artista leva à página dele (busca e Início)
            let artista = self
                .celula_link(
                    ("ini_fx_art", pos),
                    f.artistas_texto(),
                    v.fraco(),
                    f.artistas.first().map(|a| Acao::AbrirArtistaDoNome(a.clone())),
                    v,
                    cx,
                )
                .text_size(px(t().tipo.caption.tamanho));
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
                        div().relative().child(capa).child(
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
                            .child(artista),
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
                            tr!("Tocando agora")
                        } else {
                            tr!("Continue de onde parou")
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
            ("list-music", formatar_num(c.faixas), tr!("faixas")),
            ("disc-3", formatar_num(c.albuns), tr!("álbuns")),
            ("mic-vocal", formatar_num(c.artistas), tr!("artistas")),
            (
                "audio-waveform",
                formatar_num(horas.round() as u64),
                tr!("horas de música"),
            ),
            (
                "library",
                format!("{gb:.0} GB").replace('.', i18n::virgula()),
                tr!("no disco"),
            ),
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
            .child(linha)
            .when(c.faixas == 0 && self.varredura.is_none(), |d| {
                d.child(
                    tipo(div(), t().tipo.callout).text_color(v.fraco()).child(tr!(
                        "Ainda não há música aqui. Baixe por um plugin ou pelo Soulseek, ou traga do Spotify: tudo chega na pasta da coleção e aparece nesta tela."
                    )),
                )
            })
            // a varredura andando (a primeira, de uma coleção grande, leva um tempo): diz que está lendo
            .when_some(
                self.varredura
                    .as_ref()
                    .filter(|(_, feitos, total)| *total > 0 || *feitos > 0),
                |d, (_, feitos, total)| {
                    d.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .text_color(v.fraco())
                            .child(ico("loader-circle", 14.0, v.ac()))
                            .child(
                                tipo(div(), t().tipo.caption)
                                    .font_features(tnum())
                                    .child(if *total > 0 {
                                        trf!(
                                            "Lendo a coleção: {feitos} de {total} arquivos",
                                            feitos = formatar_num(*feitos),
                                            total = formatar_num(*total)
                                        )
                                    } else {
                                        trf!(
                                            "Procurando música nas pastas: {n} arquivos até agora",
                                            n = formatar_num(*feitos)
                                        )
                                    }),
                            ),
                    )
                },
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(v.tenue())
                    .child(Self::kbd(tr!("Ctrl K"), v))
                    .child(tipo(div(), t().tipo.caption).child(tr!("busca qualquer coisa"))),
            )
    }
}
