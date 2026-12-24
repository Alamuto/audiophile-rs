//! A tela dos plugins, uma aba por tipo, e a aba Plugins da Busca.

use engine::plugins::Tipo;

use crate::render::*;
use crate::telas::catalogo::desenho::quadrado;
use crate::telas::editor::AcaoEditor;
use crate::telas::plugins::desenho::etiqueta;
use crate::telas::procurar::{ABAS, AcaoProcurar, Alvo, Resposta, acao as a, tem_tempo, texto_limpo};
use crate::telas::servicos::AcaoServico;

/// Linhas da letra mostradas em cada cartão.
const LINHAS: usize = 14;

fn nome_da_aba(t: Tipo) -> &'static str {
    match t {
        Tipo::Baixar => tr!("Músicas"),
        Tipo::Letras => tr!("Letras"),
        Tipo::Dados => tr!("Dados"),
        Tipo::Links => tr!("Links"),
    }
}

fn explica(t: Tipo) -> &'static str {
    match t {
        Tipo::Baixar => tr!(
            "Procure uma música ou cole um link de música, de álbum ou de uma playlist do Spotify ou do YouTube. O \
             que você trouxer passa pela Esteira."
        ),
        Tipo::Letras => tr!("Compare a letra de cada plugin com a atual e fique com a melhor."),
        Tipo::Dados => tr!("Título, álbum, ano e capa. Nada é gravado antes de você salvar."),
        Tipo::Links => tr!("Veja onde mais uma música está, pelo nome ou pelo link."),
    }
}

impl Casca {
    pub(crate) fn tela_plugins(&mut self, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let aba = self.procurar.aba;
        let abas: Vec<(&'static str, String)> = ABAS.iter().map(|x| ("", nome_da_aba(*x).to_owned())).collect();
        let atual = ABAS.iter().position(|x| *x == aba).unwrap_or(0);
        let acoes = ABAS.iter().map(|x| a(AcaoProcurar::Aba(*x))).collect();
        let seg = self.segmentos_prontos("proc_aba", &abas, atual, 110.0, acoes, v, cx);
        let topo = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap(px(12.0))
            .child(Self::cabecalho_flex(tr!("Plugins"), explica(aba), v))
            .child(seg);
        let corpo = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .pb(px(48.0))
            .child(Self::entrar(topo, 0, p));
        if self.motor.plugins().ativos(aba).is_empty() {
            return corpo.child(Self::entrar(self.sem_plugin(v, cx), 1, p));
        }
        let trabalhando = self.procurar.trabalhando.is_some();
        let barra = match aba {
            Tipo::Baixar | Tipo::Links => {
                let campo = self.procurar.campo.clone();
                let b = self.botao_procurar(trabalhando, v, cx);
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(self.campo(&campo, None, v).flex_1().min_w_0())
                    .child(b)
            }
            Tipo::Letras | Tipo::Dados => self.barra_da_faixa(aba, trabalhando, v, cx),
        };
        let resto = self.resposta_dos_plugins(v, cx);
        corpo.child(Self::entrar(barra, 1, p)).child(Self::entrar(resto, 2, p))
    }

    /// A aba Plugins da Busca, com o que está escrito nela.
    pub(crate) fn aba_plugins(&mut self, q: &str, p: f32, v: &V, cx: &mut Context<Self>) -> Div {
        let sabem = self.motor.plugins().ativos(Tipo::Baixar);
        if !sabem.iter().any(|x| x.ficha.busca.is_some()) {
            return Self::entrar(self.sem_plugin(v, cx), 1, p);
        }
        self.procurar_na_busca(q, cx);
        Self::entrar(self.resposta_dos_plugins(v, cx), 1, p)
    }

    fn sem_plugin(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let b = self.botao(
            "proc_instalar",
            Some("plug"),
            tr!("Abrir os plugins"),
            true,
            v,
            cx,
            Acao::Procurar(AcaoProcurar::Instalar),
        );
        Self::vazio_slsk(
            "plug",
            tr!("Nenhum plugin ligado faz isto"),
            tr!("Instale ou ligue um em Configurações, na seção Plugins."),
            false,
            Some(b.into_any_element()),
            v,
        )
    }

    fn botao_procurar(&mut self, trabalhando: bool, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, icone, nome, acao) = if trabalhando {
            ("proc_parar", "x", tr!("Parar"), AcaoProcurar::Parar)
        } else {
            ("proc_ir", "search", tr!("Procurar"), AcaoProcurar::Ir)
        };
        self.botao(id, Some(icone), nome, !trabalhando, v, cx, a(acao))
    }

