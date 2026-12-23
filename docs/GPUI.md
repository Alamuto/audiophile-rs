# GPUI: a versão que usamos, os remendos e como atualizar

A interface do PC usa `gpui-kit` 0.12.0, que traz `gpui-pre` 0.3.15. As versões são exatas no `Cargo.toml` da raiz
(`=0.12.0`, `=0.3.15`) e dois crates vêm de `vendor/` por `[patch.crates-io]`: `gpui-pre` e `gpui-pre-windows`. Os
demais (`-linux`, `-macos`, `-macros`…) são os originais.

`tools/dev/gpui_remendos.py` compara `vendor/` com o original do registro do Cargo: lista o que mudou, gera um `.patch`
para ler e leva os remendos para uma versão nova. Com `--conferir`, falha se a lista abaixo esqueceu um arquivo.

## Remendos

### `gpui-pre`

| Arquivo | O que muda | Para quê |
|---|---|---|
| `src/bancada.rs` | Novo: grava o que cada quadro pintou | Bancada de testes (`BANCADA.md` ao lado) |
| `src/app/headless_app_context.rs` | Desenhar, entregar entrada e redimensionar uma janela sem tela | Bancada |
| `src/app.rs` | Com a gravação ligada, abrir endereço ou arquivo não sai do processo | Bancada |
| `src/platform/test/window.rs` | Minimizar, zoom, menu e mover não derrubam o teste | Bancada |
| `src/text_system/line.rs` | Grava cada linha de texto pintada | Bancada |
| `src/acesso.rs` | Novo: barra de rolagem, alvo mínimo, foco à vista, dedo, origem do mouse | Acessibilidade e toque (`ACESSO.md` ao lado) |
| `src/window/a11y.rs` | Texto sem nó próprio dá nome ao controle; identificador repetido avisa em vez de derrubar | Leitor de tela |
| `src/window.rs` | Campos e chamadas da gravação; toque, foco e texto acessível | Os dois |
| `src/elements/div.rs` | Gravação; barra de rolagem, papel, Tab, anel de foco e alvo mínimo | Os dois |
| `src/elements/text.rs` | Gravação; os três textos chamam `a11y_texto` | Os dois |
| `src/gpui.rs` | Declara os dois módulos | Os dois |
| `Cargo.toml` | Feature `bancada`; saem exemplos, testes, medições e `dev-dependencies` | Bancada; cópia menor |
| `BANCADA.md`, `ACESSO.md` | Explicam cada mudança | |

### `gpui-pre-windows`

| Arquivo | O que muda | Para quê |
|---|---|---|
| `src/gpui_windows.rs` | `zoom()`, `definir_zoom()` e `sistema_de_texto()` | "Tamanho da interface"; medidas de texto reais na bancada |
| `src/display.rs` | O zoom entra na escala do monitor | "Tamanho da interface" |
| `src/window.rs` | O zoom na escala da janela; `start_window_move`; os dedos na tela | Zoom; arrastar o miniplayer; toque |
| `src/events.rs` | `WM_GPUI_ZOOM`, `WM_MOUSEACTIVATE`, toque (`handle_toque`), `origem_do_mouse` e o ponto de `handle_hit_test_msg` | Zoom com a janela aberta; gaveta do miniplayer; toque |
| `ZOOM.md` | Explica cada mudança | |

**Linux e macOS.** Os remendos de `gpui-pre` valem em todo sistema. Os de `gpui-pre-windows` não: sem um equivalente em
`gpui-pre-linux` e `gpui-pre-macos`, lá não há "Tamanho da interface", toque pelo nosso caminho nem medidas de texto
reais na bancada.

## Como atualizar

Atualize só com motivo (um defeito que nos atinge, ou algo de que precisamos), num ramo próprio, sem outra mudança junto.

1. **Leia o que mudou** na versão nova do `gpui-kit` e veja qual `gpui-pre` ela pede. Os dois sobem juntos.
2. **Traga os originais e leve os remendos.** Baixe a versão nova para o registro (`cargo fetch` num projeto vazio que
   dependa dela; o nosso ainda aponta para `vendor/`) e rode, com uma pasta de saída fora do repositório:

   ```powershell
   python -X utf8 tools/dev/gpui_remendos.py --para VERSAO --saida PASTA
   ```

   Ele junta em três pontas e não toca em `vendor/`. Se sair com erro, a lista diz quais arquivos têm conflito.
   Resolva cada um olhando a tabela acima. Se a GPUI nova já faz o que o remendo fazia, tire o remendo.
3. **Troque as cópias** de `vendor/` pelas de `PASTA` e as versões exatas no `Cargo.toml` da raiz.
   `cargo tree -i gpui-pre` tem de mostrar uma versão só, a de `vendor/`: se o `[patch]` não servir para a versão pedida,
   o Cargo só avisa que ele não foi usado e compila o original, sem zoom e sem acessibilidade.
4. **Confira os remendos**: `python -X utf8 tools/dev/gpui_remendos.py --conferir`. Atualize a tabela acima e os `.md` de
   `vendor/`, inclusive o número da versão.
5. **Prove.** `tools/dev/antes-de-enviar.ps1` e a bancada completa (`docs/BANCADA.md`). O que a bancada sem janela não vê,
   à mão num perfil de teste: trocar o "Tamanho da interface" com a janela aberta e entre monitores de escalas
   diferentes, arrastar o miniplayer, abrir a gaveta dele, tocar com o dedo, ler uma tela com o leitor do sistema.
   Compare CPU e memória com `tools/dev/medir.ps1`.
