# Lista de afazeres

O que vem a seguir, na ordem, sem datas. O que já saiu está em [SHIP.md](SHIP.md); os itens de 14 a 19/12, com as
decisões de cada um, em [arquivo/AFAZERES-1.x.md](arquivo/AFAZERES-1.x.md). A versão publicada é a **2.6.3**.

## Plano depois da 2.6.3

1. **Provar no aparelho e na rede de verdade** (lista abaixo).
2. **Planejar as outras plataformas** (Linux, macOS, iOS): as reformas saíram na 2.6.0. Antes delas, as três perguntas de
   chaves em `testes\relatorios\perguntas\divida-i2.md`.
3. **Resto da R10** (paridade com o SoulSync, sem vídeo): [R10.md](R10.md). O Bemo foi cortado do projeto em 23/12/2026.

## Registro completo (26/12)

Feito: os dois apps anotam tudo o que a pessoa faz e o que eles fazem, sem nomes ([REGISTRO.md](REGISTRO.md)). Falta:

- ver num celular de verdade os sinais que o emulador não dá (Android Auto, fone Bluetooth, DAC, economia de energia do
  fabricante) e a bateria;
- conferir com gente as traduções dos dois textos novos do consentimento e da prévia.

## Relatos de 23 a 26/12 (18, 19, 20 e 21)

- **20, o app caía na tela do PC: corrigido.** Eventos seguidos do mesmo pedido, com a lista relida no meio, usavam uma
  posição calculada antes da resposta do PC e punham o pedido duas vezes. A lista agora é a `ListaDoPc`: cada leitura tem
  número, a posição só se calcula depois da resposta, uma resposta velha não desfaz uma nova e id vazio ou repetido não
  chega à tela. O mesmo cuidado foi para os candidatos, os álbuns que faltam, os amigos, as playlists do PC e a
  importação do Auxio (duas playlists com o mesmo nome).
- **19 e 21, "estourado e acelerado" no celular: causa provada, corrigido.** O decodificador de FLAC da Samsung
  (`c2.sec.flac.decoder`), quando se pede float, diz que entrega float e entrega 16 bits: a saída lia duas amostras como
  uma. O app pedia float sempre que o bit-perfect estava ligado (é o padrão, no Android 14 ou mais novo), mesmo sem DAC. O
  registro do relato 21 mostrou: 50% da duração, 40 mil amostras impossíveis, ritmo de 184%. Agora
  (`tocar/FormatoDeVerdade.kt`):
  - cada pedaço que se diz float é conferido **antes** de chegar à saída, pelos bytes e pelo tempo que ocupa. Se são 16
    bits, a saída é avisada de 16 bits antes do primeiro som. Vale para qualquer decodificador, taxa e número de canais, e
    volta a float se o decodificador passar a entregar float;
  - sem DAC USB, faixa de 16 bits não pede mais float (nada se perde);
  - FLAC em float vai de preferência ao decodificador do próprio Android, que entrega os 24 bits;
  - o registro diz `som.formato_corrigido`, com o decodificador e o que foi feito.

  Provado com um decodificador de mentira, em teste e no emulador (sem a proteção, os números do relato, também com 24
  bits; com ela, tom, pico e duração certos na saída gravada). **Falta o celular do relato:** que o FLAC de 16 bits sai com
  "sai=16_bits" e 100%, e que o de 24 vai para `c2.android.flac.decoder`. O DAC USB com bit-perfect não tem como ser
  provado aqui: com ele ligado, o pedido de float é o mesmo de antes.
- **ReplayGain não agia em float: corrigido.** Visto ao provar o relato 21: o Media3 tira os processadores de som do caminho
  quando a faixa sai em float, e o ganho é um deles; o player mostrava um ganho que não era aplicado. Até a 2.6.1 valia para
  todo FLAC com o bit-perfect ligado (o padrão, no Android 14 ou mais novo). Agora o ganho entra antes da saída também em
  float e em WAV de 24 e 32 bits; com o bit-perfect num DAC USB o ganho é 1 e nenhum bit muda. Medido na saída gravada do
  emulador. **Para as notas da versão:** com o ReplayGain ligado, os FLAC podem soar mais baixos que antes; é o volume certo.
- **O ganho da faixa vizinha: corrigido.** O ganho era um só para o player e trocava quando a faixa virava na tela; o começo da
  próxima, já processado, saía com o da anterior (480 ms na gravação do emulador, e um salto de 8 dB). Agora cada faixa tem o
  seu (`GanhoDasFaixas`), pedido quando a saída vai começá-la, e nada dela sai antes de ele chegar (no máximo 1 s; sem
  resposta, segue sem subir o volume). O teto é o mesmo em 16 bits e em float. No modo dinâmico, uma faixa que entrava
  sozinha contava como vizinha dela mesma e usava sempre o ganho do álbum; agora usa o da faixa fora de um álbum.
