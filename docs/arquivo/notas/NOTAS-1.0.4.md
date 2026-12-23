# Audiophile 1.0.4

## Português

**Computador: a esteira não trava mais o resto.** A procura de música nova nas pastas segurava o banco até acabar,
e a tela, a esteira e o celular esperavam. Agora ela roda à parte.

**Esteira mais firme.** Pedir o mesmo álbum duas vezes vira um pedido só (antes o segundo apagava os arquivos do
primeiro). O celular pode fazer vários pedidos seguidos (antes vinha "uma busca a cada 5 segundos"); as buscas
que esperam vez começam assim que podem, as mais antigas primeiro.

**Bibliotecas grandes.** Testado com 50 mil faixas no computador e 20 mil no celular:
- computador: montar o pacote do celular caiu de ~13 min para ~19 s; a fila de reprodução é gravada fora da
  tela (sem engasgos); ao abrir, o app revê a coleção sozinho e o Início mostra o andamento;
- celular: pastas que não mudaram não são relidas a cada abertura (revisão sem mudanças de ~95 s para ~1 s;
  primeira leitura de ~2 min para ~30 s). Pastas mexidas nas últimas 24 h sempre são relidas.

**Páginas de álbum, artista e faixa:** sem o fio fino no meio do fundo.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular com a
1.0.1 ou mais nova, o próprio app avisa (Início ou Configurações › Atualizações); vindo da 1.0.0, instale o
`Audiophile-1.0.4.apk` por cima.

## English

**PC: the pipeline no longer freezes everything else.** The scan for new music held the database until it
finished, so the screen, the pipeline and the phone waited. It now runs on its own.

**Sturdier pipeline.** Requesting the same album twice becomes a single request (the second one used to delete
the first one's files). The phone can send several requests in a row (it used to get "one search every 5
seconds"); queued searches start as soon as they can, oldest first.

**Large libraries.** Tested with 50,000 tracks on the PC and 20,000 on the phone:
- PC: building the phone package went from ~13 min to ~19 s; the play queue is saved off the UI thread (no
  stutters); on launch the app rescans the library by itself and Home shows the progress;
- phone: unchanged folders aren't relisted on every launch (no-change rescan from ~95 s to ~1 s; first scan
  from ~2 min to ~30 s). Folders touched in the last 24 h are always relisted.

**Album, artist and track pages:** no more thin line across the background.

**Install:** on the PC, the update shows up in Settings › System (or download the zip). On a phone with 1.0.1 or
newer, the app itself tells you (Home or Settings › Updates); coming from 1.0.0, install `Audiophile-1.0.4.apk`
over it.
