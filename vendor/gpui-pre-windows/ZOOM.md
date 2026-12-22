# gpui-pre-windows 0.3.15 + zoom da interface

Cópia do crate `gpui-pre-windows` 0.3.15 (crates.io, Apache-2.0, `LICENSE-APACHE` ao lado) com uma só
mudança: um fator de zoom (`zoom()` / `definir_zoom()` em `src/gpui_windows.rs`) multiplicado no DPI do
Windows nos três lugares que o convertem em escala (`window.rs`, `events.rs` no WM_DPICHANGED e
`display.rs`). O Audiophile usa isso para a opção "Tamanho da interface" (retorno R9, item 20).

Também uma mensagem `WM_GPUI_ZOOM` (`events.rs`): o app a posta para trocar o zoom com a janela
aberta; ela relê o DPI como um WM_DPICHANGED e avisa o tamanho na escala nova (um WM_DPICHANGED
postado por fora não chega à janela).

Para atualizar: copiar a versão nova do registro do cargo e reaplicar as mudanças (procure `zoom` e
`WM_GPUI_ZOOM`).

Também `start_window_move` (`src/window.rs`, no `impl PlatformWindow`): o original não faz nada no
Windows, e o miniplayer sem moldura não arrastava. Posta `WM_SYSCOMMAND` com `SC_MOVE | HTCAPTION`.

E `WM_MOUSEACTIVATE` (`src/events.rs`): o original sempre ativa a janela clicada. Uma janela com
`WS_EX_NOACTIVATE` (a gaveta do miniplayer) recebe o clique sem vir para a frente da capa.
- `sistema_de_texto()` (`src/gpui_windows.rs`): o DirectWrite público, para a bancada rodar a interface sem janela com medidas de texto reais.
