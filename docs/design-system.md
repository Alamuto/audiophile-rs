# Design system v3 do Audiophile

Uma só linguagem para o app do computador (GPUI) e o do celular (Compose). Herda tudo do v1
(o `DESIGN.md` do repositório privado `app3`, do sistema antigo): os tons de estado, a grade
de 4 px, os sons sintetizados, o tato com significado e a verificação por captura. A partir daí vai além,
em movimento, material, cor, som e verificação.

**Fonte única:** [`design/tokens.toml`](../design/tokens.toml). Na R1 um gerador cria
`crates/ui-theme/src/tokens.rs` (Rust) e `Tokens.kt` (Kotlin) a partir desse arquivo. Nenhuma cor,
duração, mola ou tamanho é escrito à mão fora dele, e o CI recusa literal de cor fora do tema.

Referências: Apple HIG (motion, materials, sound, haptics, typography), Material 3 (color roles, state
layers, motion physics), WCAG 2.2 AA, a pesquisa de molas físicas do SwiftUI e do Compose (resposta e
amortecimento, interrupção com velocidade preservada) e Refactoring UI (hierarquia, espaço, sombras).

---

## 1. Princípios

1. **Nada é estático, nada é gratuito.** Toda mudança de estado tem transição. Toda transição explica
   algo: de onde a coisa veio, para onde foi, o que mudou. Animação decorativa sem significado não entra.
2. **Física, não cronômetro.** Movimento é feito com molas interrompíveis. Clicar no meio de uma
   animação muda o destino sem tranco, porque a velocidade continua.
3. **A música é a protagonista.** A capa que toca dá a cor ao app inteiro. A interface se recolhe quando
   a música está em primeiro plano. Sons de interface nunca brigam com a faixa.
4. **Calma por padrão.** Uma ação principal por tela, densidade confortável e nada piscando. Brilho e
   pulso ficam para o que está de fato trabalhando.
5. **Consistência total.** O mesmo estado tem a mesma cor, o mesmo ícone, o mesmo som e a mesma
   vibração no computador e no celular, em todas as telas.
6. **Luxo mensurável.** Cada regra abaixo tem um número e um teste (seção 12).

## 2. Cor

### Papéis

Os componentes usam papéis, nunca valores: `bg`, `surface`, `surface-raised`, `surface-overlay`,
`outline`, `text`, `text-muted`, `text-faint`, `scrim`, `accent`, `on-accent` e os tons. Há três temas:
**escuro** (padrão), **claro** e **preto puro** (OLED). Por padrão o app segue o tema do sistema.

### Acento vindo da capa

1. A capa que toca é reduzida a 64×64 e agrupada em cores (k-means em OKLCH, k = 5).
2. Vence o grupo com maior `população × croma`. Se o croma ficar abaixo de 0,06 (capa cinzenta), entra o
   acento padrão.
3. A luminosidade é ajustada até o contraste com `surface` atingir **4,5:1** para texto e **3:1** para
   ícones e anel de foco (WCAG 1.4.3 e 1.4.11), no tema atual. `on-accent` é branco ou quase preto,
   escolhido pelo contraste.
4. A troca de acento interpola em OKLCH com a mola `gentle` (0,8 s): o app inteiro "respira" para a cor
   da faixa nova, sem salto.
5. O resultado fica em cache por álbum. O cálculo roda fora da thread da interface e nunca atrasa a
   troca de faixa.

Desligável: Aparência → "Cor da capa" (aí o acento é o escolhido pelo usuário ou o do sistema).

### Tons de estado (iguais ao v1)

| Tom | Cor | Estados de pedido | Sinal visual | Som | Tato |
|---|---|---|---|---|---|
| ok | `#2E9E5B` | concluido, no_celular, sem_celular | a etiqueta salta (`bouncy`), brilho verde varre o cartão uma vez | *chegou* | CONFIRM |
| warn | `#D08A1C` | escolhendo, quarentena, na_wishlist, sem_resultado | botão de ação ao lado da etiqueta | *atenção* (só quando passa a precisar de você) | — |
| error | `#D9534F` | erro | mensagem em vermelho com "tentar de novo" | *erro* | REJECT |
| busy | acento | buscando → sincronizando | ponto pulsando, barra com brilho correndo | — | — |
| off | cinza 60% | cancelado | sem faixa de estado | — | CONTEXT_CLICK ao cancelar |