    /// A faixa em que os plugins de letra e de dados trabalham.
    fn barra_da_faixa(&mut self, aba: Tipo, trabalhando: bool, v: &V, cx: &mut Context<Self>) -> Div {
        let linha = div().flex().items_center().gap(px(12.0));
        let Some(Alvo {
            caminho,
            titulo,
            artista,
        }) = self.procurar_alvo()
        else {
            return linha.child(quadrado("music", false, v)).child(Self::textos_catalogo(
                tr!("Escolha uma faixa"),
                tr!("Toque uma música, ou use o menu dela."),
                v,
            ));
        };
        let b = if aba == Tipo::Dados {
            self.botao(
                "proc_dados",
                Some("tags"),
                tr!("Procurar dados"),
                true,
                v,
                cx,
                Acao::Editor(AcaoEditor::AbrirComSugestao(caminho)),
            )
        } else {
            self.botao_procurar(trabalhando, v, cx)
        };
        linha
            .child(quadrado("music", false, v))
            .child(Self::textos_catalogo(&titulo, &artista, v))
            .child(b)
    }

    fn resposta_dos_plugins(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        if self.procurar.trabalhando.is_some() {
            let (t, s) = (tr!("Perguntando aos plugins"), tr!("Pode levar alguns segundos."));
            return Self::vazio_slsk("loader-circle", t, s, true, None, v);
        }
        let r = match self.procurar.resposta.clone() {
            None => return div(),
            Some(Err(e)) => return Self::vazio_slsk("circle-alert", tr!("Não deu certo"), &e, false, None, v),
            Some(Ok(r)) => r,
        };
        let vazia = match &*r {
            Resposta::Musicas(l) => l.is_empty(),
            Resposta::Letras(l, _) => l.is_empty(),
            Resposta::Links(x) => x.links.is_empty(),
        };
        if vazia {
            let sabem = |p: &engine::plugins::Plugin| p.ficha.busca.is_some();
            let s = match &*r {
                Resposta::Musicas(_) if !self.motor.plugins().ativos(Tipo::Baixar).iter().any(sabem) => {
                    tr!("Os plugins ligados não sabem procurar por nome: eles só recebem links.")
                }
                _ => tr!("Nenhum plugin ligado achou isto."),
            };
            return Self::vazio_slsk("search-x", tr!("Nada encontrado"), s, false, None, v);
        }
        let mut d = div().flex().flex_col().gap(px(10.0));
        match &*r {
            Resposta::Musicas(l) => {
                for (i, x) in l.iter().enumerate() {
                    let sub: Vec<&str> = [&x.artista, &x.album, &x.plugin]
                        .into_iter()
                        .map(String::as_str)
                        .filter(|s| !s.is_empty())
                        .collect();
                    let pedido = self.procurar.pedidos.contains(&x.link);
                    let trazer = self.mini_botao(
                        ("proc_trazer", i),
                        if pedido { "check" } else { "download" },
                        if pedido { tr!("Pedido") } else { tr!("Trazer") },
                        pedido,
                        v,
                        cx,
                        a(AcaoProcurar::Trazer(x.link.clone())),
                    );
                    let linha = self
                        .linha_de_fora(("proc_mus", i), v, cx)
                        .child(quadrado("music", false, v))
                        .child(Self::textos_catalogo(&x.titulo, &sub.join(" · "), v))
                        .when(!x.qualidade.is_empty(), |d| d.child(etiqueta(&x.qualidade, v.acento)))
                        .child(trazer);
                    d = d.child(linha);
                }
            }
            Resposta::Letras(l, atual) => {
                let agora = atual.clone().or_else(|| {
                    let g = self.motor.letra_online(&self.procurar_alvo()?.caminho)?;
                    g.sincronizada.or(g.simples)
                });
                let mut grade = div().flex().flex_wrap().gap(px(14.0));
                if let Some(t) = agora {
                    grade = grade.child(Self::cartao_de_letra(tr!("Letra atual"), &t, None, v));
                }
                for (i, (nome, texto)) in l.iter().take(8).enumerate() {
                    let usar = self.botao_usar_letra(i, v, cx);
                    grade = grade.child(Self::cartao_de_letra(nome, texto, Some(usar), v));
                }
                d = d.child(grade);
            }
            Resposta::Links(x) => {
                if !x.titulo.is_empty() {
                    d = d.child(Self::textos_catalogo(&x.titulo, &x.artista, v));
                }
                for (i, (nome, link)) in x.links.iter().enumerate() {
                    let pedido = self.procurar.pedidos.contains(link);
                    let mut linha = self
                        .linha_de_fora(("proc_link", i), v, cx)
                        .child(quadrado("link", true, v))
                        .child(Self::textos_catalogo(nome, link, v));
                    for (id, icone, dica, acao) in [
                        (
                            "proc_l_abrir",
                            "external-link",
                            tr!("Abrir no navegador"),
                            Acao::Servico(AcaoServico::AbrirUrl(link.clone())),
                        ),
                        (
                            "proc_l_copiar",
                            "copy",
                            tr!("Copiar o link"),
                            Acao::Copiar(link.clone()),
                        ),
                        (
                            "proc_l_trazer",
                            if pedido { "check" } else { "download" },
                            if pedido { tr!("Pedido") } else { tr!("Trazer") },
                            a(AcaoProcurar::Trazer(link.clone())),
                        ),
                    ] {
                        linha = linha.child(self.mini_botao((id, i), icone, dica, false, v, cx, acao));
                    }
                    d = d.child(linha);
                }
            }
        }
        d
    }

