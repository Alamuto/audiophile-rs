//! Os filtros da lista de faixas além do texto: pílulas de artista, álbum, gênero, estrelas e qualidade.
//! Cada uma abre um menu com as opções que existem na lista (já filtrada pelo texto e pelos outros filtros),
//! as mais comuns primeiro. Valem na tela Faixas da biblioteca e no chip "Faixas" do Início.

use crate::registro_ui::Ouvir as _;
use core_library::facetas::{Facetas, Qualidade, valores};
use gpui_kit::ClickEvent;

use crate::dialogos::ItemSuspenso;
use crate::render::*;

/// Quantas opções um menu mostra (os mais comuns; o texto do filtro acha os outros).
const OPCOES: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub enum AcaoFacetas {
    /// Troca os filtros de uma vez (um item de menu já traz o conjunto novo).
    Definir(Facetas),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Campo {
    Artista,
    Album,
    Genero,
    Estrelas,
    Qualidade,
}

fn nome_qualidade(q: Qualidade) -> &'static str {
    match q {
        Qualidade::AltaResolucao => tr!("Alta resolução"),
        Qualidade::SemPerdas => tr!("Sem perdas"),
        Qualidade::ComPerdas => tr!("Com perdas"),
    }
}

fn nome_estrelas(n: u32) -> String {
    if n == 1 {
        tr!("1 estrela ou mais").to_owned()
    } else {
        trf!("{a0} estrelas ou mais", a0 = n)
    }
}

impl Casca {
    pub(crate) fn executar_facetas(&mut self, a: &AcaoFacetas, _window: &mut Window, cx: &mut Context<Self>) {
        match a {
            AcaoFacetas::Definir(f) => {
                if self.colecao_ui.facetas != *f {
                    self.colecao_ui.facetas = f.clone();
                    self.colecao_ui.sel.clear();
                    self.colecao_ui.ancora = None;
                    // a lista nova começa do topo
                    self.rolagens.remove("faixas");
                }
            }
        }
        cx.notify();
    }

