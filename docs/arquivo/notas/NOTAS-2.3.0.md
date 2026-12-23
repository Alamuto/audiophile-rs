# Audiophile 2.3.0

## Português

O app agora cuida da sua biblioteca com os seus plugins, traz playlists do YouTube e não perde mais uma confirmação por causa de um clique acidental.

### Antes e depois

| | Antes (2.2.0) | Agora (2.3.0) |
|---|---|---|
| Arrastar a janela quando uma confirmação aparece | Cancelava tudo (uma importação de plugins tinha de ser refeita) | O diálogo continua aberto; arrastar nunca fecha nem confirma |
| Clicar fora de um diálogo | Fechava já ao apertar o botão | Só conta apertar e soltar no mesmo lugar, e só fecha diálogo que não guarda nada seu |
| Tecla Esc | Alguns diálogos, como "Plano da fila", podiam ficar presos | Fecha qualquer diálogo |
| Versões melhores das suas músicas | Procurar uma por uma | "Verificações" procura nos plugins e mostra antes → depois; a troca pode ser desfeita |
| Dados errados ou faltando (título, ano, capa…) | Corrigir à mão | Diferenças campo a campo com os plugins; você aceita um campo, a faixa ou todas |
| Letras sem tempo ou faltando | Procurar pelo botão | Também na verificação automática, só com plugins; instrumental conta como certo |
| Quando verificar | — | Agora, todo dia, toda semana, ou com o PC parado e na tomada; vem desligado |
| Playlist do YouTube e do YouTube Music | Não dava para trazer | "Trazer do YouTube": casa com a coleção, pede o que falta, e trazer de novo atualiza sem duplicar |
| Link de playlist na aba Plugins | Recusado | Aceita Spotify e YouTube; avisa quando o link só mostra as primeiras 50 ou 100 faixas |
| Segurança | A peça que lê JSON tinha 3 falhas conhecidas, uma delas capaz de derrubar o app | Corrigida no PC e no celular; toda mudança agora passa por uma checagem de falhas conhecidas |

As verificações perguntam somente aos seus plugins e, por padrão, só sugerem: nada é trocado ou gravado sem você aceitar. O arquivo antigo de uma troca vai para a pasta `_substituidos`. Do YouTube, o app lê apenas a lista de músicas.

### Para quem mexe no código

- Bancada: fluxos `dialogos_*` fazem os gestos de mouse e o Esc nos 28 tipos de diálogo.
- CI: `cargo audit` e `cargo deny`, o APK de debug é montado a cada envio, e a bancada só roda quando algo que afeta as telas muda.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular, o próprio app avisa, ou instale o `Audiophile-2.3.0.apk` por cima. Quem ainda está na 2.1 e vê "Conectando" sem parar deve forçar a parada do app (Configurações › Apps › Audiophile) antes de atualizar.

## English

The app now looks after your library with your plugins, brings in YouTube playlists, and no longer loses a confirmation to an accidental click.

### Before and after

| | Before (2.2.0) | Now (2.3.0) |
|---|---|---|
| Dragging the window as a confirmation appears | Cancelled everything (a plugin import had to be redone) | The dialog stays open; dragging never closes or confirms |
| Clicking outside a dialog | Closed as soon as the button went down | Only a press and release in the same place counts, and only closes dialogs that hold nothing of yours |
| Esc key | Some dialogs, such as the queue plan, could get stuck | Closes any dialog |
| Better versions of your songs | Search one by one | "Checks" asks your plugins and shows before → after; a swap can be undone |
| Wrong or missing data (title, year, cover…) | Fix by hand | Field-by-field differences from your plugins; accept a field, a track or all |
| Untimed or missing lyrics | Search with the button | Also in the automatic check, plugins only; instrumentals count as fine |
| When to check | — | Now, daily, weekly, or when the PC is idle and plugged in; off by default |
| YouTube and YouTube Music playlists | Could not be brought in | "Bring from YouTube": matches your collection, requests what is missing, and bringing it again updates without duplicates |
| Playlist link in the Plugins tab | Refused | Accepts Spotify and YouTube; warns when the link only shows the first 50 or 100 tracks |
| Security | The JSON reader had 3 known flaws, one able to crash the app | Fixed on PC and phone; every change is now checked for known flaws |

The checks ask only your plugins and, by default, only suggest: nothing is swapped or written until you accept. The old file of a swap goes to the `_substituidos` folder. From YouTube, the app reads only the list of songs.

### For contributors

- Test bench: the `dialogos_*` flows run the mouse gestures and Esc on all 28 dialog kinds.
- CI: `cargo audit` and `cargo deny`, the debug APK is built on every push, and the bench only runs when something affecting the screens changes.

**Install:** on the computer, the update shows up in Settings › System (or download the zip). On the phone, the app tells you, or install `Audiophile-2.3.0.apk` over the current one. If you are still on 2.1 and it keeps showing "Connecting", force-stop the app (Settings › Apps › Audiophile) before updating.
