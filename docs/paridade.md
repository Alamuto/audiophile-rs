# Matriz de paridade

Gerada por `tools/paridade.py` a partir do código dos apps atuais. Uma linha por configuração ou
funcionalidade. Estados:

- **pendente**: ainda por fazer;
- **feita**: pronta, com o teste que prova na nota;
- **absorvida**: o mecanismo some e o efeito fica (seção 5.6 do plano);
- **descartada**: obsoleta em 2026, podada de propósito, com a justificativa na nota. Critério: só sai o
  que ninguém espera de um app de música e Soulseek moderno (herança do IRC, opções da janela GTK,
  contornos de defeitos antigos). Na dúvida, fica. Autorizado pelo usuário em 04/12/2026; reverter é
  trocar o estado no CSV.

Nenhuma fase termina com linha pendente da própria fase.

**Total: 616 linhas.** Edite o estado e a nota em `paridade.csv`; rodar o script de novo preserva
o que foi marcado.

## Por fase

| Fase | Linhas |
|---|---|
| R2 — Player | 177 |
| R3 — Soulseek | 190 |
| R3s — Soulseek social | 41 |
| R4 — Esteira | 106 |
| R5 — Rede e sync | 24 |
| R6 — Celular | 69 |
| R7 — Acabamento | 2 |
| R8 — Migração | 5 |
| pós-R9 — Depois do aceite | 2 |

## Por origem

| Origem | Linhas | Pendentes | Feitas | Absorvidas | Descartadas |
|---|---|---|---|---|---|
| dopamine | 186 | 3 | 125 | 55 | 3 |
| nicotine | 233 | 0 | 119 | 96 | 18 |
| auxio | 69 | 0 | 53 | 15 | 1 |
| audiophile | 56 | 2 | 41 | 13 | 0 |
| hub | 63 | 0 | 41 | 22 | 0 |
| syncthing | 6 | 0 | 6 | 0 | 0 |
| tailscale | 3 | 0 | 3 | 0 | 0 |

## Descartadas

| ID | Item | Por quê |
|---|---|---|
| `DOP-trackspagecolumnsorder` | `tracksPageColumnsOrder` | a ordem das colunas segue a leitura (título primeiro, duração no fim); só a visibilidade muda |
| `DOP-showsquareimages` | `showSquareImages` | a forma diz o tipo: capas quadradas, pessoas redondas; uma regra só no app inteiro |
| `DOP-usecompactyearview` | `useCompactYearView` | sem cabeçalhos de ano: o ano já aparece sob cada capa, e a ordem por ano agrupa sozinha |
| `NIC-words-censored` | `words.censored` | censura das próprias mensagens; uso raríssimo, filtro de palavras-chave cobre |
| `NIC-words-autoreplaced` | `words.autoreplaced` | substituição automática de palavras no chat; o corretor do sistema cobre |
| `NIC-words-censorwords` | `words.censorwords` | liga a censura acima (descartada) |
| `NIC-words-replacewords` | `words.replacewords` | lista da substituição automática de palavras (descartada) |
| `NIC-ui-spellcheck` | `ui.spellcheck` | o campo de texto do GPUI não tem corretor; o do sistema não chega lá |
| `NIC-ui-tabmain` | `ui.tabmain` | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabrooms` | `ui.tabrooms` | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabprivate` | `ui.tabprivate` | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabinfo` | `ui.tabinfo` | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabbrowse` | `ui.tabbrowse` | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabsearch` | `ui.tabsearch` | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-speechenabled` | `ui.speechenabled` | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-speechprivate` | `ui.speechprivate` | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-speechrooms` | `ui.speechrooms` | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-speechcommand` | `ui.speechcommand` | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-reverse-file-paths` | `ui.reverse_file_paths` | caminhos aparecem como trilha (Banda › Disco), sem inverter |
| `NIC-urls-protocols` | `urls.protocols` | manipuladores de protocolo por app; o sistema abre os links |
| `NIC-ctcp-enable` | `ctcp.enable` | CTCP é herança do IRC (respostas de versão/ping por chat); clientes atuais ignoram |
| `AUX-force-reload-workaround` | `force_reload_workaround` | contorno de um defeito antigo do Android; a biblioteca nova não precisa |

## dopamine

