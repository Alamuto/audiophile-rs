# gpui-pre 0.3.15 + bancada de testes

Cópia do crate `gpui-pre` 0.3.15 (crates.io, Apache-2.0, `LICENSE-APACHE` ao lado) sem os exemplos, com uma só
mudança: a gravação de quadros da bancada de testes do Audiophile (`docs/BANCADA.md`).

- `src/bancada.rs` (novo): `ligar()`, `ligada()`, os tipos `Quadro`, `No`, `Texto` e, em `Window`,
  `bancada_quadro()` (o último quadro) e `bancada_no_ponto()` (as áreas de mouse num ponto, de cima para baixo).
- `src/window.rs`: três campos `bancada_*` no `Window`; `draw` chama `bancada_comecar` e `bancada_terminar`
  (ligada, força o repaint completo para nada vir do cache).
- `src/elements/div.rs`: `Interactivity::paint` grava o elemento (`bancada_gravar`).
- `src/elements/text.rs`: `TextLayoutInner.encurtado` e a gravação de cada linha em `paint_lines`.
- `src/text_system/line.rs`: `ShapedLine::paint_with_underline_handler` grava a linha (campos de texto e afins).

Desligada (o normal), cada elemento paga uma leitura de `AtomicBool`.

Para atualizar: copiar a versão nova do registro do cargo (sem `examples/` e sem as seções `[[example]]`,
`[[bench]]`, `[[test]]` e `[dev-dependencies]` do Cargo.toml) e reaplicar as mudanças (procure `bancada`).

- `src/app.rs`: com a gravação ligada, `open_url`, `reveal_path` e `open_with_system` não saem do processo:
  ficam anotados em `bancada::bloqueados()`.
- `src/platform/test/window.rs`: `minimize`, `zoom`, `show_character_palette`, `show_window_menu` e
  `start_window_move` não fazem nada (eram `unimplemented!()`; os botões da barra de título derrubavam o teste).
- Feature `bancada`: sem ela `ligada()` é uma constante falsa e nada disso roda (os pacotes publicados).
