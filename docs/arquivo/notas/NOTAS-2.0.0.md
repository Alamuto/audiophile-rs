# Audiophile 2.0.0

## Português

**Atualize o PC e o celular.** Um com a 2.0 e o outro com a 1.1 continuam pareando, sincronizando e pedindo música como antes; só ouvir direto do PC precisa dos dois na 2.0.

- **A coleção inteira do PC toca no celular, sem baixar.** Ela aparece na biblioteca do celular junto com o que já está nele: busca, artistas, álbuns, playlists e fila são os mesmos. Toque em qualquer música e ela vem do PC na hora. O PC precisa estar ligado, com o Audiophile aberto.
- **Em casa e fora.** Em casa vai o arquivo original; fora, uma versão leve em Opus. Os dois são ajustáveis, até o original também na rua quando a conexão é direta, com economia de dados e o total gasto no mês. Quando não há caminho direto entre o celular e o PC, a música passa cifrada por um relay, a até 96 kbps, só para ouvir.
- **IPv6 automático.** Com IPv6 nos dois lados, o celular tenta sozinho a conexão direta com o PC, sem abrir porta no roteador. O PC mostra se o IPv6 funciona e, se estiver desligado na placa de rede, oferece um botão para ligar. Ao trocar de rede, a conexão volta em segundos.
- **O celular guarda sozinho o que você mais ouve.** As 200 músicas mais ouvidas (de 50 a 1.000, à sua escolha) e todas as "Amei" ficam baixadas em Opus 160 e tocam sem internet. O que você ouviu há pouco pesa mais. As baixadas vêm só no Wi-Fi, param antes de encher o celular e nunca passam pelo relay.
- **Você ainda escolhe à mão.** "Baixar no celular" está no menu e na página do álbum. O que você já tinha escolhido na 1.1 continua valendo, somado às 200 e às "Amei". A tela agora se chama "Baixado no celular".
- **Espaço de volta, só com o seu sim.** Quem recebia "Tudo" vê, na primeira abertura, quanto espaço dá para liberar. Nada sai antes de você confirmar. Cada arquivo é conferido com o PC na hora: só sai o que o PC tem igual. Música que não veio do PC fica como está.
- **Pedidos** continuam indo para o PC e, quando chegam, ficam "Pronto para ouvir". Se quiser a música também no celular, ligue "Baixar no celular também" ao pedir.
- **O celular guarda um trecho do que você ouve** (até 5 GB, ajustável) e carrega as próximas da fila, para a rede ruim não cortar o som. Se a rede cair, ele espera e continua de onde parou.
- **O PC não dorme com o app aberto**, se houver um celular pareado; a tela pode apagar. Na bateria, só enquanto alguém ouve. Dá para mudar em Configurações › Aparelhos.
- **O PC mostra quem está ouvindo** em Aparelhos, e o que toca no celular entra nas suas estatísticas.
- **Diagnóstico da conexão**, no celular: diz se a música vem direto ou pelo relay, por quê, e quanto tempo ela leva para começar.
- **Relay próprio e Tailscale** para quem quer mais: o guia está em `docs/FORA-DE-CASA.md`.
- **Cópia de segurança antes de mudar o banco.** O PC e o celular copiam a biblioteca sozinhos antes de atualizá-la, e guardam as 3 últimas cópias. Para voltar: no PC, Configurações › Avançado › Cópias da biblioteca; no celular, Configurações › Sobre.
- **Plugins.** Configurações › Plugins instala programas à parte (`.fext` ou `.zip`) para letras, dados, links e downloads. O app mostra o que o plugin faz antes de instalar. O que cada serviço pode fica num arquivo de texto, `regras.toml`, que você pode completar com as suas regras.
- **Usar os plugins.** No menu Você › Plugins, ou na aba Plugins da busca: procurar e trazer músicas, comparar letras, corrigir informações vendo o antes de cada campo, e saber onde mais uma música está.
- **Baixar por um link.** Cole o link de uma música ou de um álbum (no celular, também pelo Compartilhar). O app tenta primeiro o próprio site, se ele oferecer o arquivo; depois os seus plugins; por fim, o Soulseek.
- **Verificador.** Solte arquivos de qualquer pasta e veja o espectro da faixa inteira, se o arquivo está íntegro e se é sem perdas de verdade.
- **Editor de informações** de uma ou de várias faixas, com capa e volume.
- **Repetidas**, lado a lado, para ficar com a melhor versão. E dá para exportar a coleção em planilha, JSON ou playlist.
- **Catálogo na busca**: peça uma música ou um álbum, guarde para depois e acompanhe artistas para saber dos discos novos.
- **Plano da fila**: hora para começar os downloads e o que fazer no fim.
- **Pastas e nomes** do que chega, com prévia, em Configurações › Coleção. Sem escolher nada, tudo fica como chegou.
- **Seis combinações de cores novas**, no PC e no celular.
- O tutorial agora começa por onde você preferir, um plugin que baixa músicas ou o Soulseek, e ganhou o capítulo de ouvir sem baixar. No celular, os estados dos pedidos agora aparecem no seu idioma.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular, o próprio app avisa, ou instale o `Audiophile-2.0.0.apk` por cima.