| ID | Tipo | Item | Fase | Estado | Nota |
|---|---|---|---|---|---|
| `DOP-language` | configuração | `language` | R2 | feita | R7.12: PT-BR e inglês (Fluent, troca na hora, os dois apps); R8.10: os outros 23 do Dopamine traduzidos por máquina, marcados "a revisar" (árabe, persa e hebraico só no celular; questionário R8 11) |
| `DOP-checkforupdates` | configuração | `checkForUpdates` | R8 | feita | R8.8: Configurações › Sistema › "Procurar versões novas ao abrir" (`[atualizacoes] verificar`); a migração traz o valor do Dopamine |
| `DOP-checkforupdatesincludesprereleases` | configuração | `checkForUpdatesIncludesPreReleases` | R8 | feita | R8.8: "Incluir pré-lançamentos" (`[atualizacoes] pre_lancamentos`); a migração traz o valor |
| `DOP-usesystemtitlebar` | configuração | `useSystemTitleBar` | R2 | feita | interface.barra_do_sistema (Aparência > Tema), vale ao reabrir |
| `DOP-fontsize` | configuração | `fontSize` | R2 | feita | interface.tamanho_texto (90–125%) |
| `DOP-theme` | configuração | `theme` | R2 | feita | interface.tema + pacotes de tema (R2.7b) |
| `DOP-showwelcome` | configuração | `showWelcome` | R2 | feita | boas-vindas na primeira execução (R2.7c) |
| `DOP-followsystemtheme` | configuração | `followSystemTheme` | R2 | feita | tema "sistema" acompanha claro/escuro do Windows |
| `DOP-uselightbackgroundtheme` | configuração | `useLightBackgroundTheme` | R2 | feita | tema "claro" |
| `DOP-followsystemcolor` | configuração | `followSystemColor` | R2 | feita | acento "sistema" lê a cor de destaque do Windows |
| `DOP-followalbumcovercolor` | configuração | `followAlbumCoverColor` | R2 | feita | interface.cor_da_capa (acento k-means em OKLab) |
| `DOP-skipremovedfilesduringrefresh` | configuração | `skipRemovedFilesDuringRefresh` | R2 | absorvida | sempre: faixas tiradas da coleção ficam em faixas_removidas e a varredura não as traz de volta (teste removida_da_colecao_fica_lembrada) |
| `DOP-downloadmissingalbumcovers` | configuração | `downloadMissingAlbumCovers` | R2 | feita | servicos.baixar_capas (Cover Art Archive) |
| `DOP-showartistimages` | configuração | `showArtistImages` | R2 | feita | servicos.imagens_de_artistas (Wikidata/Commons) |
| `DOP-showartistimagesasbackground` | configuração | `showArtistImagesAsBackground` | R2 | absorvida | sempre: a página do artista usa a foto desfocada de fundo quando há foto |
| `DOP-showallfoldersincollection` | configuração | `showAllFoldersInCollection` | R2 | absorvida | toda pasta configurada é da coleção; tirar uma é remover a pasta (as faixas e notas ficam no banco) |
| `DOP-refreshcollectionautomatically` | configuração | `refreshCollectionAutomatically` | R2 | feita | biblioteca.observar_pastas (vigia o disco, calma_ms) |
| `DOP-albumsrightpanewidthpercent` | configuração | `albumsRightPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-foldersleftpanewidthpercent` | configuração | `foldersLeftPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-artistsleftpanewidthpercent` | configuração | `artistsLeftPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-artistsrightpanewidthpercent` | configuração | `artistsRightPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-genresleftpanewidthpercent` | configuração | `genresLeftPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-genresrightpanewidthpercent` | configuração | `genresRightPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-playlistsleftpanewidthpercent` | configuração | `playlistsLeftPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-playlistsrightpanewidthpercent` | configuração | `playlistsRightPaneWidthPercent` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-volume` | configuração | `volume` | R2 | feita | audio.volume, lembrado |
| `DOP-selectedcollectionpage` | configuração | `selectedCollectionPage` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-folderstabopenedfolder` | configuração | `foldersTabOpenedFolder` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-folderstabopenedsubfolder` | configuração | `foldersTabOpenedSubfolder` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-folderstabselectedtrackorder` | configuração | `foldersTabSelectedTrackOrder` | R2 | absorvida | pastas listam as faixas na ordem do disco (número de faixa), como o explorador de arquivos |
| `DOP-albumstabselectedalbum` | configuração | `albumsTabSelectedAlbum` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-albumstabselectedalbumorder` | configuração | `albumsTabSelectedAlbumOrder` | R2 | feita | sessao.ordem_albuns |
| `DOP-albumstabselectedtrackorder` | configuração | `albumsTabSelectedTrackOrder` | R2 | absorvida | faixas do álbum sempre por disco e número |
| `DOP-artiststabselectedartisttype` | configuração | `artistsTabSelectedArtistType` | R2 | feita | sessao.tipo_artista (da faixa, do álbum, todos) |
| `DOP-artiststabselectedartist` | configuração | `artistsTabSelectedArtist` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-artiststabselectedartistorder` | configuração | `artistsTabSelectedArtistOrder` | R2 | absorvida | artistas em ordem alfabética (com prefixos ignorados) e salto por letra |
| `DOP-artiststabselectedalbum` | configuração | `artistsTabSelectedAlbum` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-artiststabselectedalbumorder` | configuração | `artistsTabSelectedAlbumOrder` | R2 | absorvida | álbuns do artista por ano |
| `DOP-artiststabselectedtrackorder` | configuração | `artistsTabSelectedTrackOrder` | R2 | absorvida | faixas do artista por álbum e número |
| `DOP-genrestabselectedgenre` | configuração | `genresTabSelectedGenre` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-genrestabselectedalbum` | configuração | `genresTabSelectedAlbum` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-genrestabselectedgenreorder` | configuração | `genresTabSelectedGenreOrder` | R2 | absorvida | gêneros em ordem alfabética e salto por letra |
| `DOP-genrestabselectedalbumorder` | configuração | `genresTabSelectedAlbumOrder` | R2 | absorvida | álbuns do gênero por ano |
| `DOP-genrestabselectedtrackorder` | configuração | `genresTabSelectedTrackOrder` | R2 | absorvida | faixas do gênero por álbum e número |
| `DOP-enablediscordrichpresence` | configuração | `enableDiscordRichPresence` | R2 | feita | discord.ligado (R2.6) |
| `DOP-enablelastfmscrobbling` | configuração | `enableLastFmScrobbling` | R2 | feita | lastfm.ligado, fila durável (R2.6) |
| `DOP-enablelistenbrainzscrobbling` | configuração | `enableListenbrainzScrobbling` | R2 | feita | listenbrainz.ligado, fila durável (R2.6) |
| `DOP-playliststabselectedplaylistfolder` | configuração | `playlistsTabSelectedPlaylistFolder` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-playliststabselectedplaylist` | configuração | `playlistsTabSelectedPlaylist` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-playliststabselectedplaylistorder` | configuração | `playlistsTabSelectedPlaylistOrder` | R2 | absorvida | árvore de pastas e playlists em ordem alfabética |
| `DOP-playliststabselectedtrackorder` | configuração | `playlistsTabSelectedTrackOrder` | R2 | absorvida | playlists guardadas seguem a ordem manual (arrastar); inteligentes, a ordem da regra |
| `DOP-showiconinnotificationarea` | configuração | `showIconInNotificationArea` | R2 | feita | sistema.icone_na_bandeja |
| `DOP-minimizetonotificationarea` | configuração | `minimizeToNotificationArea` | R2 | feita | sistema.minimizar_para_bandeja |
| `DOP-closetonotificationarea` | configuração | `closeToNotificationArea` | R2 | feita | sistema.fechar_para_bandeja |
| `DOP-invertnotificationareaiconcolor` | configuração | `invertNotificationAreaIconColor` | R2 | feita | sistema.inverter_icone |
| `DOP-showartistspage` | configuração | `showArtistsPage` | R2 | feita | interface.telas_ocultas |
| `DOP-showgenrespage` | configuração | `showGenresPage` | R2 | feita | interface.telas_ocultas |
| `DOP-showalbumspage` | configuração | `showAlbumsPage` | R2 | feita | interface.telas_ocultas |
| `DOP-showtrackspage` | configuração | `showTracksPage` | R2 | feita | interface.telas_ocultas |
| `DOP-showplaylistspage` | configuração | `showPlaylistsPage` | R2 | feita | interface.telas_ocultas |
| `DOP-showfolderspage` | configuração | `showFoldersPage` | R2 | feita | interface.telas_ocultas |
| `DOP-showrating` | configuração | `showRating` | R2 | feita | avaliacao.mostrar_estrelas |
| `DOP-saveratingtoaudiofiles` | configuração | `saveRatingToAudioFiles` | R2 | feita | avaliacao.gravar_nos_arquivos (RATING/POPM) |
| `DOP-trackspagevisiblecolumns` | configuração | `tracksPageVisibleColumns` | R2 | feita | vista.colunas_faixas, também pelo botão direito no cabeçalho |
| `DOP-trackspagecolumnsorder` | configuração | `tracksPageColumnsOrder` | R2 | descartada | a ordem das colunas segue a leitura (título primeiro, duração no fim); só a visibilidade muda |
| `DOP-lastfmusername` | configuração | `lastFmUsername` | R2 | feita | lastfm.usuario |
| `DOP-lastfmpassword` | configuração | `lastFmPassword` | R2 | absorvida | login do Last.fm pelo navegador; o app nunca guarda a senha |
| `DOP-lastfmsessionkey` | configuração | `lastFmSessionKey` | R2 | feita | sessão no cofre do Windows, nunca no config |
| `DOP-listenbrainzusername` | configuração | `listenbrainzUsername` | R2 | feita | listenbrainz.usuario |
| `DOP-listenbrainztoken` | configuração | `listenbrainzToken` | R2 | feita | token no cofre do Windows, campo mascarado |
| `DOP-showlove` | configuração | `showLove` | R2 | feita | avaliacao.mostrar_amei |
| `DOP-showalbumonnowplayingpage` | configuração | `showAlbumOnNowPlayingPage` | R2 | feita | tocando.mostrar_album |
| `DOP-showyearonnowplayingpage` | configuração | `showYearOnNowPlayingPage` | R2 | feita | tocando.mostrar_ano |
| `DOP-downloadartistinformationfromlastfm` | configuração | `downloadArtistInformationFromLastFm` | R2 | absorvida | biografia e foto vêm do MusicBrainz/Wikidata/Wikipedia, sem chave de API |
| `DOP-downloadlyricsonline` | configuração | `downloadLyricsOnline` | R2 | feita | servicos.baixar_letras (LRCLIB) |
| `DOP-showwaveprogress` | configuração | `showWaveProgress` | R2 | feita | interface.barra_onda |
| `DOP-usethicksliders` | configuração | `useThickSliders` | R2 | feita | interface.barras_grossas |
| `DOP-showaudiovisualizer` | configuração | `showAudioVisualizer` | R2 | feita | interface.visualizador |
| `DOP-audiovisualizerstyle` | configuração | `audioVisualizerStyle` | R2 | feita | interface.visualizador_estilo (chamas, linhas, barras) |
| `DOP-audiovisualizerframerate` | configuração | `audioVisualizerFrameRate` | R2 | feita | interface.visualizador_fps |
| `DOP-keepplaybackcontrolsvisibleonnowplayingpage` | configuração | `keepPlaybackControlsVisibleOnNowPlayingPage` | R2 | feita | tocando.controles_sempre |
| `DOP-showstopbutton` | configuração | `showStopButton` | R2 | feita | interface.botao_parar |
| `DOP-albumsdefinedbytitleandartist` | configuração | `albumsDefinedByTitleAndArtist` | R2 | feita | biblioteca.albuns_por = titulo_artista (teste o_que_define_um_album_escolhe_a_chave) |
| `DOP-albumsdefinedbytitle` | configuração | `albumsDefinedByTitle` | R2 | feita | biblioteca.albuns_por = titulo |
| `DOP-albumsdefinedbyfolders` | configuração | `albumsDefinedByFolders` | R2 | feita | biblioteca.albuns_por = pasta |
| `DOP-playbackcontrolsloop` | configuração | `playbackControlsLoop` | R2 | feita | sessao.repetir |
| `DOP-playbackcontrolsshuffle` | configuração | `playbackControlsShuffle` | R2 | feita | sessao.aleatorio |
| `DOP-rememberplaybackstateafterrestart` | configuração | `rememberPlaybackStateAfterRestart` | R2 | feita | interface.lembrar_sessao (fila, posição, faixa) |
| `DOP-artistsplitseparators` | configuração | `artistSplitSeparators` | R2 | feita | biblioteca.separadores_artista |
| `DOP-artistsplitexceptions` | configuração | `artistSplitExceptions` | R2 | feita | biblioteca.nao_separar |
| `DOP-sortprefixes` | configuração | `sortPrefixes` | R2 | feita | biblioteca.prefixos_ordem |
| `DOP-playertype` | configuração | `playerType` | R2 | absorvida | um só player, com modos completa, capa e mini |
| `DOP-fullplayerpositionsizemaximized` | configuração | `fullPlayerPositionSizeMaximized` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-coverplayerposition` | configuração | `coverPlayerPosition` | R2 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `DOP-usegaplessplayback` | configuração | `useGaplessPlayback` | R2 | absorvida | sempre emendado sem intervalo (teste player-gapless); o crossfade é a outra escolha |
| `DOP-usecrossfade` | configuração | `useCrossfade` | R2 | feita | audio.crossfade_s (0 desliga) |
| `DOP-crossfadeduration` | configuração | `crossfadeDuration` | R2 | feita | audio.crossfade_s |
| `DOP-preferredaudiooutputdeviceid` | configuração | `preferredAudioOutputDeviceId` | R2 | feita | audio.dispositivo |
| `DOP-audioequalizerenabled` | configuração | `audioEqualizerEnabled` | R2 | feita | audio.eq_ligado |
| `DOP-audioequalizerpreset` | configuração | `audioEqualizerPreset` | R2 | feita | audio.eq_predefinido |
| `DOP-audioequalizergains` | configuração | `audioEqualizerGains` | R2 | feita | audio.equalizador (10 bandas) |
| `DOP-usereplaygainnormalization` | configuração | `useReplayGainNormalization` | R2 | feita | audio.replaygain |
| `DOP-replaygainmode` | configuração | `replayGainMode` | R2 | feita | audio.replaygain (faixa, álbum, automático) |
| `DOP-replaygainpreamp` | configuração | `replayGainPreAmp` | R2 | feita | audio.preamp_db |
| `DOP-replaygainpreventclipping` | configuração | `replayGainPreventClipping` | R2 | feita | audio.evitar_corte |
| `DOP-logreplaygainattrackstart` | configuração | `logReplayGainAtTrackStart` | R2 | absorvida | registro estruturado com pacote de diagnóstico |
| `DOP-jumptoplayingsong` | configuração | `jumpToPlayingSong` | R2 | feita | vista.pular_para_tocando, Ctrl+J |
| `DOP-rememberscrollposition` | configuração | `rememberScrollPosition` | R2 | feita | vista.lembrar_rolagem |
| `DOP-usefuzzysearch` | configuração | `useFuzzySearch` | R2 | feita | biblioteca.busca_aproximada |
| `DOP-hideduplicatetracks` | configuração | `hideDuplicateTracks` | R2 | feita | biblioteca.esconder_duplicadas |
| `DOP-normalizegenresautomatically` | configuração | `normalizeGenresAutomatically` | R4 | feita | `[esteira] organizar_generos` (Configurações › Esteira › Pastas por gênero); mapa de gêneros em `core-pipeline::organizar` (testes de gênero) |
| `DOP-curatecollectionautomatically` | configuração | `curateCollectionAutomatically` | R4 | feita | curadoria sozinha a cada 10 min na linha da esteira (`engine::curadoria`, testes da rodada) |
| `DOP-enableaudiofilointegration` | configuração | `enableAudiofiloIntegration` | R2 | absorvida | a integração é o próprio app |
| `DOP-audiofilosounds` | configuração | `audiofiloSounds` | R4 | feita | sons do Audiofilo nos estados da esteira (atenção, erro, pronto, na fila) com a opção Sons do app; mesma regra da tela do Soulseek |
| `DOP-showsquareimages` | configuração | `showSquareImages` | R2 | descartada | a forma diz o tipo: capas quadradas, pessoas redondas; uma regra só no app inteiro |
| `DOP-usecompactyearview` | configuração | `useCompactYearView` | R2 | descartada | sem cabeçalhos de ano: o ano já aparece sob cada capa, e a ordem por ano agrupa sozinha |
| `DOP-albumcoversize` | configuração | `albumCoverSize` | R2 | feita | vista.capa (pequena, média, grande) |
| `DOP-playlistcoversize` | configuração | `playlistCoverSize` | R2 | feita | vista.capa_playlist |
| `DOP-usecompacttracklistview` | configuração | `useCompactTrackListView` | R2 | feita | vista.faixas_compactas |
| `DOP-usecompacttotalduration` | configuração | `useCompactTotalDuration` | R2 | absorvida | totais sempre no formato curto ("320 h 2 min") |
| `DOP-showalbumartondockicon` | configuração | `showAlbumArtOnDockIcon` | R2 | feita | sistema.capa_no_icone: a capa vira o ícone da janela na barra de tarefas (o Dock do macOS no Windows) |
| `DOP-miniplayeralwaysontop` | configuração | `miniPlayerAlwaysOnTop` | R2 | feita | tocando.mini_no_topo, alfinete no mini |
| `DOP-miniplayerlockposition` | configuração | `miniPlayerLockPosition` | R2 | feita | tocando.mini_travado, cadeado no mini |
| `DOP-miniplayeralwaysshowsong` | configuração | `miniPlayerAlwaysShowSong` | R2 | feita | tocando.mini_sempre_musica (formato capa) |
| `DOP-showrichlyrics` | configuração | `showRichLyrics` | R2 | absorvida | a letra tem painel próprio (Ctrl+L) e a capa cheia; não há modo pobre para desligar |
| `DOP-richlyricslinecount` | configuração | `richLyricsLineCount` | R2 | absorvida | a letra rola inteira com a linha atual no centro; o tamanho da fonte decide quantas cabem |
| `DOP-richlyricsfontsize` | configuração | `richLyricsFontSize` | R2 | feita | tocando.letra_tamanho (80–140%) |
| `DOP-showrefreshnotificationatstartup` | configuração | `showRefreshNotificationAtStartup` | R2 | absorvida | a varredura sempre mostra o progresso na lateral, ao abrir e depois |
| `DOP-album` | serviço | `album` | R2 | feita | core-library::colecao (álbuns) |
| `DOP-album-accent-color` | serviço | `album-accent-color` | R2 | feita | cor.rs acento_da_capa |
| `DOP-album-artwork-cache` | serviço | `album-artwork-cache` | R2 | feita | core-library::capas + capas_lru |
| `DOP-appearance` | serviço | `appearance` | R2 | feita | tokens, temas e pacotes |
| `DOP-application` | serviço | `application` | R2 | feita | main.rs + app.rs (casca) |
| `DOP-artist` | serviço | `artist` | R2 | feita | colecao (artistas por tipo) |
| `DOP-artist-artwork-cache` | serviço | `artist-artwork-cache` | R2 | feita | fotos de artistas em artistas/ com miniatura |
| `DOP-artist-information` | serviço | `artist-information` | R2 | feita | bio e links (MusicBrainz/Wikidata) |
| `DOP-audio-output-device` | serviço | `audio-output-device` | R2 | feita | core-audio::saida (WASAPI compartilhado/exclusivo) |
| `DOP-audio-visualizer` | serviço | `audio-visualizer` | R2 | feita | Player::espectro + render/visual.rs |
| `DOP-audiofilo` | serviço | `audiofilo` | R4 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `DOP-collection` | serviço | `collection` | R2 | feita | engine::Motor::colecao |
| `DOP-collection-navigation` | serviço | `collection-navigation` | R2 | feita | telas da coleção, detalhe e voltar |
| `DOP-curation` | serviço | `curation` | R4 | feita | `engine::curadoria` + `core-pipeline::curadoria` (18 testes) |
| `DOP-dialog` | serviço | `dialog` | R2 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `DOP-discord` | serviço | `discord` | R2 | feita | engine::servicos discord |
| `DOP-dock` | serviço | `dock` | R2 | feita | barra de tarefas: capa no ícone e botões na miniatura (ITaskbarList3) |
| `DOP-equalizer` | serviço | `equalizer` | R2 | feita | core-audio dsp (10 bandas) |
| `DOP-event-listener` | serviço | `event-listener` | R2 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `DOP-file` | serviço | `file` | R2 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `DOP-folder` | serviço | `folder` | R2 | feita | pastas da coleção |
| `DOP-genre` | serviço | `genre` | R2 | feita | colecao (gêneros) |
| `DOP-indexing` | serviço | `indexing` | R2 | feita | core-library::varredura + observador |
| `DOP-lifetime` | serviço | `lifetime` | R2 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `DOP-lyrics` | serviço | `lyrics` | R2 | feita | .lrc, tags e LRCLIB |
| `DOP-media-session` | serviço | `media-session` | R2 | feita | SMTC do Windows (sistema.rs) |
| `DOP-metadata` | serviço | `metadata` | R2 | feita | lofty + MusicBrainz |
| `DOP-navigation` | serviço | `navigation` | R2 | feita | Tela + histórico de voltar |
| `DOP-notification` | serviço | `notification` | R2 | feita | avisos (toasts) da casca |
| `DOP-now-playing-navigation` | serviço | `now-playing-navigation` | R2 | feita | tocando agora, capa cheia e painéis |
| `DOP-playback` | serviço | `playback` | R2 | feita | core-audio::player |
| `DOP-playback-indication` | serviço | `playback-indication` | R2 | feita | faixa tocando marcada nas listas |
| `DOP-playback-information` | serviço | `playback-information` | R2 | feita | barra e tocando agora |
| `DOP-player-switcher` | serviço | `player-switcher` | R2 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `DOP-playlist` | serviço | `playlist` | R2 | feita | listas.rs + core-store playlists |
| `DOP-playlist-folder` | serviço | `playlist-folder` | R2 | feita | pastas de playlists |
| `DOP-playlist-session` | serviço | `playlist-session` | R2 | feita | sessao.json (fila e posição) |
| `DOP-rating-backup` | serviço | `rating-backup` | R2 | feita | Motor::guardar_avaliacoes / restaurar (teste notas_amei_backup_e_varredura_que_nao_apaga_a_nota) |
| `DOP-scrobbling` | serviço | `scrobbling` | R2 | feita | Last.fm e ListenBrainz com fila durável |
| `DOP-scroll-position` | serviço | `scroll-position` | R2 | feita | sessao.rolagens |
| `DOP-search` | serviço | `search` | R2 | feita | FTS5 + busca aproximada + paleta |
| `DOP-semantic-zoom` | serviço | `semantic-zoom` | R2 | absorvida | uma letra em Artistas ou Gêneros salta para os nomes com ela, sem sair da lista |
| `DOP-track` | serviço | `track` | R2 | feita | faixas da coleção |
| `DOP-track-columns` | serviço | `track-columns` | R2 | feita | colunas_faixas |
| `DOP-translator` | serviço | `translator` | R2 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `DOP-tray` | serviço | `tray` | R2 | feita | ícone, menu e atalhos (sistema.rs) |
| `DOP-update` | serviço | `update` | R8 | feita | R8.8: `engine::atualizacoes` (releases do GitHub ou JSON simples, versão semver com pré-lançamentos) e "Baixar e instalar" (SHA-256 conferido, exe novo instala por cima e reabre) |
| `DOP-welcome` | serviço | `welcome` | R2 | feita | boas-vindas em três passos (R2.7c) |
| `DOP-collection-2` | tela | `collection` | R2 | feita | telas Álbuns, Artistas, Gêneros, Faixas, Pastas |
| `DOP-coverplayer` | tela | `coverplayer` | R2 | feita | mini no formato capa (tocando.mini_estilo) |
| `DOP-highlights` | tela | `highlights` | R2 | absorvida | Início: tocadas recentemente, mais tocadas e adicionadas |
| `DOP-information` | tela | `information` | R2 | absorvida | Configurações > Avançado > Sobre e diagnóstico |
| `DOP-loading` | tela | `loading` | R2 | absorvida | esqueletos nas telas enquanto a coleção monta |
| `DOP-managecollection` | tela | `managecollection` | R2 | absorvida | Configurações > Coleção |
| `DOP-nowplaying` | tela | `nowplaying` | R2 | feita | tela Tocando agora |
| `DOP-settings` | tela | `settings` | R2 | feita | tela de configurações (R2.7a) |
| `DOP-soulseek` | tela | `soulseek` | R4 | feita | telas Soulseek e Comunidade (R3) e Esteira (R4.8) |
| `DOP-welcome-2` | tela | `welcome` | R2 | feita | boas-vindas (R2.7c) |

