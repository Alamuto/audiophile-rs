# O registro (o que os relatos contam)

O app do PC e o do celular anotam, no próprio aparelho, o que a pessoa faz e o que eles fazem. Serve para um relato dizer
o que houve sem ninguém ter de lembrar. Só sai do aparelho num relato que a pessoa manda, ou no de uma queda com
"Enviar dados anônimos" ligado; a prévia mostra exatamente o que vai.

## Uma linha

```
26/12 00:16:09.995 PASSO m2q7.112 toque.botao tela=Pedido botao=Escolher_esta_fonte op=12
26/12 00:16:09.997 FEITO m2q7.114 toque.botao res=andando ms=1 op=12
26/12 00:08:09.782 app   wm86.117 celular.pediu qual=Escolher dados={id:pedido:7d8t43,candidato:fonte:9097x8} rastro=gb9y.6 op=33
26/12 00:08:09.782 AVISO wm86.118 celular.pediu res=falhou codigo=soulseek_disconnected motivo=o PC não está conectado ao Soulseek ms=0 op=33
```

`dia hora.ms TIPO sessão.número área.ação campo=valor… op=N`, igual nos dois lados.

| Tipo | O que é |
|---|---|
| `PASSO` | o que a pessoa fez: `tela`, `de` (clique, tecla, menu, bandeja, sistema…), `alvo`, `pos` |
| `FEITO` | no que deu: `res` (`ok`, `falhou`, `cancelada`, `andando`), `mudou` (antes>depois), `motivo`, `ms` |
| `app` | o que o app ou o sistema fez sozinho |
| `AVISO`, `ERRO`, `QUEDA` | o que não deu certo |

- **`op`** liga tudo o que uma ação causou, inclusive em segundo plano. `res=andando` quer dizer que a tarefa continua; o
  final vem noutro `FEITO` com o mesmo `op`. Uma ação dentro de outra tem `dentro_de`.
- **`rastro=gb9y.6`** no PC é o `op=6` da sessão `gb9y` do celular.
- **Repetições**: as primeiras saem inteiras; depois, `repetiu vezes=496 em_s=60 como: …`. Arrastar e escrever saem como o
  começo e um resumo (`vezes`, `ms`).

Filtrar: `grep PASSO`, `grep "op=12$"`, `grep "pedido:7d8t43"`.

## Onde fica

`logs/passos.txt` (passos, avisos, erros e quedas; 2 MiB, e mais um arquivo cheio) e `logs/trilha.txt` (tudo; 3 MiB, idem).
O teto é 10 MiB. Medido numa sessão de teste: perto de 0,2 MiB por hora de uso, ou seja, dias de passos. As linhas novas
são acrescentadas a cada 3 s por uma linha de execução à parte; na queda, na hora.

No relato (até 400 KiB) vão, nesta ordem: o retrato, os erros agrupados, os passos e erros, e o detalhe mais recente que
couber.

## O que se captura

- **PC**: toda ação do app, clique, clique direito, tecla de comando, menu, arrastar e soltar, diálogo, ajuste (opção, antes e
  depois), bandeja, teclas de mídia, miniplayer; eventos do motor, varredura, fila, downloads, plugins, serviços (código e
  tempo), banco lento, tarefas de fundo, som, janela, interface presa e quadros lentos.
- **Celular**: todo toque, toque longo, gesto, voltar, folha e diálogo, ajuste, fone, tela de bloqueio, Android Auto, widget,
  Tasker; fonte, formato e saída do som, trocas, esperas e erros do player; rede e caminho até o PC; cada conversa com o
  PC; sincronia; ciclo de vida, permissões, energia, memória, espaço; quadros longos, linha da tela presa (com a pilha) e
  como o processo anterior acabou; falhas que o código contornou.
- **Retrato**: versão, sistema, telas e escala, ajustes diferentes do padrão, tamanhos da coleção, pedidos por estado,
  serviços, conexões, espaço.
- **Quedas**: o rastro inteiro, o momento, o que estava em andamento e há quanto tempo.

## O que nunca se captura

Texto digitado ou de busca (só quantas letras e palavras), nome de música, artista, álbum, playlist, pasta, arquivo, usuário
ou amigo, letra, conversa, e-mail, IP, nome do aparelho, rede Wi-Fi, chave, senha, endereço com parâmetros. No lugar vai um
código, como `faixa:q49yt1`:

