# Acessibilidade e toque na GPUI

O que o Audiophile acrescenta ao `gpui-pre` para valer em qualquer elemento, sem cada tela pedir. Tudo fica desligado até o
app chamar `gpui::acesso::definir`. Para atualizar o crate, copie a versão nova e reaplique (procure `Audiophile`).

| Onde | O quê |
|---|---|
| `src/acesso.rs` | O módulo: barra de rolagem, alvo mínimo, foco à vista, dedo num controle, origem do mouse (`definir_origem`), a última entrada do app inteiro (`ultima_entrada`) e o ponto que o sistema pergunta se é barra de título (`definir_ponto_do_teste`) |
| `src/gpui.rs` | `pub mod acesso` |
| `src/window.rs` | `Hitbox::do_toque`; `dedo`, `mouse_ancora`, `foco_a_vista`; a troca entre toque e mouse em `dispatch_event`; `dedo_no_controle` antes do reconhecedor; segurar abre o menu do botão direito; `soltar_reconhecedor`; `a11y_texto`; `forcar_a11y`; `mostrar_o_foco`; `dedo_na_tela` |
| `src/window/a11y.rs` | Texto sem nó próprio dá nome ao controle em volta ou vira rótulo; identificador repetido avisa no log em vez de derrubar |
| `src/elements/text.rs` | Os três textos chamam `a11y_texto` |
| `src/elements/div.rs` | `barra_por_fora`, `sem_barra`, `arrasta_com_o_dedo`, `alvo_livre`; faixa da barra e alvo mínimo no estilo; papel, Tab e anel de quem tem `on_click` e a mãozinha; realce de mouse apagado no toque; eixo da rolagem com o dedo |
| `src/bancada.rs` | O gravador anota sobra de rolagem, barra, exceções, controles, a cor de cada texto e os fundos pintados (`paint_quad` e `paint_image`) |

A entrada de toque do Windows está em `vendor/gpui-pre-windows/ZOOM.md`.