    /// As opções de um campo: as que existem na lista com os outros filtros ligados.
    fn opcoes_de(&self, campo: Campo) -> Vec<ItemSuspenso> {
        let atual = self.colecao_ui.facetas.clone();
        let sem = |f: &mut Facetas| match campo {
            Campo::Artista => f.artista = None,
            Campo::Album => f.album = None,
            Campo::Genero => f.genero = None,
            Campo::Estrelas => f.estrelas = 0,
            Campo::Qualidade => f.qualidade = None,
        };
        let mut base = atual.clone();
        sem(&mut base);
        let item = |icone: &'static str, rotulo: String, f: Facetas, marcado: bool| {
            ItemSuspenso::novo(icone, rotulo, Acao::Facetas(AcaoFacetas::Definir(f))).marcado(marcado)
        };
        let mut v = vec![item(
            "list-music",
            match campo {
                Campo::Artista => tr!("Todos os artistas").to_owned(),
                Campo::Album => tr!("Todos os álbuns").to_owned(),
                Campo::Genero => tr!("Todos os gêneros").to_owned(),
                Campo::Estrelas => tr!("Qualquer nota").to_owned(),
                Campo::Qualidade => tr!("Qualquer qualidade").to_owned(),
            },
            base.clone(),
            base == atual,
        )];
        match campo {
            Campo::Estrelas => {
                for n in 1..=5 {
                    let f = Facetas {
                        estrelas: n,
                        ..base.clone()
                    };
                    let mut it = item("star", nome_estrelas(n), f, atual.estrelas == n);
                    if n == 1 {
                        it = it.separado();
                    }
                    v.push(it);
                }
            }
            Campo::Qualidade => {
                for (i, q) in Qualidade::TODAS.into_iter().enumerate() {
                    let f = Facetas {
                        qualidade: Some(q),
                        ..base.clone()
                    };
                    let mut it = item("gauge", nome_qualidade(q).to_owned(), f, atual.qualidade == Some(q));
                    if i == 0 {
                        it = it.separado();
                    }
                    v.push(it);
                }
            }
            Campo::Artista | Campo::Album | Campo::Genero => {
                let Some(c) = self.colecao.as_ref() else { return v };
                let mut lista = self.faixas_so_texto();
                base.filtrar(&c.faixas, &mut lista);
                let vals = match campo {
                    Campo::Artista => valores(
                        &c.faixas,
                        &lista,
                        |f| f.artistas.iter().map(String::as_str).collect(),
                        OPCOES,
                    ),
                    Campo::Album => valores(&c.faixas, &lista, |f| vec![f.album.as_str()], OPCOES),
                    _ => valores(
                        &c.faixas,
                        &lista,
                        |f| f.generos.iter().map(String::as_str).collect(),
                        OPCOES,
                    ),
                };
                let icone = match campo {
                    Campo::Artista => "user-round",
                    Campo::Album => "disc-3",
                    _ => "tag",
                };
                for (i, (nome, n)) in vals.into_iter().enumerate() {
                    let mut f = base.clone();
                    let valor = Some(nome.clone());
                    let marcado = match campo {
                        Campo::Artista => atual.artista == valor,
                        Campo::Album => atual.album == valor,
                        _ => atual.genero == valor,
                    };
                    match campo {
                        Campo::Artista => f.artista = valor,
                        Campo::Album => f.album = valor,
                        _ => f.genero = valor,
                    }
                    let mut it = item(icone, format!("{nome} · {}", formatar_num(n as u64)), f, marcado);
                    if i == 0 {
                        it = it.separado();
                    }
                    v.push(it);
                }
            }
        }
        v
    }

    /// As pílulas dos filtros, com "Limpar filtros" quando há algum ligado.
    pub(crate) fn pilulas_facetas(&mut self, ds: &mut Desenho) -> Div {
        let v = ds.v;
        let f = self.colecao_ui.facetas.clone();
        let campos: [(Campo, &'static str, &'static str, Option<String>); 5] = [
            (Campo::Artista, "faixas_f_artista", tr!("Artista"), f.artista.clone()),
            (Campo::Album, "faixas_f_album", tr!("Álbum"), f.album.clone()),
            (Campo::Genero, "faixas_f_genero", tr!("Gênero"), f.genero.clone()),
            (
                Campo::Estrelas,
                "faixas_f_estrelas",
                tr!("Estrelas"),
                (f.estrelas > 0).then(|| nome_estrelas(f.estrelas)),
            ),
            (
                Campo::Qualidade,
                "faixas_f_qualidade",
                tr!("Qualidade"),
                f.qualidade.map(|q| nome_qualidade(q).to_owned()),
            ),
        ];
        let mut linha = div().flex().flex_wrap().items_center().gap(px(8.0));
        for (campo, id, nome, valor) in campos {
            let ativa = valor.is_some();
            let hk = format!("h_{id}");
            let h = self.v(&hk, 0.0);
            let rotulo = match &valor {
                Some(x) => format!("{nome}: {x}"),
                None => nome.to_owned(),
            };
            let cor_txt = if ativa { V::h(v.sobre) } else { v.texto() };
            linha = linha.child(
                tipo(div(), t().tipo.callout)
                    .id(id)
                    .botao_a11y(rotulo.clone())
                    .h(px(30.0))
                    .max_w(px(280.0))
                    .px(px(12.0))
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
                    .when(!ativa, |d| d.border_1().border_color(v.borda()))
                    .text_color(cor_txt)
                    .child(div().min_w_0().truncate().child(rotulo))
                    .child(ico("chevron-down", 13.0, if ativa { cor_txt } else { v.fraco() }))
                    .on_hover(ds.cx.ouvir(move |me, e: &bool, _, cx| {
                        me.alvo(&hk, "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(move |me, e: &ClickEvent, _, cx| {
                        let p = e.position();
                        let itens = me.opcoes_de(campo);
                        me.abrir_suspenso(itens, f32::from(p.x), f32::from(p.y) + 12.0, 300.0);
                        cx.notify();
                    })),
            );
        }
        if f.ativas() > 0 {
            let h = self.v("h_faixas_f_limpar", 0.0);
            linha = linha.child(
                tipo(div(), t().tipo.callout)
                    .id("faixas_f_limpar")
                    .botao_a11y(tr!("Limpar filtros"))
                    .h(px(30.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .bg(v.ac_a(0.08 * h))
                    .text_color(v.ac())
                    .child(ico("x", 13.0, v.ac()))
                    .child(tr!("Limpar filtros"))
                    .on_hover(ds.cx.ouvir(|me, e: &bool, _, cx| {
                        me.alvo("h_faixas_f_limpar", "snappy", if *e { 1.0 } else { 0.0 });
                        cx.notify();
                    }))
                    .on_click(ds.cx.ouvir(|me, _, w, cx| {
                        me.executar(&Acao::Facetas(AcaoFacetas::Definir(Facetas::default())), w, cx);
                    })),
            );
        }
        linha
    }
}
