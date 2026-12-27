# Registro dos lançamentos

O que saiu em cada versão, do mais novo para o mais velho, com somas e provas. O que vem a seguir está em
[AFAZERES.md](AFAZERES.md). No fim ficam o caminho até a 1.0 (plano L1–L10) e as versões 1.0.x.

## No `main`, sem publicar

- **Interface dividida por tela (24/12).** A `Casca` ficou só com o que é de todas as telas; cada tela tem o estado, as
  ações e o desenho na sua pasta ([INTERFACE.md](INTERFACE.md)). O desenho recebe um contexto só, e quem decidia pelo
  texto de um erro usa um tipo. Nada muda na tela, fora três consertos: a barra de rolagem larga não cobre mais o fim
  dos títulos em Buscar e no Início, e artista ou aba de nome invisível aparece como "desconhecido".

## 2.6.4 publicada (27/12)

Consertos da fila do PC achados pelos testes avançados (`docs/TESTES.md`). Notas em `docs/NOTAS-2.6.4.md`. O banco continua na
versão 19.

- **PC:** a próxima é sempre a que a fila mostra; mexer na fila não derruba a que entra no crossfade nem pula a escolhida
  (`3af3bc6`).
- **Os dois:** tempos que não cabem no número em letras, CSV e cue (`b49971a`).
- **Testes:** modelo da fila, fuzzing, mutação e contraste com a cor parada (`a5e9ad3`, `2850cac`, `c514583`, `c561b53`).

Provas (tudo de `94ef53e`):

- `antes-de-enviar.ps1`: completo em `c561b53` (o mesmo código, sem o número da versão), com as bancadas rápidas do PC (2.241
  casos) e do celular (385), sem falhas; em `94ef53e`, sem as bancadas, 1.254 testes.
- CI verde nos 7 jobs, o do Android na segunda tentativa: na primeira, a API do GitHub recusou a consulta de versão que a
  bancada faz de verdade (`HTTP N`). O app já tenta a página nesse caso; a referência da bancada passou a conhecer o aviso.
- PC: zip `cea9b2e3…14e6` (62,8 MiB), `--version` 2.6.4, 0 caminhos locais, bancada fora dos dois programas, assinatura
  confere, abriu num perfil novo e por cima de um da 2.6.3 (sem músicas).
- Celular: APK `004f4af3…8890` (só arm64), versionCode 20604, certificado `5132e8c5…89e5`; no Android 15, 2.6.3 → 2.6.4 com
  as 65 faixas e 2.400 toques aleatórios sem FATAL/ANR (APK x86_64 da mesma origem). Uma volta anterior caiu com o emulador
  inteiro, sem causa achada; as duas seguintes, com a mesma semente e outra, passaram.
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: a bancada completa (só em versões x.y) e o que já faltava na 2.6.3 (celular de verdade, 4G, Bluetooth, DAC).

## 2.6.3 publicada (27/12)

Consertos achados pela bancada do celular, quase todos no app do celular. Notas em `docs/arquivo/notas/NOTAS-2.6.3.md`. O banco continua na
versão 19.

- **Celular:** abre no Android 8, FLAC com som no Android 8.0, rede local no Android 17, formato que o aparelho não lê avisa
  e pula, girar não perde a tela, receber álbum, fila limpa, letra grande, contraste e leitor de tela (`b6e7470`, `3d38f81`,
  `ab3c968`, `2a46bbe`, `7df5742`, `5e20851`).
- **PC:** pular na barra de tempo (`7c3e40e`), rádio com fila enorme e contraste (`2a1905d`).
- **zbus** (`352eaa4`): a 6 foi para a 6.9; a 5, só do Linux, não tem conserto e ficou como exceção em `deny.toml`.

Provas:

- CI verde nos 7 jobs em `5e20851`, o do Android na segunda tentativa (a primeira mediu um contraste, provavelmente no meio da animação). O `antes-de-enviar.ps1` não rodou nesta versão (decisão do usuário, por memória): só as
  checagens leves. A bancada completa não rodou com a versão final.
- PC (montado de `352eaa4`; depois dele só mudou Kotlin): zip `444cda69…b76b` (62,8 MiB), `--version` 2.6.3, 0 caminhos
  locais, bancada fora dos dois programas, assinatura confere, abriu num perfil novo e por cima de um da 2.6.2 (sem músicas).
- Celular (de `5e20851`): APK `e5037a15…c8b1` (só arm64), versionCode 20603, certificado `5132e8c5…89e5`; 1.200 toques
  aleatórios sem FATAL/ANR no Android 15 (APK x86_64 da mesma origem). Na montagem anterior, que só difere numa cor: 2.6.2 →
  2.6.3 com as 67 faixas, FLAC 16/44,1 em 16 bits e 24/96 em float, 100% da duração, 0 amostras inválidas, ganho de -6 dB.
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: Android 8 e 17 depois dos últimos consertos, um celular de verdade (o som no Galaxy com bit-perfect ligado),
  DAC USB, 4G, Android Auto, fone Bluetooth e bateria.

## 2.6.2 publicada (26/12)

Som estourado e acelerado no celular (relatos 19 e 21) e o ReplayGain em todas as faixas. Notas em `docs/arquivo/notas/NOTAS-2.6.2.md`. O
banco continua na versão 19; no PC nada muda.

- **Som:** cada pedaço que o decodificador diz ser float é conferido antes de sair (`8ad583e`).
- **ReplayGain:** age também em float (`9fcf800`), e cada faixa sai com o seu próprio ganho (`d8df981`).

Provas:

- Commit da versão `2a26ae4`; 1.239 testes e a bancada rápida (2.268 casos), sem falhas; CI verde nos 7 jobs. Montada numa
  cópia limpa do repositório.
- PC: zip `d5dc4e0f…a984` (62,8 MiB), `--version` 2.6.2, 0 caminhos locais, bancada fora dos dois programas, assinatura
  confere, abriu num perfil novo e por cima de um da 2.6.1 (os dois sem músicas).
- Celular: APK `ac684df6…9835` (só arm64), versionCode 20602, certificado `5132e8c5…89e5`; emulador 2.6.1 → 2.6.2 com a
  biblioteca preservada. FLAC 16/44,1 saiu em 16 bits e 24/96 em float, os dois com 100% da duração, 0 amostras inválidas e
  ganho de -6 dB; 1.200 toques aleatórios sem FATAL/ANR (com o APK x86_64 da mesma origem).
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: o celular dos relatos (o decodificador da Samsung foi simulado), DAC USB com bit-perfect, 4G, Android Auto,
  fone Bluetooth e bateria.

## 2.6.1 publicada (26/12)

Conserto da queda na tela do PC no celular e o registro completo e anônimo. Notas em `docs/arquivo/notas/NOTAS-2.6.1.md`. O banco
continua na versão 19.

- **Queda:** o mesmo pedido entrava duas vezes na lista (`249394f`).
- **Registro:** cada ação e operação dos dois apps, sem nomes ([REGISTRO.md](REGISTRO.md)). O receptor não mudou.

Provas:

- Commit da versão `e78aef0`; 1.180 testes e a bancada rápida (2.268 casos), sem falhas; CI verde nos 7 jobs.
- PC: zip `ec7ccca4…ff3e` (62,8 MB), `--version` 2.6.1, 0 caminhos locais, bancada fora dos dois programas, assinatura
  confere, abriu num perfil novo e por cima de um da 2.6.0 (os dois sem músicas).
- Celular: APK `52f79133…d8f9` (só arm64), versionCode 20601, certificado `5132e8c5…89e5`; emulador 2.6.0 → 2.6.1 (sem
  biblioteca) e 1.200 toques aleatórios sem FATAL/ANR (com o APK x86_64 da mesma origem).
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: celular real (4G, Android Auto, fone Bluetooth, bateria) e a causa do som "estourado e acelerado".

## 2.6.0 publicada (25/12)

Letra palavra por palavra e o fim das três reformas. Notas em `docs/arquivo/notas/NOTAS-2.6.0.md`. O banco passou para a versão 19: a
2.5.1 não abre o banco migrado (o app guarda a cópia do anterior em `copias`).

- **Letras:** palavra por palavra quando o LRCLIB tem os tempos (única fonte, por escolha do usuário).
- **Por dentro:** uma regra só para a mesma decisão (I2) e a interface dividida em partes (I3).
- **Conserto:** arrastar sobre os cartões de gênero fazia o cartão tremer, e a bancada travava 60 s ali.

Provas:

- Commit da versão `94de4ed`; 1.158 testes e a bancada rápida (2.268 casos), sem falhas; CI verde nos 7 jobs. **A bancada
  completa não rodou**, por decisão do usuário nesta versão.
- A primeira passada antes do envio falhou no teste do menu da bandeja: o mouse de verdade passava por cima do menu e
  marcava outro item. O teste foi corrigido (`26ae449`); o app não tinha defeito ali.
- PC: zip `7888171e…9ca3` (61,8 MB), `--version` 2.6.0, 0 caminhos locais, bancada fora dos dois programas, assinatura
  confere, abriu num perfil novo e por cima de um da 2.5.1. Banco de 5.005 faixas 16 → 18 (pela 2.5.1) → 19: íntegro, a
  mesma contagem nas 43 tabelas, com cópia.
- Celular: APK `88bc148c…2800` (só arm64), versionCode 20600, certificado `5132e8c5…89e5`; emulador 2.5.1 → 2.6.0 sem
  FATAL/ANR (com o APK x86_64 da mesma origem).
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: celular real (4G, relay para direto, Android Auto), o tempo das palavras de ouvido, o gasto de bateria e a
  fluidez numa janela de verdade depois da divisão da interface.

## 2.5.1 publicada (23/12)

Consertos vindos dos relatos da aba Feedback, mais a reforma das travas. Notas em `docs/arquivo/notas/NOTAS-2.5.1.md`.

- **PC:** o menu do ícone da bandeja derrubava o app (relatos 8, 12, 13 e 14; da 2.0.0 à 2.5.0); busca fechada ou cortada
  pela queda não conta como "o Soulseek parou de responder" (relato 11).
- **Celular:** a qualidade acompanha o caminho da conexão, na próxima faixa ou ao continuar (relato 15); telas, toques e
  pares pela identidade da música, e registro do pedido e do que toca (relato 16, causa não provada).
- **Travas:** um pânico com uma na mão não derruba o resto (`core-model/src/trava.rs`, `tools/dev/travas.py`).

Provas:

- Commit da versão `aef8c4e`; 1.128 testes e a bancada rápida (2.241 casos), sem falhas. Sem a bancada completa (x.y.z).
- CI verde só ao repetir o job do Ubuntu: `lista_lenta_sai_inteira_e_a_conexao_segue_ouvindo` (`slsk-net`) falhou com "early
  eof", como já tinha falhado em `e44019c`. **Causa não achada:** 24 execuções lentas e 126 variando o agendador no
  Windows, e 37 no Linux do Docker (parte com pouca CPU), sem uma falha. O código de envio é equivalente ao da 2.5.0.
- PC: zip `234cd922…98ec` (60,9 MB), `--version` 2.5.1, 0 caminhos locais, bancada fora dos dois programas, assinatura
  confere, abriu num perfil novo e por cima de um da 2.5.0; no pacote final, o menu da bandeja abre e o app segue vivo.
