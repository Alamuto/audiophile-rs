# Plugins

Um plugin é um programa à parte, num pacote `.fext` ou `.zip`, com um `extension.json`. O app o abre, passa os
argumentos e lê o que ele escreve, uma linha por evento: `@audiophile {json}`.

| `kind` | o que faz | recebe | entrega |
|---|---|---|---|
| `downloader` | traz o arquivo de um link | `{url}`, `{output}` | arquivos em `{output}` e o evento `saved` |
| `resolver` | diz onde mais a música está | `{url}` | eventos `track` e `links` |
| `lyrics` | traz a letra | `{file}` | um `.lrc` ou `.txt` ao lado de `{file}` |
| `metadata` | corrige informações e capa | `{file}` | o próprio `{file}`, que é uma cópia |

## Procurar por palavras

Um `downloader` aparece na busca quando a ficha traz `search`, um endereço https com `{query}`. Com `list`, ele também
mostra resultados: o app roda o programa com esses argumentos, `{url}` é o endereço da busca pronto, e cada música vira
um evento `result`.

```json
"search": "https://exemplo.example/busca?q={query}",
"list": ["--listar", "{url}"]
```

```
@audiophile {"event":"result","title":"Sol","artist":"Banda","album":"Disco","quality":"FLAC 24/96","url":"https://exemplo.example/1"}
```

`title` e `url` (https, de um site da ficha) são obrigatórios. Sem `list`, a busca mostra uma linha só, que entrega a
busca inteira ao plugin.

## Navegador

Um plugin que precisa de navegador diz `"browser": true`. O app não traz nenhum: a pessoa escolhe o pacote, e o plugin
recebe o caminho em `AUDIOPHILE_BROWSER`. Sem navegador, o plugin não abre e o pedido segue. O contrato completo está em
[NAVEGADOR-DOS-PLUGINS.md](NAVEGADOR-DOS-PLUGINS.md).

Quando um plugin acaba, tudo o que ele abriu é encerrado, com ou sem navegador.

## Bloqueio

O que o app se recusa a usar fica em listas, não no código: a do app e os `.toml` da pasta `plugins/bloqueio` da pessoa
(Configurações › Plugins › Regras › Lista de bloqueio). Um plugin que casa com elas aparece como recusado, mesmo já
instalado.

As telas não conhecem nenhum serviço: nomes e links vêm dos plugins, e o que não pode é decidido só pelas regras.
