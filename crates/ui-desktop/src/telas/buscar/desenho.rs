//! A aba Buscar (R7.2; completa na R7.6): o campo mora na própria aba, lá em cima. Vazia, a página
//! explora a coleção por categorias (Descobrir, Da sua coleção, Gêneros, Décadas); com texto, mostra
//! os resultados em abas sublinhadas: Tudo, Faixas, Álbuns, Artistas, Playlists e Soulseek.

use crate::registro_ui::Ouvir as _;
use crate::render::*;
use crate::telas::buscar::{ABA_CATALOGO, ABA_PLUGINS, ABA_SOULSEEK, ABAS, AcaoBusca, Categoria};
use crate::telas::colecao::desenho::VAO;
use crate::telas::colecao::desenho::{cor_do_nome, cor_do_nome_girada};

/// O que a busca achou (calculado a cada quadro: a coleção já tem os índices prontos).
struct Achados {
    faixas: Vec<usize>,
    albuns: Vec<usize>,
    artistas: Vec<String>,
    playlists: Vec<i64>,
}

impl Casca {
    pub(crate) fn tela_buscar(&mut self, p: f32, ds: &mut Desenho, largura: f32) -> Div {
        let util = crate::acesso_ui::ao_lado_da_barra(largura - 72.0).max(320.0);
        let q = self.buscar.campo.read(ds.cx).value().trim().to_string();
        let Some(c) = self.colecao.clone() else {
            return div();
        };
        let cols = ((util + VAO) / (self.cartao_min() + VAO)).floor().max(3.0) as usize;
        let w = (util - VAO * (cols as f32 - 1.0)) / cols as f32;
        let grade = Grade { util, cols, w };
        let corpo = if q.is_empty() {
            match self.buscar.categoria {
                Some(k) => self.buscar_categoria(k, &c, p, grade, ds),
                None => self.buscar_explorar(&c, p, util, ds),
            }
        } else if core_pipeline::esteira::e_link(&q) {
            self.buscar_link(&q, p, ds)
        } else {
            self.buscar_resultados(&q, &c, p, grade, ds)
        };
        div().size_full().image_cache(self.capas_lru.clone()).child(
            div()
                .id("buscar_rolagem")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.buscar.rolagem)
                .child(corpo.pb(px(40.0))),
        )
    }

    /// Vazia: as categorias para explorar.
    fn buscar_explorar(&mut self, c: &Arc<core_library::colecao::Colecao>, p: f32, util: f32, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let mut corpo = div().flex().flex_col().gap(px(30.0));
        corpo = corpo.child(Self::entrar(
            Self::cabecalho(
                tr!("Explorar"),
                tr!("Digite lá em cima, na aba, ou explore a sua coleção."),
                v,
            ),
            0,
            p,
        ));
        if !self.buscar.recentes.is_empty() {
            corpo = corpo.child(Self::entrar(self.buscas_recentes(ds), 0, p));
        }
        if let Some(g) = self.guardados(p, util, ds) {
            corpo = corpo.child(g);
        }
        let gcols = ((util + 16.0) / (200.0 + 16.0)).floor().max(2.0) as usize;
        let gw = (util - 16.0 * (gcols as f32 - 1.0)) / gcols as f32;
        let agora = crate::telas::playlists::agora_s();

        // Descobrir e Salvos
        let mut linha = div().flex().flex_wrap().gap(px(16.0));
        let salvos = self.id_salvos();
        let n_salvos = salvos.and_then(|id| self.listas.playlist(id)).map_or(0, |pl| pl.faixas);
        let cartoes: Vec<(String, String, &'static str, Acao)> = vec![
            (
                tr!("Descobrir").into(),
                tr!("Prévias do que você quase não ouve").into(),
                "compass",
                Acao::Ir(Tela::Descobrir),
            ),
            (
                i18n::tr(crate::telas::descobrir::SALVOS).into(),
                if n_salvos > 0 {
                    crate::telas::playlists::plural_faixas(n_salvos)
                } else {
                    tr!("Salve no Descobrir").into()
                },
                "bookmark",
                match salvos {
                    Some(id) => Acao::AbrirLugar(crate::abas::Lugar {
                        tela: Tela::Playlists,
                        detalhe: None,
                        playlist: Some(id),
                    }),
                    None => Acao::Ir(Tela::Descobrir),
                },
            ),
        ];
        for (k, (nome, sub, icone, acao)) in cartoes.into_iter().enumerate() {
            linha = linha.child(self.cartao_explorar(
                &format!("exd{k}"),
                |h| cartao_categoria(&nome, Some(&sub), icone, gw, h),
                acao,
                ds.cx,
            ));
        }
        corpo = corpo.child(Self::entrar(Self::prateleira(tr!("Descobrir"), None, linha, v), 1, p));

        // da sua coleção
        let mut linha = div().flex().flex_wrap().gap(px(16.0));
        for (k, cat) in [Categoria::Chegou, Categoria::Esquecidas, Categoria::Nunca]
            .into_iter()
            .enumerate()
        {
            let n = cat.albuns(c, agora).len();
            if n == 0 && cat != Categoria::Chegou {
                continue;
            }
            let sub = crate::telas::colecao::desenho::plural(n, tr!("álbum"), tr!("álbuns"));
            linha = linha.child(self.cartao_explorar(
                &format!("exc{k}"),
                |h| cartao_categoria(&cat.titulo(), Some(&sub), cat.icone(), gw, h),
                Acao::Busca(AcaoBusca::Categoria(Some(cat))),
                ds.cx,
            ));
        }
        corpo = corpo.child(Self::entrar(
            Self::prateleira(tr!("Da sua coleção"), None, linha, v),
            2,
            p,
        ));

        // gêneros
        let mut gs: Vec<usize> = (0..c.generos.len())
            .filter(|&i| !c.generos[i].nome.trim().is_empty())
            .collect();
        gs.sort_by_key(|&i| std::cmp::Reverse(c.generos[i].faixas.len()));
        let mut grade = div().flex().flex_wrap().gap(px(16.0));
        for (k, &gi) in gs.iter().take(gcols * 3).enumerate() {
            let nome = c.generos[gi].nome.clone();
            let sub = crate::telas::colecao::desenho::plural(c.generos[gi].albuns.len(), tr!("álbum"), tr!("álbuns"));
            let acao = Acao::AbrirLugar(crate::abas::Lugar {
                tela: Tela::Generos,
                detalhe: Some(crate::app::Detalhe::Genero(gi)),
                playlist: None,
            });
            grade = grade.child(self.cartao_explorar(
                &format!("exg{k}"),
                |h| cartao_categoria(&nome, Some(&sub), "tag", gw, h),
                acao,
                ds.cx,
            ));
        }
        if !gs.is_empty() {
            corpo = corpo.child(Self::entrar(Self::prateleira(tr!("Gêneros"), None, grade, v), 3, p));
        }

        // décadas
        let decadas = crate::telas::buscar::decadas(c);
        if decadas.len() > 1 {
            let mut grade = div().flex().flex_wrap().gap(px(16.0));
            for (k, (d, n)) in decadas.into_iter().rev().enumerate() {
                let cat = Categoria::Decada(d);
                let sub = crate::telas::colecao::desenho::plural(n, tr!("álbum"), tr!("álbuns"));
                grade = grade.child(self.cartao_explorar(
                    &format!("exa{k}"),
                    |h| cartao_categoria(&cat.titulo(), Some(&sub), cat.icone(), gw, h),
                    Acao::Busca(AcaoBusca::Categoria(Some(cat))),
                    ds.cx,
                ));
            }
            corpo = corpo.child(Self::entrar(Self::prateleira(tr!("Décadas"), None, grade, v), 4, p));
        }
        corpo
    }

    /// Uma categoria aberta: os álbuns dela em grade, com o "voltar".
    fn buscar_categoria(
        &mut self,
        k: Categoria,
        c: &Arc<core_library::colecao::Colecao>,
        p: f32,
        Grade { cols, w, .. }: Grade,
        ds: &mut Desenho,
    ) -> Div {
        let v = ds.v;
        let l = k.albuns(c, crate::telas::playlists::agora_s());
        let h = self.v("h_bus_volta", 0.0);
        let voltar = tipo(div(), t().tipo.callout)
            .id("bus_volta")
            .h(px(32.0))
            .pl(px(6.0))
            .pr(px(12.0))
            .rounded_full()
            .bg(v.ac_a(0.08 * h))
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .text_color(v.fraco())
            .child(
                div()
                    .relative()
                    .left(px(-2.0 * h))
                    .child(ico("chevron-left", 18.0, v.fraco())),
            )
            .child(tr!("Explorar"))
            .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                me.alvo("h_bus_volta", "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(
                ds.cx
                    .ouvir(|me, _, w, cx| me.executar(&Acao::Busca(AcaoBusca::Categoria(None)), w, cx)),
            );
        let mut corpo = div().flex().flex_col().gap(px(24.0));
        corpo = corpo.child(Self::entrar(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(div().flex().child(voltar))
                .child(Self::cabecalho(
                    &k.titulo(),
                    &format!(
                        "{} · {}",
                        k.subtitulo(),
                        crate::telas::colecao::desenho::plural(l.len(), tr!("álbum"), tr!("álbuns"))
                    ),
                    v,
                )),
            0,
            p,
        ));
        if l.is_empty() {
            corpo = corpo.child(
                tipo(div(), t().tipo.body)
                    .text_color(v.fraco())
                    .child(tr!("Nada aqui por enquanto.")),
            );
        }
        let mut grade = div().flex().flex_col().gap(px(28.0));
        for linha in l.chunks(cols) {
            grade = grade.child(self.linha_albuns(linha, w, ds));
        }
        corpo.child(Self::entrar(grade, 1, p))
    }

    /// Com texto: as abas de resultado e a aba aberta.
    fn buscar_resultados(
        &mut self,
        q: &str,
        c: &Arc<core_library::colecao::Colecao>,
        p: f32,
        Grade { util, cols, w }: Grade,
        ds: &mut Desenho,
    ) -> Div {
        let v = ds.v;
        let nomes: Vec<(i64, String)> = self
            .listas
            .playlists
            .iter()
            .map(|pl| (pl.id, pl.nome.clone()))
            .collect();
        let a = Achados {
            // a grafia mais perto primeiro; as mais tocadas desempatam (o fuzzy fica por último)
            faixas: c.faixas_por_proximidade(q),
            albuns: c.albuns_por_proximidade(q),
            artistas: c
                .artistas_por_proximidade(self.colecao_ui.tipo_artista, q)
                .into_iter()
                .map(|i| c.artistas(self.colecao_ui.tipo_artista)[i].nome.clone())
                .collect(),
            playlists: crate::telas::buscar::playlists_que_casam(&nomes, q),
        };
        let contagem = [
            None,
            Some(a.faixas.len()),
            Some(a.albuns.len()),
            Some(a.artistas.len()),
            Some(a.playlists.len()),
            None,
            None,
        ];
        let aba = self.buscar.aba.min(ABAS.len() - 1);
        let mut corpo = div().flex().flex_col().gap(px(26.0));
        corpo = corpo.child(Self::entrar(
            div()
                .flex()
                .flex_col()
                .max_w(px(util))
                .gap(px(14.0))
                .child(tipo(div(), t().tipo.title1).truncate().child(format!("“{q}”")))
                .child(self.abas_resultado(aba, &contagem, ds)),
            0,
            p,
        ));
        let vazio = |texto: String| tipo(div(), t().tipo.body).text_color(v.fraco()).child(texto);
        match aba {
            0 => {
                let nada =
                    a.faixas.is_empty() && a.albuns.is_empty() && a.artistas.is_empty() && a.playlists.is_empty();
                if nada {
                    corpo = corpo.child(vazio(trf!("Nada na sua coleção com “{q}”.", q = q)));
                }
                // as seções na ordem do quanto o melhor item de cada uma casa com a busca: "eagles" põe o
                // artista Eagles (nome igual) antes das faixas que só têm Eagles no artista
                let mut ordem: Vec<(u8, usize)> = vec![
                    (ordem_faixas(c, &a.faixas, q), 1),
                    (ordem_albuns(c, &a.albuns, q), 2),
                    (
                        a.artistas
                            .first()
                            .map_or(u8::MAX, |n| core_library::colecao::proximidade(q, n)),
                        3,
                    ),
                    (
                        a.playlists
                            .first()
                            .and_then(|id| nomes.iter().find(|(i, _)| i == id))
                            .map_or(u8::MAX, |(_, n)| core_library::colecao::proximidade(q, n)),
                        4,
                    ),
                ];
                ordem.sort_by_key(|&(nota, secao)| (nota, secao));
                for (pos, &(_, secao)) in ordem.iter().enumerate() {
                    let atraso = pos + 1;
                    match secao {
                        1 if !a.faixas.is_empty() => {
                            let el = self.faixas_grade(&a.faixas, util, 2, ds);
                            corpo = corpo.child(Self::entrar(
                                self.secao_resultado(tr!("Faixas"), 1, a.faixas.len(), el, ds),
                                atraso,
                                p,
                            ));
                        }
                        2 if !a.albuns.is_empty() => {
                            let l: Vec<usize> = a.albuns.iter().copied().take(cols).collect();
                            let el = self.linha_albuns(&l, w, ds);
                            corpo = corpo.child(Self::entrar(
                                self.secao_resultado(tr!("Álbuns"), 2, a.albuns.len(), el, ds),
                                atraso,
                                p,
                            ));
                        }
                        3 if !a.artistas.is_empty() => {
                            let el = self.linha_artistas(&a.artistas, cols, w, ds);
                            corpo = corpo.child(Self::entrar(
                                self.secao_resultado(tr!("Artistas"), 3, a.artistas.len(), el, ds),
                                atraso,
                                p,
                            ));
                        }
                        4 if !a.playlists.is_empty() => {
                            let l: Vec<i64> = a.playlists.iter().copied().take(cols).collect();
                            let el = self.linha_playlists(&l, w, ds);
                            corpo = corpo.child(Self::entrar(
                                self.secao_resultado(tr!("Playlists"), 4, a.playlists.len(), el, ds),
                                atraso,
                                p,
                            ));
                        }
                        _ => {}
                    }
                }
                corpo = corpo.child(Self::entrar(self.cartao_soulseek(q, nada, ds), 5, p));
            }
            1 => {
                if a.faixas.is_empty() {
                    corpo = corpo.child(vazio(tr!("Nenhuma faixa.").into()));
                } else {
                    let linhas = a.faixas.len().min(150).div_ceil(if util > 1100.0 { 3 } else { 2 });
                    corpo = corpo.child(Self::entrar(self.faixas_grade(&a.faixas, util, linhas, ds), 1, p));
                }
            }
            2 => {
                if a.albuns.is_empty() {
                    corpo = corpo.child(vazio(tr!("Nenhum álbum.").into()));
                }
                let mut grade = div().flex().flex_col().gap(px(28.0));
                for linha in a
                    .albuns
                    .iter()
                    .copied()
                    .take(cols * 12)
                    .collect::<Vec<_>>()
                    .chunks(cols)
                {
                    grade = grade.child(self.linha_albuns(linha, w, ds));
                }
                corpo = corpo.child(Self::entrar(grade, 1, p));
            }
            3 => {
                if a.artistas.is_empty() {
                    corpo = corpo.child(vazio(tr!("Nenhum artista.").into()));
                }
                let mut grade = div().flex().flex_col().gap(px(24.0));
                let l: Vec<String> = a.artistas.iter().take(cols * 10).cloned().collect();
                for (r, linha) in l.chunks(cols).enumerate() {
                    grade = grade.child(self.linha_artistas_de(linha, r * cols, cols, w, ds));
                }
                corpo = corpo.child(Self::entrar(grade, 1, p));
            }
            4 => {
                if a.playlists.is_empty() {
                    corpo = corpo.child(vazio(tr!("Nenhuma playlist com esse nome.").into()));
                }
                let mut grade = div().flex().flex_col().gap(px(28.0));
                for linha in a.playlists.chunks(cols) {
                    grade = grade.child(self.linha_playlists(linha, w, ds));
                }
                corpo = corpo.child(Self::entrar(grade, 1, p));
            }
            ABA_CATALOGO => corpo = corpo.child(self.aba_catalogo(q, p, util, ds)),
            ABA_PLUGINS => corpo = corpo.child(self.aba_plugins(q, p, ds)),
            _ => {
                corpo = corpo.child(Self::entrar(self.cartao_soulseek(q, true, ds), 1, p));
            }
        }
        corpo
    }

    /// As abas de resultado: texto com um traço embaixo da aberta (diferentes das pílulas do Início).
    fn abas_resultado(&mut self, aba: usize, contagem: &[Option<usize>], ds: &mut Desenho) -> Div {
        let abas = ABAS
            .iter()
            .enumerate()
            .map(|(i, nome)| crate::telas::paginas::desenho::AbaSub {
                rotulo: i18n::tr(nome).to_owned(),
                icone: match i {
                    ABA_SOULSEEK => Some("radio"),
                    ABA_CATALOGO => Some("library"),
                    ABA_PLUGINS => Some("plug"),
                    _ => None,
                },
                // aqui as vazias ficam (mostram 0): a busca diz o que não achou
                n: contagem
                    .get(i)
                    .copied()
                    .flatten()
                    .map(|n| n.max(usize::from(n == 0 && i != aba))),
            })
            .collect();
        self.abas_sublinhadas("bus_aba", abas, aba, |i| Acao::Busca(AcaoBusca::Aba(i)), ds)
    }

    /// Retorno R9, item 6: as 3 últimas buscas numa linha discreta; "Ver tudo" abre o histórico inteiro.
    fn buscas_recentes(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let todas = self.buscar.recentes_todas;
        let n = self.buscar.recentes.len();
        let mostrar: Vec<String> = self
            .buscar
            .recentes
            .iter()
            .take(if todas { n } else { 3 })
            .cloned()
            .collect();
        let link = |me: &mut Self, id: &'static str, rotulo: &'static str, acao: AcaoBusca, cx: &mut Context<Self>| {
            let hk = format!("h_{id}");
            let h = me.v(&hk, 0.0);
            tipo(div(), t().tipo.callout)
                .id(id)
                .flex_none()
                .cursor_pointer()
                .font_weight(peso(600.0))
                .text_color(hsla(cor::misturar(v.p.text_muted, v.acento, 0.3 + 0.7 * h)))
                .child(rotulo)
                .on_hover(cx.ouvir(move |me, e: &bool, _, cx| {
                    me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                    cx.notify();
                }))
                .on_click(cx.ouvir(move |me, _, w, cx| me.executar(&Acao::Busca(acao.clone()), w, cx)))
        };
        let mut itens = div().flex().flex_wrap().gap(px(8.0)).flex_1().min_w_0();
        for (i, q) in mostrar.into_iter().enumerate() {
            let hk = format!("h_bus_rec{i}");
            let h = self.v(&hk, 0.0);
            let esquecer = self.mini_botao(
                ("bus_rec_x", i),
                "x",
                tr!("Tirar do histórico"),
                false,
                ds,
                Acao::Busca(AcaoBusca::Esquecer(q.clone())),
            );
            let alvo = q.clone();
            itens =
                itens.child(
                    tipo(div(), t().tipo.callout)
                        .id(("bus_rec", i))
                        .h(px(32.0))
                        .pl(px(12.0))
                        .pr(px(2.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .bg(hsla(cor::misturar(v.p.surface_raised, v.acento, 0.06 * h)))
                        .border_1()
                        .border_color(v.borda())
                        .text_color(v.fraco())
                        .child(ico("history", 13.0, v.tenue()))
                        .child(div().max_w(px(260.0)).truncate().child(q))
                        .child(esquecer)
                        .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                            me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                            cx.notify();
                        }))
                        .on_click(ds.cx.ouvir(move |me, _, w, cx| {
                            me.executar(&Acao::Busca(AcaoBusca::Recente(alvo.clone())), w, cx)
                        })),
                );
        }
        let mut fim = div().flex().items_center().gap(px(16.0)).flex_none().h(px(32.0));
        if todas {
            fim = fim
                .child(link(
                    self,
                    "bus_hist_limpar",
                    tr!("Limpar histórico"),
                    AcaoBusca::LimparHistorico,
                    ds.cx,
                ))
                .child(link(
                    self,
                    "bus_hist_menos",
                    tr!("Mostrar menos"),
                    AcaoBusca::HistoricoInteiro(false),
                    ds.cx,
                ));
        } else if n > 3 {
            fim = fim.child(link(
                self,
                "bus_hist_tudo",
                tr!("Ver todo o histórico"),
                AcaoBusca::HistoricoInteiro(true),
                ds.cx,
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .child(tr!("Buscas recentes")),
            )
            .child(div().flex().items_start().gap(px(16.0)).child(itens).child(fim))
    }

    /// Uma seção da aba Tudo, com "Ver tudo" que abre a aba dela.
    fn secao_resultado(&mut self, titulo: &str, aba: usize, n: usize, conteudo: Div, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let hk = format!("h_bus_ver{aba}");
        let h = self.v(&hk, 0.0);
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
                    .child(
                        tipo(div(), t().tipo.caption)
                            .font_features(tnum())
                            .text_color(v.tenue())
                            .child(n.to_string()),
                    )
                    .child(div().flex_1())
                    .child(
                        tipo(div(), t().tipo.callout)
                            .id(("bus_ver", aba))
                            .cursor_pointer()
                            .font_weight(peso(600.0))
                            .text_color(hsla(cor::misturar(v.p.text_muted, v.acento, 0.3 + 0.7 * h)))
                            .child(tr!("Ver tudo"))
                            .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                                cx.notify();
                            }))
                            .on_click(
                                ds.cx
                                    .ouvir(move |me, _, w, cx| me.executar(&Acao::Busca(AcaoBusca::Aba(aba)), w, cx)),
                            ),
                    ),
            )
            .child(conteudo)
    }

    /// O convite para buscar o mesmo texto no Soulseek (a aba Soulseek e o fim da aba Tudo).
    fn cartao_soulseek(&mut self, q: &str, grande: bool, ds: &mut Desenho) -> Div {
        let v = ds.v;
        // com um plugin de baixar, dá para pedir sem escolher: ele tenta primeiro e o Soulseek fica de reserva
        let pedir = self.motor.traz_por_plugin().then(|| {
            [
                ("bus_pedir_f", tr!("Pedir a música"), true),
                ("bus_pedir_a", tr!("Pedir o álbum"), false),
            ]
            .map(|(id, rotulo, faixa)| {
                let acao = Acao::Catalogo(crate::telas::catalogo::AcaoCatalogo::Trazer(q.to_owned(), faixa));
                self.botao_dialogo(id, rotulo, crate::render::dialogos::Estilo::Secundario, ds, acao)
            })
        });
        let conectado = self.slsk.conectado();
        let sub = if pedir.is_some() {
            tr!("Pedindo, o seu plugin de baixar tenta primeiro. No Soulseek, você escolhe de quem baixar.")
        } else if conectado {
            tr!("Abre a tela do Soulseek com esta busca; o que você baixar entra na Esteira.")
        } else {
            tr!("O Soulseek está desconectado: a tela dele abre para você entrar e buscar.")
        };
        let botao = self.botao_dialogo(
            "bus_slsk",
            tr!("Buscar no Soulseek"),
            crate::render::dialogos::Estilo::Primario,
            ds,
            Acao::Busca(AcaoBusca::Soulseek),
        );
        div()
            .p(px(if grande { 22.0 } else { 16.0 }))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(hsla(com_alfa(v.p.outline, 0.5)))
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .size(px(if grande { 52.0 } else { 40.0 }))
                    .rounded_full()
                    .bg(v.ac_a(0.14))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(ico("radio", if grande { 24.0 } else { 18.0 }, v.ac())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        tipo(div(), if grande { t().tipo.title2 } else { t().tipo.body })
                            .font_weight(peso(600.0))
                            .truncate()
                            .child(if grande {
                                trf!("Buscar “{q}” no Soulseek", q = q)
                            } else {
                                tr!("Não achou? Procure no Soulseek").to_owned()
                            }),
                    )
                    .child(tipo(div(), t().tipo.callout).text_color(v.fraco()).child(sub)),
            )
            .children(pedir.into_iter().flatten())
            .child(botao)
    }

    /// Um cartão colorido do Explorar (a cor vem do nome; o ícone diz o tipo).
    fn cartao_explorar(
        &mut self,
        id: &str,
        cartao: impl FnOnce(f32) -> Div,
        acao: Acao,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hk = format!("h_bus_{id}");
        let h = self.v(&hk, 0.0);
        cartao(h)
            .id(SharedString::from(format!("bus_{id}")))
            .on_hover(cx.ouvir(move |me, e: &bool, _, cx| {
                me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.ouvir(move |me, _, w, cx| {
                me.executar(&acao, w, cx);
                cx.notify();
            }))
    }
}

/// O cartão de gênero (dicionário: o formato diz o tipo): o gradiente do gênero, o nome no alto e a
/// etiqueta inclinada no canto de baixo, que é o sinal de "gênero" em todo o app.
pub(crate) fn cartao_categoria(nome: &str, sub: Option<&str>, icone: &'static str, largura: f32, h: f32) -> Div {
    let fundo = cor_do_nome_girada(nome, 0.52, 0.12, 40.0);
    let topo = cor_do_nome(nome, 0.64, 0.13);
    let texto = cor::sobre(fundo);
    div()
        .w(px(largura))
        .h(px(104.0))
        .relative()
        .overflow_hidden()
        .rounded(px(t().raio.card))
        .bg(gpui_kit::linear_gradient(
            135.0,
            gpui_kit::linear_color_stop(hsla(cor::misturar(topo, texto, 0.06 * h)), 0.0),
            gpui_kit::linear_color_stop(hsla(fundo), 1.0),
        ))
        .cursor_pointer()
        .child(
            tipo(div(), t().tipo.title2)
                .absolute()
                .top(px(14.0))
                .left(px(16.0))
                .right(px(64.0))
                .line_clamp(2)
                .text_ellipsis()
                .text_color(hsla(texto))
                .child(nome.to_owned()),
        )
        .child(
            div()
                .absolute()
                .bottom(px(10.0 + 4.0 * h))
                .right(px(12.0))
                .size(px(40.0))
                .rounded_full()
                .bg(hsla(com_alfa(texto, 0.16)))
                .flex()
                .items_center()
                .justify_center()
                .child(ico(icone, 20.0, hsla(texto))),
        )
        .when_some(sub, |d, s| {
            d.child(
                tipo(div(), t().tipo.caption)
                    .absolute()
                    .bottom(px(14.0))
                    .left(px(16.0))
                    .right(px(64.0))
                    .truncate()
                    .text_color(hsla(com_alfa(texto, 0.78)))
                    .child(s.to_owned()),
            )
        })
}

/// A nota da melhor faixa (a primeira, já ordenada pela proximidade): menor casa mais.
fn ordem_faixas(c: &core_library::colecao::Colecao, faixas: &[usize], q: &str) -> u8 {
    faixas.first().map_or(u8::MAX, |&i| {
        let f = &c.faixas[i];
        core_library::colecao::proximidade_item(q, f.titulo_ou_arquivo(), &[&f.artistas_texto(), &f.album])
    })
}

/// A nota do melhor álbum.
fn ordem_albuns(c: &core_library::colecao::Colecao, albuns: &[usize], q: &str) -> u8 {
    albuns.first().map_or(u8::MAX, |&i| {
        let a = &c.albuns[i];
        core_library::colecao::proximidade_item(q, &a.titulo, &[&a.artista])
    })
}
