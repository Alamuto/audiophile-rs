//! O plano da fila: o diálogo e os avisos em cima da lista de downloads.

use crate::render::dialogos::Estilo;
use crate::render::*;
use crate::telas::downloads::{AcaoDownloads, AoTerminar};
use crate::telas::playlists::AcaoLista;

fn a(x: AcaoDownloads) -> Acao {
    Acao::Downloads(x)
}

impl Casca {
    /// Hora marcada, o que vem depois e pouco espaço.
    pub(crate) fn avisos_downloads(&mut self, v: &V, cx: &mut Context<Self>) -> Option<Div> {
        let mut col = div().flex().flex_col().gap(px(8.0));
        let mut algum = false;
        let faixa = |cor: Cor| {
            div()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(t().raio.medium))
                .bg(hsla(com_alfa(cor, 0.12)))
                .flex()
                .items_center()
                .gap(px(10.0))
        };
        if let Some(h) = self.downloads_hora() {
            algum = true;
            let ja = self.botao(
                "dl_ja",
                Some("play"),
                tr!("Começar já"),
                false,
                v,
                cx,
                a(AcaoDownloads::ComecarJa),
            );
            col = col.child(
                faixa(v.acento)
                    .child(ico("clock", 16.0, v.ac()))
                    .child(tipo(div(), t().tipo.callout).flex_1().child(trf!(
                        "A fila começa às {a0}. Deixe o app aberto.",
                        a0 = engine::soulseek::hora_local(h)
                    )))
                    .child(ja),
            );
        }
        let depois = match self.downloads_ui.depois {
            AoTerminar::Nada => None,
            AoTerminar::Avisar => Some(("bell", tr!("Quando a fila acabar, o app avisa"))),
            AoTerminar::AbrirPasta => Some(("folder-open", tr!("Quando a fila acabar, a pasta abre"))),
            AoTerminar::Fechar => Some(("power", tr!("Quando a fila acabar, o app fecha"))),
        };
        if let Some((icone, texto)) = depois {
            algum = true;
            let tirar = self.mini_botao(
                ("dl_depois_x", 0),
                "x",
                tr!("Cancelar"),
                false,
                v,
                cx,
                a(AcaoDownloads::AoTerminar(AoTerminar::Nada)),
            );
            col = col.child(
                faixa(v.acento)
                    .child(ico(icone, 16.0, v.ac()))
                    .child(tipo(div(), t().tipo.callout).flex_1().child(texto))
                    .child(tirar),
            );
        }
        if let Some(n) = self.downloads_ui.pouco_espaco {
            algum = true;
            col = col.child(
                faixa(t().tom_aviso)
                    .child(ico("hard-drive", 16.0, crate::acesso_ui::tom(t().tom_aviso)))
                    .child(tipo(div(), t().tipo.callout).flex_1().child(trf!(
                        "Só restam {a0} no disco dos downloads",
                        a0 = crate::telas::slsk::bytes(n)
                    ))),
            );
        }
        algum.then_some(col)
    }

    pub(crate) fn dialogo_plano_downloads(&mut self, v: &V, cx: &mut Context<Self>) -> Div {
        let Some(hora) = self.downloads_ui.hora.clone() else {
            return div();
        };
        let atual = AoTerminar::TODOS
            .iter()
            .position(|x| *x == self.downloads_ui.depois)
            .unwrap_or(0);
        let depois = self.segmentos(
            "dl_depois",
            &[
                ("circle", tr!("Nada")),
                ("bell", tr!("Avisar")),
                ("folder-open", tr!("Abrir a pasta")),
                ("power", tr!("Fechar o app")),
            ],
            atual,
            118.0,
            AoTerminar::TODOS
                .iter()
                .map(|x| a(AcaoDownloads::AoTerminar(*x)))
                .collect(),
            v,
            cx,
        );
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
            tr!("Pronto"),
            Estilo::Primario,
            v,
            cx,
            Acao::Lista(AcaoLista::Confirmar),
        );
        let nota = |s: &'static str| tipo(div(), t().tipo.caption).mt(px(6.0)).text_color(v.tenue()).child(s);
        div()
            .flex()
            .flex_col()
            .child(tipo(div(), t().tipo.headline).child(tr!("Plano da fila")))
            .child(Self::rotulo_campo(tr!("Começar às"), v))
            .child(self.campo(&hora, Some(120.0), v))
            .child(nota(tr!(
                "O que está na fila espera até essa hora. Deixe vazio para baixar já."
            )))
            .child(Self::rotulo_campo(tr!("Quando a fila acabar"), v).mt(px(20.0)))
            .child(div().flex().child(depois))
            .child(nota(tr!(
                "Vale só para esta fila. O app só fecha se tudo tiver baixado e a esteira tiver parado."
            )))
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
}
