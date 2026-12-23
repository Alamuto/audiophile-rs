# Audiophile 2.1.0

## Português

- **Menos álbuns sem capa.** Quando cada música de um disco traz uma imagem diferente, o app compara as imagens:
  as que são a mesma capa em outro tamanho contam como uma, e a maior vence. Antes, o disco ficava sem capa.
  Nas coletâneas, a capa de uma faixa não vira a do disco.
- **A capa oficial chega sozinha** quando as músicas não trazem nenhuma, não concordam entre si ou trazem uma
  imagem suspeita (uma página do encarte, a capa de outro disco). Ela vem do Cover Art Archive, mesmo sem o ID do
  MusicBrainz nas etiquetas. Enquanto isso, aparece a capa de uma das faixas.
- **Trocar capa.** Na página do álbum (botão sobre a capa) ou no menu do álbum: as imagens que as músicas já
  trazem, as edições do disco na internet e uma imagem sua. A escolha vale para sempre e também no celular.
  Os arquivos das músicas não mudam.
- **Trocar foto.** Na página do artista: as fotos da Wikimedia Commons, com autor e licença, ou uma imagem sua.
  Dá para voltar à automática.
- **Plugins.** A capa que um plugin de dados trouxer aparece em "Trocar capa" e entra sozinha quando a internet não
  tem. Um plugin de download pode deixar a capa ao lado da música, até em WebP.
- Fotos de artistas que já tinham sido baixadas, mas não apareciam (eram PNG com nome de JPEG), agora aparecem.
- **Celular:** mostra a capa escolhida no PC e a foto de cada artista.

- **Navegador dos plugins.** Alguns plugins precisam de um navegador sem janela. Em Configurações › Plugins você escolhe o pacote de um, e o app o entrega só a esses plugins. Ele não baixa, não procura e não usa nenhum navegador do computador; sem pacote, o plugin não roda e o pedido segue para o próximo caminho. Um de cada vez, fechado no fim. O formato está em `docs/NAVEGADOR-DOS-PLUGINS.md`.
- **Lista de bloqueio.** Em Configurações › Plugins: navegadores e programas que os plugins não podem usar. Vale assim que você salva.
- **Plugins mais completos.** Retomam um download parado, dizem a qualidade e a conferem com o que chegou, avisam quando falta um programa de que precisam, conferem se o serviço está no ar e mostram o site, a velocidade máxima e as novidades ao instalar.
- **Esteira:** diz quando passou um pedido ao Soulseek e recomenda o ffmpeg quando ele falta.

Os textos novos estão em português e inglês; nos outros idiomas aparecem em inglês por enquanto.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular, o próprio app avisa, ou instale o `Audiophile-2.1.0.apk` por cima.

## English

- **Fewer albums without a cover.** When each song on an album carries a different image, the app compares them:
  the same cover in different sizes counts as one, and the largest wins. Before, the album was left without a
  cover. On compilations, one track's cover does not become the album's.
- **The official cover arrives on its own** when the songs carry none, disagree, or carry a suspicious image (a
  booklet page, another album's cover). It comes from the Cover Art Archive, even without a MusicBrainz ID in the
  tags. Until then, the cover of one of the tracks shows.
- **Change cover.** On the album page (button over the cover) or in the album menu: the images your songs already
  carry, the album's editions online, and an image of your own. Your choice stays and also shows on your phone.
  Your music files do not change.
- **Change photo.** On the artist page: photos from Wikimedia Commons, with author and license, or an image of your
  own. You can go back to the automatic one.
- **Plugins.** A cover found by a metadata plugin shows in "Change cover" and is used on its own when the internet
  has none. A download plugin can leave the cover next to the song, even as WebP.
- Artist photos that were downloaded but did not show (PNG files named as JPEG) now show.
- **Phone:** shows the cover picked on the PC and each artist's photo.

- **Plugin browser.** Some plugins need a headless browser. In Settings › Plugins you pick a browser package, and the app hands it only to those plugins. It never downloads, looks for or uses a browser installed on the computer; without a package, the plugin doesn't run and the request moves on. One at a time, closed at the end. The format is in `docs/NAVEGADOR-DOS-PLUGINS.md` (in Portuguese).
- **Block list.** In Settings › Plugins: browsers and programs plugins may not use. It applies as soon as you save.
- **More complete plugins.** They resume a stopped download, state the quality and have it checked against what arrived, tell you when a program they need is missing, check whether their service is up, and show the site, top speed and what's new when you install them.
- **Pipeline:** tells you when a request moved on to Soulseek, and recommends ffmpeg when it is missing.

New texts are in Portuguese and English; other languages show them in English for now.

**Install:** on the computer, the update appears in Settings › System (or download the zip). On the phone, the app itself tells you, or install `Audiophile-2.1.0.apk` over the old one.
