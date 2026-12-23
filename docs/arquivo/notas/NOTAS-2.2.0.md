# Audiophile 2.2.0

## Português

O celular volta a se conectar ao PC sozinho, e o PC ganhou uma revisão de tela inteira, playlists que se consertam sozinhas, letras melhores, "Mais tocadas" do artista e pedidos de álbum por link.

### Antes e depois

| | Antes (2.1.1) | Agora (2.2.0) |
|---|---|---|
| Celular longe do PC (4G, troca de rede) | Ficava preso em "Conectando" para sempre, refazendo a conexão ~20 vezes por segundo; só fechar o app resolvia | Tenta com prazo que anda e limite de 90 s; depois de 20 s sem PC, mostra o PC fora e segue tentando |
| Faixa que não está no celular, sem PC | Parecia tocável, esperava e falhava | Fica cinza com a nuvem cortada; a fila pula para as baixadas |
| Chave do celular ilegível | Uma chave nova era gravada por cima (pareamento perdido) | Nunca troca por cima; o arquivo estragado fica guardado à parte |
| PC e celular em versões diferentes | Nenhum aviso | "Atualize o app do celular/PC" |
| Economia de bateria segurando a sincronia | Silêncio | Aviso com o botão "Deixar o app sincronizar" |
| Faixa de playlist que sumiu do disco | "Não encontrada", só dava para tirar | Ao abrir a playlist, procura na coleção a mesma música na melhor qualidade e religa (sem copiar arquivo); manual também, com desfazer |
| Letras | Só a que já havia | "Procurar letras" em massa e por faixa, sincronizada primeiro, plugins antes das fontes abertas, com progresso e cancelar |
| Página do artista | Só o que você tem | "Mais tocadas", inclusive as que faltam, com "Baixar" (plugins primeiro, Soulseek depois) |
| Álbum ou artista numa lista de faixas | Às vezes não abria | Abre de qualquer lista (playlist, Faixas, fila, busca, Início) |
| Link de álbum na Esteira | O plugin de links recusava; o pedido ia para o Soulseek | O link vira a lista de faixas e cada uma é pedida; o que faltar vira "Completar:" |
| Soulseek sem conta | O pedido dizia "vai para o Soulseek" e parava | "Esperando o Soulseek", botão "Configurar o Soulseek", retoma sozinho |
| Copiar arquivos para a pasta da coleção | Uma releitura a cada meio segundo | Uma releitura só, quando tudo acalma; programas e zips não disparam nada |
| Plugins do Flacora (`.fext`) com navegador | Não achavam o navegador | Ficha do navegador com `home_env` e `home_layout`; lápis "Editar a ficha" para qualquer ficha |
| Tela no tamanho mínimo, texto longo | 225 problemas de layout achados pela bancada | 8 |
| Configurações | Destaque fora do lugar, rótulos quebrando letra por letra | No lugar; o controle desce quando falta espaço |
| Aba marcada | "Início" ficava marcada em outras telas | A aba é sempre a da tela aberta |
| Aviso de erro | Texto técnico parado cobrindo botões | Texto humano, some em 8 s, numa faixa própria |
| Idiomas | Espanhol e inglês misturavam palavras | 24 idiomas completos |
| Teclado | — | Recentes no Ctrl K, folha de atalhos no Ctrl /, foco visível só no teclado, "Desfazer" ao tirar faixas |
| "Sua biblioteca" | Só um título | Leva ao Início; o Início ganhou o chip "Faixas" com filtros |

### Para quem mexe no código

- Bancada de testes da interface (só no código aberto, nunca nos pacotes): ações por nome, mundo falso, galeria de capturas e `tools/dev/antes-de-enviar.ps1`.
- Testes, exemplos e bancada só escutam no loopback: o firewall do Windows não pergunta mais nada durante os testes.

**Instalar:** no computador, a atualização aparece em Configurações › Sistema (ou baixe o zip). No celular, o próprio app avisa, ou instale o `Audiophile-2.2.0.apk` por cima. Se o celular estiver preso em "Conectando", force a parada do app (Configurações › Apps › Audiophile) antes de atualizar.

## English

The phone reconnects to the PC on its own again, and the PC gets a full screen review, playlists that repair themselves, better lyrics, an artist's "Top tracks" and album requests by link.

### Before and after

| | Before (2.1.1) | Now (2.2.0) |
|---|---|---|
| Phone away from the PC (4G, network changes) | Stuck on "Connecting" forever, rebuilding the connection ~20 times a second; only closing the app helped | Retries with a moving deadline and a 90 s cap; after 20 s without the PC it shows the PC as away and keeps trying |
| Track not on the phone, no PC | Looked playable, waited and failed | Greyed out with a crossed cloud; the queue skips to downloaded tracks |
| Unreadable phone key | A new key was written over it (pairing lost) | Never overwritten; the broken file is kept aside |
| PC and phone on different versions | No warning | "Update the phone/PC app" |
| Battery saver holding sync back | Silence | A notice with an "Let the app sync" button |
| Playlist track gone from disk | "Not found", could only be removed | When the playlist opens, the collection is searched for the same song in the best quality and relinked (no file copied); also manual, with undo |
| Lyrics | Only what was there | "Find lyrics" in bulk and per track, synced first, plugins before open sources, with progress and cancel |
| Artist page | Only what you own | "Top tracks", including missing ones, with "Download" (plugins first, then Soulseek) |
| Album or artist in a track list | Sometimes did not open | Opens from any list (playlist, Tracks, queue, search, Home) |
| Album link in the Pipeline | The link plugin refused it; the request went to Soulseek | The link becomes the track list and each track is requested; what is missing becomes "Complete:" |
| Soulseek without an account | The request said "going to Soulseek" and stalled | "Waiting for Soulseek", a "Set up Soulseek" button, resumes by itself |
| Copying files into the collection folder | A rescan every half second | One rescan when everything settles; programs and zips trigger nothing |
| Flacora plugins (`.fext`) needing a browser | Could not find the browser | Browser manifest with `home_env` and `home_layout`; "Edit manifest" pencil for any manifest |
| Smallest window, long text | 225 layout problems found by the test bench | 8 |
| Settings | Misplaced highlight, labels wrapping letter by letter | In place; the control moves down when space runs out |
| Selected tab | "Home" stayed selected on other screens | The tab always matches the open screen |
| Error notice | Technical text stuck over buttons | Human text, gone in 8 s, in its own strip |
| Languages | Spanish and English mixed words | 24 complete languages |
| Keyboard | — | Recents in Ctrl K, shortcut sheet on Ctrl /, focus ring only for the keyboard, "Undo" when removing tracks |
| "Your library" | Just a title | Goes to Home; Home gained a "Tracks" chip with filters |

### For developers

- Interface test bench (open source only, never in the packages): actions by name, fake world, screenshot gallery and `tools/dev/antes-de-enviar.ps1`.
- Tests, examples and the bench only listen on loopback: the Windows firewall no longer asks anything during tests.

**Install:** on the computer, the update appears in Settings › System (or download the zip). On the phone, the app itself tells you, or install `Audiophile-2.2.0.apk` over the old one. If the phone is stuck on "Connecting", force-stop the app (Settings › Apps › Audiophile) before updating.
