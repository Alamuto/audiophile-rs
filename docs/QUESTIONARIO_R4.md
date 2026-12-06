# Questionário do fim da R4

> Em montagem: cresce a cada etapa da R4 e vai para você inteiro no fecho (R4.9).

Juntei aqui as decisões que tomei sozinho durante a R4 porque você pediu para não parar a cada etapa.
Todas já estão no código com a opção marcada **(atual)**. Para responder, basta dizer o número e a letra do
que quer mudar, por exemplo: "tudo como está, menos 4b e 6a". O que você não citar fica como está.

## A. Pedidos e verificação (R4.1)

**1. Nome do estado "sem celular".** No Python, o álbum convertido que ainda não foi para o celular fica
"sem celular". Aqui ele se chama **Pronto** (o pareamento com o celular é a R5). No contrato com o celular
continua `sem_celular`, então o app do celular não muda.
- a) Pronto **(atual)**
- b) Sem celular, como no Python

**2. Esteira desligada por padrão.** Ela só liga depois de a coleção ser escolhida em `[esteira] colecao` e
`ligada = true`. Até a tela de configurações da esteira (R4.8), isso é feito no `config.toml`.
- a) Desligada até você escolher a coleção **(atual)**
- b) Ligada sozinha quando houver uma pasta de música na biblioteca do player (usaria a primeira como coleção)

**3. Faixas soltas.** Faixa baixada direto na pasta de downloads, fora de uma pasta de álbum, espera
**120 s** sem novidade e então as vizinhas viram um pedido só.
- a) 120 s **(atual)**
- b) 60 s
- c) 300 s (downloads lentos de várias faixas do mesmo usuário)

**4. Formato que só o ffmpeg lê, sem ffmpeg instalado** (APE, DSD, WavPack que o decodificador interno
não abre). Hoje passa marcado "sem verificar" e a linha do tempo diz isso.
- a) Passa como "sem verificar" **(atual)**
- b) Baixar o ffmpeg na hora, com o seu aviso (fica em `%LOCALAPPDATA%\Audiophile\ferramentas`)
- c) Segurar na quarentena até haver ffmpeg

**5. MD5 do FLAC diferente.** O FLAC guarda a "impressão digital" do áudio. Se o áudio decodificado não
bate com ela, o arquivo foi corrompido sem quebrar a decodificação. O Python não olhava isso; aqui vai para
a quarentena.
- a) Quarentena **(atual)**, mais rigoroso que o Python
- b) Só anotar no laudo e importar

## B. FLAC falso (R4.2)

**6. Quarentena por FLAC falso.** O detector acerta os casos claros (MP3 até 256k, AAC até ~160k), mas AAC
256 e LAME V0 escapam e há masters com corte baixo de verdade. Por isso o padrão do Python, mantido aqui, é
só avisar ("Possível FLAC falso") e guardar o laudo com o espectro.
- a) Só avisar **(atual)**
- b) "Com perdas" vai para a quarentena (você decide lá com o laudo na tela; "suspeito" continua só avisando)