- Celular: APK `a414ad2c…58c2` (53,5 MB, só arm64), versionCode 20501, certificado `5132e8c5…89e5`; emulador 2.5.0 → 2.5.1
  sem FATAL/ANR (com o APK x86_64 da mesma origem).
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: celular real (4G, a troca de relay para direto, Android Auto).

## 2.5.0 publicada (23/12)

Barra em tudo que rola, toque no PC, Configurações › Acessibilidade e notificações do app inteiro no sino. Notas em
`docs/arquivo/notas/NOTAS-2.5.0.md`.

- **PC:** barra de rolagem que não cobre nada; modo toque automático, sempre ou nunca; texto até 200%, alto contraste,
  foco visível; nomes e papéis para o leitor de tela; central de notificações por dia, com filtro e Desfazer (migração 0018).
- **Consertos:** "Mais tocadas" do artista trocava as empatadas de lugar a cada quadro (a ordem vinha de uma tabela sem
  ordem); lista grande do Soulseek não é mais cortada em 60 s; quem goteja ou não lê perde a conexão.
- **Celular:** só acompanha a versão.

Provas:

- Commit da versão `7f66e4a`, CI verde na primeira vez; 1.108 testes e a bancada rápida (2.241 casos), sem falhas.
- Por decisão do usuário, a bancada completa não rodou: no lugar, 784 casos do que mudou em 7 cenários, sem falhas. Isso
  foi antes dos últimos consertos (nome em três botões), que passaram em 192 casos de 6 cenários e na rápida.
- A checagem reprovou duas vezes antes de passar: o fluxo `sino` não esperava a revisão da coleção na abertura (era do
  teste; 40 de 40 depois), e o botão de tocar da capa cheia não tinha nome (era do app; a tela agora está em `CAPTURAS`).
- PC: zip `fec65d86…b2fd` (60,9 MB), `--version` 2.5.0, 0 caminhos locais, bancada fora dos dois programas, assinatura
  confere, abriu num perfil novo (105 MB) e por cima de um da 2.4.0, com a cópia `biblioteca-v17-….db`.
- Voltar para a 2.4.0: ela recusa o banco 18; com a cópia no lugar, abre.
- Celular: APK `d875c837…f9cc` (53,5 MB, só arm64), versionCode 20500, certificado `5132e8c5…89e5`; emulador 2.3.0 → 2.5.0
  sem FATAL/ANR (com o APK x86_64 da mesma origem). A partir da 2.4.0 não foi testado.
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: tela de toque, teclado na tela e leitor de tela reais; o sino com Esteira, Soulseek e celular reais; celular
  real.

## 2.4.0 publicada (23/12)

A passada de dívida técnica inteira, mais o trecho curto em Repetidas e no Verificador e os plugins no diagnóstico.
Notas em `docs/arquivo/notas/NOTAS-2.4.0.md`.

- **PC:** tutorial em três passos (sua música, tocar, celular); abas novas com ação na hora, em massa e com Desfazer
  (Repetidas, Plugins, Verificador, Spotify/YouTube, Aparelhos, Feedback); verificações da biblioteca mais rápidas;
  Verificador numa tela só (coleção e arquivos soltos); saídas extras com "Converter o que falta".
- **Celular:** parear pede confirmação, e trocar de PC pede um segundo sim; pedido vindo do Tasker só com permissão;
  a conexão com o PC dorme com o app fora da tela; tutorial em dois passos; o APK de lançamento passa a ser só arm64.
- **Segurança e robustez:** credenciais cifradas para a conta do Windows no app instalado; atualizador que exige
  assinatura e só aceita versão mais nova; plugins com ambiente e recursos limitados e sem acesso à rede local;
  tetos no sync e no Soulseek; arquivo estragado ou texto acentuado não derruba o app; gravação concorrente no banco
  sem "database is locked" (migração 0017).
- **Tela e desempenho:** coleção grande com menos memória e quadros mais curtos; janela estreita em Faixas e Playlists.
- **Receptor de relatos:** limites novos no código e no ar desde 23/12/2026.

Provas:

- Commit da versão `4bebf63`, CI verde na segunda vez (na primeira, `rajada_de_verdade_avisa_uma_vez` pegou uma pausa da
  máquina do GitHub; o teste agora mede a pausa); todos os testes de código (1.143) e a bancada rápida (1.771 casos).
- Bancada completa: 36.776 casos em 32 cenários, 1 falha (tolerância curta do fluxo `trecho_verificador` no cenário de 2
  núcleos lentos, corrigida e repetida com sucesso) e 28 tipos de problema de tela (eram 73), 15 deles novos.
- PC: zip `729d4bc4…da94` (60,6 MB), `--version` 2.4.0, 0 caminhos locais, bancada fora dos dois programas, assinatura
  confere, abriu num perfil novo (102 MB). Senhas falsas cifradas e devolvidas a texto pelo programa do pacote.
- Voltar para a 2.3.0: ela recusa o banco 17; com a cópia `copias/biblioteca-v16-….db` no lugar, abre.
- Celular: APK `752f5d18…3f82` (53,1 MB, só arm64), versionCode 20400, certificado `5132e8c5…89e5`; emulador 2.3.0 → 2.4.0
  sem FATAL/ANR (com o APK x86_64 da mesma origem).
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não provado: celular real, o som do trecho numa placa de verdade (só saída simulada), plugins e Soulseek reais.

## 2.3.0 publicada (22/12)

Verificações da biblioteca só com plugins (versões, dados, letras), playlists do YouTube, link de playlist na aba
Plugins, diálogos que não se perdem com um arrasto, `serde_json` corrigido e checagem de dependências no CI. Notas em
`docs/arquivo/notas/NOTAS-2.3.0.md`.

- Commit da versão `aa323e1`, CI verde; `antes-de-enviar` verde (388 s).
- PC: zip `31a8a8bc…f430` (59,7 MB), `--version` 2.3.0, 0 caminhos locais, bancada fora do pacote, assinatura de
  atualização confere, abriu num perfil novo (102 MB).
- Celular: APK `09a955ef…b277`, versionCode 20300, certificado `5132e8c5…89e5`; emulador 2.2.0 → 2.3.0 sem FATAL/ANR.
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.
- Não usado com dados reais: importar do YouTube pelo app e as verificações com plugins de verdade.

## 2.2.0 publicada (22/12)

Celular reconecta sozinho (fim do laço de refazer o ponto, chave nunca trocada por cima, aviso de versão e de bateria),
revisão de tela do PC (225 → 8 problemas no mínimo com texto longo), substitutas em playlists, letras em massa, Mais
tocadas do artista, álbum e artista clicáveis, link de álbum na Esteira, Soulseek sem conta, compatibilidade `.fext`
do navegador (`home_env`/`home_layout`), bancada de testes e testes só no loopback. Notas em `docs/arquivo/notas/NOTAS-2.2.0.md`.

- Commit da versão `eb82ebf`, CI verde; `antes-de-enviar` verde (543 s).
- PC: zip `c7e7a1ed…f756` (59,1 MB), `--version` 2.2.0, 0 caminhos locais, bancada fora do pacote, assinatura de
  atualização confere, abriu num perfil novo (95 MB).
- Celular: APK `37d0923f…f551`, versionCode 20200, certificado `5132e8c5…89e5`; emulador 2.1.1 → 2.2.0 sem FATAL/ANR.
- Rascunho com somas iguais; publicada como latest; downloads do latest iguais aos arquivos locais.

## 2.1.1 publicada (21/12)

Notas em `docs/arquivo/notas/NOTAS-2.1.1.md`: navegador dos plugins sem `browser.json` (ficha gerada pelo conteúdo, programa trocável) e
limite próprio (8192 arquivos, 4 GB); teste de privadas do Soulseek sem corrida. Antes do envio: o pacote de navegador do
usuário (pasta e zip montado dela) instalou num perfil de teste, programa principal certo entre 7, versão lida, sem args;
956 testes e clippy limpos. Zip `cba4a8fc…ec4a` (assinado, `--version` 2.1.1, sem caminhos locais, abre num perfil novo),
apk `versionCode` 20101, certificado `5132e8c5…89e5`; emulador 2.1.0 → 2.1.1 sem falhas. CI verde no `9b06542`.
Downloads de `latest` iguais aos locais.

## 2.1.0 publicada (21/12)

Notas em `docs/arquivo/notas/NOTAS-2.1.0.md`: capas que faltam e foto do artista (Trocar capa/foto, também no celular), navegador dos
plugins entregue pelo app (contrato em `docs/NAVEGADOR-DOS-PLUGINS.md`) e lista de bloqueio, paridade com o formato `.fext`,
avisos da Esteira. Textos novos só em PT e EN. Zip `f818f3b6…6215` (assinado, `--version` 2.1.0, sem caminhos locais,
abre num perfil novo), apk `versionCode` 20100, certificado `5132e8c5…89e5`; no emulador a 2.0.1 oficial atualizou para a
2.1.0 e abriu sem falhas. CI verde no `8ea6fc0`. Downloads de `latest` iguais aos locais. Não provado: celular real e 4G,
o navegador dos plugins com um navegador de verdade, downloads reais.

## 2.0.1 publicada (21/12)

Notas em `docs/arquivo/notas/NOTAS-2.0.1.md`: correções no PC vindas do uso (plugins, letras, abas, Esteira). Zip `0042c4ba…17da` (assinado,
`--version` 2.0.1, sem caminhos locais, abre num perfil novo), apk `cd5be2fb…32ff`, certificado `5132e8c5…89e5`, versionCode
20001. CI verde no `09d6fc2`; depois dele só entrou a instalação de vários plugins, com os testes locais. `latest` = v2.0.1.
Não visto na tela: os botões Rever/Cancelar todos e a pergunta de vários plugins.

## 2.0.0 publicada (21/12)

Notas em `docs/arquivo/notas/NOTAS-2.0.0.md`. CI verde (ubuntu, windows, android) no commit `d26815f`. Zip `96f8b669…1d86` (assinado,
`--version` 2.0.0, sem caminhos locais, abre num perfil novo), apk `9b66c6ff…125b`, certificado `5132e8c5…89e5`,
versionCode 20000; no emulador, atualizou da 1.1.1 e abriu. `latest` = v2.0.0. As frases novas do tutorial estão só em
português e inglês. Falta provar: celular de verdade, 4G e a rede real do Soulseek.

## 1.1.1 publicada (20/12)

Notas em `docs/arquivo/notas/NOTAS-1.1.1.md`. CI verde (ubuntu, windows, android) no commit `42fcb08`. Downloads reconferidos: zip
`bf06e45a…f178` (assinatura confere, `--version` 1.1.1, sem caminhos locais, abre num perfil novo), apk `10761703…7d02`,
certificado `5132e8c5…89e5`, versionCode 10101; `latest` = v1.1.1. README e guia de `audiophile-releases` atualizados.
Falta provar: rede real do Soulseek, celular de verdade, arrasto do miniplayer com o mouse.

### O que entrou na 1.1.1 (detalhes)

