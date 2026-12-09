# Audiophile × SoulSync 3.7.2 (09/12/2026)

Base: o código e o README do SoulSync em `../SoulSync-3.7.2` (o app do celular dele fica em outro repositório
e não veio na pasta) e o estado do Audiophile no fim da R8. Licença do SoulSync: **MIT**. Diferente do Antra
(ELv2), dá para aproveitar código dele, desde que o aviso de copyright venha junto.

## 1. São produtos de tipos diferentes

| | SoulSync | Audiophile |
|---|---|---|
| O que é | Servidor caseiro (Docker/Python) para **toda a mídia** da casa: música, filmes, séries, YouTube, audiolivros, podcasts, TV ao vivo | App **de música** para uma pessoa: PC (nativo) + celular (nativo), com a esteira Soulseek → celular |
| Interface | Páginas web (gerenciador + player no navegador) e app Android/Android TV separado | GPUI nativo no Windows; Compose no Android |
| Soulseek | Pelo **slskd**, um programa à parte | **Cliente próprio** (paridade com o Nicotine+: compartilhar, salas, chat, reputação) |
| Fontes de download | Soulseek, Tidal, Qobuz, Deezer, "HiFi", YouTube, SoundCloud, Lidarr, torrent, usenet, em cadeia | Só Soulseek |
| Uso fora de casa | Streaming do servidor; precisa de porta 8443 aberta, UPnP, Tailscale ou Cloudflare (CGNAT bloqueia) | **Cópia offline** sincronizada no celular; canal iroh P2P com relay, sem abrir porta |
| Usuários | Vários perfis, permissões, PIN, aprovação de pedidos, perfil infantil | Uma pessoa |
| Tamanho | ~1,35 milhão de linhas Python + 140 mil JS; ~35 mil testes | ~120 mil linhas Rust + 18 mil Kotlin; 631 testes |

**Conclusão:** em **amplitude**, sim, o SoulSync é muito mais completo. É um projeto de anos, com comunidade,
que tenta substituir a pilha inteira do *arr (Lidarr, Sonarr, Radarr, Overseerr, Plex). Mais da metade dele é
vídeo, audiolivros, podcasts e multiusuário, áreas que nunca estiveram no nosso plano. Em **música para uma
pessoa**, a distância é menor, e em alguns pontos o Audiophile está à frente.

## 2. Onde o Audiophile está à frente

- **Player nativo:** WASAPI bit-perfect/exclusivo, AutoEQ e equalizador, sem conversão para o navegador
  (lá, ALAC/APE/DSD são convertidos para o browser tocar).
- **Soulseek embutido:** nada de slskd à parte; compartilhamento, salas, chat e amigos dentro do app.
- **Celular offline de verdade:** a coleção vai inteira para o aparelho (álbum inteiro, hash, retomada,
  versões por 30 dias). Lá o app é primeiro streaming; os downloads são um extra.
- **Rede sem configuração:** pareamento por QR e iroh com relay público. Lá, longe de casa, é preciso abrir
  porta, usar Tailscale ou Cloudflare, e o serviço de pareamento é central (`connect.ssync.net`).
- **Não depende de nenhum servidor nosso.** O SoulSync usa o próprio domínio para pareamento e certificados.
- **Esteira com detector de FLAC falso calibrado**, conversão Opus própria, ReplayGain/R128 e pedidos do
  celular ao PC.
- **Migração** do Dopamine, Nicotine+, Audiophile antigo e Auxio, com simulação e volta atrás.
- **25 idiomas.** O SoulSync é só em inglês.
- Desktop nativo: abas, Android Auto, widget, Tasker, acessibilidade (AccessKit).

## 3. O que o SoulSync tem e nós não temos (só música)

Marcado por quanto valeria para você: **A** = encaixa direto no Audiophile, **B** = útil, mas é trabalho
grande ou muda o escopo, **C** = fora do que o projeto quer.