    fn botao_usar_letra(&mut self, i: usize, v: &V, cx: &mut Context<Self>) -> Stateful<Div> {
        const IDS: [&str; 8] = [
            "proc_usar0",
            "proc_usar1",
            "proc_usar2",
            "proc_usar3",
            "proc_usar4",
            "proc_usar5",
            "proc_usar6",
            "proc_usar7",
        ];
        self.botao(
            IDS[i.min(IDS.len() - 1)],
            Some("check"),
            tr!("Usar e gravar no arquivo"),
            false,
            v,
            cx,
            a(AcaoProcurar::UsarLetra(i)),
        )
    }

    fn cartao_de_letra(nome: &str, texto: &str, usar: Option<Stateful<Div>>, v: &V) -> Div {
        let mut linhas = tipo(div(), t().tipo.callout).flex().flex_col().text_color(v.fraco());
        // as palavras, sem as marcas de tempo
        let limpo = core_meta::letras::interpretar(texto).map_or_else(|| texto.to_owned(), |l| texto_limpo(&l));
        for l in limpo.lines().take(LINHAS) {
            linhas = linhas.child(div().min_h(px(18.0)).truncate().child(l.to_owned()));
        }
        if limpo.lines().count() > LINHAS {
            linhas = linhas.child("…");
        }
        div()
            .flex_1()
            .min_w(px(320.0))
            .p(px(16.0))
            .rounded(px(t().raio.card))
            .bg(hsla(v.p.surface_raised))
            .border_1()
            .border_color(v.borda())
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .h(px(32.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        tipo(div(), t().tipo.body)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(peso(600.0))
                            .child(nome.to_owned()),
                    )
                    .when(tem_tempo(texto), |d| d.child(etiqueta(tr!("Sincronizada"), t().tom_ok))),
            )
            .child(linhas.flex_1())
            .children(usar.map(|b| div().flex().child(b)))
    }
}