Retorno do usuário de 20/12/2026 sobre a 1.1.0 (correções para a 1.1.1, notas em `docs/arquivo/notas/NOTAS-1.1.1.md`):

1. **Buscas automáticas fora da aba Buscar.** As buscas da esteira usavam o mesmo pedido do cliente Soulseek que as
   da tela, e a tela abria uma aba para todo `BuscaIniciada` (e gravava no histórico). Agora o pedido leva `auto`; a
   tela ignora essas e o histórico não as grava. Uma vez por perfil, o histórico perde as consultas que a esteira já fez.
2. **"Sincronização" lenta = Trazer do Spotify.** O perfil deste PC nunca usou a importação (0 itens; nenhum pedido novo
   desde 16/12; compartilha 869 arquivos) e a captura diz "Nada compartilhado ainda": era o perfil novo de outra
   pessoa, baixando uma lista do Spotify. Causas: a esteira fazia no máximo 60 buscas por hora (1 a cada 5 s, 4
   juntas); o Spotify só abria pedido novo com menos de 6 andando, contando os que baixavam; e cada faixa era uma
   busca. Agora: até 6 buscando e 40 andando, faixas do mesmo álbum numa busca de álbum com `faltam`, e "não
   achado" só volta sozinho depois de 7 dias (até 3 vezes).
   **Depois (mesmo dia): conta de um amigo parou de achar qualquer coisa** ("linkin park" com 0 resultados, logo depois
   de ~55 buscas automáticas em rajada). Decisão do usuário: as automáticas nunca podem disparar o bloqueio. Agora
   elas só saem pela wishlist do servidor (`WishlistSearch`, código 103), uma por intervalo que o servidor manda
   (`WishlistInterval`, código 104: "quase sempre 12 minutos, 2 para privilegiados" segundo o SLSKPROTOCOL do
   Nicotine+, que faz uma por intervalo em `_do_next_wishlist_search`), dividindo a vez com a wishlist da pessoa
   (`slsk_client::vez`). Pedidos feitos pela pessoa (origem `app`/`celular`, primeira busca) saem como busca comum em
   `LimitesBusca::PESSOA` (1 a cada 10 s, 3 juntas, 20/h); o resto espera a vez, álbum antes de faixa e nova tentativa
   por último. Cada automática junta respostas por 40 s. Se duas buscas da pessoa seguidas voltam vazias depois de
   outras terem achado, o cliente pausa as automáticas (`Evento::BuscasPararam`) até uma voltar a achar; a busca
   vazia e o diagnóstico da rede dizem a causa, e o diagnóstico refaz a busca de teste se ela tem mais de 5 min.
   Medida (`cargo test -p engine ritmo -- --nocapture`, 500 faixas falsas, 3 em 10 sem resultado, 8 min por
   download): 1.1.0, 500 buscas comuns em 8,7 h (em rajada); agora 180 buscas pela wishlist em 36 h. 500 álbuns
   inteiros = 500 buscas ≈ 100 h (uns 4 dias). Hipóteses conferidas no código: a busca de teste já exigia um
   resultado real que confere com "love" (não "qualquer sinal"); porta fechada recebe resultados pela conexão
   indireta (teste novo `quem_esta_com_a_porta_fechada_recebe_resultados_pela_conexao_indireta`); o Nicotine+ não
   olha se quem busca compartilha. Falta o log da conta do amigo para confirmar o bloqueio.
3. **Tutorial sem beco para quem chega sem nada.** Percorrido num perfil vazio (`--portatil`, capturas por
   `PrintWindow`, demos novas `--abrir guia_vazio` e `guia_vazio_celular`). Travas achadas: pasta vazia ficava em
   "atenção" para sempre; Baixar não tinha sugestão nem saída; Celular sem celular não terminava; no celular, Receber
   esperava música que o PC não tinha; o Início vazio oferecia "Tocar tudo no aleatório" e repetia "Sua coleção".
   Agora: pasta lida (mesmo vazia) conta como compartilhada; Baixar tem "Buscar a sugestão" (The Slip, do Nine Inch
   Nails, liberado de graça pela banda) e "Não preciso agora"; Celular tem "Não uso celular"; pular só vale quando a
   pessoa diz (`Marcas::baixar_pulado`/`celular_pulado`); no celular, "Fica para depois" em Receber; Início vazio
   mostra "Como começar". A tela de estatísticas vazia não foi vista (o `--abrir` não abre essa tela).
4. **Uma pasta da coleção.** Antes eram cinco pastas independentes: `biblioteca.pastas` (lida), `esteira.colecao`
   (onde a esteira guarda), `esteira.recebidos`/`soulseek.transferencias.pasta_downloads` (downloads, por padrão
   `~/Music/Soulseek/downloads`, à vista), `esteira.prontos` (cópias para o celular) e
   `soulseek.transferencias.compartilhadas`. Agora `biblioteca.colecao` é a pasta e `engine::colecao::derivar` põe o
   resto: biblioteca = ela, esteira = ela, compartilhada = ela; incompletos e baixados em `<dados>/soulseek`, prontos
   em `<dados>/celular` (os prontos de quem já tinha ficam onde estavam). Só configuração, sem migração de banco
   (segue v12). Ao atualizar nada muda: Configurações › Coleção mostra a prévia ("Juntar", "Agora não"); juntar
   guarda `antes_de_juntar` e "Desfazer" volta igual. Boas-vindas e tutorial pedem uma pasta só; escolher a pasta na
   tela da Esteira, para quem tem pastas separadas, continua como na 1.1.0. O celular não mostra pastas do PC.
   Conferido na tela (perfil com pastas separadas: prévia; depois de juntar: uma linha + desfazer); as boas-vindas
   novas não foram vistas na tela (precisam de clique).
5. **Tutorial do PC testado de ponta a ponta.** App de verdade em perfis descartáveis, com o servidor falso do exemplo
   `palco` (`cargo run -p slsk-client --example palco`). Casos, achados, correções e o que falta provar em
   `docs/arquivo/testes/TUTORIAL-TESTE.md`. A Esteira também não recria mais vazia a pasta da coleção que sumiu.
6. **O Soulseek compartilha só música e o que acompanha o disco** (decisão do usuário, 20/12). Antes saía qualquer
   arquivo da pasta. As extensões moram num lugar só, `core_model::arquivos`, e valem para a biblioteca, a importação e
   o compartilhamento (`ACOMPANHANTES`: jpg, jpeg, png, webp, cue, log, lrc, m3u, m3u8, txt, nfo, pdf, accurip, md5,
   sfv, ffp; o `.nfo` passou a vir também na importação). Regra, em `slsk_client::compartilhar::escanear`:
   - áudio que o app reconhece sai sempre;
   - acompanhante só sai numa pasta de disco: com música direto nela, com `CD1`/`Disc 2`... com música dentro, ou nas
     pastas `Scans`, `Artwork`, `Encarte`, `Lyrics`... de um disco;
   - a pasta escolhida nunca é um disco: música solta na raiz sai, o resto da raiz não. Quem compartilhar direto a
     pasta de um álbum só manda as músicas;
   - ocultos, de sistema, temporários, parciais, downloads pela metade e pastas de trabalho da esteira não saem;
   - pasta sem nada a compartilhar não mostra nem o nome.
   Busca, navegação, conteúdo de pasta e pedido de envio leem só esse índice, refeito em memória a cada abertura; em
   disco há só o cache dos atributos de áudio, então não existe índice antigo para migrar. Os filtros "Não
   compartilhar" da pessoa tiram mais, nunca põem de volta.

## 1.1.0 publicada (20/12)

Spotify, escolha do celular e tutorial (abaixo), estatísticas no PC, bandeja e miniplayer. Notas em
`docs/arquivo/notas/NOTAS-1.1.0.md`. CI verde (ubuntu, windows, android) no código dos pacotes. Downloads reconferidos: zip
`ce6cddc0…420b` (assinatura confere, `--version` 1.1.0, sem caminhos locais), apk `838df48a…792d`, certificado
`5132e8c5…89e5`, versionCode 10100 (daqui em diante: maior×10000 + menor×100 + correção); `latest` = v1.1.0. O README e
o guia de `audiophile-releases` foram atualizados junto. Não testada num celular de verdade.

- **`audiophile --help` migrava o banco do usuário.** Qualquer opção desconhecida abria o motor no perfil real. Em 19/12
  isso, rodado durante o desenvolvimento, levou um banco de verdade à versão 12, que a 1.0.10 instalada não abre.
  Corrigido: ajuda e opções desconhecidas não abrem o motor. Em teste, `audiophile.exe` usa `--dados PASTA` e `audiophile-desktop.exe` usa `--portatil PASTA`; o app de janela
  ignora `--dados`.
- **Fechar vai para a área de notificação (20/12).** Um segundo tratador de fechar no `main.rs` anulava o da bandeja. E só há
  uma cópia por perfil, também depois de instalar e com a primeira ainda abrindo. Conferido no `.exe` do pacote.
- **Estatísticas no PC (20/12).** Tela nova ao lado de Você; a conta foi para `core-store::estatisticas` e o celular usa a mesma. O que toca no celular fica de fora: só chegam contagens sem data.
- **Miniplayer (20/12).** No formato capa, apertar um botão começava o arrasto da janela e o clique se perdia. Nome,
  controles, linha do tempo e opções foram para uma segunda janela que desliza para o lado com espaço, sem cobrir a
  capa. Provado com mouse real num monitor a 175%; dois monitores só em teste de unidade.
- **Voltar da 1.1.0 para a 1.0.x não funciona** com o mesmo banco (versão 12; a 1.0.10 vai até a 10).

**19/12:** "Trazer do Spotify" no PC, a primeira parte da 1.1 (`docs/AFAZERES.md`, item 3).
Testado com .zips montados à mão (leitura, associação, reimportação, fila com limite, histórico) e na janela, em claro e
escuro, com um perfil de teste. Para a prova real: abrir a tela, exportar no Exportify e conferir a prévia.

**19/12: o tutorial**, a última parte de código da 1.1 (`docs/AFAZERES.md`, item 4). Cinco passos no PC,
cada um feito na tela de verdade e marcado pelo que o app vê; versão curta no celular; ajudas curtas no lugar da dúvida.
A rede do Soulseek foi simulada: falta ver os passos 2 a 5 com uma conta nova e um celular de verdade.

### O que entrou na 1.1.0 (detalhes)

**O celular escolhe o que recebe do PC (19/12).** Em "Você" → PC → "O que recebo do PC". As opções se somam: Tudo,
músicas mais tocadas, álbuns mais tocados, curtidas, o que eu pedi daqui, playlists, artistas, álbuns e músicas uma a
uma, com limite de espaço. O diálogo "Mudar" do PC edita a mesma escolha.

- **Onde mora.** Uma escolha por aparelho, no banco do PC (`aparelhos.selecao`, `sync::selecao::Selecao`). O celular
  guarda só a última que viu e o rascunho. JSON antigo continua valendo: campo novo ausente = desligado.
- **Nada mudou de sentido.** `mais_tocadas` continua sendo N **álbuns** e `playlists` continua sendo os álbuns
  inteiros. As novidades têm campo próprio: `mais_musicas` (N **músicas**), `playlists_musicas`, `musicas`, `curtidas`
  e `pedidos`.
