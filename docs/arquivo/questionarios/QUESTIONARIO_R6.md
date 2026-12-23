# Questionário da R6 (o app do celular)

> **Respondido em 07/12/2026: "9 b / 14 b / O restante aceito."** R6 aceita. 9b: o celular busca a letra no
> LRCLIB quando a faixa não tem nenhuma (interruptor em Configurações, ligado por padrão). 14b: parear já liga
> a sincronização. As outras respostas ficam como a opção **(atual)**.

Decisões que tomei sozinho durante a R6, com a opção que está no código marcada **(atual)**. Responda
"tudo como está", ou só as exceções (por exemplo "tudo como está, menos 4b").

## A. Navegação e visual

**1. Abas.** O Spotify tem três abas; o app tem quatro.
- a. **(atual)** Início, Buscar, Sua biblioteca e **PC** (pedidos, sincronização, tocar no PC). O PC é o
  que o Spotify não tem, então ganhou lugar fixo.
- b. Três abas como no Spotify; o PC entra pelo selo no topo do Início.

**2. Configurações e estatísticas.** Ficam em ícones no topo do Início (engrenagem e gráfico), como o
Spotify faz com as configurações.
- a. **(atual)** No topo do Início, mais o cartão "Seu 2026 em música" numa prateleira.
- b. Dentro da aba Sua biblioteca.

**3. Tema claro.** O design system tem os três temas (escuro, preto puro, claro).
- a. **(atual)** Escuro é o padrão; claro e preto puro nas configurações; "do sistema" segue o Android.
  O player cheio é sempre escuro (a capa manda nele), como no Spotify.
- b. O player cheio também clareia no tema claro.

## B. Player

**4. ReplayGain padrão.**
- a. **(atual)** Dinâmico: ganho de álbum quando a fila toca o álbum em ordem (o vizinho é do mesmo disco),
  de faixa no resto. Pré-amplificação 0 dB com ReplayGain, −6 dB sem (Auxio: igual).
- b. Por faixa sempre.
- c. Desligado.

**5. Bit-perfect × ReplayGain.** No DAC USB em bit-perfect (Android 14+), qualquer ganho quebraria o
"bit-perfect".
- a. **(atual)** Bit-perfect ganha: o ganho fica desligado enquanto o DAC estiver em bit-perfect, e o player
  mostra a etiqueta "bit-perfect" no lugar da do ganho.
- b. ReplayGain ganha: o app deixa de pedir o modo bit-perfect quando o ReplayGain está ligado.

**6. Bit-perfect não testado.** O emulador não tem saída USB. O código segue a API do Android 14
(`setPreferredMixerAttributes` com `MIXER_BEHAVIOR_BIT_PERFECT`, na taxa e nos bits da faixa); falta
testar num celular de verdade com DAC.
- a. **(atual)** Fica ligado por padrão e é testado quando você tiver o celular com o DAC à mão (a fase
  aceita assim).
- b. Fica desligado por padrão até o teste.

**7. O que conta como "tocou".**
- a. **(atual)** A partir da metade da faixa ou de 4 minutos (o mesmo do PC e do Last.fm).
- b. 30 segundos (o do Spotify).

**8. Embaralhar.** O embaralhado reordena a fila de verdade (e guarda a ordem original para desembaralhar
sem cortar a faixa). Assim "tocar a seguir" e arrastar na fila valem o que se vê.
- a. **(atual)** Assim.
- b. Embaralhado "virtual" do ExoPlayer (a fila mostrada na ordem original).

**9. Letras.** Só locais: o `.lrc` ao lado do arquivo primeiro, depois a etiqueta da faixa. O PC já baixa
as letras (LRCLIB) quando organiza; o celular não busca na internet.
- a. **(atual)** Só locais.
- b. O celular também busca no LRCLIB quando não acha (precisa de rede).

## C. Biblioteca

**10. Artistas com vírgula.** O histórico guarda os artistas de uma faixa juntados por ", "; as
estatísticas separam por ", " de novo. Um artista com vírgula no nome ("Crosby, Stills, Nash & Young")
aparece partido nas estatísticas (só lá; a biblioteca usa os separadores das configurações).
- a. **(atual)** Assim, por enquanto; vira um campo próprio no histórico quando o banco mudar de versão.
- b. Corrigir já (mexe no esquema do banco do celular).

