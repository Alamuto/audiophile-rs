# Audiophile 1.0.5

## Português

Versão de robustez da ligação entre o celular e o computador. **Atualize os dois.**

**Sincronização do celular que funciona.** Várias rodadas abriam ao mesmo tempo, escreviam no mesmo arquivo e nada
chegava (o contador piscava entre 1, 2, 3…). Agora é uma rodada por vez, com andamento na tela e na notificação:
arquivos, álbum, MB, velocidade e tempo restante.

**Ao chegar em casa, sai do relay sozinho.** O app avisa a rede quando muda de Wi-Fi para 4G e de volta; a
etiqueta "direto / pelo relay" na tela do PC acompanha a conexão.

**Não trava mais quando a conexão vai mal.**
- PC ligado mas parado no meio de um arquivo (disco dormindo): a rodada desiste em 60 s e a próxima continua de
  onde parou (antes ficava presa para sempre).
- PC desligado: as ações falham juntas em vez de uma atrás da outra.
- Wi-Fi sem internet: o app percebe em 15 s (antes 35 s).
- Ao abrir o app de novo, reconecta na hora (no Android 15 o app perde a rede em segundo plano; antes podia
  ficar até 1 minuto em "PC fora").

**Sincronia automática não vai pelo relay.** O relay público é lento (medido: 0,1 MB/s). Sem caminho direto, a
sincronia automática espera e volta sozinha quando ele aparece; "Sincronizar agora" vai assim mesmo.

**Mensagens no seu idioma.** Os erros vindos do computador (42 frases) estavam só em português.

**Computador:** o app passa a gravar log; pedidos na fila com o PC ligado tentam de novo e dizem por que esperam.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular com a
1.0.1 ou mais nova, o próprio app avisa (Início ou Configurações › Atualizações); vindo da 1.0.0, instale o
`Audiophile-1.0.5.apk` por cima.

## English

A robustness release for the link between the phone and the PC. **Update both.**

**Phone sync that works.** Several rounds started at once, wrote to the same file and nothing arrived (the
counter flickered between 1, 2, 3…). Now it is one round at a time, with progress on screen and in the
notification: files, album, MB, speed and time left.

**Leaves the relay on its own when you get home.** The app tells the network layer when it switches between
Wi-Fi and mobile data; the "direct / via relay" label on the PC screen follows the connection.

**No more hangs when the connection is bad.**
- PC on but stalled in the middle of a file (sleeping disk): the round gives up after 60 s and the next one
  resumes where it stopped (it used to hang forever).
- PC off: actions fail together instead of one after another.
- Wi-Fi without internet: noticed in 15 s (was 35 s).
- Reopening the app reconnects right away (Android 15 cuts background network; it could sit at "PC offline"
  for up to a minute).

**Automatic sync doesn't use the relay.** The public relay is slow (measured: 0.1 MB/s). Without a direct path,
automatic sync waits and resumes by itself when one appears; "Sync now" goes ahead anyway.

**Messages in your language.** Errors coming from the PC (42 phrases) were Portuguese only.

**PC:** the app now writes a log; queued requests retry while the PC is on and say why they are waiting.

**Install:** on the PC, the update shows up in Settings › System (or download the zip). On a phone with 1.0.1 or
newer, the app itself tells you (Home or Settings › Updates); coming from 1.0.0, install
`Audiophile-1.0.5.apk` over it.