## nicotine

| ID | Tipo | Item | Fase | Estado | Nota |
|---|---|---|---|---|---|
| `NIC-server-server` | opção [server] | `server.server` | R3 | feita | servidor e porta no núcleo (padrão server.slsknet.org:2242); sem tela, só config.toml |
| `NIC-server-login` | opção [server] | `server.login` | R3 | feita | diálogo Entrar; nome em config.toml |
| `NIC-server-passw` | opção [server] | `server.passw` | R3 | feita | senha no arquivo de credenciais (fora do config.toml) |
| `NIC-server-interface` | opção [server] | `server.interface` | R3 | feita | IP local no núcleo (vazio: automático); sem tela |
| `NIC-server-autosearch` | opção [server] | `server.autosearch` | R3 | feita | wishlist: aba Buscar › Wishlist, estrela na busca, rodízio no intervalo do servidor (R3.8) |
| `NIC-server-autoreply` | opção [server] | `server.autoreply` | R3 | feita | Configurações › Soulseek › Conta › Resposta automática; uma vez por pessoa enquanto ausente |
| `NIC-server-portrange` | opção [server] | `server.portrange` | R3 | feita | faixa de portas no núcleo (2234); porta mostrada e testável em Rede |
| `NIC-server-upnp` | opção [server] | `server.upnp` | R3 | feita | Configurações › Soulseek › Rede › Abrir a porta no roteador (NAT-PMP/UPnP) |
| `NIC-server-auto-connect-startup` | opção [server] | `server.auto_connect_startup` | R3 | feita | Configurações › Soulseek › Conta › Conectar ao abrir o app |
| `NIC-server-userlist` | opção [server] | `server.userlist` | R3 | feita | amigos (Comunidade › Amigos) com nota, avisar, confiável, prioridade, visto por último |
| `NIC-server-banlist` | opção [server] | `server.banlist` | R3 | feita | Configurações › Soulseek › Pessoas bloqueadas; também no perfil do usuário |
| `NIC-server-ignorelist` | opção [server] | `server.ignorelist` | R3 | feita | Configurações › Soulseek › Pessoas bloqueadas; também no perfil do usuário |
| `NIC-server-ipignorelist` | opção [server] | `server.ipignorelist` | R3 | feita | no núcleo (mensagens, buscas e pedidos); sem tela, só config.toml |
| `NIC-server-ipblocklist` | opção [server] | `server.ipblocklist` | R3 | feita | no núcleo (conexões recusadas); sem tela, só config.toml |
| `NIC-server-autojoin` | opção [server] | `server.autojoin` | R3 | absorvida | salas abertas voltam no próximo login (autojoin = salas em que você está) |
| `NIC-server-autoaway` | opção [server] | `server.autoaway` | R3 | feita | Configurações › Soulseek › Conta › Ficar ausente sozinho; conta o tempo sem mexer no app |
| `NIC-server-away` | opção [server] | `server.away` | R3 | feita | pílula do topo do Soulseek e Configurações › Conta › Ausente |
| `NIC-server-private-chatrooms` | opção [server] | `server.private_chatrooms` | R3 | feita | Configurações › Soulseek › Conversas › Aceitar convites para salas privadas |
| `NIC-transfers-incompletedir` | opção [transfers] | `transfers.incompletedir` | R3 | feita | no núcleo (Música/Soulseek/incompletos); sem tela |
| `NIC-transfers-downloaddir` | opção [transfers] | `transfers.downloaddir` | R3 | feita | Configurações › Soulseek › Downloads › Pasta dos downloads |
| `NIC-transfers-uploaddir` | opção [transfers] | `transfers.uploaddir` | R3 | feita | pasta de recebidos no núcleo; sem tela |
| `NIC-transfers-usernamesubfolders` | opção [transfers] | `transfers.usernamesubfolders` | R3 | feita | Configurações › Soulseek › Downloads › Uma pasta por usuário |
| `NIC-transfers-shared` | opção [transfers] | `transfers.shared` | R3 | feita | Configurações › Soulseek › Compartilhamento (nível Todos) |
| `NIC-transfers-buddyshared` | opção [transfers] | `transfers.buddyshared` | R3 | feita | Configurações › Soulseek › Compartilhamento: nível Amigos em cada pasta (R3.8) |
| `NIC-transfers-trustedshared` | opção [transfers] | `transfers.trustedshared` | R3 | feita | Configurações › Soulseek › Compartilhamento: nível Confiáveis em cada pasta (R3.8) |
| `NIC-transfers-share-filters` | opção [transfers] | `transfers.share_filters` | R3 | feita | no núcleo (padrões do Nicotine+); sem tela, só config.toml |
| `NIC-transfers-uploadbandwidth` | opção [transfers] | `transfers.uploadbandwidth` | R3 | feita | Configurações › Soulseek › Envios › Vagas pela banda › Banda para novas vagas |
| `NIC-transfers-use-upload-speed-limit` | opção [transfers] | `transfers.use_upload_speed_limit` | R3 | feita | Configurações › Soulseek › Envios › Velocidade dos envios |
| `NIC-transfers-uploadlimit` | opção [transfers] | `transfers.uploadlimit` | R3 | feita | Configurações › Soulseek › Envios › Velocidade dos envios (escolhas prontas) |
| `NIC-transfers-uploadlimitalt` | opção [transfers] | `transfers.uploadlimitalt` | R3 | feita | limite alternativo no núcleo; a tela só oferece o principal |
| `NIC-transfers-use-download-speed-limit` | opção [transfers] | `transfers.use_download_speed_limit` | R3 | feita | Configurações › Soulseek › Downloads › Velocidade dos downloads |
| `NIC-transfers-downloadlimit` | opção [transfers] | `transfers.downloadlimit` | R3 | feita | Configurações › Soulseek › Downloads › Velocidade dos downloads (escolhas prontas) |
| `NIC-transfers-downloadlimitalt` | opção [transfers] | `transfers.downloadlimitalt` | R3 | feita | limite alternativo no núcleo; a tela só oferece o principal |
| `NIC-transfers-preferfriends` | opção [transfers] | `transfers.preferfriends` | R3 | feita | Configurações › Soulseek › Envios › Amigos furam a fila |
| `NIC-transfers-useupslots` | opção [transfers] | `transfers.useupslots` | R3 | feita | Configurações › Soulseek › Envios › Vagas pela banda (desligado: número fixo) |
| `NIC-transfers-uploadslots` | opção [transfers] | `transfers.uploadslots` | R3 | feita | Configurações › Soulseek › Envios › Envios ao mesmo tempo |
| `NIC-transfers-afterfinish` | opção [transfers] | `transfers.afterfinish` | R3 | feita | Configurações › Soulseek › Downloads › Ao terminar um arquivo (sem shell) |
| `NIC-transfers-afterfolder` | opção [transfers] | `transfers.afterfolder` | R3 | feita | Configurações › Soulseek › Downloads › Ao terminar uma pasta (sem shell) |
| `NIC-transfers-fifoqueue` | opção [transfers] | `transfers.fifoqueue` | R3 | feita | Configurações › Soulseek › Envios › Fila em ordem de chegada |
| `NIC-transfers-usecustomban` | opção [transfers] | `transfers.usecustomban` | R3 | feita | Configurações › Soulseek › Pessoas bloqueadas › Dizer o motivo |
| `NIC-transfers-limitby` | opção [transfers] | `transfers.limitby` | R3 | feita | Configurações › Soulseek › Envios › Limite por envio |
| `NIC-transfers-customban` | opção [transfers] | `transfers.customban` | R3 | feita | Configurações › Soulseek › Pessoas bloqueadas › Motivo |
| `NIC-transfers-usecustomgeoblock` | opção [transfers] | `transfers.usecustomgeoblock` | R3 | feita | no núcleo (motivo para país bloqueado); sem tela |
| `NIC-transfers-customgeoblock` | opção [transfers] | `transfers.customgeoblock` | R3 | feita | no núcleo (motivo para país bloqueado); sem tela |
| `NIC-transfers-queuelimit` | opção [transfers] | `transfers.queuelimit` | R3 | feita | Configurações › Soulseek › Envios › Fila por pessoa: tamanho |
| `NIC-transfers-filelimit` | opção [transfers] | `transfers.filelimit` | R3 | feita | Configurações › Soulseek › Envios › Fila por pessoa: arquivos |
| `NIC-transfers-reveal-buddy-shares` | opção [transfers] | `transfers.reveal_buddy_shares` | R3 | feita | Configurações › Soulseek › Compartilhamento › Mostrar pastas restritas trancadas |
| `NIC-transfers-reveal-trusted-shares` | opção [transfers] | `transfers.reveal_trusted_shares` | R3 | feita | mesma chave de reveal_buddy_shares (uma opção na tela) |
| `NIC-transfers-friendsnolimits` | opção [transfers] | `transfers.friendsnolimits` | R3 | feita | Configurações › Soulseek › Envios › Amigos sem limite de velocidade |
| `NIC-transfers-groupdownloads` | opção [transfers] | `transfers.groupdownloads` | R3 | absorvida | a lista mostra pasta e usuário em cada linha; sem modos de agrupar |
| `NIC-transfers-groupuploads` | opção [transfers] | `transfers.groupuploads` | R3 | absorvida | a lista mostra pasta e usuário em cada linha; sem modos de agrupar |
| `NIC-transfers-geoblock` | opção [transfers] | `transfers.geoblock` | R3 | feita | Configurações › Soulseek › Pessoas bloqueadas › Bloquear países (base de países por IP) |
| `NIC-transfers-geoblockcc` | opção [transfers] | `transfers.geoblockcc` | R3 | feita | Configurações › Soulseek › Pessoas bloqueadas › Países |
| `NIC-transfers-remotedownloads` | opção [transfers] | `transfers.remotedownloads` | R3 | feita | Configurações › Soulseek › Envios › Aceitar arquivos mandados |
| `NIC-transfers-uploadallowed` | opção [transfers] | `transfers.uploadallowed` | R3 | feita | Configurações › Soulseek › Envios › Quem pode mandar |
| `NIC-transfers-autoclear-downloads` | opção [transfers] | `transfers.autoclear_downloads` | R3 | feita | Configurações › Soulseek › Downloads › Tirar da lista ao concluir |
| `NIC-transfers-autoclear-uploads` | opção [transfers] | `transfers.autoclear_uploads` | R3 | feita | Configurações › Soulseek › Envios › Tirar envios terminados da lista |
| `NIC-transfers-rescanonstartup` | opção [transfers] | `transfers.rescanonstartup` | R3 | absorvida | sempre lê as pastas ao ligar o Soulseek (sem opção) |
| `NIC-transfers-rescan-shares-daily` | opção [transfers] | `transfers.rescan_shares_daily` | R3 | feita | Configurações › Soulseek › Compartilhamento › Ler as pastas todo dia |
| `NIC-transfers-rescan-shares-hour` | opção [transfers] | `transfers.rescan_shares_hour` | R3 | feita | Configurações › Soulseek › Compartilhamento › Hora da leitura |
| `NIC-transfers-enablefilters` | opção [transfers] | `transfers.enablefilters` | R3 | feita | Configurações › Soulseek › Downloads › Não baixar certos arquivos |
| `NIC-transfers-downloadfilters` | opção [transfers] | `transfers.downloadfilters` | R3 | feita | Configurações › Soulseek › Downloads › Padrões (o liga/desliga de cada um fica no config.toml) |
| `NIC-transfers-download-doubleclick` | opção [transfers] | `transfers.download_doubleclick` | R3 | absorvida | ações por botão em cada linha; sem duplo clique configurável |
| `NIC-transfers-upload-doubleclick` | opção [transfers] | `transfers.upload_doubleclick` | R3 | absorvida | ações por botão em cada linha; sem duplo clique configurável |
| `NIC-transfers-expand-downloads` | opção [transfers] | `transfers.expand_downloads` | R3 | absorvida | lista plana, sem árvore para expandir |
| `NIC-transfers-expand-uploads` | opção [transfers] | `transfers.expand_uploads` | R3 | absorvida | lista plana, sem árvore para expandir |
| `NIC-userbrowse-expand-folders` | opção [userbrowse] | `userbrowse.expand_folders` | R3 | absorvida | árvore de pastas com a primeira pasta com arquivos já aberta |
| `NIC-userinfo-descr` | opção [userinfo] | `userinfo.descr` | R3 | feita | Configurações › Soulseek › Perfil › Descrição (uma linha) |
| `NIC-userinfo-pic` | opção [userinfo] | `userinfo.pic` | R3 | feita | Configurações › Soulseek › Perfil › Imagem (até 4 MB) |
| `NIC-userinfo-picture-visible` | opção [userinfo] | `userinfo.picture_visible` | R3 | absorvida | a imagem do perfil dos outros aparece sempre como avatar |
| `NIC-words-censored` | opção [words] | `words.censored` | R3s | descartada | censura das próprias mensagens; uso raríssimo, filtro de palavras-chave cobre |
| `NIC-words-autoreplaced` | opção [words] | `words.autoreplaced` | R3s | descartada | substituição automática de palavras no chat; o corretor do sistema cobre |
| `NIC-words-keywords` | opção [words] | `words.keywords` | R3s | feita | Configurações › Soulseek › Conversas › Palavras vigiadas |
| `NIC-words-censorwords` | opção [words] | `words.censorwords` | R3s | descartada | liga a censura acima (descartada) |
| `NIC-words-replacewords` | opção [words] | `words.replacewords` | R3s | descartada | lista da substituição automática de palavras (descartada) |
| `NIC-words-watch-keywords` | opção [words] | `words.watch_keywords` | R3s | feita | Configurações › Soulseek › Conversas › Vigiar palavras |
| `NIC-words-tab` | opção [words] | `words.tab` | R3s | absorvida | autocompletar no chat com comportamento fixo (usuários, salas, comandos) |
| `NIC-words-dropdown` | opção [words] | `words.dropdown` | R3s | absorvida | autocompletar no chat com comportamento fixo (usuários, salas, comandos) |
| `NIC-words-characters` | opção [words] | `words.characters` | R3s | absorvida | autocompletar no chat com comportamento fixo (usuários, salas, comandos) |
| `NIC-words-roomnames` | opção [words] | `words.roomnames` | R3s | absorvida | autocompletar no chat com comportamento fixo (usuários, salas, comandos) |
| `NIC-words-buddies` | opção [words] | `words.buddies` | R3s | absorvida | autocompletar no chat com comportamento fixo (usuários, salas, comandos) |
| `NIC-words-roomusers` | opção [words] | `words.roomusers` | R3s | absorvida | autocompletar no chat com comportamento fixo (usuários, salas, comandos) |
| `NIC-words-commands` | opção [words] | `words.commands` | R3s | absorvida | autocompletar no chat com comportamento fixo (usuários, salas, comandos) |
| `NIC-logging-debug` | opção [logging] | `logging.debug` | R3s | absorvida | registro estruturado com pacote de diagnóstico (um só lugar, níveis) |
| `NIC-logging-debugmodes` | opção [logging] | `logging.debugmodes` | R3s | absorvida | registro estruturado com pacote de diagnóstico (um só lugar, níveis) |
| `NIC-logging-debuglogsdir` | opção [logging] | `logging.debuglogsdir` | R3s | absorvida | registro estruturado com pacote de diagnóstico (um só lugar, níveis) |
| `NIC-logging-logcollapsed` | opção [logging] | `logging.logcollapsed` | R3s | absorvida | registro estruturado com pacote de diagnóstico (um só lugar, níveis) |
| `NIC-logging-transferslogsdir` | opção [logging] | `logging.transferslogsdir` | R3s | absorvida | transferencias.log na pasta de dados (sem escolher a pasta) |
| `NIC-logging-rooms-timestamp` | opção [logging] | `logging.rooms_timestamp` | R3s | absorvida | data e hora no formato do idioma; histórico carregado ao rolar |
| `NIC-logging-private-timestamp` | opção [logging] | `logging.private_timestamp` | R3s | absorvida | data e hora no formato do idioma; histórico carregado ao rolar |
| `NIC-logging-log-timestamp` | opção [logging] | `logging.log_timestamp` | R3s | absorvida | data e hora no formato do idioma; histórico carregado ao rolar |
| `NIC-logging-privatechat` | opção [logging] | `logging.privatechat` | R3s | feita | Configurações › Soulseek › Conversas › Guardar as conversas privadas |
| `NIC-logging-chatrooms` | opção [logging] | `logging.chatrooms` | R3s | feita | Configurações › Soulseek › Conversas › Guardar as salas |
| `NIC-logging-transfers` | opção [logging] | `logging.transfers` | R3s | feita | Configurações › Soulseek › Conversas › Registrar transferências (R3.8) |
| `NIC-logging-debug-file-output` | opção [logging] | `logging.debug_file_output` | R3s | absorvida | registro estruturado com pacote de diagnóstico (um só lugar, níveis) |
| `NIC-logging-roomlogsdir` | opção [logging] | `logging.roomlogsdir` | R3s | absorvida | conversas/salas na pasta de dados (sem escolher a pasta) |
| `NIC-logging-privatelogsdir` | opção [logging] | `logging.privatelogsdir` | R3s | absorvida | conversas/privadas na pasta de dados (sem escolher a pasta) |
| `NIC-logging-readroomlines` | opção [logging] | `logging.readroomlines` | R3s | absorvida | data e hora no formato do idioma; histórico carregado ao rolar |
| `NIC-logging-readprivatelines` | opção [logging] | `logging.readprivatelines` | R3s | absorvida | data e hora no formato do idioma; histórico carregado ao rolar |
| `NIC-logging-private-chats` | opção [logging] | `logging.private_chats` | R3s | feita | Configurações › Soulseek › Conversas › Histórico ao abrir uma conversa (linhas) |
| `NIC-logging-rooms` | opção [logging] | `logging.rooms` | R3s | feita | Configurações › Soulseek › Conversas › Histórico ao abrir uma sala (linhas) |
| `NIC-chatrooms-user-list-visible` | opção [chatrooms] | `chatrooms.user_list_visible` | R3s | absorvida | lista de membros aparece sozinha quando a janela é larga |
| `NIC-privatechat-store` | opção [privatechat] | `privatechat.store` | R3s | feita | Configurações › Soulseek › Conversas › Reabrir as conversas privadas |
| `NIC-privatechat-users` | opção [privatechat] | `privatechat.users` | R3s | feita | conversas abertas guardadas e reabertas no login |
| `NIC-columns-file-search` | opção [columns] | `columns.file_search` | R3 | absorvida | um só sistema de colunas (mostrar, ordenar, largura) para todas as listas |
| `NIC-columns-download` | opção [columns] | `columns.download` | R3 | absorvida | um só sistema de colunas (mostrar, ordenar, largura) para todas as listas |
| `NIC-columns-upload` | opção [columns] | `columns.upload` | R3 | absorvida | um só sistema de colunas (mostrar, ordenar, largura) para todas as listas |
| `NIC-columns-user-browse` | opção [columns] | `columns.user_browse` | R3 | absorvida | um só sistema de colunas (mostrar, ordenar, largura) para todas as listas |
| `NIC-columns-buddy-list` | opção [columns] | `columns.buddy_list` | R3 | absorvida | um só sistema de colunas (mostrar, ordenar, largura) para todas as listas |
| `NIC-columns-chat-room` | opção [columns] | `columns.chat_room` | R3 | absorvida | um só sistema de colunas (mostrar, ordenar, largura) para todas as listas |
| `NIC-searches-expand-results` | opção [searches] | `searches.expand_results` | R3 | absorvida | resultados agrupados por pasta, abertos; cada pasta recolhe |
| `NIC-searches-group-searches` | opção [searches] | `searches.group_searches` | R3 | absorvida | sempre agrupado por pasta (o melhor do Nicotine+ como padrão) |
| `NIC-searches-maxresults` | opção [searches] | `searches.maxresults` | R3 | feita | Configurações › Soulseek › Busca › Resultados que você manda |
| `NIC-searches-enable-history` | opção [searches] | `searches.enable_history` | R3 | feita | Configurações › Soulseek › Busca › Guardar as buscas recentes |
| `NIC-searches-history` | opção [searches] | `searches.history` | R3 | feita | buscas recentes na busca vazia |
| `NIC-searches-enablefilters` | opção [searches] | `searches.enablefilters` | R3 | feita | Filtros › Usar em toda busca (R3.8) |
| `NIC-searches-filters-visible` | opção [searches] | `searches.filters_visible` | R3 | absorvida | ficha Filtros abre o painel; mostra quantos estão ativos |
| `NIC-searches-defilter` | opção [searches] | `searches.defilter` | R3 | feita | Filtros › Usar em toda busca guarda os filtros padrão |
| `NIC-searches-filtercc` | opção [searches] | `searches.filtercc` | R3 | feita | Filtros › País (!XX exclui) |
| `NIC-searches-filterin` | opção [searches] | `searches.filterin` | R3 | feita | Filtros › Com (expressão regular) |
| `NIC-searches-filterout` | opção [searches] | `searches.filterout` | R3 | feita | Filtros › Sem (expressão regular) |
| `NIC-searches-filtersize` | opção [searches] | `searches.filtersize` | R3 | feita | Filtros › Tamanho (sem unidade: MiB, diferente do Nicotine+) |
| `NIC-searches-filterbr` | opção [searches] | `searches.filterbr` | R3 | feita | Filtros › Bitrate |
| `NIC-searches-filtertype` | opção [searches] | `searches.filtertype` | R3 | feita | Filtros › Tipo (extensões ou grupos) |
| `NIC-searches-filterlength` | opção [searches] | `searches.filterlength` | R3 | feita | Filtros › Duração (m:ss) |
| `NIC-searches-search-results` | opção [searches] | `searches.search_results` | R3 | feita | Configurações › Soulseek › Compartilhamento › Responder a buscas |
| `NIC-searches-max-displayed-results` | opção [searches] | `searches.max_displayed_results` | R3 | feita | no núcleo (2500 por busca); sem tela |
| `NIC-searches-min-search-chars` | opção [searches] | `searches.min_search_chars` | R3 | feita | Configurações › Soulseek › Busca › Buscas curtas demais |
| `NIC-searches-private-search-results` | opção [searches] | `searches.private_search_results` | R3 | feita | Configurações › Soulseek › Busca › Mostrar resultados privados (com cadeado) |
| `NIC-ui-language` | opção [ui] | `ui.language` | R3 | absorvida | o app inteiro é PT-BR; idiomas ficam para o plano geral |
| `NIC-ui-dark-mode` | opção [ui] | `ui.dark_mode` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-header-bar` | opção [ui] | `ui.header_bar` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-icontheme` | opção [ui] | `ui.icontheme` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-chatme` | opção [ui] | `ui.chatme` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-chatremote` | opção [ui] | `ui.chatremote` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-chatlocal` | opção [ui] | `ui.chatlocal` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-chatcommand` | opção [ui] | `ui.chatcommand` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-chathilite` | opção [ui] | `ui.chathilite` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-urlcolor` | opção [ui] | `ui.urlcolor` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-useronline` | opção [ui] | `ui.useronline` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-useraway` | opção [ui] | `ui.useraway` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-useroffline` | opção [ui] | `ui.useroffline` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-usernamehotspots` | opção [ui] | `ui.usernamehotspots` | R3 | absorvida | nomes de usuário sempre clicáveis, com menu de contexto |
| `NIC-ui-usernamestyle` | opção [ui] | `ui.usernamestyle` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-textbg` | opção [ui] | `ui.textbg` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-search` | opção [ui] | `ui.search` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-inputcolor` | opção [ui] | `ui.inputcolor` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-spellcheck` | opção [ui] | `ui.spellcheck` | R3 | descartada | o campo de texto do GPUI não tem corretor; o do sistema não chega lá |
| `NIC-ui-exitdialog` | opção [ui] | `ui.exitdialog` | R3 | absorvida | fechar vai para a bandeja ou sai conforme a preferência da bandeja (R7) |
| `NIC-ui-tab-default` | opção [ui] | `ui.tab_default` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-tab-hilite` | opção [ui] | `ui.tab_hilite` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-tab-changed` | opção [ui] | `ui.tab_changed` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-tab-select-previous` | opção [ui] | `ui.tab_select_previous` | R3 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `NIC-ui-tabmain` | opção [ui] | `ui.tabmain` | R3 | descartada | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabrooms` | opção [ui] | `ui.tabrooms` | R3 | descartada | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabprivate` | opção [ui] | `ui.tabprivate` | R3 | descartada | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabinfo` | opção [ui] | `ui.tabinfo` | R3 | descartada | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabbrowse` | opção [ui] | `ui.tabbrowse` | R3 | descartada | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-tabsearch` | opção [ui] | `ui.tabsearch` | R3 | descartada | posição das abas (cima/baixo/lados) da janela GTK; a navegação nova é outra |
| `NIC-ui-globalfont` | opção [ui] | `ui.globalfont` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-textviewfont` | opção [ui] | `ui.textviewfont` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-chatfont` | opção [ui] | `ui.chatfont` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-tabclosers` | opção [ui] | `ui.tabclosers` | R3 | absorvida | abas e conversas sempre com botão de fechar e clique do meio |
| `NIC-ui-searchfont` | opção [ui] | `ui.searchfont` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-listfont` | opção [ui] | `ui.listfont` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-browserfont` | opção [ui] | `ui.browserfont` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-transfersfont` | opção [ui] | `ui.transfersfont` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-ui-last-tab-id` | opção [ui] | `ui.last_tab_id` | R3 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `NIC-ui-modes-visible` | opção [ui] | `ui.modes_visible` | R3 | absorvida | Soulseek e Comunidade são telas do app; a lateral escolhe as telas |
| `NIC-ui-modes-order` | opção [ui] | `ui.modes_order` | R3 | absorvida | ordem fixa das abas, pensada para o fluxo buscar → baixar |
| `NIC-ui-buddylistinchatrooms` | opção [ui] | `ui.buddylistinchatrooms` | R3 | absorvida | amigos são uma aba da Comunidade |
| `NIC-ui-trayicon` | opção [ui] | `ui.trayicon` | R3 | absorvida | ícone na bandeja é do app inteiro (Configurações › Sistema) |
| `NIC-ui-startup-hidden` | opção [ui] | `ui.startup_hidden` | R3 | absorvida | é do app inteiro (Configurações › Sistema) |
| `NIC-ui-filemanager` | opção [ui] | `ui.filemanager` | R3 | absorvida | abre no gerenciador de arquivos do sistema |
| `NIC-ui-speechenabled` | opção [ui] | `ui.speechenabled` | R3 | descartada | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-speechprivate` | opção [ui] | `ui.speechprivate` | R3 | descartada | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-speechrooms` | opção [ui] | `ui.speechrooms` | R3 | descartada | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-speechcommand` | opção [ui] | `ui.speechcommand` | R3 | descartada | ler mensagens em voz alta por comando externo; leitores de tela fazem isso |
| `NIC-ui-width` | opção [ui] | `ui.width` | R3 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `NIC-ui-height` | opção [ui] | `ui.height` | R3 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `NIC-ui-xposition` | opção [ui] | `ui.xposition` | R3 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `NIC-ui-yposition` | opção [ui] | `ui.yposition` | R3 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `NIC-ui-maximized` | opção [ui] | `ui.maximized` | R3 | absorvida | estado de cada tela lembrado automaticamente (um só mecanismo, sem uma chave por painel) |
| `NIC-ui-reverse-file-paths` | opção [ui] | `ui.reverse_file_paths` | R3 | descartada | caminhos aparecem como trilha (Banda › Disco), sem inverter |
| `NIC-ui-file-size-unit` | opção [ui] | `ui.file_size_unit` | R3 | absorvida | unidades decimais fixas (kB, MB, GB), iguais ao resto do app |
| `NIC-urls-protocols` | opção [urls] | `urls.protocols` | R3 | descartada | manipuladores de protocolo por app; o sistema abre os links |
| `NIC-interests-likes` | opção [interests] | `interests.likes` | R3s | feita | Comunidade › Interesses (gosto) |
| `NIC-interests-dislikes` | opção [interests] | `interests.dislikes` | R3s | feita | Comunidade › Interesses (não gosto) |
| `NIC-players-npothercommand` | opção [players] | `players.npothercommand` | R3 | absorvida | /np anuncia o que o player interno está tocando |
| `NIC-players-npplayer` | opção [players] | `players.npplayer` | R3 | absorvida | /np anuncia o que o player interno está tocando |
| `NIC-players-npformatlist` | opção [players] | `players.npformatlist` | R3 | absorvida | /np anuncia o que o player interno está tocando |
| `NIC-players-npformat` | opção [players] | `players.npformat` | R3 | feita | /np nas conversas; modelo em Configurações › Soulseek › Conversas › Tocando agora, com prévia |
| `NIC-notifications-notification-window-title` | opção [notifications] | `notifications.notification_window_title` | R3 | absorvida | contador de não lidos no título e no ícone |
| `NIC-notifications-notification-tab-colors` | opção [notifications] | `notifications.notification_tab_colors` | R3 | absorvida | design system v2: temas e tokens; o usuário escolhe tema, acento e tamanho de fonte, não cor por elemento |
| `NIC-notifications-notification-popup-sound` | opção [notifications] | `notifications.notification_popup_sound` | R3 | absorvida | sons de interface do design system v2 |
| `NIC-notifications-notification-popup-file` | opção [notifications] | `notifications.notification_popup_file` | R3 | feita | Configurações › Soulseek › Notificações › Arquivo baixado (aviso do app) |
| `NIC-notifications-notification-popup-folder` | opção [notifications] | `notifications.notification_popup_folder` | R3 | feita | Configurações › Soulseek › Notificações › Pasta baixada |
| `NIC-notifications-notification-popup-queued-upload` | opção [notifications] | `notifications.notification_popup_queued_upload` | R3 | feita | Configurações › Soulseek › Notificações › Alguém pediu um arquivo seu |
| `NIC-notifications-notification-popup-private-message` | opção [notifications] | `notifications.notification_popup_private_message` | R3 | feita | Configurações › Soulseek › Notificações › Mensagem privada |
| `NIC-notifications-notification-popup-private-mention` | opção [notifications] | `notifications.notification_popup_private_mention` | R3 | feita | Configurações › Soulseek › Notificações › Seu nome numa mensagem privada |
| `NIC-notifications-notification-popup-chatroom` | opção [notifications] | `notifications.notification_popup_chatroom` | R3 | feita | Configurações › Soulseek › Notificações › Toda mensagem de sala |
| `NIC-notifications-notification-popup-chatroom-mention` | opção [notifications] | `notifications.notification_popup_chatroom_mention` | R3 | feita | Configurações › Soulseek › Notificações › Seu nome numa sala |
| `NIC-notifications-notification-popup-wish` | opção [notifications] | `notifications.notification_popup_wish` | R3 | feita | Configurações › Soulseek › Notificações › Wishlist encontrou algo |
| `NIC-plugins-enable` | opção [plugins] | `plugins.enable` | pós-R9 | absorvida | sistema de plugins em WebAssembly depois do aceite (R-D7) |
| `NIC-plugins-enabled` | opção [plugins] | `plugins.enabled` | pós-R9 | absorvida | sistema de plugins em WebAssembly depois do aceite (R-D7) |
| `NIC-ctcp-enable` | opção [ctcp] | `ctcp.enable` | R3s | descartada | CTCP é herança do IRC (respostas de versão/ping por chat); clientes atuais ignoram |
| `NIC-statistics-since-timestamp` | opção [statistics] | `statistics.since_timestamp` | R3 | feita | Configurações › Soulseek › Estatísticas › Contagem (Zerar) |
| `NIC-statistics-started-downloads` | opção [statistics] | `statistics.started_downloads` | R3 | feita | contado no núcleo; Estatísticas › Downloads |
| `NIC-statistics-completed-downloads` | opção [statistics] | `statistics.completed_downloads` | R3 | feita | contado no núcleo; Estatísticas › Downloads |
| `NIC-statistics-downloaded-size` | opção [statistics] | `statistics.downloaded_size` | R3 | feita | bytes dos downloads concluídos |
| `NIC-statistics-started-uploads` | opção [statistics] | `statistics.started_uploads` | R3 | feita | contado no núcleo; Estatísticas › Envios |
| `NIC-statistics-completed-uploads` | opção [statistics] | `statistics.completed_uploads` | R3 | feita | contado no núcleo; Estatísticas › Envios |
| `NIC-statistics-uploaded-size` | opção [statistics] | `statistics.uploaded_size` | R3 | feita | bytes enviados nos envios concluídos |
| `NIC-buddies` | módulo | `buddies` | R3s | feita | Comunidade › Amigos (R3.7) |
| `NIC-chatrooms` | módulo | `chatrooms` | R3s | feita | Comunidade › Salas, com salas privadas, tickers e operadores convidando (R3.7) |
| `NIC-downloads` | módulo | `downloads` | R3 | feita | núcleo + aba Downloads (R3.4/R3.6) |
| `NIC-interests` | módulo | `interests` | R3s | feita | Comunidade › Interesses: recomendações e pessoas parecidas (R3.7) |
| `NIC-networkfilter` | módulo | `networkfilter` | R3 | feita | banidos, ignorados, IPs e países no núcleo; pessoas na tela (R3.8) |
| `NIC-notifications` | módulo | `notifications` | R3 | absorvida | avisos do app com som; sem notificação do Windows (questionário) |
| `NIC-nowplaying` | módulo | `nowplaying` | R3 | absorvida | o player é o próprio app: /np com o modelo (sem MPRIS/Last.fm) |
| `NIC-pluginsystem` | módulo | `pluginsystem` | R3 | absorvida | plugins do app no plano geral (pós-R9); nenhum plugin do Nicotine+ |
| `NIC-portchecker` | módulo | `portchecker` | R3 | absorvida | o teste abre a página do Soulseek no navegador |
| `NIC-portmapper` | módulo | `portmapper` | R3 | feita | NAT-PMP e UPnP no núcleo (R3.2) |
| `NIC-privatechat` | módulo | `privatechat` | R3s | feita | Comunidade › Conversas (R3.7) |
| `NIC-search` | módulo | `search` | R3 | feita | buscas, wishlist, filtros e respostas às buscas dos outros (R3.3/R3.8) |
| `NIC-shares` | módulo | `shares` | R3 | feita | três níveis, filtros, índice e leitura diária (R3.5/R3.8) |
| `NIC-slskmessages` | módulo | `slskmessages` | R3 | feita | crate slsk-proto: mensagens de servidor, pares e distribuídas (R3.1) |
| `NIC-slskproto` | módulo | `slskproto` | R3 | feita | crate slsk-net: conexões, quadros de mensagem, NAT e conexão indireta (R3.1/R3.2) |
| `NIC-transfers` | módulo | `transfers` | R3 | feita | filas, limites, retomada e prioridades (R3.4/R3.5) |
| `NIC-uploads` | módulo | `uploads` | R3 | feita | aba Envios e regras de fila (R3.5/R3.6) |
| `NIC-userbrowse` | módulo | `userbrowse` | R3 | feita | Usuários › navegar pastas e baixar (R3.6) |
| `NIC-userinfo` | módulo | `userinfo` | R3 | feita | Usuários › perfil com imagem, números e ações (R3.6/R3.8) |
| `NIC-users` | módulo | `users` | R3 | feita | status, estatísticas e vigiar usuários no núcleo (R3.2/R3.7) |

