# Audiophile 2.4.0

## Português

Uma versão de arrumação: o app ficou mais leve, mais seguro e mais fácil de começar a usar. As telas de conferência também tocam só um trecho, sem mexer na sua fila.

### Antes e depois

| | Antes (2.3.0) | Agora (2.4.0) |
|---|---|---|
| Ouvir em Repetidas e no Verificador | A música entrava na sua fila | Toca um trecho de até 30 segundos, e a fila volta como estava |
| Resolver repetidas | Uma confirmação a cada escolha | Vale na hora, dá para fazer em massa e desfazer |
| Conferir a biblioteca | Duas telas parecidas (Qualidade e Verificador), uma música por vez | Uma tela só, que verifica várias ao mesmo tempo, guarda os resultados e continua de onde parou |
| Saídas extras (como uma pasta em MP3) | Só convertia o que chegasse depois | "Converter o que falta" completa a pasta, com prévia e pausa, sem alterar o que você já tinha |
| Primeiros passos | 5 passos no PC | 3 no PC e 2 no celular, com dicas em cada aba |
| Coleção enorme (500 mil faixas) | 736 MB parado; cliques na lateral em 20 a 25 ms | 568 MB; cerca de 4 ms |
| App do celular | 110,7 MB | Cerca de 53 MB |
| Parear um celular | Direto | Pede confirmação |
| Bateria do celular | A conexão com o PC ficava ligada com o app fora da tela | Dorme depois de 1 minuto; os avisos do PC podem demorar mais |
| Senhas guardadas no PC | Em texto | Cifradas para a sua conta do Windows, no app instalado |
| Plugins | Viam todo o ambiente do PC | Ambiente, memória e processos limitados |
| Atualizações do PC | — | Sempre exigem assinatura e recusam versão mais antiga |
| Relato de problema | Não dizia nada dos plugins | Inclui a situação dos plugins e do navegador deles; você vê tudo antes de enviar |

### Consertos

- Arquivo estragado ou texto com acentos não derruba mais o app.
- Fim dos erros de "database is locked", e a playlist Salvos não corre mais o risco de esvaziar.
- O Início podia fechar o app depois de uma mudança na coleção.
- Repetir uma fila em que nada pode ser tocado agora para depois de uma volta.
- Janela estreita: a tabela de playlists não some mais, e os textos cortados foram corrigidos.

### Antes de atualizar

- **Voltar para a 2.3.0 ou anterior:** a versão antiga não abre a biblioteca atualizada. Na primeira abertura, a 2.4.0 guarda uma cópia do jeito antigo na pasta `copias`, dentro de `%LOCALAPPDATA%\Audiophile\nucleo` (`biblioteca-v16-….db`). Com o app fechado, rode `audiophile credenciais texto` (senão a versão antiga pede os logins de novo), guarde os arquivos `biblioteca.db*` em outro lugar e ponha a cópia ali com o nome `biblioteca.db`. O que mudou depois da atualização não volta junto.
- **Celular:** este APK é só para aparelhos de 64 bits (arm64).
- **Plugins:** um plugin que precise de uma variável de ambiente própria tem de declará-la no manifesto.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular, o próprio app avisa, ou instale o `Audiophile-2.4.0.apk` por cima.

## English

A tidying-up release: the app is lighter, safer and easier to start with. The checking screens also play just a snippet, without touching your queue.

### Before and after

| | Before (2.3.0) | Now (2.4.0) |
|---|---|---|
| Listening in Duplicates and the Checker | The song went into your queue | Plays a snippet of up to 30 seconds, and the queue comes back as it was |
| Sorting out duplicates | A confirmation for every choice | Applies at once, works in bulk and can be undone |
| Checking the library | Two similar screens (Quality and Checker), one song at a time | One screen that checks several at once, keeps the results and resumes where it stopped |
| Extra outputs (such as an MP3 folder) | Only converted what arrived later | "Convert what's missing" completes the folder, with preview and pause, never altering what you already had |
| First steps | 5 steps on the PC | 3 on the PC and 2 on the phone, with hints in each tab |
| Huge collection (500,000 tracks) | 736 MB idle; sidebar clicks in 20 to 25 ms | 568 MB; about 4 ms |
| Phone app | 110.7 MB | About 53 MB |
| Pairing a phone | Immediate | Asks for confirmation |
| Phone battery | The PC connection stayed on with the app off screen | Sleeps after 1 minute; notices from the PC can take longer |
| Passwords stored on the PC | Plain text | Encrypted for your Windows account, in the installed app |
| Plugins | Saw the PC's whole environment | Limited environment, memory and processes |
| PC updates | — | Always require a signature and refuse an older version |
| Problem report | Said nothing about plugins | Includes the state of the plugins and their browser; you see everything before sending |

### Fixes

- A broken file or accented text no longer crashes the app.
- No more "database is locked" errors, and the Saved playlist is no longer at risk of being emptied.
- Home could close the app after a change in the collection.
- Repeating a queue in which nothing can be played now stops after one round.
- Narrow window: the playlist table no longer disappears, and cut-off texts were fixed.

### Before updating

- **Going back to 2.3.0 or earlier:** the older version does not open the updated library. The first time it opens, 2.4.0 saves a copy in the old format in the `copias` folder, inside `%LOCALAPPDATA%\Audiophile\nucleo` (`biblioteca-v16-….db`). With the app closed, run `audiophile credenciais texto` (otherwise the older version asks for your logins again), move the `biblioteca.db*` files elsewhere and put the copy there as `biblioteca.db`. Changes made after updating do not come back with it.
- **Phone:** this APK is only for 64-bit devices (arm64).
- **Plugins:** a plugin that needs its own environment variable must declare it in its manifest.

**Install:** on the computer, the update shows up in Settings › System (or download the zip). On the phone, the app tells you, or install `Audiophile-2.4.0.apk` over the current one.