- **Prioridade com limite:** músicas uma a uma → o resto escolhido à mão → mais tocadas → Tudo. Com Tudo ligado e sem
  limite, o resto não muda nada, e a tela diz isso.
- **Álbum parcial.** Vão os áudios escolhidos, a letra e a capa, sem o `.m3u` do álbum. O celular não o conta como
  álbum completo (`chave` vazia, `chave_parcial`).
- **Só a pasta Prontos.** O que ainda não foi convertido não aparece para escolher; a tela diz quantas músicas são.
- **Prévia antes de aplicar:** quantas ficam, quanto baixa e quais saem. A lista do que sai volta ao PC junto com a
  escolha; se ela mudou nesse meio-tempo, nada é aplicado e a conta aparece de novo. Enquanto a folha está aberta, o
  recebimento espera. `MAX_REMOVER` (200) continua valendo: passar dele só com a confirmação daquela escolha
  (`Remocao::DaEscolha`). Escolha que não leva nada não apaga nada, e arquivo que não veio do PC não é tocado.
- **Os dois lados mudaram.** Quem grava manda a escolha de onde partiu (`base`). Se não é mais a do PC, as duas são
  juntadas em três vias e a pessoa confere de novo.
- **No meio de um recebimento**, a rodada para em até 250 ms, guarda o que chegou e recomeça com a lista nova.
- **Sem o PC**, a tela mostra a última escolha conhecida e guarda o rascunho, que só vale depois de conferido com o PC.
  **PC antigo:** aviso para atualizar, e continua chegando o que está escolhido lá.
- **Catálogo.** O PC manda a lista em páginas, com versão; o celular guarda e só pede de novo quando ela muda. As capas
  vêm em lotes de 48 e não são pedidas pelo relay.
- **Testado** com perfil de teste e emulador (Android 15, APK de lançamento) e uma biblioteca fictícia de 5.200
  músicas: listas e busca, prévia, 4.991 saídas confirmadas com 441 arquivos de outras pastas intactos, troca no meio
  (sem arquivo parcial sobrando), conflito, sem o PC, PC 1.0.9, claro, escuro e fonte grande. Falta um celular de
  verdade e a rede pelo relay.
- **Continua como era:** todas as playlists da pasta Prontos vão para o celular, então uma que não tenha música
  escolhida aparece com 0 faixas.
- **Tema claro do celular:** pílulas, interruptores desligados e trilhos de progresso eram brancos sobre o cartão
  branco; agora usam `Cores.peca`.

**Feedback no PC:** o destaque de "O que é?" e "Onde aconteceu?" acompanha a opção escolhida na hora.

**Testes de reconexão do canal no Linux (19/12): porta errada, não reconexão.** `ponto_refeito_…` falhava em 8 de 12 e
`celular_guarda_o_pc_…` em 7 de 16 no Docker. O iroh abre um soquete IPv4 e outro IPv6, cada um com a sua porta, e
`Servidor::endereco()` escrevia as duas como `127.0.0.1`. Os testes usam a menor: quando era a do IPv6, discavam uma
porta em que o PC não atende em IPv4.

- **Prova.** Com o `tracing` do iroh dos dois lados, na falha o PC não recebeu pacote nenhum depois da troca de
  endereço. Com o prazo de 30 s também falhou (1 de 2), pelo mesmo motivo: não era prazo curto, ponto refeito nem
  estado velho do mesmo aparelho.
- **Correção.** A porta do IPv6 sai como `::1`, e o `eu` procura a porta do IPv4 pelo tipo do soquete, não pela ordem.
  Depois: 0 falhas em 40 do teste e 0 em 20 do arquivo `canal`, no mesmo Docker. Teste novo: `endereco_local_do_pc_atende`.
- **Quem usa o app não era atingido por isto.** O celular recebe os endereços pelo `eu`, sem os de `127.0.0.1`, e o
  iroh 1.6 lista o soquete IPv4 primeiro.
- **Não explica os 481 "authentication failed" da 1.0.10.** Lá os pacotes chegavam ao PC e não abriam; aqui não
  chegava nenhum. A causa daquele caso continua não provada.

## 1.0.10 publicada (19/12)

Notas em `docs/arquivo/notas/NOTAS-1.0.10.md`. CI verde (ubuntu, windows, android). Downloads reconferidos: zip `0980b9f0…3520`
(assinatura confere, `--version` 1.0.10, sem caminhos locais), apk `f63138fc…f64a`, certificado `5132e8c5…89e5`,
versionCode 110; `latest` = v1.0.10. Não testada num celular de verdade.