- o mesmo item tem o mesmo código no relato inteiro, e o das faixas do PC e dos pedidos é igual nos dois aparelhos;
- vem de um segredo sorteado em cada instalação (`codigos.chave`), que nunca sai no relato: quem lê não volta ao nome, nem
  testando nomes. O celular recebe do PC, no pareamento, só o segredo das faixas e pedidos dele.

A exceção é escolha da pessoa, em cada relato: "Deixar os nomes das músicas" põe no fim uma legenda dos códigos.

São duas barreiras. **Na origem** (`crates/feedback/src/limpo.rs`) fica só o texto que mora no próprio programa; o que veio
de fora vira código, menos os números. **No envio** (`anonimo.rs`), os nomes conhecidos da biblioteca, e-mails, endereços e
caminhos são procurados de novo.

### Mensagens de erro

A causa de uma falha tem de se ler, e uma mensagem pode levar um nome dentro. O registro a reconhece pela **frase inteira**
(`molde.rs`): o que é fixo fica e o que varia vira código.

```
Key "texto:k2v9ab" was already used. If you are using LazyColumn/Row please make sure you provide a unique key for each item.
```

- **As do app**: `moldes.txt`, tirado do código por `python -X utf8 tools/dev/moldes.py`, também na tradução em uso. A CI
  falha se faltar uma mensagem nova.
- **As do sistema e das bibliotecas** (Compose, Media3, Android, SQLite, rede, pânicos do Rust): `conhecidas.txt`, à mão.
- **As do Windows, do Linux e do Android por número de erro**: perguntadas ao próprio sistema, no idioma dele.
- **Formatos fechados**, que saem como são: códigos do protocolo, tipos de mídia, caminho da conexão, status HTTP, número de
  erro (`os error 10061`, `0x887a002d`), classes e quadros da pilha.

Uma mensagem que não confere fica só com as palavras técnicas ou, inteira, em código com o tamanho: `texto:rkph9k(84l_12p)`
são 84 letras e 12 palavras. Apareceu num relato? Acrescente o molde dela.

Restam dois limites. Uma frase de fora com três ou mais palavras do vocabulário técnico, em minúsculas, é lida como mensagem,
e essas palavras ficam. E um nome igual, letra por letra, a uma mensagem inteira conhecida passa por ela quando está no lugar
de um erro.

## Como registrar algo novo

Quase nunca é preciso: quem usa o caminho comum já registra.

| Lugar | Use | Em vez de |
|---|---|---|
| PC, tela | `cx.ouvir(…)`, `self.executar(&Acao::…)`, `cx.tarefa(…)` | `cx.listener`, `executar_ja`, `cx.spawn` |
| Motor | `trilha::em_fundo("nome", …)`, `core_meta::http::medir`, `trilha::evento` | `thread::spawn`, chamada HTTP direta |
| Celular | `Modifier.toque`, `Folha("Nome", …)`, `AoVoltar`, `escopoDaTela()`, `Registro.medir` | `clickable`, `ModalBottomSheet`, `BackHandler`… |

Num campo, diga o que o valor é: `cod("faixa", caminho)`, `tamanho(texto)`, `chave(codigo)`, `fixo("…")`. Texto solto não
compila.

`python -X utf8 tools/dev/registro.py` (no `antes-de-enviar.ps1` e na CI) falha quando algo passa por fora. Exceção: um
comentário `registro-direto: MOTIVO` ao lado.

## Provas

- `crates/feedback/tests/anonimato.rs`: nomes curtos, comuns, com acento, com cara de erro e noutros alfabetos por todos os
  caminhos; nada no arquivo, na prévia nem no corpo enviado, com a segunda barreira às cegas.
- `crates/feedback/src/molde.rs`: a causa fica em mensagens reais de cada biblioteca, todo molde do código é reconhecido, e
  um nome no trecho variável vira código, mesmo quando é um pedaço de molde.
- `python -X utf8 tools/dev/juiz_teste.py`: as regras que julgam o registro em todo caso da bancada (`tools/dev/juiz.py`,
  explicadas em [BANCADA.md](BANCADA.md)), cada uma com o defeito dela e o caso bom ao lado. `juiz.py ler ARQUIVO` aplica as
  mesmas regras a um relato.
- `python -X utf8 tools/dev/registro-prova.py`: a bancada clica no app do PC inteiro; cada ação com origem e resultado, e
  nenhum nome da biblioteca no registro.
- `python -X utf8 tools/android/registro-prova.py`: o mesmo no emulador `r11_teste`.
- `cargo run --release -p feedback --example custo`: quanto custa cada linha.
