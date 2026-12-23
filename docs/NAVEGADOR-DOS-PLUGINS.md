# Navegador dos plugins (contrato v1)

O Audiophile é um app de música para computador (publicado para Windows; Linux e macOS ainda não). Ele roda **plugins**: programas à parte, num
pacote `.zip` ou `.fext` com um `extension.json`. Alguns precisam de um navegador sem janela. Este documento diz como
fazer esse navegador e como um plugin o usa. Ele se basta: não é preciso ler o código do app.

O app não traz navegador, não baixa, não procura e não usa o que estiver instalado no computador. A pessoa escolhe **um**
pacote em Configurações › Plugins › Navegador dos plugins, e o app o entrega a quem pede. Quem o abre é o plugin.

## O pacote

Um `.zip` (ou uma pasta) com o navegador. A ficha `browser.json` na raiz é opcional: sem ela, o app monta uma (veja
[Sem ficha](#sem-ficha)). Com ela:

```json
{
  "id": "navegador-exemplo",
  "name": "Navegador Exemplo",
  "version": "0.1.0",
  "executable": {
    "windows-x64": "bin/navegador.exe",
    "linux-x64": "bin/navegador"
  },
  "args": ["--sem-janela"],
  "protocol": "exemplo-1",
  "sha256": { "windows-x64": "…64 letras e números…" }
}
```

| campo | |
|---|---|
| `id` | 1 a 64 caracteres: letras minúsculas sem acento, números, `-` e `_` |
| `name`, `version` | texto que aparece na tela |
| `executable` | o programa de cada plataforma, com caminho relativo dentro do pacote. Chaves: `windows-x64`, `windows-arm64`, `linux-x64`, `linux-arm64`, `macos-arm64`, `macos-x64` |
| `args` | opcional: argumentos que o plugin deve usar sempre |
| `protocol` | texto livre: como se fala com o navegador. O app não o interpreta, só repassa. Se o protocolo mudar de forma incompatível, mude o texto |
| `sha256` | opcional: a soma do programa principal de cada plataforma, conferida ao instalar |
| `generated` | opcional: `true` quando quem montou a ficha foi o app |
| `home_env` | opcional: para plugins feitos para o Flacora (`.fext`). O nome da variável em que o plugin espera a pasta do navegador. Veja [Plugins do Flacora](#plugins-do-flacora-fext) |
| `home_layout` | opcional: o nome da subpasta que esse plugin procura dentro da pasta; `{version}` vira a `version` |

Limites do navegador: 8192 arquivos (numa pasta, as subpastas também contam) e 4 GB descompactados, conferidos durante a
extração. Os plugins continuam com 256 arquivos e 1 GB. Um caminho que sai do pacote ou um atalho faz o pacote ser
recusado. O `browser.json`, quando vem, precisa estar na raiz do `.zip`. Campos a mais são ignorados. O app copia o
pacote para a pasta dele; escolher outro troca o anterior.

### Sem ficha

Se o pacote não tem `browser.json` na raiz, o app monta um pelo conteúdo e o grava na pasta instalada, para valer igual
nas próximas vezes. Uma ficha que vem no pacote manda sempre e não é tocada.

| campo | de onde sai |
|---|---|
| `executable` | um `.exe` no Windows, ou um arquivo que pode rodar no Linux e no macOS, na raiz ou numa subpasta. Com vários, vem primeiro o que tem uma biblioteca irmã de mesmo nome (`x.exe` e `x.dll`, `.so` ou `.dylib`), depois o mais raso, depois o nome mais curto. A regra é genérica: o app nunca escolhe pelo nome de um navegador |
| `id`, `name` | o nome do `.zip` ou da pasta; o `id` sai em minúsculas, com `-` no lugar do resto, até 64 caracteres |
| `version` | os números da pasta que guarda o programa, ou de uma pasta ao lado dele que só tenha números (como `1.2.3`), ou a versão gravada no `.exe`; sem nada disso, "desconhecida" |
| `protocol` | `desconhecido` |
| `args` | vazio: o app não acrescenta nenhum argumento |
| `sha256` | a soma do programa escolhido |

A ficha gerada deixa `home_env` e `home_layout` vazios. A tela avisa que a ficha foi gerada, mostra o programa
escolhido e deixa trocá-lo por outro da lista de candidatos (a ficha é refeita com o novo programa). A lista de bloqueio vale para a ficha gerada do mesmo jeito.

**Editar a ficha** (o lápis, para qualquer ficha, gerada ou não) mostra os dois campos de
[compatibilidade](#plugins-do-flacora-fext) e confere os valores ao salvar; **Abrir o arquivo** abre o `browser.json`
instalado num editor.

## O que o plugin recebe

Só o plugin com `"browser": true` no `extension.json`. Os outros não veem nenhuma destas variáveis (nem a de `home_env`).

| variável | valor |
|---|---|
| `AUDIOPHILE_BROWSER` | caminho completo do programa |
| `AUDIOPHILE_BROWSER_ARGS` | os `args`, numa lista JSON (`[]` se não há) |
| `AUDIOPHILE_BROWSER_PROTOCOL` | o `protocol` |
| `AUDIOPHILE_BROWSER_VERSION` | a `version` |
| `AUDIOPHILE_BROWSER_PROFILE` | uma pasta vazia, só desta execução |

Nos `args` e no `env` do `extension.json`, a marca `{browser}` vira a pasta do pacote instalado.

Não existe variável com nome de navegador. Um plugin feito para um navegador certo, que espera uma variável ou uma pasta
própria dele, precisa ser adaptado para ler estas, a não ser que seja um plugin do Flacora (a seção a seguir).

## Plugins do Flacora (.fext)

Um plugin feito para o Flacora com `"browser": true` não lê `AUDIOPHILE_BROWSER`: ele recebe uma **pasta**, numa
variável própria (`<NOME>_HOME`) e em `{browser}`, e procura o programa sozinho lá dentro, numa subpasta
`<prefixo>-<versão>`. A pasta do pacote instalado não tem esse formato. Os dois campos da ficha resolvem isso sem mexer
no plugin nem no pacote:

```json
{
  "id": "navegador-exemplo",
  "name": "Navegador Exemplo",
  "version": "1.2.3",
  "executable": { "windows-x64": "bin/navegador.exe" },
  "protocol": "exemplo-1",
  "home_env": "NAVEGADOR_EXEMPLO_HOME",
  "home_layout": "motor-{version}"
}
```

O nome da variável e o da subpasta são os que o plugin espera; veja na documentação dele.

- `home_env`: só `A-Z`, `0-9` e `_`; não pode começar com `AUDIOPHILE_` ou `FLACORA_` nem ser uma variável que muda
  como um programa carrega ou se conecta (`PATH`, `LD_PRELOAD`, `TEMP`, proxies…).
- `home_layout`: um nome de pasta só, de um nível, sem `..`, `/`, `\`, `:` nem outras chaves além de `{version}`.

Valores ruins são recusados ao instalar o pacote e ao salvar na tela.

Com `home_layout`, a cada execução o app monta uma **pasta-ponte** em `plugins\tmp\navegador`, junto do perfil, com uma
só subpasta: `motor-1.2.3`, que é um link para a pasta do programa (`bin`). No Windows o link é uma junção de pasta, que
qualquer usuário pode criar; no Linux e no macOS, um link simbólico. Nada é copiado. O plugin recebe:

| | sem `home_layout` | com `home_layout` |
|---|---|---|
| `home_env` | a pasta do pacote | a pasta-ponte |
| `{browser}` | a pasta do pacote | a pasta-ponte |

Assim o plugin acha `NAVEGADOR_EXEMPLO_HOME\motor-1.2.3\navegador.exe`. As variáveis `AUDIOPHILE_BROWSER*` continuam
iguais. Só os plugins com `"browser": true` recebem `home_env`; nos outros, a variável é tirada do ambiente. Se a ficha
do próprio plugin declara a mesma variável em `env`, vale a do plugin. A lista de bloqueio olha também `home_env` e
`home_layout`, como olha o `env` de um plugin.

Quando o plugin acaba, a ponte some como o perfil: o app apaga só o link, sem entrar nele, e o navegador instalado fica
intacto.

## Ciclo de vida

1. As regras de link e de serviço vêm antes de tudo: o que elas recusam nem chega aqui.
2. Sem navegador (nenhum, arquivo sumido ou bloqueado), o plugin não é aberto. O app diz isso na tela e o pedido segue
   para outro plugin ou para o Soulseek.
3. Um navegador por vez, mesmo com vários plugins baixando juntos. Os outros esperam, e cancelar tira da fila. A espera
   não gasta o prazo do plugin, mas tem o mesmo tamanho dele.
4. O app cria a pasta de perfil e abre o plugin. O plugin abre o navegador, com os `args`, e passa o perfil do jeito que
   o protocolo mandar.
5. Quando o plugin acaba (bem, com erro, cancelado ou fora do prazo), o app encerra à força tudo o que ele abriu e apaga
   o perfil (e a pasta-ponte, se houver). Não há aviso antes: grave o que importa no `{output}` antes de sair.

Prazos: 6 horas para baixar, 60 segundos para procurar, letras e links, 2 minutos para dados das músicas.

## O que o navegador deve cumprir

- **Sair quando o plugin fecha.** O app garante isso no Windows com um Job Object, que também vale se o próprio app cair.
  No Linux e no macOS é um grupo de processos: não crie uma sessão própria (`setsid`), ou o navegador escapa. Nesses
  dois, se o app cair, ninguém encerra o navegador; por isso, saia sozinho quando a conexão com o plugin fechar.
- **Não tentar sair do Job** (`CREATE_BREAKAWAY_FROM_JOB`): no Windows, isso falha.
- **Gravar só em `AUDIOPHILE_BROWSER_PROFILE`**: cache, cookies, registros e quedas. Nada na pasta do pacote, em AppData,
  no registro ou na pasta da pessoa.
- **Nenhuma janela**, nem ícone, som ou aviso do sistema.
- **Nenhuma porta fora de 127.0.0.1.** Melhor ainda sem porta: canos (stdin e stdout) ou uma porta que o sistema escolhe,
  com um segredo por execução, para outro programa do computador não usar o navegador.
- **Não se atualizar nem baixar outros programas.**
- **Abrir rápido e gastar pouco.** É o motivo de ele existir.

O app não tem nada para burlar CAPTCHA ou detecção de robôs, e este contrato também não prevê isso.

## Bloqueio

O app recusa os navegadores e plugins que casam com a lista de bloqueio: a que vem com ele e os arquivos `.toml` da pasta
`plugins/bloqueio` da pessoa, que só soma. A comparação ignora maiúsculas, espaços e sinais, e olha:

- no navegador: `id`, `name`, `protocol`, `args`, `home_env`, `home_layout` (também já com a versão), os caminhos em
  `executable` e os nomes dos arquivos do pacote;
- no plugin: `id`, `name`, `args`, `env`, os caminhos em `executable` e os nomes dos arquivos do pacote.

```toml
[[bloqueio]]
nome = "Navegador Exemplo"
contem = ["navegadorexemplo"]   # opcional; 4 letras ou mais
motivo = "a frase que aparece na tela"
```

Vale também para o que já está instalado. Com um erro no arquivo da pessoa, nada que use navegador abre até ela corrigir.
O app compara o que está escrito, não examina o programa por dentro.

## Um plugin mínimo

`extension.json`, num `.zip` junto com o programa:

```json
{
  "id": "rede-exemplo",
  "name": "Rede Exemplo",
  "version": "1.0.0",
  "kind": "downloader",
  "hosts": ["rede.example"],
  "browser": true,
  "executable": { "windows-x64": "rede.exe" },
  "args": ["{url}", "{output}"]
}
```

O programa, em Python (empacote-o num executável; o app não traz Python):

```python
import json, os, pathlib, subprocess, sys

link, saida = sys.argv[1], pathlib.Path(sys.argv[2])

def evento(**e):
    print("@audiophile " + json.dumps(e), flush=True)

if os.environ["AUDIOPHILE_BROWSER_PROTOCOL"] != "exemplo-1":
    evento(event="error", message="este plugin não conhece o protocolo do navegador")
    sys.exit(1)

# neste protocolo inventado, o navegador recebe o perfil e o link e escreve o arquivo na saída padrão
r = subprocess.run(
    [os.environ["AUDIOPHILE_BROWSER"], *json.loads(os.environ["AUDIOPHILE_BROWSER_ARGS"]),
     "--perfil", os.environ["AUDIOPHILE_BROWSER_PROFILE"], link],
    stdout=subprocess.PIPE,
)
if r.returncode or not r.stdout:
    evento(event="error", message="o navegador não trouxe o arquivo")
    sys.exit(1)
(saida / "musica.flac").write_bytes(r.stdout)
evento(event="saved", path="musica.flac")
```

O app lê a saída do plugin linha a linha: não deixe o navegador escrever nela.

## Testar no app

Use um perfil descartável, para não tocar na coleção nem nas configurações de verdade:

```powershell
audiophile-desktop.exe --portatil (pwsh -File tools/dev/perfil.ps1 -Nome plugins)
```

Abra **Plugins** pelo menu. (`--abrir plugins` só existe no build com a feature `bancada`.)

1. Navegador dos plugins › **Escolher arquivo…**: o `.zip`, ou o `browser.json` de uma pasta. Confira nome e versão.
   Sem ficha, confira também o programa escolhido.
2. Instale o plugin. Ele mostra a etiqueta **Precisa do navegador**.
3. Escolha uma pasta de coleção vazia e peça um link do site do plugin.
4. Durante o pedido, veja no Gerenciador de Tarefas o navegador debaixo do plugin. Cancele: os dois somem na hora.
5. Repita deixando terminar. `plugins\tmp\navegador`, na pasta do perfil, fica vazia.
6. Peça dois links ao mesmo tempo: só um navegador fica aberto.
7. Remova o navegador e peça de novo: a Esteira diz que o plugin precisa dele, e o pedido segue.
