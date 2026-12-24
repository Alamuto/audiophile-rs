//! O diálogo "Trocar capa" / "Trocar foto" e o botão que aparece sobre a imagem na página do álbum e do artista.

use engine::imagens::{Opcao, Origem};
use gpui_kit::{AnyElement, ClickEvent, Context, Div, ExternalPaths, ObjectFit, SharedString, Stateful, div, img, px};

use crate::app::{Acao, Casca};
use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::imagens::{AcaoImagens, Alvo, Busca};
use crate::telas::playlists::AcaoLista;

const LADO: f32 = 132.0;

fn a(x: AcaoImagens) -> Acao {
    Acao::Imagens(x)
}

impl Casca {
    /// A imagem com um botão de trocar no canto, que aparece com o mouse em cima.
    pub(crate) fn com_trocar(
        d: Stateful<Div>,
        id: &'static str,
        dica: &'static str,
        acao: AcaoImagens,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        d.relative().group(id).child(
            div()
                .id(SharedString::from(format!("{id}_trocar")))
                .absolute()
                .bottom(px(8.0))
                .right(px(8.0))
                .size(px(34.0))
                .rounded_full()
                .bg(hsla(com_alfa(v.p.surface_overlay, 0.92)))
                .border_1()
                .border_color(v.borda())
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .opacity(revelar(0.0))
                .group_hover(id, |s| s.opacity(1.0))
                .child(ico("image-plus", 16.0, v.texto()))
                .tooltip(move |w, cx| Tooltip::new(dica).build(w, cx))
                .botao_a11y(dica)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |me, _, w, cx| {
                    cx.stop_propagation();
                    me.executar(&a(acao.clone()), w, cx);
                })),
        )
    }

    fn opcao_de_imagem(
        &mut self,
        i: usize,
        o: &Opcao,
        marcada: bool,
        atual: bool,
        v: &V,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chave = format!("h_img{i}");
        let h = self.v(&chave, 0.0);
        let raio = t().raio.medium;
        let legenda = if atual {
            tr!("A de agora").to_owned()
        } else if !o.detalhe.is_empty() {
            o.detalhe.clone()
        } else {
            match o.origem {
                Origem::Faixas => tr!("Das músicas").to_owned(),
                Origem::Arquivo => tr!("Do seu arquivo").to_owned(),
                Origem::Plugin => "Plugin".to_owned(),
                Origem::Guardada => tr!("Automática").to_owned(),
                Origem::Commons(_) => "Wikimedia Commons".to_owned(),
                Origem::Grupo(_) | Origem::Lancamento(_) => "Cover Art Archive".to_owned(),
            }
        };
        div()
            .id(("img_opcao", i))
            .w(px(LADO))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .cursor_pointer()
            .child(
                div()
                    .relative()
                    .size(px(LADO))
                    .rounded(px(raio + 3.0))
                    .p(px(3.0))
                    .border_2()
                    .border_color(if marcada { v.ac() } else { v.ac_a(0.45 * h) })
                    .overflow_hidden()
                    .child(
                        // o lado certo, e não "tudo": uma foto em pé não pode passar do quadro
                        img(o.imagem.clone())
                            .size(px(LADO - 10.0))
                            .rounded(px(raio))
                            .object_fit(ObjectFit::Cover),
                    )
                    .when(marcada, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(8.0))
                                .right(px(8.0))
                                .size(px(24.0))
                                .rounded_full()
                                .bg(v.ac())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(ico("check", 14.0, V::h(cor::sobre(v.acento)))),
                        )
                    }),
            )
            .child(
                tipo(div(), t().tipo.caption)
                    .truncate()
                    .text_color(if marcada { v.texto() } else { v.tenue() })
                    .child(legenda.clone()),
            )
            .botao_a11y(legenda)
            .on_hover(cx.listener(move |me, e: &bool, _, cx| {
                me.alvo(&chave, "snappy", if *e { 1.0 } else { 0.0 });
                cx.notify();
            }))
            .on_click(cx.listener(move |me, e: &ClickEvent, w, cx| {
                me.executar(&a(AcaoImagens::Marcar(i)), w, cx);
                if e.click_count() == 2 {
                    me.executar(&a(AcaoImagens::Usar), w, cx);
                }
            }))
    }

    fn andamento_das_imagens(&mut self, busca: &Busca, vazia: bool, v: &V, cx: &mut Context<Self>) -> AnyElement {
        let linha = tipo(div(), t().tipo.callout)
            .min_h(px(36.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .text_color(v.fraco());
        match busca {
            &Busca::Procurando { plugins } => linha
                .child(Self::girando(16.0, v))
                .child(if plugins {
                    tr!("Procurando nos plugins…")
                } else {
                    tr!("Procurando mais na internet…")
                })
                .into_any_element(),
            Busca::Pronta if vazia => linha
                .child(ico("search-x", 16.0, v.tenue()))
                .child(tr!("Nada encontrado. Você pode usar uma imagem sua."))
                .into_any_element(),
            Busca::Pronta => div().into_any_element(),
            Busca::Falhou(_) | Busca::Parada => {
                let falhou = matches!(busca, Busca::Falhou(_));
                let botao = self.botao(
                    "img_procurar",
                    Some(if falhou { "refresh-cw" } else { "search" }),
                    if falhou {
                        tr!("Tentar de novo")
                    } else {
                        tr!("Procurar na internet")
                    },
                    false,
                    v,
                    cx,
                    a(AcaoImagens::Procurar),
                );
                linha
                    .when(falhou, |d| {
                        d.child(ico("wifi-off", 16.0, v.tenue()))
                            .child(div().flex_1().child(tr!("A busca parou no meio. Confira a internet.")))
                    })
                    .child(botao)
                    .into_any_element()
            }
        }
    }

    pub(crate) fn dialogo_imagens(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(e) = self.imagens.as_ref() else {
            return div().id("img_dialogo");
        };
        let (opcoes, marcada, atual, busca, escolhida) =
            (e.opcoes.clone(), e.marcada, e.atual, e.busca.clone(), e.escolhida);
        let (titulo, quem, texto) = match &e.alvo {
            Alvo::Capa(d) => (
                tr!("Trocar capa"),
                format!("{} · {}", d.titulo, d.artistas.first().cloned().unwrap_or_default()),
                tr!(
                    "A capa fica guardada no app e vale também no celular. Os arquivos das músicas não mudam. A busca envia só o nome do artista e do álbum."
                ),
            ),
            Alvo::Foto(n) => (
                tr!("Trocar foto"),
                n.clone(),
                tr!("A foto fica guardada no app e vale também no celular. A busca envia só o nome do artista."),
            ),
        };
        let mut grade = div().flex().flex_wrap().gap(px(14.0));
        for (i, o) in opcoes.iter().enumerate() {
            grade = grade.child(self.opcao_de_imagem(i, o, marcada == Some(i), atual == Some(i), v, cx));
        }
        let andamento = self.andamento_das_imagens(&busca, opcoes.is_empty(), v, cx);
        let arquivo = self.botao(
            "img_arquivo",
            Some("folder-open"),
            tr!("Usar um arquivo…"),
            false,
            v,
            cx,
            a(AcaoImagens::Arquivo),
        );
        let automatica = escolhida.then(|| {
            self.botao(
                "img_auto",
                Some("rotate-ccw"),
                tr!("Voltar à automática"),
                false,
                v,
                cx,
                a(AcaoImagens::Automatica),
            )
        });
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            Acao::Lista(AcaoLista::Fechar),
        );
        let muda = marcada.is_some() && (marcada != atual || !escolhida);
        let usar = self
            .botao_dialogo(
                "dlg_ok",
                tr!("Usar esta"),
                Estilo::Primario,
                v,
                cx,
                a(AcaoImagens::Usar),
            )
            .opacity(if muda { 1.0 } else { 0.45 });
        div()
            .id("img_dialogo")
            .flex()
            .flex_col()
            .on_drop(cx.listener(|me, p: &ExternalPaths, _, cx| {
                if let Some(p) = p.paths().first() {
                    me.imagens_soltar(p);
                }
                cx.notify();
            }))
            .child(tipo(div(), t().tipo.headline).child(titulo))
            .child(
                tipo(div(), t().tipo.callout)
                    .pt(px(2.0))
                    .truncate()
                    .text_color(v.ac())
                    .child(quem),
            )
            .child(
                tipo(div(), t().tipo.body)
                    .pt(px(8.0))
                    .text_color(v.fraco())
                    .child(texto),
            )
            .child(
                div()
                    .id("img_lista")
                    .mt(px(16.0))
                    .max_h(px((altura - 380.0).clamp(170.0, 500.0)))
                    .overflow_y_scroll()
                    .child(grade),
            )
            .child(div().mt(px(12.0)).child(andamento))
            .child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(arquivo)
                    .children(automatica)
                    .child(div().flex_1())
                    .child(cancelar)
                    .child(usar),
            )
    }
}