A lista vive em `core-model` (`RequestState::tone()`, 17 estados), testada contra esta tabela.

## 3. Tipografia

- **Figtree** (licença OFL), geométrica, vai embutida nos dois apps em quatro pesos estáticos (Regular, Medium,
  SemiBold, Bold). Durações, contagens, tamanhos e velocidades usam **números tabulares** (`tnum`), para nada
  tremer enquanto o valor muda.
- A escala é fixa, com oito degraus (`display` → `micro`) definidos nos tokens. No celular cada degrau tem
  o seu valor em sp e respeita o tamanho de fonte do sistema até 200% sem cortar texto.
- A hierarquia nasce de peso e cor (`text` / `muted` / `faint`), não de tamanho a mais.
- Acessibilidade tem um "tamanho do texto" (90–200%). Até 140% só as letras crescem; daí em diante a interface inteira
  cresce junto, para nada ser cortado. Quando falta lugar: rodapés de botões e seletores quebram em linhas, um diálogo sem
  lista própria rola inteiro, e em página com menos de 520 px de altura o cabeçalho da coleção fica numa linha só.
- Cores de texto do PC passam por `acesso_ui`: `legiveis` ajusta os textos secundários do tema e `tom(cor)` as cores de
  aviso, erro e ok, sempre contra a pior superfície. Texto colorido novo usa `tom`, nunca a cor crua.
- Campo de texto do PC é `Entrada::nova(...)`: a dica vira o nome para o leitor de tela e ganha reticências se não couber.
- Ao trocar texto (título da faixa, contador) há crossfade com deslocamento de 4 px. Números que contam
  rolam dígito a dígito.

## 4. Espaço, forma e profundidade

- Grade de **4 px**. Margens de tela: 24 px no computador, 16 dp no celular. Entre cartões: 12 px.
- Raios: 6 (pequeno), 10 (campo, botão), 12 (cartão), 16 (painel), 24 (folha), pílula (etiqueta, chip).
- **Elevação em camadas:** cada nível soma uma sombra curta e nítida a outra longa e difusa
  (`e1`–`e4`), como luz real. No tema escuro a elevação também clareia a superfície.
- **Materiais:** barras flutuantes, paleta de comandos e menus usam vidro (desfoque de 30 px e tinta de
  72%) onde o GPUI permitir, o que será confirmado na prova 1. Sem desfoque usam superfície opaca, nunca
  transparência ilegível.
- **Tocando agora:** a capa gigante desfocada (80 px) e escurecida (55%) fica ao fundo, com um leve
  movimento de paralaxe ao mover o mouse. Com movimento reduzido ela fica parada.
- Cartão de pedido: superfície própria, borda só no hover e faixa de estado de 3 px à esquerda.

## 5. Movimento

### Molas

| Mola | Resposta | Amortecimento | Uso |
|---|---|---|---|
| `snappy` | 0,25 s | 0,90 | hover, toque, alternar, anel de foco |
| `smooth` | 0,40 s | 1,00 | entrar, mudar de estado, expandir, navegar |
| `bouncy` | 0,50 s | 0,72 | celebração: "chegou", contador que pula |
| `flight` | 0,55 s | 0,86 | capa voando, elementos compartilhados entre telas |
| `gentle` | 0,80 s | 1,00 | acento, fundo de capa, troca de tema |
| `drag` | 0,18 s | 0,95 | seguir o ponteiro ou o dedo ao arrastar e reordenar |

Conversão (massa 1): rigidez = (2π / resposta)², amortecimento = 4π · fração / resposta. A mola acaba
quando deslocamento < 0,5 px e velocidade < 1 px/s. Ao soltar um arrasto, a velocidade do gesto vira a
velocidade inicial da mola.

