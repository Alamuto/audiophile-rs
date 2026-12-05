# Análise do Antra (05/12/2026)

O usuário pediu: analisar o `Antra-main` função por função, achar o que repete o que já temos, e dizer o que
é útil e como melhora o projeto. Este documento é a resposta. O apêndice `ANTRA-FUNCOES.md` lista as **1.902
funções e classes** dos **111 módulos** (88 em Python e 23 em Go; testes e o frontend web ficaram fora), cada
uma sob o veredito do seu módulo.

## O que é o Antra

O Antra é um app de computador (Python, com interface em Go/Wails e Svelte) que pega um link do Spotify,
Apple Music, Amazon, Tidal, Qobuz, Deezer ou YouTube e entrega arquivos FLAC/ALAC/AAC/MP3 etiquetados numa
pasta `Artista/Álbum`. São 64.511 linhas de Python e 15.896 de Go.

O núcleo dele é **baixar o áudio dos serviços pagos de streaming**. Ele faz isso de três formas:
- servidores "espelho" privados (`tidal_mirror`, `qobuz_mirror`, `deezer_mirror`), cujos endereços chegam
  por um manifesto em caminho secreto (`endpoint_manifest.py`) ou por um Gist "premium" (`premium.py`);
- token de conta do Deezer (ARL) com decriptação Blowfish (`sources/deezer.py`);
- decriptação AES-CTR do DRM CENC do Apple Music e da Amazon (`utils/cenc.py`, `sources/apple.py`,
  `sources/amazon.py`).

## Duas barreiras antes de qualquer porte

1. **Licença.** O Antra é **Elastic License 2.0**, que não é compatível com a GPL-3.0-or-later do Audiophile
   (decisão A18). Nenhuma linha dele entra no nosso código. O que entra são ideias, regras e números
   medidos, reescritos do zero em Rust a partir da documentação pública de cada serviço.
2. **A parte de download.** Contornar DRM e usar contas compartilhadas dos serviços pagos não entra no
   Audiophile, nem como plugin. O Audiophile continua obtendo música pelo Soulseek (R3) e pela biblioteca do
   usuário. Os módulos dessa parte ficam no veredito "não adotar".

## Vereditos

- **Adotar a ideia**: traz algo que não temos e vale a pena reescrever.
- **Já temos**: repete algo do Audiophile Python (app3), da R1/R2 em Rust ou do plano, igual ou pior.
- **Não adotar**: fora do produto (download de streaming, DRM, APIs privadas) ou sem valor para nós.

### Letras e metadados: o que mais interessa

