# Questionário do fim da R4

> Final: R4.1 a R4.9 (06/12/2026). 31 perguntas, de A a I.
>
> **Resposta (06/12/2026): "Questionário r4 aceito"**: tudo fica como está (26 e 31 já superadas pela
> mudança "esteira sem busca no PC").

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

## C. Importação organizada (R4.3)

**7. Tags gravadas nos arquivos baixados.** Ao importar, a esteira grava DISCNUMBER/TOTALDISCS (pastas
CD1, CD2…) e troca o GENRE pelo nome do mapa de gêneros, como o Python fazia. Isso mexe só nos arquivos que
acabaram de chegar, nunca nos que já estão na coleção, mas a regra R-D14 diz "nada é gravado sem você
pedir".
- a) Gravar ao importar, só nos arquivos novos **(atual)**, como o Python
- b) Não gravar: disco e gênero só no banco do player; gravar só pelo editor de tags

**8. Para onde vai o que sai da coleção.** A imagem dividida pelo cue e a versão antiga trocada por uma
melhor vão para `coleção/_substituidos/`, e a limpeza de 30 dias (R4.7) apaga.
- a) `_substituidos` dentro da coleção **(atual)**, como o Python
- b) Lixeira do Windows na hora

**9. Áudio antes da faixa 1 no cue** (a "faixa escondida" antes do `INDEX 01` da primeira faixa). O Python
descarta e aqui também.
- a) Descartar **(atual)**
- b) Virar `00 - Faixa escondida.flac` quando tiver mais de 2 s

**10. Campos a mais no padrão de nomes.** Além dos do Python (`artist`, `title`, `album`, `date`, `track`,
`genre`), aceito `albumartist`, `disc` e `year`.
- a) Com os campos a mais **(atual)**
- b) Só os do Python

## D. Conversão (R4.4)

**11. Sem pasta de prontos.** Quando a esteira chega em "Convertendo" e não há pasta de prontos (para o
celular) configurada, o pedido fica esperando ali; assim que a pasta for escolhida, converte.
- a) Esperar em Convertendo **(atual)**
- b) Ir direto para Pronto sem converter (o celular recebe o FLAC)

**12. Normalizar volume.** O Python usava o `loudnorm` do ffmpeg, que comprime a dinâmica para chegar no
alvo. Aqui é um ganho só, até o alvo, limitado para o pico não passar de −1,5 dB (a música não perde
dinâmica, mas uma faixa muito dinâmica pode ficar abaixo do alvo). O ReplayGain (sem mexer no áudio)
continua sendo o recomendado.
- a) Ganho limitado pelo pico **(atual)**
- b) Igual ao Python (`loudnorm`, comprime)

## E. Metadados (R4.5)

**13. Completar metadados ligado ou desligado por padrão.** No Python vinha desligado. Ligado, cada faixa
convertida para os prontos consulta o MusicBrainz (1 por segundo) e o Cover Art Archive. Só os prontos são
alterados, nunca a coleção.
- a) Desligado, liga em `[esteira] completar_metadados` **(atual)**
- b) Ligado por padrão

**14. O que fazer com as correspondências incertas (< 80%) na esteira.** O hub do Python jogava fora. Aqui
ficam no pedido (`revisao`) para aprovar depois, uma a uma, pelo `audiophile esteira revisar` (e pela tela,
na R4.8).
- a) Guardar para revisar **(atual)**
- b) Gravar direto mesmo incertas
- c) Jogar fora, como o Python

**15. Qual álbum quando a música está em vários.** O MusicBrainz devolve gravações diferentes da mesma música
(a do álbum original, a da trilha sonora, a da coletânea), todas com nota máxima. Fica a primeira, como no
Python: no teste, "Angel" (Massive Attack) ganhou o álbum da trilha de "π" em vez de "Mezzanine". Quando a
faixa já tem a tag de álbum, ela decide e isso não acontece.
- a) Como o Python (a primeira) **(atual)**
- b) Buscar mais resultados e preferir o álbum original de estúdio, mesmo sendo uma consulta a mais

**16. Letras.** Para cada pronto, `.lrc` ao lado: a da origem, a embutida, ou a do LRCLIB.
- a) Ligado, com o LRCLIB **(atual)**
- b) Só as que já existem (sem internet)
- c) Desligado

## F. Busca automática (R4.6)

**17. Quando baixar sozinho.** Como no Python: só com confiança alta e só se o pedido veio com
"automático". Uma fonte única sem alternativa só chega a alta se o par tiver boa reputação (≥ 80%), então
uma faixa avulsa (completar álbum) quase sempre espera a escolha.
- a) Como o Python **(atual)**
- b) Faixas avulsas de completar álbum baixam sozinhas com confiança média

**18. Limites de busca.** 1 busca a cada 5 s, 60 por hora, 4 ao mesmo tempo (próprios, conservadores, para
não ser barrado pelo servidor).
- a) Manter **(atual)**
- b) Mais folgados (1 a cada 2 s, 120 por hora)

