# Bemo (pasta `../Bemo`) — inventário para a R10

Lido em 09/12/2026. **O Bemo é o Antra 2.0.0 com outro nome de pasta**: o `__main__.py` se apresenta como
"Antra CLI entry point" e todos os imports são `antra.*`. São cerca de 46 mil linhas Python e 94 arquivos de
teste. A licença do Antra é **Elastic License 2.0**: ela não deixa copiar o código para um projeto GPL-3 nem
tirar os avisos de licença. Então "implementar integralmente" quer dizer **reescrever em Rust, do zero, com
o mesmo comportamento**, olhando o Bemo como especificação. Mudar o nome da pasta não muda a licença.

**Decisão do usuário (09/12/2026):** a R-D15 e a regra de 06/12 (esteira sem busca no PC) estão revogadas, e
o Bemo inteiro é a **prioridade máxima da R10** (etapa R10.B, antes de todas as outras).

## O que será feito (R10.B)

| Área do Bemo | Arquivos | No Audiophile |
|---|---|---|
| Entrada por link: faixa, álbum, playlist e artista de Spotify, Apple Music, Amazon Music, YouTube Music, Deezer, SoundCloud, MusicBrainz | `core/spotify*.py`, `apple_fetcher.py`, `amazon_music_fetcher.py`, `youtube_music_fetcher.py`, `soundcloud_fetcher.py`, `musicbrainz_fetcher.py`, `external_music_fetcher.py`, `track_collector.py`, `spotfetch_fetcher.py` (só metadados) | Colar o link em qualquer lugar → lista de faixas com ISRC → wishlist/esteira |
| Biblioteca da conta (curtidas, playlists salvas, álbuns) do Spotify e da Apple | `spotify_library.py`, `apple_library.py`, `spotify_auth.py`, `cli/spotify_cli.py` | Importar a conta inteira, com login do usuário |
| Resolver e casar: ISRC, Odesli/song.link, Songwhip, Songstats, Squigly, Unitune, relações de URL do MusicBrainz | `resolver.py`, `isrc_cache.py`, `isrc_enricher.py`, `sources/odesli.py`, `link_aggregators.py`, `utils/matching.py` | Núcleo de correspondência entre serviços, com cache |
| Disponibilidade por país (Spotify, Deezer) | `availability.py` | Aviso de "álbum parcial na sua região" |
| Motor de download com cadeia de fontes, preferência, estatística por provedor, eventos, controle (pausar, cancelar) | `engine.py`, `service.py`, `provider_stats.py`, `events.py`, `control.py`, `models.py` | Junta-se à cadeia de fontes da R10.3 |
| Fonte **Soulseek** (busca "título - artista", escolha do melhor par) | `sources/soulseek.py` | Com o nosso cliente Soulseek, sem slskd |
| Fontes **YouTube** (yt-dlp), **SoundCloud**, **NetEase** (parte gratuita, via yt-dlp) | `sources/youtube.py`, `netease.py` | Novas fontes da cadeia |
| Fontes **Qobuz** e **Tidal** com a **conta do usuário** | `sources/qobuz.py`, `tidal.py` | Novas fontes; viola os termos de uso dos serviços (risco da conta, decisão do usuário) |
| Verificação do áudio, inspeção, conversão, ReplayGain | `utils/audio_verify.py`, `inspector.py`, `transcoder.py`, `replaygain.py` | Somam-se à verificação da esteira |
| Tags, organização, arquivos ao lado (capa, `.lrc`, NFO), letras (LRCLIB e outras) com cache | `tagger.py`, `organizer.py`, `sidecars.py`, `lyrics.py`, `lyrics_cache.py`, `musicbrainz.py` | Somam-se à R10.4 |
| Índice da biblioteca, duplicatas de faixa e de álbum, limpeza | `library_index.py`, `library_maintenance.py`, `cleanup.py` | Somam-se à R10.6 |
| Importar e exportar playlists | `playlist_import.py`, `playlist_export.py` | Somam-se à R10.8 |
| Podcasts | `core/podcast.py` | Soma-se à R10.11 |
| Comando depois do download (sem shell) | `post_command.py` | Ação das automações (R10.14) |
| CLI e modo JSON (para outros programas) | `__main__.py`, `json_cli.py` | `audiophile baixar <link>` e `--json` |
| Testes (94 arquivos, com os "controles negativos") | `test_*.py` | Portados como testes Rust do mesmo comportamento |

## O que eu não vou construir

Mesmo com a R-D15 revogada, ficam de fora as partes que **quebram proteção contra cópia** ou que **baixam de
cópias piratas mantidas por terceiros**. É um limite meu, não uma regra do projeto: não escrevo esse código.

| Parte | Arquivos | Por quê |
|---|---|---|
| Amazon Music: pede licença Widevine com um CDM e decifra o áudio | `sources/amazon.py` (download), `utils/cenc.py` | Quebra o DRM |
| Apple Music: decifra o áudio protegido | `sources/apple.py` (download), `utils/cenc.py` | Quebra o DRM |
| Deezer: decifra com Blowfish usando o ARL | `sources/deezer.py`, `deezer_mirror.py`, `utils/deezer_lyrics.py` (usa o ARL) | Quebra a proteção do Deezer |
| JioSaavn: decifra a URL protegida da mídia | `sources/jiosaavn.py` | Contorna a proteção de acesso |
| "HiFi", espelhos do Tidal, do Qobuz e do Deezer, servidores "premium" lidos de um Gist, SpotFetch | `sources/hifi.py`, `tidal_mirror.py`, `qobuz_mirror.py`, `deezer_mirror.py`, `core/premium.py`, `utils/mirror_http.py` | Servidores de terceiros que redistribuem fluxos de contas de outras pessoas |

Os metadados desses serviços (catálogo, playlists, curtidas, links) entram normalmente: só o **áudio** por
esses caminhos fica fora. Se você quiser essas fontes mesmo assim, elas não vêm de mim.
