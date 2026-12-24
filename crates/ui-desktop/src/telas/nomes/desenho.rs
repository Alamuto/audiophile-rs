//! O diálogo de pastas e nomes (Configurações › Coleção) e a linha das capas guardadas (Avançado).

use gpui_kit::{Context, Div, SharedString, div, px};

use crate::app::{Acao, Casca};
use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::config::desenho::Linha;
use crate::telas::nomes::{AcaoNomes, MODELOS, PARTES, Previa, previa, problema};
use crate::telas::playlists::AcaoLista;

fn a(x: AcaoNomes) -> Acao {
    Acao::Nomes(x)
}

impl Casca {
    fn ficha_nome(
        &mut self,
        id: String,
        rotulo: &'static str,
        ligada: bool,
        v: &V,
        cx: &mut Context<Self>,
        acao: AcaoNomes,
    ) -> gpui_kit::Stateful<Div> {
        let fundo = v.ac_a(0.12);
        tipo(div(), t().tipo.caption)
            .id(SharedString::from(id))
            .px(px(11.0))
            .py(px(5.0))
            .rounded_full()
            .border_1()
            .border_color(if ligada { v.ac() } else { v.borda() })
            .when(ligada, |d| d.bg(v.ac_a(0.16)).text_color(v.ac()))
            .cursor_pointer()
            .hover(move |s| s.bg(fundo))
            .child(i18n::traduzir(rotulo).to_string())
            .on_click(cx.listener(move |me, _, w, cx| me.executar(&a(acao.clone()), w, cx)))
    }

    fn linha_exemplo(p: &Previa, v: &V) -> Div {
        let mut l = tipo(div(), t().tipo.caption)
            .flex()
            .items_center()
            .gap(px(6.0))
            .overflow_hidden();
        for pasta in &p.pastas {
            l = l
                .child(ico("folder", 12.0, v.tenue()))
                .child(
                    div()
                        .max_w(px(170.0))
                        .truncate()
                        .text_color(v.fraco())
                        .child(pasta.clone()),
                )
                .child(ico("chevron-right", 11.0, v.tenue()));
        }
        l.child(div().flex_1().min_w_0().truncate().child(p.nome.clone()))
    }

    pub(crate) fn dialogo_nomes(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let Some(campo) = self.nomes_ui.campo.as_ref().map(|c| c.0.clone()) else {
            return div();
        };
        let modelo = self.modelo_digitado(cx);
        let ruim = problema(&modelo);
        let mut modelos = div().flex().flex_wrap().gap(px(8.0));
        for (i, (nome, m)) in MODELOS.into_iter().enumerate() {
            modelos = modelos.child(self.ficha_nome(
                format!("nm_modelo_{i}"),
                nome,
                m == modelo,
                v,
                cx,
                AcaoNomes::Modelo(m),
            ));
        }
        let mut partes = div().mt(px(10.0)).flex().flex_wrap().gap(px(6.0));
        for (i, (nome, p)) in PARTES.into_iter().enumerate() {
            partes = partes.child(self.ficha_nome(format!("nm_parte_{i}"), nome, false, v, cx, AcaoNomes::Parte(p)));
        }
        let exemplos = self
            .colecao
            .as_ref()
            .filter(|_| ruim.is_none())
            .map(|c| previa(&modelo, &c.faixas))
            .unwrap_or_default();
        let mut quadro = div()
            .mt(px(6.0))
            .p(px(14.0))
            .min_h(px(112.0))
            .rounded(px(t().raio.medium))
            .bg(v.ac_a(0.06))
            .flex()
            .flex_col()
            .gap(px(8.0));
        if let Some(r) = ruim {
            quadro = quadro.child(
                tipo(div(), t().tipo.caption)
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(crate::acesso_ui::tom(t().tom_erro))
                    .child(ico("circle-alert", 14.0, crate::acesso_ui::tom(t().tom_erro)))
                    .child(r),
            );
        } else if exemplos.is_empty() {
            quadro = quadro.child(
                tipo(div(), t().tipo.caption)
                    .text_color(v.tenue())
                    .child(tr!("A prévia aparece quando a coleção tiver músicas.")),
            );
        }
        for e in &exemplos {
            quadro = quadro.child(Self::linha_exemplo(e, v));
        }
        let cancelar = self.botao_dialogo(
            "dlg_cancelar",
            tr!("Cancelar"),
            Estilo::Secundario,
            v,
            cx,
            Acao::Lista(AcaoLista::Fechar),
        );
        let ok = self.botao_dialogo(
            "dlg_ok",
            tr!("Usar"),
            Estilo::Primario,
            v,
            cx,
            Acao::Lista(AcaoLista::Confirmar),
        );
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(tr!("Pastas e nomes")))
            .child(
                tipo(div(), t().tipo.caption)
                    .mt(px(6.0))
                    .text_color(v.tenue())
                    .child(tr!(
                        "Vale para o que chegar daqui em diante. O que já está na coleção não muda de lugar."
                    )),
            )
            .child(div().mt(px(18.0)).child(modelos))
            .child(Self::rotulo_campo(tr!("Modelo"), v))
            .child(self.campo(&campo, None, v))
            .child(partes)
            .child(Self::rotulo_campo(tr!("Como fica"), v))
            .child(quadro)
            .children(self.mensagem_dialogo(v))
            .child(
                div()
                    .mt(px(24.0))
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(cancelar)
                    .child(ok),
            )
    }

    /// Configurações › Coleção.
    pub(crate) fn linha_nomes(&mut self, v: &V, cx: &mut Context<Self>) -> Linha {
        let atual = self.motor.config().esteira.padrao_nomes.clone();
        let sub = MODELOS.iter().find(|(_, m)| *m == atual).map_or_else(
            || atual.clone(),
            |(n, m)| {
                if m.is_empty() {
                    tr!("O que chega fica com as pastas e os nomes que trouxe").to_owned()
                } else {
                    i18n::traduzir(n).to_string()
                }
            },
        );
        let mudar = self.botao(
            "cfg_nomes",
            Some("pencil"),
            tr!("Mudar"),
            false,
            v,
            cx,
            a(AcaoNomes::Abrir),
        );
        self.linha_cfg(
            "cfg_nomes_l",
            "folder",
            tr!("Pastas e nomes"),
            &sub,
            Some(mudar.into_any_element()),
            None,
            v,
            cx,
        )
    }

    /// Configurações › Avançado.
    pub(crate) fn linha_capas_guardadas(&mut self, v: &V, cx: &mut Context<Self>) -> Linha {
        self.medir_capas(cx);
        let b = crate::telas::slsk::bytes;
        let (sub, sobra) = match self.nomes_ui.capas {
            None => (tr!("Medindo…").to_owned(), 0),
            Some((tudo, 0)) => (trf!("{a0} · nada sobrando", a0 = b(tudo)), 0),
            Some((tudo, s)) => (
                trf!(
                    "{a0} · {a1} de músicas que já saíram da coleção",
                    a0 = b(tudo),
                    a1 = b(s)
                ),
                s,
            ),
        };
        let controle = if self.nomes_ui.medindo {
            Some(Self::girando(18.0, v).into_any_element())
        } else if sobra > 0 {
            Some(
                self.botao(
                    "cfg_capas",
                    Some("trash-2"),
                    tr!("Limpar"),
                    false,
                    v,
                    cx,
                    a(AcaoNomes::LimparCapas),
                )
                .into_any_element(),
            )
        } else {
            None
        };
        self.linha_cfg(
            "cfg_capas_l",
            "image",
            tr!("Capas guardadas"),
            &sub,
            controle,
            None,
            v,
            cx,
        )
    }
}
