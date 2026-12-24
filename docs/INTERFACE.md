# A interface do PC: onde está cada coisa

A janela é uma entidade só do GPUI, a `Casca` (`crates/ui-desktop/src/app.rs`). Ela guarda **só o que é de todas as
telas**: o player e o que toca, a navegação (tela, abas, rolagens, cursor), a coleção carregada, os diálogos, menus e
avisos, a aparência e a janela. Cada tela guarda o resto num campo próprio (`casca.buscar`, `casca.letra`…).

## Os lugares

| Onde | O que tem |
|---|---|
| `app.rs` | `Casca`, `Tela`, `Acao` e o `executar`, que entrega cada ação à tela dona dela |
| `render.rs`, `render/` | a moldura: janela, abas, diálogos, atalhos, arrastar, menu de contexto e as peças comuns (`Desenho`, `Rotulo`, `Icone`, `Grade`, `Entrada`) |
| `telas/<tela>/mod.rs` | o estado da tela (`XxxUi`) e as ações |
| `telas/<tela>/desenho.rs` | o desenho dela |
| `aparencia.rs`, `integracao.rs`, `acesso_ui.rs`, `reindexar.rs` | tema e cores, Discord e mídia do sistema, acessibilidade, índices guardados quando a coleção muda |
| `bancada/` | os testes da interface ([BANCADA.md](BANCADA.md)) |

As pastas têm o nome da tela. As que não são óbvias:

- `telas/colecao`: Álbuns, Artistas, Gêneros, Faixas e Pastas; `telas/paginas`: as páginas de artista e álbum;
- `telas/tocando`: Tocando agora e a fila; a letra é à parte, `letra.rs` (estado, busca) e `letra_desenho.rs` (o painel). O
  tempo das palavras achado no LRCLIB fica à parte (`letras_palavras` no banco, ou a linha `[palavras:…]` no `.lrc` que a
  esteira gera; `core-meta/src/letra_palavras.rs`): versão antiga e outros tocadores leem a letra por linha;
- `telas/slsk` e `telas/social`: Soulseek e Comunidade; `telas/catalogo` e `telas/procurar`: o catálogo de fora em
  Buscar e a tela dos plugins;
- `telas/barra`, `lateral`, `mini` e `paleta`: não são telas, mas têm estado e desenho próprios.

## O contexto do desenho

Função de desenho recebe `ds: &mut Desenho` (as cores do quadro em `ds.v`, a janela em `ds.cx`) e depois só o que é
dela. Passou de sete parâmetros: junte o que anda junto (`Rotulo`, `Icone`, `Grade`), sem `allow(too_many_arguments)`.
Página que rola calcula a largura com `acesso_ui::ao_lado_da_barra`, para a barra larga não cobrir o conteúdo.

## Criar uma tela

1. `telas/nova/mod.rs` com `pub struct NovaUi` (o estado), `pub enum AcaoNova` e `impl Casca { fn executar_nova }`;
   `telas/nova/desenho.rs` com `impl Casca { fn tela_nova(&mut self, p: f32, ds: &mut Desenho, …) -> Div }`.
2. Em `app.rs`: o campo na `Casca`, a variante em `Acao` (e a linha dela no `executar`) e a variante em `Tela`, com
   nome, chave e ícone (`Tela::TODAS` põe a tela na bancada sozinha).
3. Em `render.rs`, a linha em `pagina`.
4. Texto novo entra nos 24 catálogos de `i18n`. Estado que guarda índice da coleção entra em `reindexar.rs`.

O `match` sem `_` faz o compilador cobrar o que faltar. Um campo só sobe para a `Casca` quando duas telas precisam dele.
Quem decide por um erro usa um tipo (`NaoConferiu`, `MotivoEspera`, `Recado`), nunca o texto da mensagem.