Curvas fixas (`emphasized`, `decelerate`, `accelerate`) ficam só para opacidade pura, progresso
indeterminado e brilho de esqueleto.

### Coreografia

- **Entrar:** subir 10 px + aparecer (`smooth`). Listas entram em cascata de 30 ms, no máximo 8 itens; o
  resto entra junto.
- **Sair:** encolher para 96% + sumir (`smooth`, 70% do tempo de entrada). Sair é sempre mais rápido.
- **Reordenar e filtrar:** os itens deslizam até o lugar novo (animação de layout), nunca pulam.
- **Navegar:** a tela nova entra 24 px na direção da navegação. Voltar inverte.
- **Elemento compartilhado:** a capa sai da grade, voa até o "tocando agora" (`flight`), muda de raio e
  de sombra no caminho, e o fundo desfocado aparece por baixo. Fazer isso a 120 Hz é a prova 1 da R0.
- **Só anima o que é novo.** Dados que chegam do núcleo trazem identidade estável. Item já mostrado não
  reanima. Progresso parte do valor anterior.
- **Esqueletos, nunca branco.** O que carrega mostra a forma final com brilho correndo (1,4 s). Se
  carregar em menos de 150 ms, o esqueleto nem aparece.
- **Nenhum salto de layout.** O espaço é reservado antes do conteúdo chegar: capas têm proporção fixa e
  listas têm altura estimada.

### Movimento reduzido

Segue a configuração do sistema ("Efeitos de animação" no Windows, "Reduzir movimento" no macOS,
"Remover animações" no Android) e pode ser forçado no app. Deslocamentos, voos, paralaxe, pulsos e
brilhos viram crossfade de 120 ms. Cor e estado continuam mudando. Com isso, nenhuma informação depende
de movimento.

## 6. Estados de interação

Todo elemento interativo tem os seis estados, com as mesmas regras em toda parte:

| Estado | Desktop | Celular |
|---|---|---|
| repouso | — | — |
| hover | camada do acento a 8%, `snappy` | — |
| pressionado | camada a 14% + escala 0,98, `snappy` | ondulação a partir do dedo + escala 0,98 |
| foco (teclado) | anel de 2 px no acento, afastado 2 px, `snappy`; só com teclado (`:focus-visible`) | anel ao navegar por teclado ou controle |
| desabilitado | 38% de opacidade, sem hover, com dica do porquê | igual |
| arrastando | elevação `e3`, escala 1,02, `drag` | igual + GESTURE_START |
| carregando | o rótulo vira esqueleto ou anel, a largura se mantém | igual |

Alvo mínimo: 24 px no computador com o mouse (WCAG 2.5.8), **44 px no modo toque** e 48 dp no celular.

### Toque no computador

O primeiro toque de verdade liga o modo toque e um mouse ou touchpad de verdade o desliga (o mouse que o Windows inventa a
partir do toque não conta, nem um esbarrão de menos de 4 px). O teclado não muda o modo, e nada muda de tamanho com o dedo na
tela. No modo toque:

- Controles e linhas têm 44 px ou mais (`acesso_ui::alvo`); com o mouse a densidade é a de sempre.
- O que aparecia só com o mouse em cima fica à vista (`acesso_ui::revelar`), e o realce de mouse some.
- Arrastar rola com inércia, um eixo por vez, e nunca aciona o que está embaixo; um toque curto clica; segurar abre o menu do
  botão direito.
- Um controle de valor diz em que eixo o dedo o puxa (`.arrasta_com_o_dedo`): no outro eixo a tela rola.
- Um campo em foco nunca fica atrás do teclado na tela: a janela se encolhe até a altura livre.
- Alvo menor só declarado, com o motivo (`.alvo_livre("...")`). Usos hoje: links no meio do texto de uma linha, em que a
  linha inteira é o alvo; links da faixa que toca, que a tela Tocando tem maiores; e as cinco estrelas de uma linha, que também estão no menu dela.

### Barra de rolagem