- **Sem pausa entre 16 e 24 bits: em aberto, raro.** Quando uma faixa sai em 16 bits e a seguinte em float (ou o contrário), o
  Android recria a saída e há perto de 0,15 s de silêncio. Um disco que misture FLAC de 16 e de 24 bits na mesma taxa passou
  a ter isso, porque os de 16 não pedem mais float.
- **Nome errado da exceção no registro: corrigido.** O R8 fundia exceções parecidas numa classe só, e um erro do som saía
  com o nome de um da câmera. Agora cada uma fica com a sua (26 a mais no app, 3 KB; o APK ficou do mesmo tamanho).
- **18, "tentativa de conexão ilegível": sem efeito, origem achada.** Não é o celular nem um estranho: são os relays do
  iroh respondendo tarde às medidas de rede que o próprio PC faz. Um ponto sem aparelho nenhum recebeu 7 em 150 s, todos da
  porta 7842 de dois relays, no mesmo ritmo do relato. Matar e reabrir o PC com o celular tocando não gerou nenhum. Não
  passam pelo caminho do celular, então não explicam ligação lenta nem som pelo relay. Saem calados, contados por origem, e
  o registro diz "resposta atrasada de medida de rede"; os que vierem de outra porta continuam como aviso.

## Falta provar

- **Celular real, 4G, relay público e Android Auto** com a 2.x: [ROTEIRO-2.0.0.md](ROTEIRO-2.0.0.md).
- **Spotify:** uma exportação real de uma conta grande, um download real saído dessa fila e as playlists no celular.
- **Tutorial:** uma pessoa nova fazer os passos na rede de verdade.
- **Soulseek:** a busca de teste depois de entrar contra o servidor real; o log da conta que parou de achar.
- **Toque e acessibilidade no PC:** uma tela de toque (com a troca entre dedo e mouse), o teclado na tela e um leitor de tela.
- **Letra palavra por palavra:** no celular real, com músicas da pessoa (o tempo das palavras bate com a voz?).
- **Sino:** avisos vindos da Esteira, do Soulseek e do celular de verdade.
- **Plugins:** o navegador dos plugins com um navegador de verdade e downloads reais.

- **Testes avançados (27/12):** fuzzing, teste por modelo e mutação rodaram ([TESTES.md](TESTES.md)); os consertos da fila, das
  letras, do CSV, do cue e da medição de contraste ainda não saíram numa versão. Ficou em aberto:
  - fila do PC, vistos só na leitura do código: acrescentar no último meio segundo da última faixa pode não tocar; mexer na fila
    com o crossfade já preparado pode cortar o fim da atual; janelas de milissegundos entre a saída do som e a mudança da fila;
    ligar e desligar o aleatório desfaz o "tocar em seguida" e a ordem arrastada;
  - `lofty` 0.25.5: um opus estragado estoura uma conta lá dentro; o app segura e o arquivo aparece como ilegível;
  - sem fuzzing: mensagens dos plugins, canal PC↔celular e importação do Spotify. Sem teste por modelo: a sincronia.
- **Bancada do celular (27/12):** os 25 defeitos plantados foram conferidos (24 achados; [BANCADA-CELULAR.md](BANCADA-CELULAR.md)).
  Com a versão final não terminaram a rodada completa na JVM, os sorteios no emulador, as horas de uso, nem nada no Android 8
  e no 17. A prova de som (`bancada.sh prova`) ainda não foi instalada no celular da pessoa.
- **Bancada, sem conferir ainda:** formato que muda no meio da faixa; o relay só pelos testes Rust; com o PC sumindo, a primeira
  faixa que vinha dele pode esperar ~50 s antes de o app desistir.

## Ficou de fora

Dos logs e do Feedback (lista de 19/12):

- captura da janela como anexo;
- ideias parecidas já enviadas (mostraria texto privado de outras pessoas: precisa de outra forma);
- "Melhorias que vieram de vocês";
- resumo de memória, disco, rede e firewall no retrato.

## Ferramentas novas da 2.0 (21/12/2026)

Prontos: plugins, Verificador, editor de informações, repetidas, exportar, plano da fila, catálogo, link, pastas e
nomes com prévia e seis temas. Os textos estão nos 24 idiomas (só o inglês é considerado revisado).

Como funciona:
- Um link segue esta ordem: site do link (só se ele oferece o arquivo) → plugins de baixar → Soulseek.
- A única trava sobre o que um plugin pode baixar é o `regras.toml` do app, mais o `plugins/regras.toml` da pessoa.
  O pacote ainda precisa estar íntegro (ficha válida, SHA-256, nada fora da pasta).
- Os plugins falam com o app por linhas `@audiophile {json}` na saída.

Falta conferir na tela, no claro e no escuro:
- [ ] Capas guardadas com sobra e o botão Limpar; editor salvando pela tela; aviso de pouco espaço.
- [ ] Estados vazio, carregando e erro do Catálogo, das Repetidas e do Verificador.
- [ ] Celular: Cores, link em Pedir e receber pelo Compartilhar.