## auxio

| ID | Tipo | Item | Fase | Estado | Nota |
|---|---|---|---|---|---|
| `AUX-ui` | configuração | `ui` | R6 | absorvida | grupo de telas do Auxio; as seções viraram Aparência e Interface nas Configurações (R6.7) |
| `AUX-personalize` | configuração | `personalize` | R6 | absorvida | grupo de telas; seção Aparência das Configurações (R6.7) |
| `AUX-music` | configuração | `music` | R6 | absorvida | grupo de telas; seção Biblioteca das Configurações (R6.7) |
| `AUX-audio` | configuração | `audio` | R6 | absorvida | grupo de telas; seção Reprodução das Configurações (R6.7) |
| `AUX-theme` | configuração | `theme` | R6 | feita | tema do sistema, escuro, preto puro, claro; Configurações > Aparência; a troca vale na hora (R6.7) |
| `AUX-black-theme` | configuração | `black_theme` | R6 | feita | opção "Preto puro" do tema (R6.7) |
| `AUX-accent` | configuração | `accent` | R6 | feita | cor de destaque da capa (padrão) ou fixa, com animação de troca (R6.7) |
| `AUX-reindex` | configuração | `reindex` | R6 | absorvida | a varredura é incremental pela assinatura do arquivo; "Ler tudo de novo" cobre a releitura completa (núcleo: Opcoes::reler_tudo) |
| `AUX-rescan` | configuração | `rescan` | R6 | feita | "Ler tudo de novo" e "Procurar música agora" nas Configurações > Biblioteca (R6.3) |
| `AUX-observing` | configuração | `observing` | R6 | feita | ContentObserver do MediaStore com espera de 3 s, desligável (Estado.observar, R6.3) |
| `AUX-music-dirs` | configuração | `music_dirs` | R6 | feita | pastas de música pela tela do sistema; a pasta da sincronização entra sempre (R6.3) |
| `AUX-excluded-dirs` | configuração | `excluded_dirs` | R6 | feita | pastas excluídas (ConfigBiblioteca::excluir, R6.3) |
| `AUX-fs-cache` | configuração | `fs_cache` | R6 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `AUX-cover-mode` | configuração | `cover_mode` | R6 | feita | capas desligadas, rápidas ou alta qualidade (ui/Capa.kt, R6.7) |
| `AUX-square-covers` | configuração | `square_covers` | R6 | feita | capas quadradas cortam (Crop) ou mostram inteiras (Fit) (R6.7) |
| `AUX-exclude-non-music` | configuração | `exclude_non_music` | R6 | feita | "Só música": sem toques, alarmes, notificações, gravações e audiolivros (R6.3) |
| `AUX-with-hidden` | configuração | `with_hidden` | R6 | feita | incluir pastas e arquivos ocultos (R6.3) |
| `AUX-saf-multithread` | configuração | `saf_multithread` | R6 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `AUX-music-locations` | configuração | `music_locations` | R6 | absorvida | as pastas de música (AUX-music-dirs) com o URI da árvore do sistema |
| `AUX-excluded-locations` | configuração | `excluded_locations` | R6 | absorvida | as pastas excluídas (AUX-excluded-dirs) |
| `AUX-filter-mode` | configuração | `filter_mode` | R6 | absorvida | incluir e excluir convivem: pastas de música mais a lista de exclusão; não precisa do modo |
| `AUX-filtered-locations` | configuração | `filtered_locations` | R6 | absorvida | a lista de pastas excluídas |
| `AUX-separators` | configuração | `separators` | R6 | feita | separadores de artista (; / & feat. ...) na ConfigBiblioteca (R6.3) |
| `AUX-auto-sort-names` | configuração | `auto_sort_names` | R6 | feita | "Ordenar sem artigos" (The/A/O/Os/El/Le/Der...) em todas as listas (R6.3) |
| `AUX-locations-mode` | configuração | `locations_mode` | R6 | absorvida | um só modo: pastas escolhidas pela tela do sistema, ou a pasta Música quando não há escolha |
| `AUX-headset-autoplay` | configuração | `headset_autoplay` | R6 | feita | tocar ao conectar o fone (AudioDeviceCallback no Tocador, R6.2) |
| `AUX-replay-gain` | configuração | `replay_gain` | R6 | feita | ReplayGain de faixa, de álbum, dinâmico ou desligado; o pico limita o ganho; desligado no bit-perfect (tocar/ProcessadorGanho.kt, R6.2) |
| `AUX-pre-amp` | configuração | `pre_amp` | R6 | absorvida | as duas pré-amplificações abaixo, cada uma com o seu controle |
| `AUX-pre-amp-with` | configuração | `pre_amp_with` | R6 | feita | pré-amplificação com etiqueta, passos de 0,5 dB (R6.2/R6.7) |
| `AUX-pre-amp-without` | configuração | `pre_amp_without` | R6 | feita | pré-amplificação sem etiqueta, padrão −6 dB (R6.2/R6.7) |
| `AUX-play-in-list-with` | configuração | `play_in_list_with` | R6 | feita | ao tocar de uma lista: a lista toda ou só a faixa (Tocador.tocarDaLista, R6.2) |
| `AUX-play-in-parent-with` | configuração | `play_in_parent_with` | R6 | feita | ao tocar de um álbum, artista ou gênero: a coleção ou a lista mostrada (R6.2) |
| `AUX-keep-shuffle` | configuração | `keep_shuffle` | R6 | feita | manter embaralhado ao tocar outra lista (R6.2) |
| `AUX-rewind-prev` | configuração | `rewind_prev` | R6 | feita | anterior volta ao começo depois de 3 s (R6.2) |
| `AUX-repeat-pause` | configuração | `repeat_pause` | R6 | feita | pausar ao repetir a faixa (R6.2) |
| `AUX-remember-pause` | configuração | `remember_pause` | R6 | feita | pular de faixa pausado continua pausado (R6.2) |
| `AUX-home-tabs` | configuração | `home_tabs` | R6 | feita | fichas da biblioteca: quais aparecem e em que ordem (R6.7) |
| `AUX-hide-collaborators` | configuração | `hide_collaborators` | R6 | feita | esconder colaboradores: só artistas de álbum (núcleo ConfigBiblioteca::colaboradores, R6.3) |
| `AUX-round-mode` | configuração | `round_mode` | R6 | feita | cantos arredondados nas capas e cartões (R6.7) |
| `AUX-bar-action` | configuração | `bar_action` | R6 | feita | botão do mini-player: amar, próxima, repetir ou embaralhar (R6.7) |
| `AUX-search-filters` | configuração | `search_filters` | R6 | feita | fichas Tudo/Faixas/Álbuns/Artistas na busca, desligáveis (R6.3) |
| `AUX-task-exit` | configuração | `task_exit` | R6 | feita | parar ao fechar o app pelos recentes (ServicoTocador.onTaskRemoved, R6.2) |
| `AUX-songs-sort` | configuração | `songs_sort` | R6 | feita | ordem lembrada da lista de faixas (R6.3) |
| `AUX-albums-sort` | configuração | `albums_sort` | R6 | feita | ordem lembrada da lista de álbuns (R6.3) |
| `AUX-artists-sort` | configuração | `artists_sort` | R6 | feita | ordem lembrada da lista de artistas (R6.3) |
| `AUX-genres-sort` | configuração | `genres_sort` | R6 | feita | ordem lembrada da lista de gêneros (R6.3) |
| `AUX-playlists-sort` | configuração | `playlists_sort` | R6 | feita | ordem lembrada da lista de playlists (R6.3) |
| `AUX-album-songs-sort` | configuração | `album_songs_sort` | R6 | feita | ordem das faixas no álbum: disco, alfabética, mais tocadas (Colecao.ordenar, R6.3) |
| `AUX-artist-songs-sort` | configuração | `artist_songs_sort` | R6 | feita | ordem das faixas no artista, padrão mais tocadas (R6.3) |
| `AUX-genre-songs-sort` | configuração | `genre_songs_sort` | R6 | feita | ordem das faixas no gênero (R6.3) |
| `AUX-library-revision` | configuração | `library_revision` | R6 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `AUX-force-reload-workaround` | configuração | `force_reload_workaround` | R6 | descartada | contorno de um defeito antigo do Android; a biblioteca nova não precisa |
| `AUX-audiofilo` | pacote | `audiofilo` | R6 | feita | a integração com o PC: aba PC (pareamento, pedidos, tocar no PC, sincronização, estatísticas e playlists) (R6.5) |
| `AUX-detail` | pacote | `detail` | R6 | feita | telas de álbum, artista, gênero e playlist com ações (ui/Detalhes.kt, R6.1–R6.3) |
| `AUX-diagnostics` | pacote | `diagnostics` | R6 | feita | relatório de diagnóstico pelo compartilhar, sem serviço de terceiros (Diagnostico.kt, R6.7) |
| `AUX-home` | pacote | `home` | R6 | feita | Início com prateleiras, "Chegou do PC", gêneros e o cartão do ano (ui/Inicio.kt, R6.1/R6.4) |
| `AUX-image` | pacote | `image` | R6 | feita | capas da pasta, embutidas e de alta qualidade, com cache (ui/Capa.kt) |
| `AUX-list` | pacote | `list` | R6 | feita | listas e grades com toque longo e folha de ações (ui/Componentes.kt, ui/Acoes.kt, R6.3) |
| `AUX-lyrics` | pacote | `lyrics` | R6 | feita | letra sincronizada (LRC e embutida) no player e em tela cheia (R6.2) |
| `AUX-music-2` | pacote | `music` | R6 | feita | biblioteca pelo núcleo Rust (mobile-ffi::Biblioteca): varredura, coleção, busca, playlists, estatísticas |
| `AUX-playback` | pacote | `playback` | R6 | feita | Media3/ExoPlayer com sessão, notificação, fila, bit-perfect e ReplayGain (Tocador.kt, tocar/, R6.2) |
| `AUX-search` | pacote | `search` | R6 | feita | busca com filtros e "Pedir ao PC" (ui/Buscar.kt, R6.3) |
| `AUX-settings` | pacote | `settings` | R6 | feita | Configurações completas (ui/Configuracoes.kt, R6.7) |
| `AUX-tasker` | pacote | `tasker` | R6 | feita | ações "Tocar" e "Pedir ao PC" para o Tasker (fora/Tasker.kt, R6.6) |
| `AUX-ui-2` | pacote | `ui` | R6 | feita | design system v2 gerado dos tokens (tools/android/gerar.py), tema, tato e sons (R6.1/R6.6) |
| `AUX-util` | pacote | `util` | R6 | absorvida | detalhe interno da implementação atual; não é funcionalidade |
| `AUX-widgets` | pacote | `widgets` | R6 | feita | widget "Tocando agora" (fora/Widget.kt, R6.6) |
| `AUX-widgets-2` | funcionalidade | `widgets` | R6 | feita | widget com capa e controles que funcionam com o app fechado (R6.6) |
| `AUX-android-auto` | funcionalidade | `android-auto` | R6 | feita | árvore de navegação para o carro: recentes, amadas, álbuns, artistas (ServicoTocador.Arvore, R6.2) |

