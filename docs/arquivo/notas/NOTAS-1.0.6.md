# Audiophile 1.0.6

## Português

Versão de som e de segurança, feita a partir de uma pesquisa de estado da arte de cada parte do programa.

**Equalizador paramétrico de verdade.** Perfis AutoEQ no formato ParametricEQ agora tocam exatamente como foram
medidos: cada filtro com a frequência, o Q e o ganho do perfil (antes eram aproximados por 10 bandas). As barras
mostram uma aproximação; mexer nelas volta às dez bandas.

**Sem estouro no equalizador.** A pré-amplificação agora desce o pico da curva inteira. Antes ela olhava só a maior
banda, e duas bandas vizinhas reforçadas podiam passar de 0 dBFS e distorcer.

**Reamostragem mais limpa.** Ao converter 44,1 kHz para 48 kHz (e outras taxas), o som fica fiel até 20 kHz e o
que sobra acima é cortado com mais de 139 dB de rejeição.

**Áudio com prioridade no Windows.** A parte que alimenta a placa de som roda na prioridade "Pro Audio" do sistema,
o que reduz falhas com o computador ocupado.

**Downloads do Soulseek não travam mais.** Quem parava de mandar no meio do arquivo sem fechar a conexão deixava o
download preso para sempre. Agora, depois de 60 s sem dados, ele desiste e a tentativa automática continua de onde
parou.

**FLAC conferido.** Todo FLAC convertido é lido de volta e o MD5 do áudio é conferido antes de entrar na biblioteca.

**Pastas sempre em dia.** Quando o Windows perde avisos de mudança (numa cópia muito grande), o programa revê as
pastas inteiras.

**Atualizações assinadas.** A partir desta versão, o programa do computador só instala uma atualização do
repositório oficial que venha com a assinatura de quem publica. Quando o GitHub limita as consultas, ele procura
a atualização pela página de lançamentos.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular, o
próprio app avisa (Início ou Configurações › Atualizações), ou instale o `Audiophile-1.0.6.apk` por cima.

## English

A sound and security release, based on a state-of-the-art review of every part of the program.

**A real parametric equalizer.** AutoEQ profiles in ParametricEQ format now play exactly as measured: every
filter with the profile's frequency, Q and gain (they used to be approximated by 10 bands). The sliders show an
approximation; moving them switches back to ten bands.

**No equalizer clipping.** The preamp now lowers the peak of the whole curve. It used to look only at the
largest band, so two boosted neighbouring bands could go past 0 dBFS and distort.

**Cleaner resampling.** Converting 44.1 kHz to 48 kHz (and other rates) stays faithful up to 20 kHz, and
everything above is cut with more than 139 dB of rejection.

**Audio priority on Windows.** The part that feeds the sound card runs at the system's "Pro Audio" priority,
which reduces dropouts on a busy computer.

**Soulseek downloads no longer hang.** A peer that stopped sending mid-file without closing the connection left
the download stuck forever. Now, after 60 s without data, it gives up and the automatic retry resumes where it
stopped.

**Checked FLAC.** Every converted FLAC is read back and its audio MD5 checked before it enters the library.

**Folders always up to date.** When Windows drops change notifications (in a very large copy), the program
rescans the whole folders.

**Signed updates.** From this version on, the PC program only installs an update from the official repository
if it carries the publisher's signature. When GitHub rate-limits lookups, it finds the update through the
releases page.

**Install:** on the PC, the update shows up in Settings › System (or download the zip). On the phone, the app
itself tells you (Home or Settings › Updates), or install `Audiophile-1.0.6.apk` over it.
