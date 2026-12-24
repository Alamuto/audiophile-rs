# Plugins

Um plugin é um programa à parte, num pacote `.fext` ou `.zip`, com um `extension.json`. O app o abre, passa os
argumentos e lê o que ele escreve, uma linha por evento: `@audiophile {json}`.

| `kind` | o que faz | recebe | entrega |
|---|---|---|---|
| `downloader` | traz o arquivo de um link | `{url}`, `{output}` | arquivos em `{output}` e o evento `saved` |
| `resolver` | diz onde mais a música está | `{url}` | eventos `track` e `links` |
| `lyrics` | traz a letra | `{file}` | um `.lrc` ou `.txt` ao lado de `{file}` |
| `metadata` | corrige informações e capa | `{file}` | o próprio `{file}`, que é uma cópia |

## Verificações da biblioteca

A tela Verificações pergunta SOMENTE aos plugins (nunca ao Soulseek nem às fontes abertas do app):

- **Versões melhores**: a busca por palavras dos `downloader` (`search` + `list`, abaixo) com "Artista Título". O campo
  `quality` de cada `result` diz a qualidade: `FLAC 24/96`, `FLAC 16/44.1`, `ALAC 24-bit 192kHz`, `MP3 320`, `Hi-Res`.
  Sem perda ganha de com perda; depois mais bits e taxa; no empate, o mesmo álbum (o mesmo master). Qualidade que o
  texto não diz não prova nada. A troca é um pedido da esteira com o `url` do resultado, só por plugins.
- **Dados e metadados**: os `metadata`, como sempre, numa cópia; o app compara campo a campo e só grava o que a pessoa
  aceitar.
- **Letras**: os `lyrics`. Para dizer que a faixa é instrumental (sem letra, e isso está certo), o plugin grava um
  `.lrc` ou `.txt` só com `[instrumental]` (ou `instrumental`, ou `[au:instrumental]`). Um `.lrc` com o tempo de cada
  palavra (`[00:12.30]<00:12.30>uma <00:12.80>linha`) ganha do por linha. Aqui também aparece, como sugestão, o tempo de
  palavras que o app achou no LRCLIB por outro caminho e que mudaria a hora das linhas.

Como as verificações chamam os plugins: cada plugin tem a sua fila, no máximo 2 chamadas juntas e 1,2 s entre o
começo de duas; no total, até 4 juntas, sempre deixando uma vaga da mesa para os downloads da pessoa. Um erro com
"429", "rate limit", "too many", "espere", "aguarde" ou "try again later" no texto faz só esse plugin esperar (30 s,
dobrando até 5 min) e tentar de novo. Três falhas seguidas (erro ou prazo estourado) tiram o plugin da rodada,
com aviso na tela. O que já foi verificado com os mesmos plugins (id e `version`) não é perguntado de novo por 30
dias, até o arquivo mudar ou um plugin entrar ou mudar de versão; a mesma procura de versões (artista e título)
vale para as faixas iguais. Os `metadata` e `lyrics` continuam recebendo a cópia inteira do arquivo: podem ouvir o
áudio e gravam nela.

## Capas e fotos

O app aproveita as imagens dos plugins sem que eles precisem de nada novo:

- **`metadata`**: a capa que o plugin puser dentro de `{file}`, ou deixar ao lado dele, aparece em "Trocar capa". Quando
  a internet não tem a capa de um álbum, o app também a pede aos plugins ligados. Uma imagem ao lado chamada
  `artist.jpg` (ou `.png`, `.webp`) vale como foto do artista em "Trocar foto". Nada disso altera a música da pessoa.
- **`downloader`**: a capa vai dentro da música ou ao lado dela, em `{output}`, como `cover.jpg`, `cover.png` ou
  `cover.webp`. Ao lado de uma música só, qualquer nome serve.

JPEG, PNG ou WebP, até 20 MB.

## Playlists do YouTube

"Trazer do YouTube" (Playlists) e o link de playlist colado na aba Plugins pedem a lista primeiro ao `resolver` que
cuida do site. Se ele mandar dois ou mais eventos `track`, cada um é uma música da playlist, na ordem em que chegam:

```
@audiophile {"event":"track","title":"Manhã","artist":"Banda Sol"}
@audiophile {"event":"track","title":"Noite","artist":"Banda Sol"}
```

Com um `track` só (ou nenhum), o app lê a página pública da playlist, como qualquer visitante: sem chave e sem conta.
Ele só lê os nomes. Nunca baixa o áudio do YouTube; cada música que falta é pedida pela Esteira, como sempre.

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

## Mais campos da ficha

Os mesmos do formato `.fext`. Todos opcionais.

| campo | o que faz |
|---|---|
| `resume_args` | argumentos para continuar um download parado. `{checkpoint}` precisa ser um argumento sozinho. O plugin manda `{"event":"checkpoint","token":"…"}` (até 4096 caracteres); a próxima tentativa do mesmo link, com o mesmo plugin, versão e escolhas, recebe a mesma pasta e o marcador. Cancelar descarta; o marcador vale por um dia |
| `audio_quality`, `quality_by_service`, `audio_quality` e `allow_lower_quality` nas escolhas | `cd`, `hires` ou `best`. Um arquivo sem perdas com menos bits que o pedido (16 para `cd`, 24 para `hires`) faz o pedido seguir para outro caminho, a não ser que a escolha aceite menos. A qualidade por serviço vale quando o nome do serviço está no site do link |
| `requires` | nomes de programas que precisam estar no PATH. Sem eles, o plugin não abre e o pedido segue; a tela diz qual falta |
| `status` | argumentos que fazem o plugin mandar `{"event":"services","services":[…]}` com o que funciona agora. Os serviços que as regras recusam não aparecem |
| `status_url`, `status_response` | um endereço https público, sem usuário nem `#`. `{"type":"health"}` (o padrão) aceita qualquer resposta 2xx; `{"type":"nonempty_array","field":"x"}` exige uma lista não vazia em `x`. Com `status` ou `status_url`, a linha do plugin ganha o botão de conferir |
| `speed_limit` | o plugin respeita `AUDIOPHILE_RATE_LIMIT_BPS` (e `FLACORA_RATE_LIMIT_BPS`), em bytes por segundo, definido em Plugins › Pedidos |
| `changelog` | aparece na pergunta antes de instalar |
| `legacy_fingerprints`, `legacy_name_fingerprints` | SHA-256 (em hexadecimal) do id ou do nome, em minúsculas, de um plugin que este substitui. Ao instalar, o antigo sai, e as escolhas, o ligado/desligado e a pasta de dados passam ao novo |
| `catalog`, `catalog_only`, `writes_tags` | aceitos e conferidos como no `.fext`. Um plugin `catalog_only` não recebe arquivos e não entra nas listas de dados |
| `package_format` | aceito; o app não exige versão mínima |

Um link de `description` que comece com `https://` vira o botão do site do plugin.

O app passa sempre `AUDIOPHILE_VERSION`. O `env` da ficha não pode definir nada que mude como os programas carregam ou se
conectam (`PATH`, `LD_PRELOAD`, `DYLD_*`, `NODE_OPTIONS`, `PYTHONPATH`, proxies, certificados, `TEMP`…), nem o que comece
com `AUDIOPHILE_` ou `FLACORA_`: a ficha é recusada. Eventos além dos da tabela: `quality` (texto), `transfer` (`bytes`,
`total`, vira progresso). Linhas terminam em `\n` ou `\r`; quem não manda `saved` pode escrever `Saved caminho (…)`.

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
