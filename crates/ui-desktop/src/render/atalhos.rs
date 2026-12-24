//! A folha de atalhos (Ctrl /): todas as teclas do app numa tela só, por grupo.

use super::*;
use crate::render::dialogos::Estilo;
use crate::telas::playlists::AcaoLista;
use crate::telas::playlists::desenho::l;

/// Os grupos da folha: o título e, em cada linha, o que a tecla faz e a tecla.
pub(crate) fn grupos() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    vec![
        (
            tr!("Tocar"),
            vec![
                (tr!("Tocar ou pausar"), tr!("Espaço")),
                (tr!("Próxima faixa"), tr!("Ctrl →")),
                (tr!("Faixa anterior"), tr!("Ctrl ←")),
                (tr!("Aleatório"), tr!("Ctrl S")),
                (tr!("Repetir"), tr!("Ctrl R")),
                (tr!("Volume"), tr!("↑ ↓")),
                (tr!("Capa cheia"), tr!("F11")),
                (tr!("Miniplayer"), tr!("Ctrl M")),
            ],
        ),
        (
            tr!("Ir para"),
            vec![
                (tr!("Procurar qualquer coisa"), tr!("Ctrl K")),
                (tr!("Buscar"), tr!("Ctrl T")),
                (tr!("Início, Soulseek e Busca"), tr!("Ctrl 1 2 3")),
                (tr!("Álbuns, Artistas, Gêneros, Faixas, Playlists"), tr!("Ctrl 4 a 8")),
                (tr!("Descobrir"), tr!("Ctrl 9")),
                (tr!("Comunidade"), tr!("Ctrl 0")),
                (tr!("Tocando agora"), tr!("Ctrl J")),
                (tr!("Letra"), tr!("Ctrl L")),
                (tr!("Fila"), tr!("Ctrl Q")),
                (tr!("Esteira"), tr!("Ctrl E")),
                (tr!("Notificações"), tr!("Ctrl N")),
                (tr!("Aparelhos"), tr!("Ctrl D")),
                (tr!("Configurações"), tr!("Ctrl ,")),
                (tr!("Voltar"), tr!("Esc")),
                (tr!("Esta lista de atalhos"), tr!("Ctrl /")),
            ],
        ),
        (
            tr!("Abas"),
            vec![
                (tr!("Fechar a aba"), tr!("Ctrl W")),
                (tr!("Próxima aba"), tr!("Ctrl Tab")),
                (tr!("Aba anterior"), tr!("Ctrl Shift Tab")),
                (tr!("Reabrir a aba fechada"), tr!("Ctrl Shift T")),
                (tr!("Abrir numa aba nova"), tr!("Ctrl clique")),
            ],
        ),
        (
            tr!("Listas"),
            vec![
                (tr!("Filtrar"), tr!("Ctrl F")),
                (tr!("Selecionar tudo"), tr!("Ctrl A")),
                (tr!("Andar pela lista"), tr!("↑ ↓")),
                (tr!("Abrir ou tocar"), tr!("Enter")),
                (tr!("Pular para a letra"), tr!("A a Z")),
            ],
        ),
        (
            tr!("Repetidas"),
            vec![
                (tr!("Ficar com a escolhida"), tr!("Enter")),
                (tr!("Ficar com uma pelo número"), tr!("1 a 9")),
                (tr!("Não são repetidas"), "I"),
                (tr!("Comparar no Verificador"), "C"),
                (tr!("Desfazer"), tr!("Ctrl Z")),
            ],
        ),
    ]
}

impl Casca {
    pub(crate) fn dialogo_atalhos(&mut self, v: &V, altura: f32, cx: &mut Context<Self>) -> Div {
        let mut colunas = div().flex().flex_wrap().gap(px(t().esp("x6")));
        for (titulo, linhas) in grupos() {
            let mut g = div()
                .flex()
                .flex_col()
                .gap(px(t().esp("x2")))
                .flex_1()
                .min_w(px(t().medida("label-min") + 120.0))
                .child(
                    tipo(div(), t().tipo.caption)
                        .font_weight(peso(600.0))
                        .text_color(v.tenue())
                        .child(titulo.to_uppercase()),
                );
            for (o_que, tecla) in linhas {
                g = g.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(t().esp("x3")))
                        .child(tipo(div().min_w_0(), t().tipo.callout).child(o_que))
                        .child(Self::kbd(tecla, v).flex_none()),
                );
            }
            colunas = colunas.child(g);
        }
        let fechar = self.botao_dialogo(
            "atalhos_ok",
            tr!("Entendi"),
            Estilo::Primario,
            v,
            cx,
            l(AcaoLista::Fechar),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(t().esp("x4")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(t().esp("x3")))
                    .child(ico("keyboard", 20.0, v.ac()))
                    .child(tipo(div(), t().tipo.title2).child(tr!("Atalhos do teclado"))),
            )
            .child(
                div()
                    .id("atalhos_rolagem")
                    .max_h(px((altura - 260.0).max(200.0)))
                    .overflow_y_scroll()
                    .child(colunas),
            )
            .child(div().flex().justify_end().child(fechar))
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn folha_tem_os_atalhos_que_o_teclado_atende() {
        let todas: Vec<&str> = super::grupos()
            .into_iter()
            .flat_map(|(_, l)| l.into_iter().map(|(_, k)| k))
            .collect();
        for k in ["Ctrl K", "Ctrl /", "Espaço", "Ctrl W", "Ctrl E", "Ctrl ,"] {
            assert!(todas.contains(&k), "falta {k}");
        }
    }
}
