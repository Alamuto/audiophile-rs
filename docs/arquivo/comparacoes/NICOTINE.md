# Audiophile × Nicotine+: comparação lado a lado (fecho da R3)

Feita em 06/12/2026, no fecho da R3.8. A referência é o código do Nicotine+ (`nicotine-plus-master`, GPL-3,
lido só como especificação) e as telas dele como o código as monta. O lado do Audiophile foi visto em
release, com os dados de exemplo das capturas (`--portatil` e `--abrir soulseek…`, `comunidade…`, `cfg5…`).
Não houve sessão lado a lado na rede real: a mesma conta nos dois apps derruba uma das sessões, e os testes
na rede real ficam com o usuário (a semana de uso do aceite).

A conta das linhas está em `paridade.md`. As 233 linhas do Nicotine+ (190 R3, 41 R3s e 2 pós-R9):
**119 feitas, 96 absorvidas, 18 descartadas, 0 pendentes**.

## Tela por tela

| Tela | Nicotine+ | Audiophile | Veredito |
|---|---|---|---|
| **Buscar** | abas de busca, modo (rede, salas, amigos, usuário), resultados em árvore ou lista, filtros em linha, wishlist em janela | abas em fichas com contagem e estado (girando enquanto pergunta), modo rede, amigos ou usuário, resultados agrupados por pasta com as melhores (vaga livre, fila curta, rápido) em cima, fichas Sem perda e Vaga livre, painel Filtros com a sintaxe do Nicotine+ e "usar em toda busca", wishlist na própria aba com "buscar agora" e estrela na busca aberta | feita. A busca em salas foi absorvida: a sala é um lugar de conversa aqui |
| **Downloads e envios** | árvore por usuário ou pasta, colunas, menu de contexto longo | lista com progresso em mola, estado em selo, velocidade e tempo, ações por linha (pausar, retomar, tentar de novo, mostrar na pasta) e em massa, fila com o lugar do outro lado | feita. Os modos de agrupar foram absorvidos: cada linha já diz pasta e usuário |
| **Navegar usuário** | árvore de pastas e lista de arquivos, baixar pasta, salvar a lista | árvore com contagem, a primeira pasta com arquivos já aberta, arquivos com qualidade, duração e estado, baixar pasta ou arquivo, pastas privadas com cadeado | feita |
| **Perfil** | descrição, imagem, números, "interesses" | faixa com avatar (a imagem dele ou a inicial), números, status, descrição embaixo; buscar nos arquivos, conversar, adicionar amigo, ignorar, banir, pedir de novo; selo vermelho quando ignorado ou banido | feita, e junta as ações que no Nicotine+ ficam no menu |
| **Salas** | lista de salas, chat, membros em tabela, tickers, sala privada | catálogo filtrável, chat com autores coloridos e menção destacada, recados (`/ticker`), painel de pessoas que aparece em janela larga, salas privadas com convite por quem é dono ou operador | feita |
| **Mensagens privadas** | abas por pessoa, histórico em arquivo | conversas em balões, não lidas na lista e na barra lateral, histórico no formato do Nicotine+, reabrem no login, `/me` e `/np` | feita |
| **Amigos** | tabela com colunas e notas | cartões com status, "visto há", nota e fichas (avisar, confiável, prioridade) | feita |
| **Interesses** | gostos, não gostos, recomendações, usuários parecidos | fichas de gosto e não gosto, recomendações nossas ou da rede, pessoas parecidas com afinidade em pontos | feita |
| **Configurações** | diálogo com 20 páginas | uma seção "Soulseek" com 11 blocos (Conta, Rede, Compartilhamento, Downloads, Envios, Perfil, Busca, Conversas, Notificações, Pessoas bloqueadas, Estatísticas), busca que atravessa tudo, textos que gravam com Enter ou ao sair do campo | feita. As opções da janela GTK foram descartadas ou absorvidas pelo app |
| **Estatísticas** | página com contadores e "zerar" | bloco com downloads e envios concluídos de quantos começaram, tamanho, "zeradas há…" e Zerar | feita |

## O que o Audiophile tem e o Nicotine+ não

- O Soulseek dentro do player: baixou, a esteira (R4) põe na coleção; `/np` sabe o que está tocando sem
  integração com outro player.
- Busca com as melhores fontes primeiro e qualidade lida do arquivo (FLAC 24/96 em destaque).
- Wishlist dentro da busca, com a estrela na aba aberta.
- Ausente pela pílula do topo, com volta automática quando foi o tempo que passou.
- Ações de pessoa (conversar, amigo, ignorar, banir) no próprio perfil, sem menu escondido.
- Tamanho sem unidade no filtro vale MiB (no Nicotine+, bytes).
- Mesmas molas, sons e verificações visuais do resto do app.

## Diferenças de propósito

- **Versão 177 com minor própria**, identificando o cliente com honestidade (P5).
- **Comando ao terminar sem shell:** só o programa e os argumentos, com `$` virando o caminho.
- **Ler as pastas ao ligar** sempre acontece (sem opção), e o resto da leitura é diária.
- **Histórico das conversas** fica na pasta de dados, sem escolher outra.
- **Notificações** são os avisos do app, com som, e vão também para a central do Windows quando a
  janela não está na frente; clicar abre a conversa.
- **Descrição do perfil** numa linha (o campo de texto de várias linhas do GPUI é outro tipo).
- **Download interrompido ao fechar** volta na fila e é pedido de novo ao conectar (o Nicotine+ o
  marca como "usuário saiu" até a pessoa aparecer).

## Opções avançadas

Ficam num bloco "Avançado", fechado por padrão no fim da seção Soulseek (a busca das configurações acha
todas): servidor e porta, IP local, faixa de portas, pastas de incompletos e de recebidos, filtros do
compartilhamento, listas de IPs ignorados e bloqueados, motivo para país bloqueado, limite alternativo de
velocidade, máximo de resultados guardados por busca, liga/desliga de cada padrão do filtro de download.

## O que fica para outra fase

- Semana de uso real sem erro de protocolo: com o usuário (aceite da R3).
- Plugins: no plano geral, depois do aceite (pós-R9).
- Idioma da interface: R7.