## audiophile

| ID | Tipo | Item | Fase | Estado | Nota |
|---|---|---|---|---|---|
| `AUD-acoustid-api-key` | opção de linha de comando | `--acoustid-api-key` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-always-reencode` | opção de linha de comando | `--always-reencode` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-bitrate` | opção de linha de comando | `--bitrate` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-check-updates` | opção de linha de comando | `--check-updates` | R8 | feita | R8.8: `audiophile --check-updates` (ou `atualizacoes`): só mostra, nunca baixa |
| `AUD-contact-info` | opção de linha de comando | `--contact-info` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-dry-run` | opção de linha de comando | `--dry-run` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-export-log` | opção de linha de comando | `--export-log` | R4 | absorvida | pacote de diagnóstico na interface |
| `AUD-ext` | opção de linha de comando | `--ext` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-fetch-missing-metadata` | opção de linha de comando | `--fetch-missing-metadata` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-ffmpeg-threads` | opção de linha de comando | `--ffmpeg-threads` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-folder-cover` | opção de linha de comando | `--folder-cover` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-hub` | opção de linha de comando | `--hub` | R4 | absorvida | o hub é o próprio app |
| `AUD-hub-notify` | opção de linha de comando | `--hub-notify` | R4 | absorvida | o download termina dentro do próprio app |
| `AUD-hub-retry` | opção de linha de comando | `--hub-retry` | R4 | absorvida | o hub é o próprio app |
| `AUD-hub-setup` | opção de linha de comando | `--hub-setup` | R4 | absorvida | primeira execução guiada (R7) |
| `AUD-hub-status` | opção de linha de comando | `--hub-status` | R5 | feita | `audiophile status` e `audiophile aparelhos` (R5.1) |
| `AUD-install-ffmpeg` | opção de linha de comando | `--install-ffmpeg` | R4 | absorvida | ffmpeg opcional baixado sob demanda (R-D9) — continua, com outro mecanismo |
| `AUD-install-nicotine-plugin` | opção de linha de comando | `--install-nicotine-plugin` | R4 | absorvida | o Soulseek é interno |
| `AUD-install-shortcut` | opção de linha de comando | `--install-shortcut` | R4 | absorvida | o instalador cria os atalhos |
| `AUD-list-formats` | opção de linha de comando | `--list-formats` | R4 | absorvida | a interface mostra os formatos |
| `AUD-list-profiles` | opção de linha de comando | `--list-profiles` | R4 | absorvida | a interface mostra os perfis |
| `AUD-max-cover-size` | opção de linha de comando | `--max-cover-size` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-no-cover-art` | opção de linha de comando | `--no-cover-art` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-no-lookup-cache` | opção de linha de comando | `--no-lookup-cache` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-no-recursive` | opção de linha de comando | `--no-recursive` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-no-tags` | opção de linha de comando | `--no-tags` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-normalize` | opção de linha de comando | `--normalize` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-overwrite` | opção de linha de comando | `--overwrite` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-playlists` | opção de linha de comando | `--playlists` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-profile` | opção de linha de comando | `--profile` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-prune` | opção de linha de comando | `--prune` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-quality` | opção de linha de comando | `--quality` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-rename-pattern` | opção de linha de comando | `--rename-pattern` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-replaygain` | opção de linha de comando | `--replaygain` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-review-uncertain` | opção de linha de comando | `--review-uncertain` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-save-profile` | opção de linha de comando | `--save-profile` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-target-lufs` | opção de linha de comando | `--target-lufs` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-to` | opção de linha de comando | `--to` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-update` | opção de linha de comando | `--update` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-verbose` | opção de linha de comando | `--verbose` | R4 | absorvida | aceito e ignorado: os detalhes vão para o log do app |
| `AUD-version` | opção de linha de comando | `--version` | R4 | feita | `audiophile --version` e `audiophile converter --version` |
| `AUD-watch` | opção de linha de comando | `--watch` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-watch-interval` | opção de linha de comando | `--watch-interval` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-workers` | opção de linha de comando | `--workers` | R4 | feita | `audiophile converter` (testes do conversor em `engine/src/bin/audiophile/converter.rs` e `core-pipeline::conversao`) |
| `AUD-gui` | módulo | `gui` | R4 | absorvida | o conversor com janela virou a esteira (coleção → celular sozinha), os perfis nas configurações e `audiophile converter`; tela de conversão avulsa no questionário R4 (28) |
| `AUD-gui-profiles` | módulo | `gui_profiles` | R4 | feita | Configurações › Esteira › Perfis de conversão (listar e rodar; criar pela linha de comando, questionário R4 28) |
| `AUD-gui-review` | módulo | `gui_review` | R4 | feita | revisão de metadados na tela Esteira (marcar, gravar, descartar; `Comando::Revisar`) |
| `AUD-gui-wizard` | módulo | `gui_wizard` | R4 | absorvida | o assistente virou o estado vazio da tela Esteira (escolher a coleção liga) e as configurações |
| `AUD-tray` | módulo | `tray` | R7 | feita | ícone na área de notificação, minimizar e fechar para ela, controles no botão direito (R2.7) |
| `AUD-autostart` | módulo | `autostart` | R7 | feita | R7.14: "Iniciar com o Windows" (chave Run do usuário, abre com --minimizado; desligado no modo portátil) |
| `AUD-watcher` | módulo | `watcher` | R4 | feita | `core-pipeline::conversao::vigia` (`--watch`) |
| `AUD-updates` | módulo | `updates` | R8 | feita | R8.8: `engine::atualizacoes` + `engine::instalar` (instalação por usuário, desinstalar pelo Windows) |
| `AUD-profiles` | módulo | `profiles` | R4 | feita | `core-pipeline::conversao::perfis` (mesmo arquivo do Python) |
| `AUD-replaygain-2` | módulo | `replaygain` | R4 | feita | `core-pipeline::sonoridade` (ReplayGain e LUFS) |
| `AUD-playlists-2` | módulo | `playlists` | R4 | feita | `core-pipeline::conversao::playlists` |
| `AUD-enricher` | módulo | `enricher` | R4 | feita | `core-pipeline::metadados::enriquecer` |

## hub

| ID | Tipo | Item | Fase | Estado | Nota |
|---|---|---|---|---|---|
| `HUB-enabled` | configuração do hub | `enabled` | R4 | feita | `[esteira] ligada`; Configurações › Esteira e `audiophile esteira ligar|desligar` (teste opcoes_da_esteira_pelo_nome) |
| `HUB-flacs-dir` | configuração do hub | `flacs_dir` | R4 | feita | `[esteira] colecao`; escolhida na tela Esteira ou nas configurações |
| `HUB-prontos-dir` | configuração do hub | `prontos_dir` | R4 | feita | `[esteira] prontos`; Configurações › Esteira |
| `HUB-staging-dir` | configuração do hub | `staging_dir` | R4 | absorvida | o download termina dentro do próprio app |
| `HUB-nicotine-data-dir` | configuração do hub | `nicotine_data_dir` | R4 | absorvida | o Soulseek é interno |
| `HUB-syncthing-config` | configuração do hub | `syncthing_config` | R5 | absorvida | sincronização própria (R-D3) |
| `HUB-syncthing-folder-id` | configuração do hub | `syncthing_folder_id` | R5 | absorvida | sincronização própria (R-D3) |
| `HUB-phone-devices` | configuração do hub | `phone_devices` | R5 | feita | aparelhos pareados no banco (migração 0006), tela Aparelhos (R5.5); `canal.rs::pareamento_pendente_permitir_e_eu` |
| `HUB-bitrate` | configuração do hub | `bitrate` | R4 | feita | `[esteira] taxa_opus` (128/160/192/256 nas configurações) |
| `HUB-max-cover` | configuração do hub | `max_cover` | R4 | feita | `[esteira] capa_max` (500/600/800/1000) |
| `HUB-verify-integrity` | configuração do hub | `verify_integrity` | R4 | feita | `[esteira] verificar` (testes de `core-pipeline::verificar`) |
| `HUB-fake-flac-check` | configuração do hub | `fake_flac_check` | R4 | feita | `[esteira] flac_falso` (testes de `core-pipeline::espectro`) |
| `HUB-fake-flac-quarantine` | configuração do hub | `fake_flac_quarantine` | R4 | feita | `[esteira] quarentena_flac_falso` (teste da quarentena na esteira) |
| `HUB-import-normalize` | configuração do hub | `import_normalize` | R4 | feita | `[esteira] organizar_arquivos` (cue, WAV/AIFF/ALAC/APE/WavPack/DSD → FLAC; testes de `organizar`) |
| `HUB-genre-normalize` | configuração do hub | `genre_normalize` | R4 | feita | `[esteira] organizar_generos` |
| `HUB-lyrics-lrc` | configuração do hub | `lyrics_lrc` | R4 | feita | `[esteira] letras_lrc` (testes de `metadados::letras`) |
| `HUB-lyrics-online` | configuração do hub | `lyrics_online` | R4 | feita | `[esteira] letras_online` (LRCLIB) |
| `HUB-playlists-sync` | configuração do hub | `playlists_sync` | R4 | feita | `[esteira] playlists_celular` (testes de `curadoria::playlists`) |
| `HUB-dopamine-playlists-dir` | configuração do hub | `dopamine_playlists_dir` | R4 | absorvida | uma só biblioteca dentro do app |
| `HUB-do-celular-dir` | configuração do hub | `do_celular_dir` | R4 | absorvida | uma só biblioteca dentro do app |
| `HUB-propagate-removal` | configuração do hub | `propagate_removal` | R4 | feita | `[esteira] remocao_propagada` (testes de `curadoria::remocao`) |
| `HUB-library-json` | configuração do hub | `library_json` | R4 | absorvida | uma só biblioteca dentro do app |
| `HUB-pc-stats` | configuração do hub | `pc_stats` | R4 | feita | `[esteira] estatisticas_pc` (testes de `curadoria::estatisticas`) |
| `HUB-dopamine-db` | configuração do hub | `dopamine_db` | R4 | absorvida | uma só biblioteca dentro do app |
| `HUB-wishlist-hours` | configuração do hub | `wishlist_hours` | R4 | feita | `[esteira] wishlist_horas` (3/6/12/24 h; testes da wishlist em `esteira/pedir_testes.rs`) |
| `HUB-loose-quiet-seconds` | configuração do hub | `loose_quiet_seconds` | R4 | feita | `[esteira] silencio_soltos_s` (teste das faixas soltas) |
| `HUB-sync-poll-seconds` | configuração do hub | `sync_poll_seconds` | R4 | absorvida | sem sondagem: `sincronia_avaliar` roda quando o aparelho confirma o que recebeu, quando a lista de aparelhos muda e quando um pedido fica Pronto (R5.3) |
| `HUB-api-enabled` | configuração do hub | `api_enabled` | R5 | absorvida | chamadas internas; o celular usa o canal iroh |
| `HUB-api-port` | configuração do hub | `api_port` | R5 | absorvida | chamadas internas; o celular usa o canal iroh |
| `HUB-api-hosts` | configuração do hub | `api_hosts` | R5 | absorvida | sem servidor HTTP: o celular fala pelo canal iroh, que só aceita chaves pareadas |
| `HUB-keep-awake` | configuração do hub | `keep_awake` | R4 | feita | `[esteira] manter_acordado` (`SetThreadExecutionState`, teste do motor) |
| `HUB-phone-mailbox` | configuração do hub | `phone_mailbox` | R5 | absorvida | o canal iroh funciona em qualquer rede |
| `HUB-phone-access` | configuração do hub | `phone_access` | R5 | absorvida | permissões por aparelho no pareamento (R5) |
| `HUB-api` | módulo do hub | `api` | R5 | feita | as rotas da API v1 como operações do canal (`sync::protocolo`, `engine::remoto`); `remoto.rs::motor_atende_o_aparelho`, `canal.rs` |
| `HUB-bridge-client` | módulo do hub | `bridge_client` | R4 | absorvida | o Soulseek é interno |
| `HUB-curation` | módulo do hub | `curation` | R4 | feita | `core-pipeline::curadoria` |
| `HUB-diagnostics` | módulo do hub | `diagnostics` | R4 | feita | `engine::diagnostico` com `esteira/pedidos.json`, `curadoria.json` e `pc-acordado.json` |
| `HUB-discography` | módulo do hub | `discography` | R4 | feita | `core-pipeline::busca::discografia` (testes) |
| `HUB-downloads` | módulo do hub | `downloads` | R4 | feita | `esteira/pedir.rs` (download, troca de fonte, reputação; testes de fluxo com rede falsa) |
| `HUB-events` | módulo do hub | `events` | R4 | absorvida | o barramento de eventos virou `core_model::Event` do motor (`RequestChanged`, `Notice`) |
| `HUB-genres` | módulo do hub | `genres` | R4 | feita | mapa de gêneros em `core-pipeline::organizar` |
| `HUB-importer` | módulo do hub | `importer` | R4 | feita | `core-pipeline::importar` (cópia conferida, testes) |
| `HUB-inbox` | módulo do hub | `inbox` | R4 | absorvida | a caixa de entrada em arquivos (CLI → hub rodando) virou `Comando::Avisar` e `audiophile esteira avisar` |
| `HUB-keepawake` | módulo do hub | `keepawake` | R4 | feita | `engine::curadoria` (PC acordado) |
| `HUB-library` | módulo do hub | `library` | R4 | feita | `core-pipeline::curadoria::biblioteca` (biblioteca.json) |
| `HUB-lyrics` | módulo do hub | `lyrics` | R4 | feita | `core-pipeline::metadados::letras` |
| `HUB-mailbox` | módulo do hub | `mailbox` | R5 | feita | fila sem rede no aparelho, processada uma vez pelo ID (R5.1); `canal.rs::fila_*` |
| `HUB-organize` | módulo do hub | `organize` | R4 | feita | `core-pipeline::organizar` + `nomes` |
| `HUB-pairing` | módulo do hub | `pairing` | R5 | feita | QR com a chave do PC e código de uso único, pendente até permitir (R5.1); `pareamento.rs`, `canal.rs` |
| `HUB-pc-stats-2` | módulo do hub | `pc_stats` | R4 | feita | `core-pipeline::curadoria::estatisticas` |
| `HUB-phone-stats` | módulo do hub | `phone_stats` | R5 | feita | `estatisticas_aparelho` → `aparelho_tocadas` e "amei" (R5.4); `remoto.rs::aparelho_escolhe_o_que_vai_e_manda_estatisticas` |
| `HUB-playlist-bridge` | módulo do hub | `playlist_bridge` | R5 | feita | ponte de playlists da R4.7 pelo canal (`playlists`/`playlists_aparelho`, R5.2); `curadoria/playlists.rs`, `remoto.rs::motor_atende_o_aparelho` |
| `HUB-plugin-install` | módulo do hub | `plugin_install` | R4 | absorvida | o Soulseek é interno |
| `HUB-quality` | módulo do hub | `quality` | R4 | feita | `core-pipeline::busca::qualidade` |
| `HUB-ranking` | módulo do hub | `ranking` | R4 | feita | `core-pipeline::busca::ranqueamento` (testes portados) |
| `HUB-searches` | módulo do hub | `searches` | R4 | feita | buscas com limites em `esteira/pedir.rs` |
| `HUB-service` | módulo do hub | `service` | R4 | absorvida | o app roda em segundo plano na bandeja (R7) |
| `HUB-setup` | módulo do hub | `setup` | R4 | absorvida | primeira execução guiada (R7) |
| `HUB-spectral` | módulo do hub | `spectral` | R4 | feita | `core-pipeline::espectro` (calibrado contra o Python, 20/20 vereditos) |
| `HUB-states` | módulo do hub | `states` | R4 | feita | `core-pipeline::estados` (transições testadas) |
| `HUB-store` | módulo do hub | `store` | R4 | feita | `core-store::esteira` + `core-pipeline::pedidos` (migração 0005) |
| `HUB-syncthing` | módulo do hub | `syncthing` | R5 | absorvida | sincronização própria pelo canal (R-D3, R5.3) |
| `HUB-wizard` | módulo do hub | `wizard` | R4 | absorvida | primeira execução guiada (R7) |

## syncthing

| ID | Tipo | Item | Fase | Estado | Nota |
|---|---|---|---|---|---|
| `SYN-enviar-opus-ao-celular` | funcionalidade | `enviar Opus ao celular` | R5 | feita | tudo dos prontos, como o Syncthing (R5.3); `sincronizar.rs::vai_tudo_dos_prontos_como_o_syncthing` |
| `SYN-confirmar-no-celular-por-arquivo` | funcionalidade | `confirmar 'no celular' por arquivo` | R5 | feita | o aparelho confirma cada arquivo pelo BLAKE3 e o pedido vira No celular (R5.3); `remoto.rs::pedido_pronto_vai_ao_celular` |
| `SYN-retomar-transfer-ncia` | funcionalidade | `retomar transferência` | R5 | feita | `.part` com retomada (R5.3); `sincronizar.rs::retoma_a_parte_e_adota_o_que_ja_estava_la` |
| `SYN-nunca-mandar-arquivo-pela-metade` | funcionalidade | `nunca mandar arquivo pela metade` | R5 | feita | álbum só entra inteiro e conferido; regravado no PC não sai do celular (R5.3); `sincronizar.rs::parte_estragada_e_baixada_de_novo`, `album_sendo_regravado_nao_sai_do_celular` |
| `SYN-vers-es-de-arquivos-substitu-dos` | funcionalidade | `versões de arquivos substituídos` | R5 | feita | versões guardadas 30 dias (R5.3); `sincronizar.rs::versao_melhor_guarda_a_antiga_e_removido_sai` |
| `SYN-pastas-ignoradas` | funcionalidade | `pastas ignoradas` | R5 | feita | `[rede] ignorar` e as regras do `.stignore` (R5.3, configurável na R5.5); `remoto.rs::pedido_pronto_vai_ao_celular` |

## tailscale

| ID | Tipo | Item | Fase | Estado | Nota |
|---|---|---|---|---|---|
| `TSC-acesso-de-qualquer-rede` | funcionalidade | `acesso de qualquer rede` | R5 | feita | iroh: o PC é achado pela chave em qualquer rede (R5.1); E2E pela internet na R5.6 |
| `TSC-conex-o-direta-com-furo-de-nat` | funcionalidade | `conexão direta com furo de NAT` | R5 | feita | iroh fura o NAT e prefere o direto (R5.1); E2E da R5.6 conectou direto; entre redes de verdade foi a prova 4 da R0 e volta no celular na R6 |
| `TSC-relay-quando-n-o-d-direto` | funcionalidade | `relay quando não dá direto` | R5 | feita | relay da n0 quando não dá direto; E2E da R5.6 com `--relay` (só relay) respondeu |