## English

**Update both the PC and the phone.** With one on 2.0 and the other on 1.1, pairing, syncing and requests keep working as before; only listening straight from the PC needs both on 2.0.

- **Your PC's whole collection plays on the phone, without downloading.** It shows up in the phone's library next to what is already there: search, artists, albums, playlists and queue are the same. Tap any song and it comes from the PC right away. The PC has to be on, with Audiophile open.
- **At home and away.** At home you get the original file; away, a lighter Opus version. Both can be changed, up to the original file away from home too when the connection is direct, with a data saver and the total used this month. When there is no direct path between the phone and the PC, the music goes encrypted through a relay, at up to 96 kbps, for listening only.
- **Automatic IPv6.** With IPv6 on both sides, the phone tries a direct connection to the PC by itself, with no port to open on the router. The PC shows whether IPv6 works and, if it is turned off on the network adapter, offers a button to turn it on. After a network change, the connection is back within seconds.
- **The phone keeps what you play most by itself.** Your 200 most played songs (50 to 1,000, your choice) and all your loved songs stay downloaded in Opus 160 and play offline. Recent plays count more. Downloads run on Wi-Fi only, stop before the phone fills up and never go through the relay.
- **You can still pick by hand.** "Download to phone" is in the menu and on the album page. What you had chosen in 1.1 still applies, on top of the 200 and your loved songs. The screen is now called "Downloaded to phone".
- **Space back, only when you say yes.** If you used to receive "All", the first launch shows how much space you can free. Nothing is removed before you confirm. Each file is checked with the PC at that moment: only what the PC has an identical copy of is removed. Music that didn't come from the PC stays as it is.
- **Requests** still go to the PC and become "Ready to play" when they arrive. If you want the music on the phone as well, turn on "Download to the phone too" when requesting.
- **The phone keeps part of what you play** (up to 5 GB, adjustable) and loads the next songs in the queue, so a bad network doesn't cut the sound. If the network drops, it waits and carries on from where it stopped.
- **The PC stays awake while the app is open**, if a phone is paired; the screen can turn off. On battery, only while someone is listening. Change it in Settings › Devices.
- **The PC shows who is listening** in Devices, and what plays on the phone counts in your stats.
- **Connection diagnostics**, on the phone: tells you whether the music comes directly or through the relay, why, and how long it takes to start.
- **Your own relay, and Tailscale**, for those who want more: the guide is in `docs/FORA-DE-CASA.md` (in Portuguese).
- **A backup before the library changes.** The PC and the phone copy the library on their own before upgrading it, and keep the last 3 copies. To go back: on the PC, Settings › Advanced › Library copies; on the phone, Settings › About.
- **Plugins.** Settings › Plugins installs separate programs (`.fext` or `.zip`) for lyrics, data, links and downloads. The app shows what a plugin does before installing it. What each service may do is in a text file, `regras.toml`, which you can extend with your own rules.
- **Use your plugins.** Under You › Plugins, or in the Plugins tab of the search: find and get songs, compare lyrics, fix data seeing the previous value of each field, and see where else a song is.
- **Download from a link.** Paste the link of a song or album (on the phone, Share works too). The app tries the site itself first, if it offers the file; then your plugins; and finally Soulseek.
- **Checker.** Drop files from any folder to see the spectrum of the whole track, whether the file is intact and whether it is truly lossless.
- **Information editor** for one or many tracks, with cover and volume.
- **Duplicates**, side by side, so you can keep the best version. You can also export the collection as a spreadsheet, JSON or playlist.
- **Catalog in search**: request a song or album, save it for later, and follow artists to hear about new records.
- **Queue plan**: a time to start downloads and what to do at the end.
- **Folders and names** for what arrives, with a preview, in Settings › Collection. If you choose nothing, everything stays as it arrived.
- **Six new color sets**, on the PC and the phone.
- The tutorial now starts wherever you prefer, a plugin that downloads music or Soulseek, and has a new chapter on listening without downloading. On the phone, request states now show in your language.

**Install:** on the computer, the update appears in Settings › System (or download the zip). On the phone, the app itself tells you, or install `Audiophile-2.0.0.apk` over the old one.