| Módulo | Veredito | Por quê |
|---|---|---|
| `utils/lyrics.py` (659) | **adotar a ideia** (R2.6) | a melhor parte do Antra. `fetch` nunca se contenta com letra sem tempo enquanto houver fonte não consultada; `_candidate_is_plausible` recusa letra de outra gravação (menos de 3 linhas com tempo, ou último tempo mais de 30 s além do fim da faixa); `_is_unreachable` separa "host fora do ar" (pula as outras consultas ao mesmo host) de "respondeu que não tem"; erro de rede não grava "sem letra" no cache; o LRCLIB é consultado em 4 formas (com álbum, sem álbum, busca, título simplificado). Diferença nossa: o Antra achata as letras palavra por palavra em linhas; o Audiophile guarda o tempo de cada palavra (as "letras ricas" da R2.4) |
| `utils/lyrics_cache.py` (154) | **adotar a ideia** (R2.6) | chave pelo ISRC, e na falta dele título+artista+duração; resultado negativo expira. Entra como tabela no `core-store`, não como outro SQLite |
| `utils/matching.py` (478) | **adotar a ideia** (R2.6, depois R3 e R4) | `version_markers` e `designator_mismatch` impedem que "Música (Ao vivo)", "(Instrumental)" ou "(Remix X)" casem com a original, a maior causa de casamento errado; `artist_match_score` separa os artistas de um crédito e reconhece bandas de tributo; `duration_close` tem tolerância que cresce com a duração. Serve às letras, ao MusicBrainz e ao ranqueamento do Soulseek |
| `utils/audio_verify.py` (284) | **adotar a ideia** (R4) | confere se o arquivo baixado é mesmo a gravação pedida: impressão Chromaprint do arquivo contra a prévia gratuita de 30 s (Deezer pelo ISRC, iTunes com título, artista e duração conferidos), deslizando uma sobre a outra. Os números medidos (mesma gravação até 0,151 de erro de bits; música diferente a partir de 0,401; limite 0,35) são fatos e servem de ponto de partida. Nós fazemos a impressão com `rusty-chromaprint`, sem o `fpcalc` |
| `core/metadata_enricher.py` (920) | **adotar a ideia, em parte** (R2.6 e R4) | a ordem (dados da origem → Deezer público → iTunes Search → MusicBrainz → letras → capa maior) e a regra "só preenche lacunas, nunca sobrescreve". `_clean_search_title` tira "(Remaster 2011)", "(Dolby Atmos)" só da consulta. `_upgrade_artwork` (capa de 3000×3000 do iTunes) vira opção da R4. Para nós o MusicBrainz vem primeiro, porque é a fonte com IDs estáveis |
| `core/musicbrainz_fetcher.py`, `utils/musicbrainz.py` | **já temos** | o `enricher.py` do app3 faz mais (MBIDs, AcoustID, cache, limite de 1 pedido/s, revisão); vai para o `core-meta` |
| `core/isrc_enricher.py`, `core/isrc_cache.py` | **não adotar** | pega o ISRC por um token anônimo do web player do Spotify (TOTP), uma API privada. Para nós o ISRC vem das tags, do MusicBrainz ou do AcoustID |
| `utils/deezer_lyrics.py` | **não adotar** | letras por uma conta Deezer compartilhada num espelho |
| `utils/replaygain.py` (282) | **já temos** | o player lê ReplayGain desde a R2.1 e o app3 mede; a medição BS.1770 vai para a R4, nativa, sem ffmpeg |
| `utils/tagger.py` (1059) | **já temos** | leitura com `lofty` na R1; gravação na R2.5 (avaliações) e R4. Duas ideias anotadas: proveniência no arquivo (`_write_antra_provenance`) e `.lrc` ao lado do áudio para outros players (`_write_lyrics_sidecars`), ambas opcionais |
| `utils/sidecars.py` (553) | **adotar a ideia** (R4, opcional) | `.cue`, `.nfo` e `.json` por pasta, com a regra de só escrever numa pasta que a importação cobriu inteira (`filter_to_covered`) |

### Biblioteca e organização