| Recurso dele | Nós | Valor |
|---|---|---|
| **Watchlist de artistas/selos**: avisa e baixa lançamentos novos (regras por tipo: álbum, EP, single, ao vivo) | Temos "álbuns que faltam" sob demanda, sem acompanhar artistas | **A** |
| **Perfis de qualidade** com escada (formato, bits, taxa) e "melhorar até o corte"; troca do álbum inteiro de uma vez | "Achar versão melhor" manual, por álbum | **A** |
| **Quarentena e revisão** com motivo e quem enviou; lixeira com retenção; trilha de auditoria por faixa | Laudo e linha do tempo do pedido; lixeira da curadoria | A (já quase lá) |
| **Caixa de importação** estilo Picard: identifica por ISRC, tags, nome e AcoustID; linha de confiança; parear faixas arrastando | Esteira importa o que baixou; revisão de metadados incertos | **A** |
| **Saúde da biblioteca**: nota, caixa de achados, "corrigir tudo o que é seguro", mais de 40 tarefas agendadas (duplicatas, órfãos, tags inconsistentes, faixas curtas, pastas vazias) | Curadoria básica (lixeira, remoção, estatísticas) | **A** |
| **Análise de BPM, tom e início/fim real** de cada faixa, em segundo plano | Só a onda (picos e clímax) | A |
| **Editor de tags** com prévia do diff; trocar a edição do álbum regravando as tags; cadeado de "revisado" | Não há editor de tags na interface | A |
| **Playlists espelhadas** de Spotify, Deezer, Tidal, YouTube, Apple, ListenBrainz, Last.fm, CSV/M3U, com sincronização agendada que baixa o que falta | Playlists próprias + importação das do Dopamine | B (exige catálogo externo e conta) |
| **Descobrir mais rico**: mixes que se renovam ("Fresh Tape", "Time Machine", construtor de mix), estações, Deezer Curated, ListenBrainz, mapa de artistas, notícias, shows perto | Descobrir, Rádio, Parecidas (só da sua coleção e do Last.fm) | B |
| **Importar histórico** do Last.fm, ListenBrainz e do export do Spotify; "Seu ano" no estilo Wrapped | Estatísticas próprias; histórico do Dopamine e do Auxio | **A** (o histórico do Last.fm é seu) |
| **ListenBrainz** como scrobble principal (o Last.fm vai cobrar pela API a partir de 01/12/2026) | Há código de ListenBrainz no `core-meta` só para consultas | **A** (verificar o aviso deles sobre o Last.fm) |
| **Backups** de todos os bancos com verificação, restauração e "tudo num arquivo" | Pontos de volta só da migração | **A** |
| **Automações** QUANDO → FAÇA → ENTÃO, avisos por Discord, Telegram, ntfy… | Não | B |
| **API Subsonic** (tocar em Symfonium, Feishin…) | Não | C (o celular já é nosso) |
| **Identificar música** pelo microfone (Shazam) | Não | B (serviço de terceiros) |
| Fontes Tidal/Qobuz/Deezer/YouTube/torrent/usenet | Só Soulseek | C (o plano é Soulseek; as de streaming são juridicamente cinzentas) |
| Chromecast, festas de audição, chat interno, Sample Studio, vídeo, podcasts, audiolivros, multiusuário | Não | C |

## 4. Coisas dele que valem como ideia, mesmo sem copiar o recurso

- **Explicar por que algo travou**, em palavras simples, em cada item da wishlist (a "Nebula" agrupa por
  "não achei" e "baixei, mas recusei").
- **Pausa por pane**: um serviço que falha várias vezes seguidas (MusicBrainz, Last.fm…) fica pausado por um
  tempo, em vez de cada consulta esperar o timeout e marcar a coleção como "não encontrado".
- **Publicação atômica do álbum**: o álbum só aparece inteiro, nunca pela metade. A nossa esteira já faz isso
  no celular; vale conferir na coleção do PC.
- **Ritmo de downloads** e espera pela volta do login do Soulseek, retomando do mesmo par.
- **Modelos de nome** com prévia ao vivo e a separação de artistas homônimos (desambiguação do MusicBrainz).
- **Gêneros com árvore**: gênero que não está na sua lista vira o "pai" mais próximo em vez de sumir.

## 5. Sugestão

Não trocar de projeto: o SoulSync é um servidor web para a casa inteira e não faz o que o Audiophile faz
(player nativo bit-perfect, Soulseek próprio, celular offline sem abrir porta, tudo num PC com Windows).
Vale **trazer os itens "A"** como uma fase nova depois da R9 (ou antes, se você quiser), começando pelos de
maior retorno no uso diário:

1. Watchlist de artistas + perfis de qualidade (a esteira busca sozinha o que sai de novo, na qualidade que
   você quer). Isso mexe na regra "a esteira não busca no PC", então só com o seu aval.
2. Saúde da biblioteca + caixa de importação estilo Picard.
3. Importar o histórico do Last.fm/ListenBrainz e scrobble no ListenBrainz.
4. Backups dos bancos.
5. Editor de tags + BPM/tom.

Como a licença é MIT, as regras deles (ranqueamento de qualidade, árvore de gêneros, tarefas de manutenção)
podem ser portadas para Rust levando junto o aviso de copyright deles (num arquivo de terceiros novo, ainda não existe).

## 6. Decisão (09/12/2026)

O usuário decidiu: **depois da R9, trazer tudo do SoulSync, menos a parte de vídeo**, incluindo "melhorar até
o corte". Plano da fase em `R10.md`, que começa por um questionário de abertura (A1–A9) para os pontos que
esbarram em decisões anteriores (baixar de serviços de streaming, a regra da esteira, servidor central dos
rankings, chaves de terceiros).