Tudo que rola com conteúdo sobrando mostra a barra, sempre à vista: 14 px de faixa (22 px na larga), polegar arrastável de no
mínimo 36 px, clique na faixa pula uma página. A faixa é reservada, então a barra nunca cobre texto nem botão. Vem sozinha com
`overflow_y_scroll`; `.barra_por_fora()` é para tabelas com cabeçalho alinhado, e `.sem_barra("motivo")` é a exceção.

## 7. Som

Os sons de interface são **sintetizados pelo motor de áudio do próprio app**, sem arquivos e com o mesmo
timbre do v1 (sino suave com eco curto e escuro):

| Som | Quando | Forma |
|---|---|---|
| *enviado* | pedido feito, download na fila | Ré → Lá, 0,25 s |
| *chegou* | álbum pronto (no PC ou no celular) | arpejo de Ré maior em sino, 0,9 s |
| *atenção* | um pedido passou a precisar de você | Lá suave, duas vezes, 0,4 s |
| *erro* | algo falhou | Lá → Fá# abafado, 0,35 s |
| *pareado* | celular conectado pela primeira vez | quinta ascendente com brilho, 0,6 s |

Regras:
- O som toca −26 dB abaixo do volume da música, e a música **abaixa 9 dB por baixo** (ataque de 60 ms,
  volta em 400 ms). Nunca há som por cima da música sem ducking.
- Em saída **exclusiva / bit-perfect** os sons ficam mudos, porque mixar quebraria o bit-perfect.
- O mesmo som não se repete em menos de 400 ms: vários eventos juntos tocam uma vez.
- Nunca toca com a janela minimizada nem durante "não perturbe".
- Desligável em Aparência → "Sons da interface".
- **Celular:** sem som, porque o app está tocando música. O retorno é tátil.

## 8. Tato (celular)

Só existe vibração que tenha significado, sempre pelos efeitos do sistema, respeitando a configuração
do aparelho: CONFIRM (pedir, chegou), REJECT (falhou), CONTEXT_CLICK (cancelar, toque longo),
SEGMENT_FREQUENT_TICK (detentes do volume e do seletor de posição), GESTURE_START e GESTURE_END (pegar e
soltar ao reordenar).

## 9. Fluxos e texto

- **Paleta de comandos (Ctrl+K):** alcança toda tela, ação, configuração, álbum, artista e usuário do
  Soulseek. Busca aproximada, resultados por seção, mostra o atalho de cada comando.
- **Atalhos de teclado em todas as telas**, listados com `?`. Também funcionam com controle e no controle
  remoto do celular.
- **Desfazer em vez de "tem certeza?":** o que dá para desfazer acontece na hora, sem diálogo, com um aviso
  que tem "Desfazer" por 8 s; onde há lista, Ctrl Z desfaz também, uma ação de cada vez, até a primeira.
  - "Desfazer" devolve tudo o que a ação mudou (arquivos, notas, "Amei", playlists, lugar na lista). Se não
    devolve tudo, não é desfazível.
  - **Confirmação** só para o que não volta (apagar de vez, esquecer um aparelho), para o que muda muita coisa de
    uma vez, e para programas de outras pessoas (instalar plugin, escolher ou tirar o navegador dos plugins). Ela
    diz quantos e quais, e aparece **uma vez por lote**, nunca uma por item.
  - Trabalho que se repete tem **ação em massa** ("Ficar com as sugeridas", "Esquecer todos"): uma pergunta, um
    "Desfazer" para o lote inteiro.
  - Cliques seguidos entram numa fila. A tela não trava, e a lista não anda debaixo do mouse.
  - O que demora mostra quanto falta e tem como parar. O que é solto ou colado durante o trabalho espera a vez,
    nunca é ignorado.
- **Estado vazio:** ícone animado discreto, uma frase e o próximo passo com botão.
- **Erros:** o que aconteceu, por quê (se souber) e o que fazer, com o botão da ação. Código técnico só
  em "detalhes".