**11. Esconder colaboradores.**
- a. **(atual)** Ligado: a lista de artistas tem só os artistas de álbum; quem só participa de faixas
  aparece na faixa, mas não na lista. Desligado, entram todos.
- b. Desligado por padrão.

**12. "Ler tudo de novo" (o rescan do Auxio).** Relê as etiquetas de todos os arquivos, mesmo os que não
mudaram; contagens, amadas e playlists ficam.
- a. **(atual)** Assim, com confirmação.

## D. PC

**13. Pasta da música sincronizada.** A música que vem do PC vai para a pasta do app
(`Android/data/app.audiophile/files/Music`): não precisa de permissão de escrita e entra na varredura
sozinha, mas **some se o app for desinstalado**.
- a. **(atual)** Pasta do app.
- b. Uma pasta pública que você escolhe (pela tela do sistema), que sobrevive à desinstalação.

**14. Sincronização padrão.**
- a. **(atual)** Desligada até você ligar; quando ligada, de 6 em 6 horas e sempre que o PC avisa que
  algo chegou, só no Wi-Fi (carregando: opcional).
- b. Ligada já no pareamento.

**15. Estatísticas e playlists para o PC.**
- a. **(atual)** Vão no fim de cada sincronização (as duas ligadas por padrão, desligáveis).
- b. Só quando você manda à mão.

**16. "Pedir" × "Escolher fonte".** O botão principal pede direto (o PC escolhe a melhor fonte, como na
esteira); "Escolher fonte" faz a busca e mostra os candidatos com nota, confiança e fonte.
- a. **(atual)** Assim.
- b. Sempre mostrar os candidatos antes.

**17. Pedidos sem rede.** Pedir com o PC fora do ar põe o pedido na fila do celular, que vai sozinha
quando o PC volta (até 14 dias, a regra da R5).
- a. **(atual)** Assim, com o aviso "vai quando o PC voltar".

## E. Android

**18. Sons da interface.**
- a. **(atual)** Desligados por padrão; ligados, são cliques sintetizados a −26 dB pelo canal de sons do
  sistema (não o da música), e ficam mudos no bit-perfect.
- b. Ligados por padrão.

**19. Fechar o app nos recentes.**
- a. **(atual)** A música continua (Spotify e Auxio fazem igual); se estava pausada, o serviço fecha.
  A opção "parar ao fechar" muda isso.

**20. Relatório de falhas.** Sem serviço de terceiros: a falha fica num arquivo do app e você manda pelo
"compartilhar" do Android, se quiser.
- a. **(atual)** Assim.

**21. Android Auto.** A árvore é Tocadas recentemente, Amadas, Álbuns e Artistas. As capas não aparecem
no carro (o Auto não lê arquivos do app; precisaria de um provedor de conteúdo).
- a. **(atual)** Assim por enquanto; o provedor de capas entra no acabamento (R7).
- b. Fazer o provedor de capas já.

## F. Medidas e o que ficou de fora (R6.8)

**22. Teste num celular de verdade.** Tudo foi conferido no emulador (abertura a frio 733 ms; rolagem com
11 % de quadros atrasados, quase todos da tradução de GL do emulador). Falta medir num aparelho seu: rolagem,
bateria numa hora de música, bit-perfect num DAC USB e a troca Wi-Fi ↔ 4G no meio da sincronização.
- a. **(sugerido)** Você instala o APK de release no seu celular e eu meço por cabo (adb), no começo da R7.
- b. Fica para a migração (R8).

**23. Tamanho do app.** O APK tem 50 MB (as duas arquiteturas, sem minificação). Só arm64 já fica em ~32 MB; com o R8
ligado, a estimativa é perto de 25 MB (o núcleo Rust é 16 MB disso).
- a. **(sugerido)** Ligar o R8 e separar por arquitetura no acabamento (R7).
- b. Ligar já.

**24. O topo do player.** Mostra de onde a música veio ("Tocando da playlist · Domingo", "Tocando do artista",
"Embaralhando · Todas as faixas"); sem origem, deduz da fila. Tocar a seguir uma faixa de outro lugar não muda
o topo (igual ao Spotify).
- a. **(atual)** Assim.
- b. Mudar para "Sua fila" quando entra coisa de outro lugar.