| Módulo | Veredito | Por quê |
|---|---|---|
| `utils/library_maintenance.py` (505) | **adotar a ideia** (R4, curadoria) | acha álbuns e faixas duplicados por chaves de identidade (ISRC, título+artista, título+artista+álbum) e escolhe qual manter: **nunca o MP3 no lugar do FLAC**, depois o que está na pasta certa, depois o mais antigo. A biblioteca real tem duplicatas (a busca por "peg" mostra a mesma faixa duas vezes). Para nós a remoção vai para a lixeira, que já é o modelo da R4 |
| `utils/library_index.py` (246) | **já temos** | cache por caminho, `mtime` e tamanho: é o que a varredura incremental da R1 já faz. Ideia anotada: `compute_logic_version` invalida o cache quando a regra que gera as chaves muda |
| `utils/organizer.py` (1547) | **já temos** | pastas `Artista/Álbum`, multidisco, deduplicação: importação organizada do app3, que vai para a R4 |
| `antra_shared/filename_prefs.py` (864) | **já temos** | modelos de nome de arquivo; o app3 tem `rename_pattern`. Ideia anotada: só oferecer marcadores que algum campo de fato preenche |
| `utils/longpath.py` (92) | **já temos** | caminhos longos no Windows; o Rust já usa `\\?\` quando precisa. Fica um teste para isso na R4 |
| `utils/playlist_export.py` (346) | **adotar a ideia** (R2.5) | exportar playlist em M3U8, XSPF, CSV, JSON e TXT |
| `utils/playlist_import.py`, `playlist_import.go` | **adotar a ideia** (R2.5) | importar M3U/CSV e mostrar o que falta na biblioteca |
| `playlist_orphans.go` | **já temos** | arquivos que saíram da playlist; a remoção propagada com lixeira da R4 cobre isso |
| `utils/transcoder.py` (341) | **já temos** | conversão com perfis do app3 (R4) |
| `utils/cleanup.py`, `utils/fsutil.py`, `utils/inspector.py` | **já temos** | escrita atômica e limpeza de temporários já estão no `core-store` e na sessão |
| `utils/post_command.py` (379) | **adotar a ideia** (R4) | rodar um comando do usuário depois de importar (para Navidrome, Plex ou um script), com os caminhos como argumentos e nunca por uma shell |

### Análise de áudio

| Módulo | Veredito | Por quê |
|---|---|---|
| `spectrum.go` (593) | **adotar a ideia** (R4, FLAC falso) | o veredito "lossy" exige três sinais juntos: o corte é abrupto, está onde um codificador poria, e cai no piso digital. Os níveis medidos (MP3 320 cai a −98 dB, MP3 128 a −91 dB, um master de 96 kHz a −85 dB) separam o corte de codificador do *roll-off* de masterização. O resultado sempre diz a confiança e pode dizer "inconclusivo". É melhor que o detector por limiar fixo |
| `analyzer.go` (690) | **já temos** | estatísticas pelo ffmpeg e leitura de LRC; nós decodificamos com `symphonia` |
| `artwork_theme.go` (599) | **já temos** | cor da capa em OKLCH, igual à R2.2. Ideia anotada: `artMaxChroma` limita a croma ao gamut sRGB para cada luminosidade, em vez de cortar o RGB (o nosso `de_oklab` corta); vale para o acento ficar fiel na R2.7 |
| `custom_theme.go` (310) | **adotar a ideia** (R2.7) | tema montado por base + acento escolhidos de uma tabela; entra nos pacotes de tema |

### Motor, serviços e janela

| Módulo | Veredito | Por quê |
|---|---|---|
| `core/engine.py`, `core/service.py`, `core/resolver.py`, `json_cli.py`, `__main__.py`, `core/control.py`, `core/events.py`, `core/models.py`, `core/config.py`, `core/exceptions.py`, `utils/config.py` | **já temos** | orquestração, eventos, configuração e linha de comando: `engine` e `core-*` da R1. O `resolver` é a cascata de fontes de streaming, que não adotamos |
| `core/provider_stats.py` (165) | **adotar a ideia** (R4) | memória de quem entregou e quem falhou, ordenando as fontes por sucesso recente. Para nós: os usuários do Soulseek no ranqueamento e o download automático |
| `download_queue.go`, `download_queue_app.go` | **já temos** | fila de downloads; a do Soulseek é da R3 |
| `utils/logging_setup.py`, `log_export.go` (328) | **adotar a ideia** (R7) | exportar o log para um relatório de erro, **com segredos e caminhos pessoais apagados** (`log_export.go` redige tokens) |
| `network_diagnostic.go` (584) | **adotar a ideia** (R5) | diagnóstico de rede legível (DNS, TLS, host fora do ar) com mensagens em linguagem simples (`mirror_http.py` faz o mesmo para erros). Serve ao "acesso de qualquer rede" |
| `app.go`, `app_backend.go`, `main.go`, `proc_unix.go`, `proc_windows.go`, `runtime_assets_*.go`, `utils/runtime.py`, `build_desktop.py`, `packaging/flatpak/*` | **não adotar** | casca Wails que sobe um processo Python; nós somos um binário só |
| `player_library.go`, `preview.go`, `release_preview.go`, `external_link.go` | **não adotar** | servidor HTTP local para o player web e prévias de lojas; o nosso player é nativo |
| `device_login.go`, `support_status.go` | **não adotar** | login de apoiador e estado de licença |
| `tools/fetch_fpcalc.py` | **não adotar** | baixa o binário `fpcalc`; usamos `rusty-chromaprint` |

### Links, catálogos e streaming

| Módulo | Veredito | Por quê |
|---|---|---|
| `core/spotify_auth.py` (289), `core/spotify_library.py` (857), `cli/spotify_cli.py` | **adotar a ideia** (R4) | login OAuth PKCE na API **oficial** do Spotify com a conta do próprio usuário para ler as playlists e músicas curtidas dele. Para nós vira uma **lista de desejos**: o que falta na biblioteca vai para a busca do Soulseek (R3/R4) |
| `sources/odesli.py` (698), `sources/link_aggregators.py` | **adotar a ideia** (R4) | API pública do song.link: de um link de qualquer serviço chega aos IDs dos outros e ao ISRC. Entra na lista de desejos por link |
| `core/spotify.py`, `core/spotify_fetcher.py`, `core/apple_fetcher.py`, `core/amazon_music_fetcher.py`, `core/soundcloud_fetcher.py`, `core/youtube_music_fetcher.py`, `core/external_music_fetcher.py`, `core/track_collector.py`, `core/discovery.py`, `core/availability.py` | **não adotar**, salvo a lista de faixas | tiram a lista de faixas de páginas dos serviços. Só a leitura de playlist pública pela API oficial vale, e já está acima |
| `core/spotify_partner.py`, `core/spotfetch_fetcher.py`, `core/apple_library.py` | **não adotar** | APIs privadas do web player e terceiros |
| `core/podcast.py` (1138) | **não adotar** | baixa podcasts do Spotify |
| `sources/amazon.py`, `sources/apple.py`, `sources/deezer.py`, `sources/deezer_mirror.py`, `sources/qobuz.py`, `sources/qobuz_mirror.py`, `sources/tidal.py`, `sources/tidal_mirror.py`, `sources/hifi.py`, `sources/jiosaavn.py`, `sources/netease.py`, `sources/youtube.py`, `sources/base.py` | **não adotar** | download dos serviços de streaming (espelhos, contas compartilhadas, decriptação) |
| `utils/cenc.py`, `core/endpoint_manifest.py`, `core/premium.py`, `utils/mirror_http.py` | **não adotar** | decriptação de DRM e endereços secretos dos espelhos |
| `sources/soulseek.py` (1031), `utils/slskd_manager.py`, `utils/slskd_onboarding.py` | **já temos** | o Antra usa o `slskd` por HTTP; o Audiophile tem o protocolo embutido (prova 3 da R0, R3). A pontuação de candidatos (formato, bits, taxa, nome) já existe no ranqueamento do app3 |

## Como o Antra melhora o Audiophile

1. **Letras sincronizadas em segundo plano**, com as regras do `lyrics.py`: preferir sincronizada, recusar
   letra de outra gravação, não insistir em host fora do ar, não lembrar "sem letra" depois de erro de rede.
2. **Casamento mais preciso** (`matching.py`): ao vivo, instrumental, remix e tributo deixam de casar com a
   original. Melhora letras, MusicBrainz e o ranqueamento do Soulseek ao mesmo tempo.
3. **Verificação pelo som** (`audio_verify.py`): um download do Soulseek com as tags certas e o áudio errado é
   pego antes de entrar na biblioteca.
4. **FLAC falso com confiança** (`spectrum.go`): três sinais e "inconclusivo" em vez de acusar à toa.
5. **Duplicatas** (`library_maintenance.py`): achar e consolidar, sem nunca trocar o FLAC pelo MP3.
6. **Lista de desejos por link**: playlists do Spotify do próprio usuário, ou qualquer link via song.link,
   viram buscas no Soulseek do que falta.
7. Pequenos: exportar e importar playlists, comando depois da importação, `.cue`/`.nfo`/`.json`, log com
   segredos apagados, diagnóstico de rede legível, croma limitada ao gamut.

O que o Antra **não** muda: o motor de áudio, a biblioteca, a varredura, a organização, a conversão e o
MusicBrainz, que já temos iguais ou melhores (nativos, sem ffmpeg nem fpcalc, num binário só).

## Onde cada coisa entra no roteiro

| Etapa | O que entra |
|---|---|
| R2.5 | exportar e importar playlists (M3U8, XSPF, CSV, JSON, TXT) |
| R2.6 | `core-meta` com tarefas em segundo plano: letras (LRCLIB), casamento preciso, metadados por ID (MusicBrainz, Cover Art Archive), imagens de artista |
| R2.7 | temas por base + acento; croma limitada ao gamut |
| R4 | verificação pelo som, FLAC falso com confiança, AcoustID em segundo plano com revisão, duplicatas, memória de fontes, lista de desejos por link, `.cue`/`.nfo`/`.json`, comando depois da importação, capa de 3000 px |
| R5 | diagnóstico de rede legível |
| R7 | exportar log com segredos apagados |
