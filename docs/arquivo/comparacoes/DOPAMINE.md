# Audiophile × Dopamine: comparação lado a lado (aceite da R2)

Feita em 05/12/2026 no fecho da R2.7d. Os dois apps estavam abertos na mesma máquina: o Dopamine 3 compilado
do código (repositório `digimezzo/dopamine`, só para olhar) e o Audiophile em release com a pasta de
demonstração. As imagens lado a lado ficam fora do repositório, porque mostram a biblioteca real do
usuário; as do Audiophile usam só os dados de demonstração.

A conta das linhas está em `paridade.md`. Das 176 linhas da R2: **119 feitas, 54 absorvidas, 3 descartadas,
0 pendentes**. Outras quatro saíram da R2 por decisão de fase: idioma (R7) e as três de atualização (R8).

## Tela por tela

| Tela | Dopamine | Audiophile | Veredito |
|---|---|---|---|
| **Coleção: artistas, gêneros e álbuns** | três colunas (lista de artistas, álbuns do artista, faixas do álbum) e o "zoom semântico" das letras | lista ou grade à esquerda e detalhe com cabeçalho grande à direita; letra no teclado salta para o nome e repetir anda entre os da mesma letra | paridade, com outro desenho. As três colunas foram absorvidas pelo detalhe, que mostra mais (capa, ano, duração, qualidade) |
| **Coleção: faixas** | tabela com colunas escolhidas, ordem por cabeçalho | tabela com colunas em fichas ou no botão direito do cabeçalho, seleção múltipla (Ctrl/Shift/Ctrl+A), busca aproximada, esconder repetidas, ir até a tocando (Ctrl+J), rolagem lembrada | feita, e vai além |
| **Coleção: pastas** | navegação por pastas | navegação por pastas com as faixas de cada uma | feita |
| **Playlists** | pastas de playlists, inteligentes, arrastar faixas | pastas, inteligentes com editor de regras, importar e exportar em 5 formatos, arrastar de qualquer lista para o painel "Soltar numa playlist", teclado (↑/↓, ←/→, Enter, Delete) | feita, e vai além |
| **Tocando agora** | capa grande, cor da capa, fila, letra; vista "parede de capas" | capa voando da barra, cor da capa em OKLab, fila arrastável, letra sincronizada palavra por palavra, caminho do sinal (bit-perfect, taxa, ReplayGain) | feita. Não temos a parede de capas: ela entra na lista de ideias da R7 (não é linha da matriz) |
| **Capa cheia** | capa em tela cheia com controles | capa cheia com controles que somem depois de 3 s e voltam ao mexer o mouse | feita |
| **Miniplayer** | tipos de player separados (`playerType`), sempre por cima, travar posição, sempre mostrar a música | um player só com modos completa, capa e mini; o mini em barra ou em capa, "sempre a música", opacidade (volta ao normal no hover), alfinete e cadeado no próprio mini | feita. Os tipos de player foram absorvidos pelos modos |
| **Equalizador** | janela própria, 10 bandas, curva preenchida até embaixo | cartão nas configurações, 10 bandas e 14 predefinidos, bandas em mola e curva suave que passa pelo centro de cada botão, preenchida até o zero | feita. O preenchimento até o zero mostra o que é reforço e o que é corte |
| **Configurações** | páginas com abas | sete seções com busca em todas, deslizadores, segmentos, prévia dos temas | feita |
| **Barra de título** | própria ou do sistema | própria (padrão) ou do Windows, valendo ao reabrir | feita |
| **Windows** | bandeja, SMTC, botões na miniatura, capa no ícone | bandeja com menu, SMTC com AUMID, botões anterior/tocar/próxima na miniatura, capa no ícone da barra de tarefas | feita |
| **Serviços** | Last.fm, Discord, imagens de artista | Last.fm e ListenBrainz, Discord, imagens de artista, letras do LRCLIB, metadados do MusicBrainz | feita, e vai além |

## O que o Audiophile tem e o Dopamine não

- Saída WASAPI exclusiva bit-perfect, com o caminho do sinal à vista.
- Letra sincronizada palavra por palavra.
- Importação de perfis do AutoEQ no equalizador (arquivo, colar ou soltar).
- Pacotes de tema com recarga ao vivo e galeria com prévia.
- Paleta de comandos (Ctrl+K) que atravessa telas, ações e configurações.
- Busca aproximada e "esconder repetidas" em Faixas.
- Painel "Soltar numa playlist" ao arrastar faixas.
- Molas em toda transição e "reduzir movimento".
- Visualizador na barra em três estilos.

## O que fica para outra fase

| O quê | Fase | Por quê |
|---|---|---|
| Inglês e os 25 idiomas do Dopamine | R7 | PT-BR está pronto; os idiomas vão juntos com o acabamento (decisão do usuário no aceite) |
| Verificar e baixar atualizações | R8 | depende do instalador e da migração |
| Painel próprio da bandeja | R7 | o menu nativo da bandeja já cobre a paridade; o painel é acabamento |
| Parede de capas no tocando agora | R7 (ideia) | não é linha da matriz |
| Nome no painel de mídia do Windows depois do AUMID | conferir no app instalado | o código grava o registro, mas só dá para olhar o painel com o app instalado |

## Descartadas (3)

- `tracksPageColumnsOrder`: as colunas seguem a ordem de leitura (título primeiro, duração no fim); só a visibilidade muda.
- `showSquareImages`: a forma diz o tipo, com capas quadradas e pessoas redondas. É uma regra só para o app inteiro.
- `useCompactYearView`: sem cabeçalhos de ano. O ano já aparece sob cada capa, e a ordem por ano agrupa sozinha.