- **Celular sem conexão desde 14/12: causa não provada.** O log do PC tem 481 "authentication failed" (17 e 18/12): o
  primeiro pacote QUIC não abre, antes de saber quem chama. Pode nem ser o celular. Sondas contra o app em uso
  conectaram sempre (direto, só relay, com endereços velhos), e um cliente de vida longa reconectou a um PC
  reiniciado em outra porta. O que entrou: o PC registra a origem dessas tentativas ("tentativa de conexão ilegível
  de …"), e o celular refaz o ponto iroh a cada 3 falhas seguidas (`Cliente::refazer_ponto`).
- **Playlists.** Migração 0010: um gatilho guarda os dados da faixa de playlist que sai (`faixas_saidas`), e o fim da
  varredura religa à cópia com mesmo título, artista principal e duração a até 3 s. As mortas de antes só têm o nome
  do arquivo: a caixa das substitutas (2.2.0) sugere e a pessoa confirma; com mais de uma versão, vem desmarcada.
- **Janela ("RefCell already borrowed").** `ShowWindow`/`SetWindowPos` chamados com o GPUI emprestado reentravam no
  procedimento da janela. Agora saem de uma linha própria (`sistema::na_janela`). Minimizar e abrir de novo 5 vezes:
  16 erros no log da 1.0.9, nenhum na nova.
- **Diagnóstico** sem a pasta pessoal nem o nome da conta do computador.
- **Soulseek:** ver o item 1 de `docs/AFAZERES.md`.
- **Feedback e trilha (PC).** `engine::trilha` guarda as últimas 2.000 linhas e grava `logs/trilha.txt` a cada 3 s;
  um pânico ou exceção nativa vira `logs/queda.txt`, com a primeira falha preservada. `engine::anonimo` troca nomes,
  caminhos, IPs e músicas por códigos, e `conferir` barra o envio se sobrar algo. `engine::relato` monta, enfileira e
  envia. Receptor em `tools/receptor-feedback` (6 testes; no ar desde 18/12 em `audiophile-feedback.audiophiliac.workers.dev`). Testado de ponta a ponta no computador: queda
  simulada → próxima abertura → envio automático → issue no GitHub de mentira. `RECEPTOR` aponta para o
  Worker; para publicar de novo, `tools/receptor-feedback/publicar.ps1`.
- **Feedback no celular e uma chave só (19/12).** Trilha, limpeza e fila saíram do motor para a crate `feedback`, usada
  pelo PC e pelo `mobile-ffi`. `config.feedback.dados_anonimos` (PC) e `dados_anonimos` (celular) são a única chave;
  desligada, vai só o que a pessoa escreveu. O celular manda direto ao receptor, porque muitas vezes é a ligação com
  o PC que falha. Testado no emulador (Android 15, APK de lançamento) com o receptor real: relato, queda com a chave
  ligada e desligada, prévia. Falta um celular de verdade e um travamento (ANR).
- **DNS do celular.** O iroh no Android precisa de `install_android_jni_context`; sem ele, caía em `1.1.1.1`/`8.8.8.8`
  e não lia as placas de rede (a trilha mostrou o pânico na primeira abertura). Registrado em `Contexto.registrar`,
  antes de qualquer rede. É uma causa possível, não provada, das falhas de ligação celular ↔ PC.
- **Novidades** saiu do celular.

## 1.0.9 publicada (14/12)

Conexão direta pelos endereços que o PC manda no `eu`, playlists do PC no celular, pedido do celular pelo relay,
botões da janela com muitas abas, ícone novo na barra de status e nas notificações. Notas em `docs/arquivo/notas/NOTAS-1.0.9.md`.
CI verde (ubuntu, windows, android). Downloads reconferidos: zip `db39cab6…9866` (assinatura confere, `--version`
1.0.9, sem caminhos locais), apk `46ee238c…5336`, certificado `5132e8c5…89e5`, versionCode 109; `latest` = v1.0.9.
A troca relay → direto ainda não foi vista num celular de verdade: o log do PC agora mostra os caminhos de cada
conexão.

### O que entrou na 1.0.9 (detalhes)

- **Playlists do PC chegavam vazias no celular.** O PC manda `Playlists/*.m3u8`, mas só o Auxio lia esses arquivos; o app
  do celular não (as do backup do Auxio vieram com 0 faixas). Agora o núcleo do celular (`importar_playlists_do_pc`)
  lê os m3u8 depois de cada varredura e de cada sincronia: cria ou enche a playlist de mesmo nome (sem o sufixo
  " (Audiophile)"), cresce quando chegam mais faixas e não sobrescreve uma que você editou no celular.
- **Botões da janela sumiam com muitas abas.** O `TitleBar` do gpui-component não encolhe abaixo do conteúdo; a barra
  de cima agora fica numa camada absoluta, as abas abertas encolhem até o ícone e o X, e minimizar, maximizar e
  fechar ficam sempre. Conferido no app de teste.
- **Pedido parado em "Enviando ao celular".** Fora do caminho direto (outro roteador da casa, 4G), a rodada automática
  esperava o direto sem dizer nada. Agora um pedido feito pelo celular vai mesmo pelo relay (é um álbum), e a linha
  diz "Esperando a rede do PC" quando a rodada foi adiada.
- **Celular no relay mesmo na mesma rede (14/12, roteadores em modo AP).** O PC pinga o celular (pela rede de casa), o
  firewall libera o app, mas desde a reabertura das 12:20 nenhuma conexão foi direta. A descoberta do iroh publica
  só o relay; os endereços diretos eram trocados pelo próprio relay, que estava limitando o PC ("rate-limiting this
  endpoint"). Agora o PC manda os endereços diretos no `eu`, o celular guarda no `pc.json` e, se a conexão está no
  relay, abre outra discando direto (no máximo uma tentativa por minuto). O PC também registra no log os caminhos de
  cada conexão, ao conectar e 20 s depois. Sem isso, "O PC está montando a lista…" levava minutos (o manifesto
  inteiro pelo relay).
- **Ícone antigo.** A barra de status do celular (notificações do player e da sincronia) usava a onda sonora; agora
  é o "a" do Monograma. As notificações do Windows usavam o disco violeta antigo, gravado uma vez em
  `nucleo/audiophile.png`; agora `audiophile-monograma.png`, tirado do ícone do .exe.

## O caminho até a 1.0 e as versões 1.0.x

Escrito em 12/12/2026. A R9 está aceita: o kit de imagens e texto do uso real (`R9_RETORNO.md`, 25 pontos, todos
feitos) fez o papel do vídeo do `ACEITE.md`. O resto do questionário foi aceito ("todo o restante aceito").

Quem faz cada passo: **eu** (Claude), **você** (o usuário) ou **juntos**. Os passos seguem a ordem; cada um só
começa quando o anterior está verde.

| # | Passo | Quem | Pronto quando |
| --- | --- | --- | --- |
| L1 | **Versão 1.0.0**: workspace `1.0.0`, celular `versionName 1.0.0` / `versionCode 100`, notas da versão (`docs/arquivo/notas/NOTAS-1.0.md`, em português e inglês) | eu | versões batem nos dois apps; o app mostra 1.0.0 em Sobre |
| L2 | **Chave de assinatura do celular**: hoje o release usa a chave de depuração (`build.gradle.kts`), que não serve para distribuir. Criar a chave própria do app (`app.audiophile`), fora do repositório; a senha fica num arquivo local que nunca vai para log, relatório ou commit; você guarda uma cópia (sem ela não há atualização do app no celular) | eu cria, você guarda | APK release assinado com a chave nova; `apksigner verify` ok |
| L3 | **Build do celular**: abrir o Docker Desktop (os contêineres do Immich sobem junto), recompilar o núcleo e o APK release (`tools/android/docker.sh`, depois `release`); está sem compilar desde a R8.10 e ganhou o ícone novo | eu | APK gerado; emulador: abre, toca, pareia com o PC de rascunho, sincroniza; macaco de 5 000 eventos sem queda |
| L4 | **Pacote do PC**: `tools/release/empacotar.ps1` → `dist/Audiophile-1.0.0-windows-x64.zip` + `.sha256`; conferir que o zip abre e roda num perfil de rascunho | eu | zip e SHA-256 conferidos |
| L5 | **Verificação final**: `cargo test --workspace --release`, clippy `-D warnings`, `tools/paridade.py --conferir`, orçamentos de CPU (R9.4) | eu | tudo verde, números anotados no `R9.md` |
| L6 | **Publicar** a `v1.0.0` em `Alamuto/audiophile-releases` (público): o zip do PC, o `.sha256`, o APK e as notas. Nada de código-fonte | eu | release visível; o app de rascunho acha a 1.0.0 em "Procurar atualizações" e confere o SHA-256 |
| L7 | **Instalar no seu PC**: abrir o zip, Configurações › Sistema › "Instalar neste PC". Isso conserta o "Iniciar com o Windows", que hoje aponta para a pasta de build | você | o app abre do Menu Iniciar; aparece em "Aplicativos instalados" |
| L8 | **Migração real**: com o app fechado, `audiophile migrar simular` (0 falhas) e `audiophile migrar aplicar`; anotar o ponto de volta. Desfazer: `audiophile migrar desfazer` | você (eu acompanho) | relatório sem falhas; biblioteca, playlists, uso e Soulseek no app novo |
| L9 | **Celular**: instalar o APK, parear (QR) e sincronizar; testar fora de casa (4G) e no carro (Android Auto) | você | pedido, sincronia e carro funcionando no celular real |
| L10 | **Troca**: depois de alguns dias usando só o app novo, `migrar trocar confirmar` aposenta o Dopamine, o Nicotine+, o Audiophile em Python e o Auxio (com volta) | você | só o app novo em uso; 1.0 lançada |

## Depois da 1.0 (plano de 12/12)

Os problemas que você achar no uso real (L7–L10) viram a 1.0.1. Depois disso vem a R10 (paridade com o SoulSync,
começando pelo Bemo), e então plugins, iOS e streaming (R-D7, R-D8, R-D10).

## Pendências conhecidas que não impedem a 1.0

- Árabe, persa e hebraico ficam escondidos no PC: o GPUI não desenha escrita da direita para a esquerda.
- Parte das traduções está marcada "a revisar".
- "Mandar diagnóstico ao PC", do celular, fica para o começo da R10.
- O atualizador do PC só consulta a API do GitHub (60 consultas/hora por IP sem login): estourado o limite,
  mostra "http status: 403" até zerar. Falta o caminho alternativo que o celular ganhou na 1.0.1 (o
  redirecionamento de `releases/latest` e o `.zip.sha256` ao lado). Adiado pelo usuário em 12/12.

## Andamento

- **L1 ✅ (12/12):** workspace `1.0.0`; celular `1.0.0` (`versionCode 100`); notas em `docs/arquivo/notas/NOTAS-1.0.md`.
- **L2 ✅ (12/12):** chave `audiophile-lancamento.jks` (RSA 4096, 100 anos, CN=Audiophile) em
  `%USERPROFILE%\.audiophile-assinatura\`, com a senha em `assinatura.properties` (gerada, nunca mostrada).
  Criada por `tools/android/criar_chave.sh`; o Docker monta a pasta em `/assinatura` (só leitura) e o
  `build.gradle.kts` assina o release com ela (sem a pasta, cai na de depuração com aviso). **Guarde uma cópia
  da pasta.**
- **L3 ✅ (12/12):** o app não compilava desde a R8.10 (`I18n.kt`: `it` sombreado dentro do `getOrElse`),
  corrigido. APK release assinado com a chave nova (`apksigner`: CN=Audiophile); no emulador abre na
  primeira execução (25 idiomas, 1.0.0) e o monkey de 5 000 eventos passou sem queda. As boas-vindas dos dois
  apps e a barra de título do PC usam o Monograma âmbar com a cor fixa da marca.
- **L4 ✅ (12/12):** `empacotar.ps1` compila em `target\pacote` com `CARGO_ENCODED_RUSTFLAGS`
  (`--remap-path-prefix`; a raiz tem espaço) e `CFLAGS=/d1trimfile` (o `__FILE__` do código C das dependências):
  os caminhos desta máquina não vão para o binário publicado (sobra só o endereço público do repositório de
  versões). Zip de 50,4 MB, SHA-256 `65643560…d73f`; extraído, `audiophile --version` = 1.0.0 e o app abre num
  perfil novo. APK em `dist/Audiophile-1.0.0.apk` (+ `.sha256`), sem o nome de usuário nas bibliotecas.
- **L5 ✅ (12/12):** 658 testes, clippy sem avisos, matriz 616/0 pendentes.
- **Adendo (12/12): acento padrão âmbar.** `design/tokens.toml` `accent.default = "#F2A33A"` (a cor da marca; era
  violeta); a amostra "Âmbar" do PC passa a ser a mesma cor e o celular ganha a opção "Âmbar". Atalhos do ícone e
  botão do widget em âmbar com traço escuro. A cor da capa que toca continua por cima, como antes. O
  `tools/android/gerar.py` tinha se desencontrado do código (faltavam o ícone `languages` e o "Menos movimento"
  em `Tokens.kt`): agora gera os dois. Conferido no emulador e no PC com perfil novo.
- **L6 ✅ (12/12):** v1.0.0 publicada em `Alamuto/audiophile-releases` (zip 1343bb40…4dda, APK 7e97ea7d…1a16, os
  dois `.sha256` e as notas), já com o acento âmbar (os arquivos foram trocados minutos depois de publicar, antes de
  qualquer instalação). O app 1.0.0 extraído procura atualização e responde "em dia". **Próximo: L7–L10, do usuário** (feitos; ver abaixo).
- **Página pública (12/12):** `Alamuto/audiophile-releases` ganhou README em português e inglês (downloads
  diretos da 1.0.0, recursos, instalação rápida, atualizações) e `docs/GUIA.md` + `docs/GUIDE.md` (requisitos,
  SmartScreen, primeiros passos, celular, pareamento, migração, atualizar, conferir o SHA-256, onde ficam os
  dados, desinstalar, o que vai para a internet, problemas comuns). As capturas são de perfis novos, sem a
  coleção real. Os rótulos citados foram conferidos no código e no `en.ftl`.
- **Código aberto (12/12):** `Alamuto/audiophile-rs` ficou público (GPL-3.0, README com estrutura e build). Antes, o
  histórico foi reescrito com `git filter-repo`: o e-mail dos commits virou o `noreply` do GitHub e as capturas de
  tela (que mostravam a coleção real) saíram de todos os commits; o código ficou idêntico. Os hashes de commit
  citados nos documentos de antes deste dia não valem mais. Cópia completa do histórico antigo, só local:
  `projeto audiofilo\backup-audiophile-rs-historico-2026-12-12.git`. As capturas continuam no disco, ignoradas
  pelo `.gitignore`, e este repositório local já commita com o `noreply`.
- **1.0.1 — retorno do celular (12/12, publicada em `audiophile-releases`):**
  - *Duplicatas:* o manifesto leva a `chave` de cada álbum (artista + álbum aproximados, lidos da 1ª faixa sem a
    capa, com cache por hash). O celular manda os álbuns que já tem por conta própria (`albuns_alheios`, fora do
    índice da sincronia) e a recepção pula o álbum do PC quando o aparelho já tem pelo menos as mesmas faixas; a
    cópia repetida que nós mesmos pusemos vai para `.audiophile/versoes/`. A varredura não entra mais em pastas
    ocultas (o `.audiophile/versoes` aparecia como álbum).
  - *Vazamento:* a barra que aparece no topo do álbum/artista/playlist ao rolar era translúcida (a cor da capa
    tem transparência) e o título, o ano e o formato apareciam por baixo; agora é opaca. As outras telas ganharam
    uma faixa opaca atrás da barra de status (o que rolava passava por baixo do relógio).
  - *⋯ do álbum:* "Receber o álbum completo do PC" (op `receber_album`: acha pela chave aproximada, põe na escolha
    do aparelho se ela não é "tudo" e sincroniza; a chave entra em `albunsInteiros` e deixa de ser pulada).
    "Pedir as faixas que faltam" virou "Baixar as faixas que faltam (Soulseek)", para não confundir.
  - *Descobrir:* saiu das abas (ficaram 4) e virou o primeiro botão quadrado dos atalhos do Início; o feed não é
    mais refeito a cada "Amar" (era o que o deixava "bugado").
  - *Estatísticas do PC:* op `historico_pc` (o histórico do PC a partir de `desde`, em lotes de 5 000); na
    sincronização o celular junta ao dele como `aparelho = "pc"`, achando a faixa por título + artista (a que não
    está no celular conta pelo nome). "Recentes" continua só do celular.
  - *Configurações:* a primeira tela é só a lista de 6 grupos (Aparência e idioma, Reprodução, Biblioteca, PC e
    sincronização, Atualizações, Sobre), cada um com um resumo; cada grupo abre na tela dele.
  - *Atualizador do celular:* `Atualizador.kt` lê o último lançamento de `Alamuto/audiophile-releases`, baixa o
    APK, confere o SHA-256 (o `digest` do GitHub ou o `.sha256`) e entrega ao `PackageInstaller` (mesma chave:
    instala por cima). Procura ao abrir, uma vez por dia (desligável); cartão no Início quando há versão nova.
  - Testes novos: 4 de sincronia, importação do histórico (mobile-ffi), `receber_album` + `historico_pc` (engine).
    Conferido no emulador: Início com o botão, Descobrir, biblioteca rolando, álbum rolando, configurações e
    "Procurar agora" (responde "em dia" contra a 1.0.0). **O PC também precisa da 1.0.1** (as ops novas e
    a chave do manifesto são do PC).
  - *Prova do atualizador (depois de publicar):* uma cópia rotulada 1.0.0, com a mesma chave, achou a 1.0.1,
    baixou, conferiu e se instalou por cima. A prova achou dois defeitos, corrigidos antes de trocar o APK da
    release: (1) o cartão do Início saía da tela ao começar o download e levava a corrotina junto (parava em 0%);
    agora o download roda no escopo do app e o cartão mostra o progresso e a falha; (2) a API do GitHub responde
    403 depois de 60 consultas/hora por IP; recusada a API, o app segue o redirecionamento de `releases/latest`
    e lê o `Audiophile-X.apk.sha256` ao lado (nome fixo dos arquivos). O APK da release foi trocado pelo
    corrigido (mesma 1.0.1, mesma chave; conferido instalando por cima da publicada).
  - Arquivos publicados (SHA-256): `Audiophile-1.0.1-windows-x64.zip` `a63116a2…c49899`;
    `Audiophile-1.0.1.apk` `a2c3eb58…69e8ca`.
- **1.0.2 — busca pela grafia (12/12, publicada em `audiophile-releases`):**
  - *Busca pela grafia:* buscando "wave", "Wave" (Jobim, nunca tocada) aparecia só lá embaixo, depois de
    "Waters of March" e "Salt Water" muito tocadas, que só a busca aproximada acha. A tela de Busca do PC e a
    busca do celular ordenavam por "mais tocadas". Agora ordenam pela proximidade da grafia
    (`colecao::proximidade`): igual; começa com; palavras inteiras; começo de palavra; dentro de palavra; só
    no artista ou no álbum; só a aproximada. As mais tocadas desempatam. A busca aproximada continua.
    Custo medido em 30 mil faixas: busca ampla ("a") de ~65 ms para ~95 ms; típica de ~5 ms para ~13 ms.
  - Arquivos publicados (SHA-256): `Audiophile-1.0.2-windows-x64.zip` `3786ba4d…ded78d0`;
    `Audiophile-1.0.2.apk` `f85a2856…0288d1` (mesma chave da 1.0.0/1.0.1). Notas em `docs/arquivo/notas/NOTAS-1.0.2.md`.
- **1.0.3 (12/12, publicada):** `Audiophile-1.0.3-windows-x64.zip` `ab0b4013…7b72dd8`, `Audiophile-1.0.3.apk`
  `5c58bf7f…b5af6d9` (mesma chave). Notas em `docs/arquivo/notas/NOTAS-1.0.3.md`. O que entrou:
  - *Depois da conferência de qualidade, as ações:* em Configurações › Coleção › Qualidade, acabada a
    conferência, aparecem "Versão sem perdas dos FLAC falsos (N)", "Também os suspeitos (N ao todo)", "Copiar a
    lista" e "Mostrar todos" (a lista mostrava só 60). Cada linha ganhou "Pedir à esteira uma versão sem perdas
    de verdade" (vira ✓ e leva à Esteira depois de pedida) e "Buscar no Soulseek e escolher à mão". A esteira
    (`melhorar_com_perdas`, comando `MelhorarComPerdas`) pede o álbum inteiro quando todas as faixas dele estão
    na lista, senão faixa por faixa (`alvos_de_melhoria`). A qualidade atual conta como "com perdas", então
    um FLAC 16/44,1 de verdade já serve. A antiga só vai para `_substituidos` quando a nova chega e passa na
    verificação; a quarentena de FLAC falso segura a nova que também for falsa. Com a esteira ou o Soulseek
    desligados, um arquivo abre a busca do Soulseek e o lote só avisa. 14 frases nos 24 idiomas.
  - Conferido num perfil de rascunho (dois FLAC falsos de um álbum, um avulso, um verdadeiro): acha os três
    falsos e desenha as ações. Os cliques não foram feitos na tela (a janela de teste ficou coberta); o caminho
    do pedido está no teste `flac_falso_pede_versao_sem_perdas_e_troca_so_o_que_esta_ruim`.
  - *Celular: abertura presa na tela preta.* A varredura de toda abertura fria segurava o banco do núcleo até
    acabar, e a coleção (e a tela do PC, que espera por ela) ficava preta o tempo todo. A varredura agora tem
    uma ligação própria com o banco (WAL) e uma trava só dela; a coleção sai em dezenas de ms com a varredura
    rodando (teste `colecao_nao_espera_a_varredura`, que falha no código antigo). Enquanto a coleção não chega,
    um indicador no lugar da tela preta; o log diz quanto a coleção levou.
  - *Celular: "Pedir" ao PC não baixava.* O pedido saía sem `auto`, e o PC buscava e ficava esperando alguém
    escolher, ao contrário do que a tela promete. Agora vai com `auto` (baixa sozinho com candidato de
    confiança alta; sem um, pede a escolha) e com o "Aceita MP3" (campo novo `permitir_perdas` no pedido; um PC
    antigo ignora).
- **1.0.4 (13/12, publicada):** `Audiophile-1.0.4-windows-x64.zip` `e420d8f9…bd628f2`, `Audiophile-1.0.4.apk`
  `07ffd0d7…ec9c3dd` (mesma chave, conferido com `apksigner`). Notas em `docs/arquivo/notas/NOTAS-1.0.4.md`. Entram as duas
  entradas abaixo. Zip sem caminhos desta máquina, abre num perfil de rascunho; a API do GitHub dá a v1.0.4
  como a mais nova. A consulta da 1.0.3 do PC deu 403 (limite de 60/h do IP estourado na hora; ver pendência
  do atualizador do PC acima).
- **1.0.5 (13/12, publicada):** `Audiophile-1.0.5-windows-x64.zip` `b4ad7b08…dd53444d`, `Audiophile-1.0.5.apk`
  `84865420…71acb819` (mesma chave da 1.0.4, conferido com `apksigner`; versionCode 105). Notas em
  `docs/arquivo/notas/NOTAS-1.0.5.md`. Entram a sincronização do celular corrigida, o teste PC↔celular, relay → direto e o
  estresse da ligação (entradas abaixo). `releases/latest` aponta para a v1.0.5.
- **L7–L10 ✅ (dito pelo usuário em 14/12):** usa o app todo dia desde a 1.0.0, fez a migração e aposentou o
  setup antigo (Dopamine, Nicotine+, Audiophile em Python, Auxio). A 1.0 está lançada; o retorno do uso real
  vira as próximas 1.0.x.
- **1.0.8 (14/12, publicada):** `Audiophile-1.0.8-windows-x64.zip` `93821c80…916728da` + `.sha256` + `.sig`,
  `Audiophile-1.0.8.apk` `20cc7add…655cb7fe0` (versionCode 108, mesmo certificado `5132e8c5…89e5`); os dois
  conferidos baixando do GitHub. CI verde (Windows, Linux, Android); o macOS saiu do CI de cada envio
  (`.github/workflows/macos.yml`, só à mão), porque a fila sem máquina reprovava o envio. Notas em
  `docs/arquivo/notas/NOTAS-1.0.8.md`. Cache de compilação: `tools/dev/limpar-target.ps1` (105 → 9 GB).
- **Retorno do uso diário (14/12; publicado na 1.0.8):**
  - *EQ paramétrico de verdade na tela:* o motor já era paramétrico (1.0.6), mas a tela seguia com 10
    deslizadores. Agora é um gráfico: pontos numerados arrastáveis (frequência e ganho), roda do mouse em cima
    de um ponto muda o Q (fora dos pontos a página rola), dois cliques criam um filtro (até 24), botão direito
    tira; embaixo, tipo (pico, graves, agudos), frequência, ganho e Q com −/+. Os 10 de antes viram 10 picos.
  - *Busca:* em "Tudo", as seções seguem a melhor nota de cada uma; nome de artista exato põe Artistas no topo.
  - *Capas fora do quadrado* (capa de DVD) eram esticadas por cima do texto: agora cortadas no quadro.
  - *Capa cheia:* atalhos viraram ícones no topo, a capa cresce quando os controles somem, e as "ilhas" (o
    visualizador e a linha do tempo, pintados por cima de tudo) não vazam mais através dela nem de diálogos.
  - *Barra de título:* as áreas de arrastar/minimizar/maximizar/fechar também são registradas na raiz da
    janela; o GPUI não as copia de uma vista em cache, e com música o visualizador redesenha a janela com a
    casca em cache. No teste o arrasto funcionou antes e depois; fica a correção pela causa provável.
  - *Miniplayer:* o `start_window_move` do GPUI no Windows não fazia nada (consertado no `vendor/`, ver
    `ZOOM.md`); janela opaca com canto arredondado do sistema (sem as bordas fantasmas); o formato capa é
    quadrado de verdade. Travado (o cadeado, que veio do "travar posição" do Dopamine), ele não anda: o cadeado
    acende quando se tenta arrastar.
  - *Ícone:* tocando de uma playlist, o ícone da janela usa a capa dela (mosaico 2×2 com 4 capas). O ícone da
    bandeja passa a ser o do app (era um disco desenhado).
  - *Padrões:* só o comportamento do app vira padrão (ReplayGain por faixa, bandeja ao minimizar e fechar,
    capa no ícone, esconder duplicadas, letras não baixadas). Aparência (cor, texto, visualizador, mini) e
    Soulseek voltaram aos padrões de antes, a pedido.
  - *ListenBrainz:* "o token não vale mais" era um 401 do `submit-listens` porque a conta MetaBrainz não tem
    e-mail confirmado (o `validate-token` diz que o token vale). Agora a mensagem diz isso, as escutas ficam
    guardadas e o envio espera mais entre tentativas.
  - *Last.fm:* desde 01/12/2026 chave nova exige Last.fm Pro; chave antiga segue com scrobble e "tocando
    agora" de graça, mas `track.love` passou a exigir Pro: o "Amei" falho agora só vai ao log, sem aviso.
    O passo a passo da conexão diz isso. Mensagens dos serviços traduzidas (24 idiomas).
- **Segundo retorno (14/12; publicado na 1.0.8):**
  - *CI:* o e-mail de falha do `126fbac` foi o GitHub sem máquina macOS ("job was not acquired"); Windows,
    Linux e Android passaram. O job do macOS agora tem `continue-on-error` (falha de lá não reprova o CI).
  - *Estatísticas:* "Black Country, New Road" virava dois artistas. Separador de pontuação (vírgula, `&`,
    `/`) só divide quando o nome inteiro não é artista de álbum e ao menos uma parte aparece sozinha em outra
    faixa; `feat.`/`with` dividem sempre. No celular, o artista vem da coleção (o histórico guardava os nomes
    juntos por ", ").
  - *Celular sem achar as músicas:* elas iam para a pasta privada do app, que o Android esconde. Com "acesso
    a todos os arquivos" vão para `<pasta escolhida ou Música>/Audiophile`, os arquivos já recebidos são
    levados para lá e o banco (notas, histórico, playlists) acompanha (`Banco::mover_pasta`). Em
    Configurações › Biblioteca, "Música que vem do PC" mostra o destino e pede a permissão.
  - *Pedidos do celular:* os candidatos aparecem a cada 2 s durante a busca (antes, só no fim dos 12 s) e dá
    para escolher antes de acabar; até 100 candidatos. Ordenar candidatos (nota, qualidade, rapidez, mais
    faixas, tamanho) e pedidos (recentes, em andamento, mexidos por último, A–Z).
  - *Esteira modular:* MP3 (ou outro com perdas) não é mais recomprimido para Opus: vai como está, também
    MP3→MP3 em outra qualidade ("Recomprimir o que já tem perdas", desligado). Formato dos prontos (Opus, MP3,
    AAC) com qualidade por formato (Opus 96–256k; MP3 V2/V0/256k/320k; AAC 192–320k). Saídas extras (até 4):
    pasta, formato (MP3, Opus, AAC, FLAC), qualidade e capa (original/600/1000), ligar/desligar; uma saída que
    falha fica no laudo e não segura o pedido.
  - *Selo no ícone:* com a capa no ícone da barra de tarefas, um selo no canto de baixo diz que é o
    Audiophile: "Símbolo" (o ícone do app, o padrão), "Bolinha" (âmbar) ou "Só a capa". Configurações ›
    Sistema; troca na hora.

- **1.0.7 (14/12, publicada):** `Audiophile-1.0.7-windows-x64.zip` `b38cb38e…44f72a1a` + `.sha256` + `.sig`
  (conferida baixando do GitHub), `Audiophile-1.0.7.apk` `18b3ca38…438f16be` (versionCode 107, mesmo certificado
  `5132e8c5…89e5`, núcleo recompilado no build do APK; instalou por cima da 1.0.6 no emulador e abriu sem
  erro). CI verde nos 3 sistemas + Android. Notas em `docs/arquivo/notas/NOTAS-1.0.7.md`. É a primeira atualização que a 1.0.6
  instala exigindo a assinatura.
- **Transferência direta mais rápida (14/12; publicado na 1.0.7):** medido no Linux com `tc netem` (atraso,
  banda e perda feitos pelo próprio sistema), o mesmo conteúdo antes (1.0.6) → depois, `zz_velocidade_direta`:
  6 ms de ida e volta 113 → 219 MB/s em arquivos grandes, 13 → 45 em arquivos de 200 KB; 20 ms 41 → 88 e
  4,7 → 17,6; 0,5 % de perda 10,6 → 111; 200 Mbit com 1 % de perda 2,1 → 18,6; 100 ms 8,7 → 22,7; enlace de
  50 Mbit no limite 5,6 → 5,6 (nada piorou). O que mudou:
  - *4 arquivos ao mesmo tempo* (`ARQUIVOS_JUNTOS`), na ordem do manifesto: enquanto um álbum é conferido e
    posto no lugar o próximo já vem; o álbum continua indo para o lugar só inteiro e conferido. A parte passa
    a ser `<hash>-<caminho>.part` (dois caminhos com o mesmo conteúdo baixando juntos gravavam na mesma); a
    parte antiga (`<hash>.part`) é adotada, o retomar continua valendo entre versões.
  - *Hash enquanto os bytes chegam* (antes o arquivo inteiro era relido no fim).
  - *BBR3 no lugar do Cubic* e janelas maiores (16 MB por fluxo, 32 MB por conexão): o Cubic do noq desaba
    com perda aleatória (o TCP do Linux, no mesmo caso, faz 202 MB/s contra 23: era daí boa parte da vantagem
    do Syncthing). A medição da 1.0.5 que descartou o BBR era artefato do proxy dos testes no Windows (timer de
    ~15 ms, pacotes em rajada); o proxy agora espera com relógio fino, e no Windows dos dois lados o BBR3 dá
    1,7 MB/s num enlace de 2 MB/s e 1,44 com 1 % de perda (Cubic: 0,23).
  - `tools/android/dentro.sh release` recompila o núcleo antes do Gradle (até a 1.0.6 levava o núcleo do último
    build; o da 1.0.6 era o da 1.0.5, sem diferença para o celular porque `sync` e `mobile-ffi` não mudaram).
- **1.0.6 (13/12, publicada):** `Audiophile-1.0.6-windows-x64.zip` `ae320236…d55ece27f` + `.sha256` + `.sig`
  (primeira assinada; conferida baixando do GitHub com a chave embutida), `Audiophile-1.0.6.apk` `e81170bf…69d2722f`
  (versionCode 106, mesmo certificado `5132e8c5…89e5`; instalou por cima no emulador e abriu). Notas em
  `docs/arquivo/notas/NOTAS-1.0.6.md`. Antes, CI estável de novo (`4015088`, verde nos 3 sistemas + Android): `remoto_desligar`
  fecha o servidor na hora (com outra cópia viva ele seguia respondendo; o macOS do CI pegou), `social.rs` espera o
  `MessageAcked`, e o passo do apt tira a fonte da Microsoft que dava 403.
- **CI verde de novo (13/12):** o `ci` do GitHub falhava desde a R0 (114 de 122 execuções) e mandava e-mail a cada push: `cargo fmt` nunca rodado; o app do PC não compilava fora do Windows (stubs faltando); testes com caminhos do Windows rodando no Linux/macOS (agora só no Windows); teste de disco exigindo HD/SSD numa máquina virtual. O macOS achou um defeito real: o limite de envio do Soulseek só valia depois do "EnvioComecou" (corrida; o começo saía sem freio); agora vale desde o primeiro byte. Commits 5888b6d, d3e6c6c, eda1c20.
- **Sincronização do celular + teste PC↔celular (13/12; ainda não publicado):**
  - *Defeito relatado:* o celular "ficava mandando várias coisas de uma vez e não recebia nada", com o
    contador piscando 1/2/3/4/5. Causa: várias rodadas ao mesmo tempo (botão, trabalho periódico, evento do
    PC, "receber álbum") escrevendo na mesma `.part` → "o hash não confere". Agora uma rodada por vez
    (trava no `sync::recepcao` e, no app, um pedido durante a rodada só marca "mais uma ao fim"); tudo passa
    pelo WorkManager, em primeiro plano (sem o limite de 10 min), com notificação de andamento. Teste novo
    `rodadas_ao_mesmo_tempo_nao_se_atrapalham` (falhava antes da trava).
  - *Andamento:* o cartão e a notificação mostram arquivos, álbum N de M, MB recebidos de quantos,
    velocidade e tempo restante, a faixa atual; depois, o resumo com "há N min"; o erro da última tentativa
    aparece no cartão. Emulador, 14 álbuns / 168 arquivos / 827 MB: uma rodada só com 3 toques seguidos, ~60 s.
  - *Teste de tudo que liga o PC e o celular* (app do PC num perfil de rascunho + emulador): pareamento,
    "tocando no PC", tocar/pausar/próxima/volume, pedir (erro claro sem Soulseek), "receber o álbum inteiro",
    "versão melhor", playlist do celular → `do-celular/playlists`, estatísticas e amadas → PC, histórico do PC
    → celular, fila sem rede. A remoção, as permissões e a fila têm testes no `sync`.
  - *Achados e corrigidos:* (1) os erros do PC chegavam em português num celular em inglês: as 42 mensagens
    do protocolo entram nos catálogos (o `extrair.py` agora acha `erro(codigos::…, "…")`) e o celular traduz
    ao mostrar; (2) com o PC fora, o celular seguia dizendo "Conectado": "sem contato com o PC" agora marca
    fora do ar; (3) pedido na fila que o PC devolvia com "tente depois" (sem Soulseek) só ia de novo ao
    reconectar — podia esperar horas com o PC ligado; agora vai também no "Atualizar" e a cada sincronização,
    e a linha diz o porquê ("1 pedido na fila: o PC não está conectado ao Soulseek"); (4) o texto do pedido
    sumia mesmo quando o pedido falhava; agora só some quando o PC aceita ou entra na fila; (5) o app do PC
    não gravava log nenhum (só a CLI ligava): o Diagnóstico ia sem o que o app fez.
  - *Relay → direto ao entrar no Wi-Fi (relato do usuário: "demorou"):* no Android o iroh não vê a rede
    mudar (o monitor de rede do `netwatch` é vazio lá; a documentação do `Endpoint::network_change` pede que o
    app avise). O app nunca avisava: a troca só vinha nas sondagens do iroh (furo de NAT a cada 60 s,
    relatório de rede a cada 5 min), e a tela lia "direto/relay" uma vez só, ao conectar. Agora o app segue a
    rede padrão do Android (`Rede.kt`) e chama `rede_mudou` → `network_change`, acorda a reconexão (que podia
    estar numa espera de 60 s) e a tela acompanha o caminho a cada 3 s. Medido no emulador (root, UDP bloqueado por iptables lá dentro =
    "4G sem furo"): com a conexão aberta, relay → direto ao liberar levou 2 s com e sem o aviso (o iroh tenta o
    direto a cada 5 s enquanto a conexão vive) — o "demorou" visto era sobretudo a etiqueta parada no "relay";
    depois de 3 min sem rede, voltar ao PC levou 19 s (ainda relay) sem o aviso e 11 s (direto em 13 s) com ele;
    sem o trabalho de sincronia, que acorda com a rede, a espera da reconexão chegaria a 60 s.
  - *Instalação no emulador travando:* não era o APK; o emulador estava sem memória (144 MB livres). Com
    4 GB, instala em 7 s.
- **Estresse da ligação celular ↔ PC (13/12; ainda não publicado):** `crates/sync/tests/estresse.rs` põe um
  "cabo" (proxy UDP: cortar, banda, atraso, perda) entre aparelho e PC — aparelho só IPv6 e PC só IPv4
  (`Rede::Fixo`), senão o iroh acha o endereço do PC dentro da conexão e passa por fora — e um PC falso que
  para no meio de um arquivo. No emulador: root + iptables, `deviceidle force-idle`, `device_config` do limite
  de serviço em primeiro plano, `emu network speed`. O que achou e o que mudou:
  - *PC vivo mas parado no meio de um arquivo* (disco dormindo, unidade de rede caída): a leitura não tinha
    prazo e a conexão seguia viva (keep-alive) → rodada presa para sempre, segurando a trava, nenhuma outra
    começava. Agora 60 s sem bytes (e no cabeçalho do arquivo) = erro "repetível"; a parte fica e a próxima
    retoma. Teste: 3 rodadas seguidas, 2 s cada (prazo de teste), +100 KB guardados por rodada.
  - *Trava da conexão atravessando a tentativa de 30 s:* com o PC fora, 8 chamadas juntas iam uma atrás da
    outra (8 × 30 s) e até ler "direto/relay" esperava. Agora uma tentativa por vez, quem chega junto recebe o
    mesmo resultado, e o caminho é lido sem esperar: 8 chamadas falham juntas em 3 s (prazo de teste), caminho
    em 0 ms. Uma tentativa que começou com a rede cortada recomeça quando a rede muda (antes, "Sincronizar
    agora" falhava na hora herdando a falha velha): as duas chamadas passam assim que o cabo volta.
  - *Conexão que morre calada* (Wi-Fi sem internet): a chamada levava 35 s para falhar (30 s de silêncio + nova
    tentativa). Agora a conexão morre com 15 s sem resposta (padrão do noq era 30; keep-alive a cada 5 s) e, se
    morreu por silêncio, não tenta de novo na hora: 15 s. Abrir fluxo e o primeiro quadro dos eventos ganharam
    prazo (10 s / 60 s; eventos: 45 s sem nada, o PC manda pulso a cada 15 s).
  - *Relay público da n0* (4G sem furo de NAT): medido de verdade, **0,10 MB/s** (20 MB em 196 s). Uma
    primeira sincronia de 20 GB levaria mais de 2 dias. A rodada automática agora não vai pelo relay: espera até
    10 s pelo direto e, se não vier, adia (texto em cinza no cartão, não é erro) e volta sozinha quando o
    caminho fica direto ou a rede muda — no emulador: UDP liberado 17:46:16, direto 17:46:20, rodada na mesma
    hora. "Sincronizar agora" vai assim mesmo.
  - *Perda de pacotes:* com 2 MB/s e 40 ms, 1,35 MB/s sem perda; 0,24 com 0,5 %, 0,12 com 1 %, ~0,1 com 3 %
    (o Cubic confunde perda com congestionamento). O BBR3 do noq 1.6 foi testado e rendeu menos em tudo
    (1,1 MB/s sem limite nenhum), ficou o Cubic. Os números absolutos com atraso valem pouco (o timer do
    Windows tem ~15 ms), a queda com perda é real.
  - *Android 15 corta a rede do app em segundo plano* (`blocked=APP_BACKGROUND`, 6 s depois do HOME; o PC vê a
    queda 26 s depois). Não é o Doze. Ao voltar para a frente o app ficava "PC fora" até 60 s (a reconexão
    estava na espera maior); agora `voltouAFrente()` reconecta na hora. Enquanto toca música o app é serviço em
    primeiro plano e não perde a rede. Consequência que fica: com o app fechado e sem tocar, os avisos do PC
    ("chegou no PC") não chegam; a sincronia periódica (trabalho do sistema, que tem rede) segue.
  - *Sincronia começada em segundo plano* não pode virar serviço em primeiro plano (o Android 12+ recusa:
    "Background started FGS: Disallowed"): roda como trabalho comum, sem notificação e com o limite de ~10 min
    do sistema por vez; a próxima retoma das partes. Só a começada com o app aberto tem a notificação.
  - *Dois aparelhos ao mesmo tempo:* a trava de "uma rodada por vez" era global no processo; agora é por pasta.
    Teste: 20 + 20 arquivos certos em 0,9 s, chamadas no meio da transferência em até 33 ms.
  - *PC dorme no meio:* um corte de 10 s (abaixo dos 15 s) passa sem erro; um sono longo derruba a rodada e a
    próxima retoma da parte (trouxe 10,1 MB dos 16; 5,9 já estavam).
  - *Fila de 10 pedidos com o PC a 1 s cada:* 10 s, na ordem, uma vez só. Fica em série (a ordem importa).
  - *"Direto/relay" na tela* agora só é lido a cada 3 s enquanto a tela do PC está aberta (antes, o dia todo).
  - *Limite de 6 h/dia do serviço em primeiro plano* (reduzido para 60 s no emulador com `device_config`):
    o Android parou o serviço em 62 s e o WorkManager 2.10 cancelou o trabalho sem quebrar o app. Mas a rodada
    em Rust rodava numa tarefa à parte (`RT.spawn`) e ficava **órfã**: seguia baixando sem ninguém ver e
    segurando a trava da pasta até o prazo de 60 s sem bytes. Agora `ate_o_fim` para a tarefa quando o Kotlin
    desiste (teste em `mobile-ffi`). O trabalho volta sozinho (sem notificação, ver acima) e retoma das partes.
  - *Reprodução parada mas serviço de música ainda em primeiro plano* (estado NONE com `isForeground=true`):
    visto de passagem, não mexido aqui.
  - Não coberto: celular de verdade (IP de Wi-Fi que muda de fato, economia de bateria do fabricante).
- **Depois da pesquisa de estado da arte (13/12; publicado na 1.0.6):** relatório em
  `projeto audiofilo/reports/Estado da arte do Audiophile.md` (fora do repositório), cada pesquisa auditada contra o código.
  Corrigido e acrescentado:
  - *Soulseek:* download de quem parava de mandar sem fechar a conexão ficava preso para sempre (o mesmo
    defeito da sincronia do celular). Agora 60 s sem bytes = `TempoEsgotado`: o incompleto fica e a
    tentativa automática (a cada 180 s) continua de onde parou; envio para quem parou de ler também
    desiste. Teste `quem_envia_parado_no_meio_nao_prende_o_download`.
  - *Equalizador paramétrico:* perfil `ParametricEQ` do AutoEQ toca **exato** (todos os filtros PK/LSC/HSC
    com Q e frequência como vieram), não mais aproximado por 10 bandas; as barras mostram a aproximação e
    mexer nelas, escolher predefinido ou zerar volta às bandas. `config.toml`: `[audio] eq_parametrico`.
    A pré-amplificação agora desce o pico da **curva somada** (antes, o maior ganho: duas bandas vizinhas
    a +12 passavam de 0 dBFS). GraphicEQ continua nas 10 bandas.
  - *Reamostragem:* Kaiser β 10 / 32 cruzamentos → β 14 / 96 (`zz_medir`): fiel até 20 kHz em 44,1→48
    (erro −108 dB; antes −23 dB em 20 kHz e −76 em 19 kHz), rejeição ≥ 139 dB logo acima do Nyquist (antes
    ~95–120). Custo ~4× de um processo que já era desprezível.
  - *MMCSS:* a linha que alimenta a placa entra na tarefa "Pro Audio" do Windows.
  - *FLAC convertido* (`flacenc`) é lido de volta inteiro e o MD5 conferido antes de entrar; estragado vira
    falha da conversão (teste `flac_gravado_estragado_reprova`).
  - *Observador de pastas:* quando o Windows perde avisos (buffer do `ReadDirectoryChangesW` cheio numa
    cópia grande), revê as pastas inteiras em vez de ficar sem saber.
  - *Entrada hostil:* `slsk-proto/tests/aleatorio.rs` (todas as mensagens do servidor e dos pares com
    corpos aleatórios, tamanhos 0xFFFFFFFF, quadros de 4 GB, zlib aleatório) e
    `core-pipeline/tests/arquivos_hostis.rs` (300 FLAC estragados de 4 jeitos + lixo em 8 extensões, pelo
    decodificador, pela conferência e pelo lofty). Nada derrubou; os limites que já existiam seguraram.
  - *Atualizador do PC assinado:* `tools/assinar` (fora do workspace e do pacote) gera a chave Ed25519
    (`~/.audiophile-assinatura/atualizacao-ed25519.chave`; **guardar cópia**, como o `.jks`) e grava
    `<pacote>.sig` sobre nome + versão + SHA-256; `empacotar.ps1` já assina. Do repositório oficial, sem
    assinatura válida não instala (a partir do app 1.0.6; versões até a 1.0.5 não têm `.sig` e não precisam,
    porque só versão maior é oferecida). E a API do GitHub recusando (403/429, limite por IP) agora segue o
    `releases/latest` da página, como o celular (era a pendência do atualizador do PC).
  - Não feito aqui (decisão ou trabalho maior): agrupar por MBID, recomendação por áudio (licença dos
    modelos), relay própria, UIDT no Android, Authenticode.
- **Depois da 1.0.3 (12/12, commit 8138f90; publicado na 1.0.4):**
  - *PC travava com a esteira.* A varredura da coleção (ao abrir e a cada álbum que a esteira põe na coleção)
    segurava a conexão única do banco do motor até acabar; a tela (tocar, playlists), a esteira e o servidor dos
    aparelhos esperavam. Na coleção real (5.089 faixas) uma varredura sem mudanças leva ~6,7 s. Agora a
    varredura usa uma conexão só dela (uma por vez); teste `motor_indexa_avisa_e_acerta_pastas` prende o banco
    das telas e a varredura termina mesmo assim.
  - *Fio no meio das páginas de álbum/artista/faixa.* A foto do fundo (modo cobrir) passava do próprio quadro
    e aparecia na fileira de pixel meio transparente da borda do degradê. Foto cortada num quadro menor e o
    degradê passa da borda; conferido nos pixels.
  - *Celular sem as músicas novas:* não é defeito: a escolha do celular no PC está "Nada" (Tudo desligado e
    nenhum artista/álbum/playlist). Quem muda é o usuário, em Aparelhos.
- **Estresse da esteira e da biblioteca grande (12/12; publicado na 1.0.4):**
  - *Esteira (ensaio de ponta a ponta, servidor Soulseek falso + celular simulado):* 8 pedidos de uma vez
    (prontos em ~49 s), o mesmo álbum pedido duas vezes (fica um pedido só: o segundo pedido apagava os
    arquivos do primeiro e acabava em erro), nomes difíceis (acentos, `<>:"/\|?*`, japonês) até o celular, faixa
    corrompida (vai para a quarentena, nada chega ao celular), fechar o app com pedidos andando (retomam),
    sincronia de 600 álbuns (2ª vez não baixa nada; remover 30 álbuns retém até confirmar).
  - *Celular pedindo várias buscas seguidas:* o limite "uma busca a cada 5 s / 4 abertas" do servidor dos
    aparelhos recusava pedidos; agora só um teto de 120 por hora (o ritmo é da esteira). Buscas que esperavam
    vez só tentavam a cada 20 s, uma por vez; agora começam assim que o ritmo deixa, as mais velhas primeiro.
  - *50 mil faixas no PC* (`cargo test --release -p engine --test estresse -- --ignored --nocapture`):
    primeira varredura 26,6 s, sem mudanças 0,38 s, coleção 0,36 s, busca ≤31 ms; montar o pacote do
    celular caiu de 791 s para 18,6 s (1,1 s com cache) e avaliar a sincronia de 5,8 s para 1,1 s (hashes
    em lote, fora do banco); a tela nunca esperou o banco mais de 0,18 s.
  - *Tela do PC com 50 mil faixas:* Faixas, Álbuns (5.000), filtro e aleatório na hora, ~180 MB de RAM. O
    app agora revê a coleção ao abrir (antes o que mudava com ele fechado só entrava no "Atualizar") e o
    Início mostra "Lendo a coleção: N de M". A sessão (fila de 50 mil = 8,8 MB) era gravada a cada 5 s na
    linha da tela, junto com a configuração; agora vai compacta numa thread à parte e o volume só grava
    quando muda.
  - *Celular:* núcleo com 50 mil faixas: varredura 2,6 s, sem mudanças 0,25 s, coleção 0,5 s. No emulador
    com 20 mil faixas o app abre em ~1 s e mostra a coleção em 0,3–0,5 s, mas a revisão em segundo plano
    levava 95 s sem nada mudar (com 5 mil, 19 s). O custo é listar cada pasta pelo FUSE do Android (~30 ms
    por pasta; 5 mil faixas numa pasta só: 1,3 s). Agora as pastas são lidas 8 por vez e o banco lembra o
    que havia em cada uma: pasta com a mesma data não é listada de novo (os arquivos seguem conferidos; pasta
    mexida nas últimas 24 h sempre é relida, porque arquivo ainda não indexado pelo Android não aparece; "Ler
    tudo de novo" ignora o lembrado). 20 mil faixas: primeira varredura 122 s → 30 s, abrir sem mudança
    96 s → 0,2–1 s; álbum novo e álbum apagado conferidos. A listagem mostra "N arquivos até agora".
