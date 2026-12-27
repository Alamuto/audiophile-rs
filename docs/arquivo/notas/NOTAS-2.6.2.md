# Audiophile 2.6.2

## Português

Conserta o som estourado e acelerado no celular e faz o ReplayGain valer em todas as faixas. No computador, nada muda.

### Antes e depois

| | Antes (2.6.1) | Agora (2.6.2) |
|---|---|---|
| Som estourado e acelerado | Em alguns celulares, um FLAC podia tocar no dobro da velocidade e no volume máximo | O app confere o som antes de ele sair e toca no ritmo e no volume certos |
| ReplayGain em FLAC | No Android 14 ou mais novo, o player mostrava o ganho, mas ele não era aplicado | O ganho mostrado é o que você ouve |
| Troca de faixa sem pausa | O começo da próxima podia sair com o volume da anterior | Cada faixa começa já com o seu volume |
| ReplayGain no modo dinâmico | Uma faixa fora do seu álbum podia usar o ganho do álbum | Usa o ganho da própria faixa |

### Bom saber

- **Algumas músicas podem soar mais baixas que antes.** É o ReplayGain funcionando. Se preferir sem ele, desligue nas configurações do celular.
- **O que era o som estourado:** o decodificador de FLAC de alguns aparelhos Samsung diz que entrega o som num formato e entrega em outro. A conferência vale para qualquer decodificador que faça isso.
- **Testado com um decodificador simulado**, que repetiu o defeito com os números de um relato. Falta a confirmação num aparelho com o problema: se ainda acontecer com você, mande um relato.
- Num DAC USB com bit-perfect, o som continua sem nenhuma alteração.
- Num disco que mistura FLAC de 16 e de 24 bits, pode haver uma pausa curta entre uma faixa e outra.
- A biblioteca é a mesma da 2.6.1: dá para voltar para ela sem fazer nada.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular, o próprio app avisa, ou instale o `Audiophile-2.6.2.apk` por cima (só aparelhos de 64 bits, arm64).

## English

Fixes loud, sped-up sound on the phone and makes ReplayGain work on every track. Nothing changes on the PC.

### Before and after

| | Before (2.6.1) | Now (2.6.2) |
|---|---|---|
| Loud, sped-up sound | On some phones, a FLAC could play at double speed and full volume | The app checks the sound before it goes out and plays it at the right pace and volume |
| ReplayGain on FLAC | On Android 14 or newer, the player showed the gain but did not apply it | The gain shown is the one you hear |
| Gapless track change | The start of the next track could play at the previous track's volume | Each track starts at its own volume |
| ReplayGain in dynamic mode | A track played outside its album could use the album gain | It uses the track's own gain |

### Good to know

- **Some songs may sound quieter than before.** That is ReplayGain working. If you would rather not have it, turn it off in the phone's settings.
- **What the loud sound was:** the FLAC decoder on some Samsung devices says it delivers sound in one format and delivers another. The check covers any decoder that does this.
- **Tested with a simulated decoder**, which reproduced the problem with the numbers from a report. It still needs confirming on an affected device: if it happens to you again, send a report.
- On a USB DAC with bit-perfect, the sound is still not altered in any way.
- On an album that mixes 16-bit and 24-bit FLAC, there may be a short pause between tracks.
- The library is the same as in 2.6.1: you can go back to it without doing anything.

**Install:** on the PC, the update appears in Settings › System (or download the zip). On the phone, the app itself tells you, or install `Audiophile-2.6.2.apk` over the old one (64-bit devices only, arm64).