**19. Duas wishlists.** A do Soulseek (tela Soulseek, o servidor busca de tempos em tempos) e a da esteira
(pedidos sem resultado, buscados de novo a cada `wishlist_horas`, 6 h). Hoje ficam separadas.
- a) Separadas **(atual)**
- b) A da esteira usa a do Soulseek por baixo (uma lista só)

**20. Intervalo da wishlist da esteira.** 6 h como no Python, configurável em `[esteira] wishlist_horas`
(mínimo 1).
- a) 6 h **(atual)**
- b) Outro valor

## G. Curadoria (R4.7)

**21. Playlists e estatísticas do Dopamine.** O Audiophile agora é o player do PC; a ponte usa as
playlists e as contagens do próprio app (e as `.m3u` da coleção). As do Dopamine não são mais lidas.
- a) Só o app e a coleção **(atual)**
- b) Ler também a pasta de playlists do Dopamine (transição)
- c) Importar uma vez o histórico e as playlists do Dopamine para o app

**22. Playlist nova feita no celular.** Entra como playlist do app (no Python virava um `.m3u` na pasta
do Dopamine).
- a) No app **(atual)**
- b) Num `.m3u` na coleção

**23. Lixeira dos FLAC apagados.** Como no Python, fica ao lado dos prontos. Se os prontos estiverem em
outro disco que a coleção, apagar um álbum copia os FLAC para lá (mais lento, e ocupa o outro disco por 30
dias).
- a) Ao lado dos prontos, como o Python **(atual)**
- b) Ao lado da coleção (mesmo disco, instantâneo), e só os Opus ao lado dos prontos

## H. Telas e linha de comando (R4.8)

**24. Onde fica a Esteira na lateral.** Em "Rede", depois de Soulseek e Comunidade, com Ctrl+E.
- a) Em "Rede" **(atual)**
- b) Num grupo próprio "Esteira", acima de "App"
- c) Dentro da tela do Soulseek, como uma aba

**25. Revisão de metadados.** As sugestões começam todas marcadas; "Gravar marcadas" grava e descarta as
desmarcadas.
- a) Começam marcadas **(atual)**
- b) Começam desmarcadas (você marca o que confia)

**26. Busca automática por padrão.** *(Superada em 06/12/2026: a busca saiu da tela Esteira; os pedidos
do celular e o "Álbuns que faltam" baixam sozinhos com confiança alta.)* A ficha "Automático" começa ligada: com uma fonte de confiança alta
a esteira já baixa sem perguntar.
- a) Ligada **(atual)**
- b) Desligada (sempre escolher)

**27. Esteira sem janela.** `audiophile esteira rodar` faz o papel do `--hub`. Não há trava contra rodar
junto com o app aberto (os dois mexeriam nos mesmos pedidos).
- a) Pôr uma trava: só um dos dois roda a esteira por vez
- b) Deixar como está e só avisar na ajuda **(atual)**

## I. Fecho (R4.9) e as correções desta rodada

**28. Conversão avulsa no app.** Os perfis salvos aparecem em Configurações › Esteira e rodam com um
clique; criar ou editar um perfil, e converter uma pasta qualquer, ainda é só pela linha de comando
(`audiophile converter`), como era o modo CLI do Python. A janela de conversão do Python (Tkinter) não
foi refeita.
- a) Fica assim: perfis no app, o resto na linha de comando **(atual)**
- b) Uma tela "Converter" no app (escolher pasta, formato, opções, ver o progresso) e editar perfis
- c) Só o editor de perfis no app (converter continua pelos perfis)

**29. Botão "Início" com música carregada.** A lateral tem só "Início": com música carregada ele abre o
"Tocando agora"; clicar de novo nele mostra as prateleiras (e o cartão "Continue de onde parou" volta).
- a) Assim **(atual)**
- b) Sempre as prateleiras, com o "Tocando agora" grande no topo delas
- c) Voltar a ter "Tocando agora" como item próprio na lateral

**30. Onde ficou "Pastas".** Saiu da lateral e abre por Configurações › Biblioteca › "Navegar pelas
pastas" (o atalho Ctrl+6 continua levando lá).
- a) Assim **(atual)**
- b) Como aba dentro de "Faixas" (Lista | Pastas)

**31. "Baixar o álbum completo".** *(Superada em 06/12/2026: virou "Completar o álbum" e "Achar versão
melhor" no menu, ver R4.md.)* No menu de qualquer faixa: a esteira busca artista + álbum no Soulseek
como pasta inteira e abre a tela Esteira no pedido. Respeita a ficha "Automático" da esteira (ligada:
baixa sozinha se a fonte for de confiança alta; desligada: você escolhe a fonte). As faixas que você já
tem não são puladas: o álbum vem inteiro e a importação junta as cópias como qualquer download.
- a) Assim **(atual)**
- b) Sempre perguntar a fonte, mesmo com "Automático" ligado
- c) Baixar só as faixas que faltam (pelo MusicBrainz, como o "completar álbum" da busca automática)