- **Voz:** português do Brasil direto, frases curtas, sem jargão ("Baixando 4 de 12", não "Transfer
  queued"). O produto se chama **Audiophile** em todos os textos.
- **Primeira execução guiada:** pastas, Soulseek, celular. Cada passo pode ser pulado e retomado.

## 10. Acessibilidade

- AccessKit no GPUI (Narrator, VoiceOver, Orca) e semânticas do Compose: todo controle tem nome, papel,
  estado e valor.
- Região viva para status, progresso (a cada 10%, não a cada byte) e avisos.
- Navegação completa por teclado com ordem de foco lógica. Pular para o conteúdo, para o player e para a
  busca.
- Contraste AA verificado no CI para os três temas e para os acentos gerados de uma amostra de capas.
- Nenhuma informação só por cor: cada tom também tem ícone e texto.
- Texto até 200% sem cortar; alto contraste do Windows respeitado, ou ligado no app: fundo e texto puros, contornos fortes e
  texto a 7:1 em qualquer tema.
- No computador, **Configurações › Acessibilidade** reúne modo toque, alvos maiores, barra larga, tamanho do texto, alto
  contraste, foco sempre visível e movimento reduzido. O padrão não muda nada, e um botão volta a ele.
- Quem tem `on_click`, id e a mãozinha já é botão para o leitor de tela e entra no Tab; o texto de dentro é o nome. Só ícone:
  dê o nome com `botao_a11y` ou `aria_label`. Chaves, abas e deslizadores dizem o estado e atendem às setas.
- Menu e diálogo prendem o Tab, Esc fecha um por vez, e o foco volta a quem abriu.
- Avisos são lidos sozinhos: erro na hora, o resto quando o leitor termina a frase.
- A bancada reprova o quadro com rolagem sem barra, botão sem nome ou fora do Tab, alvo pequeno no toque ou texto abaixo de AA
  (docs/BANCADA.md).

## 11. Idiomas

`fluent-rs` no núcleo e no desktop, recursos do Android no celular, com as mesmas chaves geradas de um
só arquivo. Português do Brasil e inglês desde a R1; os 25 idiomas do Dopamine entram na R7. Plurais,
datas, números e tamanhos seguem o idioma. Os layouts aguentam textos 40% mais longos (alemão).

## 12. Verificação visual e medidas

Nenhuma mudança visual entra sem captura nova revisada.

**Desktop (GPUI):**
1. **Relógio virtual:** nos testes a animação anda por um relógio controlado, então cada quadro é
   determinístico.
2. **Capturas de referência** por tela × tema (escuro, claro, preto) × escala (100, 150, 200%) × idioma
   (pt-BR, en) × movimento (normal, reduzido), renderizadas fora da tela. Se o GPUI não renderizar fora
   da tela no Windows, usa-se janela oculta com leitura do quadro; isso será confirmado na prova 1.
3. **Quadros de animação:** cada transição é capturada em 0, 25, 50, 75 e 100% e montada numa folha de
   contato, que é revisada como imagem.
4. **Comparação perceptual** (DSSIM) com tolerância por tela. O CI anexa ao PR o antes, o depois e a
   diferença.
5. **Tempo de quadro:** instrumentação por quadro. No computador de referência o CI falha se o p99 passar
   de **8,3 ms** (120 Hz) nas telas principais ou se houver qualquer quadro acima de 16,7 ms durante
   uma transição.
6. **Salto de layout:** a posição dos elementos-âncora antes e depois do carregamento tem de ser igual.

**Celular (Compose):** Roborazzi para capturas na JVM (mesma matriz, com tamanhos de fonte 100 e 200%) e
Macrobenchmark para quadros perdidos (*jank*) e partida a frio.

**Contraste e alvos:** um teste percorre a árvore de acessibilidade de cada tela e confere o contraste de
cada texto e o tamanho de cada alvo.

**Revisão humana:** a cada fase, as folhas de contato e um vídeo curto das transições vão para a
aprovação do usuário.

## 13. Como os componentes usam isto

Todo componente de `ui-desktop` (e o seu par em Compose) recebe só papéis e tokens, declara os seis
estados da seção 6, tem captura de referência e folha de animação, e entra no catálogo de componentes
(uma tela de demonstração dentro do próprio app, aberta com `--catalogo`) com todos os estados lado a
lado.
