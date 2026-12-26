# A bancada de testes da interface

O agente vê e aciona tudo no app pelo nome, sem coordenadas de tela, e roda varreduras e sequências aleatórias
em dezenas de configurações de computador ao mesmo tempo. Comandos em `tools/dev/bancada.py` (o topo do arquivo
lista todos); regras de onde testar em [TESTES.md](TESTES.md).

```powershell
python -X utf8 tools/dev/bancada.py rapido      # ~2 min: todo envio (já incluso em antes-de-enviar.ps1)
python -X utf8 tools/dev/bancada.py completo    # 20 a 40 min, até os limites: só antes de versões x.y (2.5, 3.0)
python -X utf8 tools/dev/bancada.py galeria     # ~5 min: o app de verdade, uma captura de cada caso em 5 configurações
python -X utf8 tools/dev/bancada.py varrer --cenario padrao --filtro "tela:nova"   # só a parte nova
python -X utf8 tools/dev/bancada.py limpar      # apaga tudo o que a bancada guarda em testes\tmp\bancada
python -X utf8 tools/dev/bancada.py app         # o app de verdade num perfil de teste, com o canal ligado
python -X utf8 tools/dev/bancada.py canal arvore
python -X utf8 tools/dev/bancada.py canal clicar topo_config
python -X utf8 tools/dev/bancada.py canal captura config
```

E o que o registro permite (seção "O juiz do registro"):

```powershell
python -X utf8 tools/dev/bancada.py referencia mostrar    # o que as últimas rodadas acrescentariam à referência
python -X utf8 tools/dev/bancada.py referencia gravar
python -X utf8 tools/dev/bancada.py roteiro RELATO.txt    # refaz os passos de um relato, com a biblioteca falsa
python -X utf8 tools/dev/juiz.py ler RELATO.txt           # as mesmas regras num registro de verdade
python -X utf8 tools/dev/juiz.py tempo RELATO.txt         # a linha do tempo dele
```

## O que foi escolhido, e por quê

O que havia de pesquisa (o GPUI desta cópia, o jeito do Zed, AccessKit, Playwright, proptest):

- **GPUI já traz** `TestAppContext`/`HeadlessAppContext`: plataforma de teste, executor determinístico
  (`TestDispatcher`, semente), relógio simulado (`advance_clock`) e entrada simulada. O `HeadlessAppContext`
  aceita o sistema de texto real (DirectWrite), então as medidas de texto são as do app. O que falta nele é
  *ver* a tela: `debug_bounds` só acha elementos marcados um a um com `debug_selector`.
- **AccessKit** (o GPUI tem): só entram na árvore os elementos com `.role()` e id; o app não marca quase nada
  (1 `role` em ~70 mil linhas). Marcar tudo seria um trabalho enorme e ainda deixaria o texto de fora.
- **Playwright** é a referência de testes de interface: localizadores por papel e texto, ações que passam pelo
  caminho real da entrada, espera pelo estado em vez de sono. **proptest**/fuzz: sequências aleatórias
  reproduzíveis por semente.

A escolha, em camadas:

1. **Gravador de quadro dentro do GPUI** (`vendor/gpui-pre`, ~250 linhas, `vendor/gpui-pre/BANCADA.md`). Com a
   bancada ligada, cada quadro guarda cada elemento com id ou área de mouse (caminho de ids, área, parte
   visível depois dos recortes, se aceita clique, clique direito, arrasto, rolagem, foco, e os papéis e
   estados de acessibilidade quando há) e cada linha de texto pintada (área, parte visível, se o GPUI a
   encurtou). Não pede nada às telas: tudo que existe aparece, inclusive o que a acessibilidade não vê.
   Desligado, custa uma leitura de `AtomicBool` por elemento.
2. **Árvore e localizadores no estilo Playwright** (`crates/ui-desktop/src/bancada/mod.rs`). Cada elemento
   tem nome interno estável (o caminho de ids sem as partes que mudam), papel, texto, estado, área e ações.
   Acha-se por nome (ou o fim dele), por texto ou por `#N`. As ações viram eventos de entrada de verdade
   (mouse, rolagem, teclas, digitação pelo IME) entregues por `Window::dispatch_event`, a mesma porta do
   Windows: um clique num botão coberto por um diálogo cai no diálogo, como para o usuário.
3. **Sem janela, determinístico** (`bancada/sem_janela.rs`, feature `bancada`): a interface inteira no
   `HeadlessAppContext` com DirectWrite. Nenhum sono nem relógio real para esperar: os quadros são pedidos à
   mão e o relógio anda 16 ms por quadro (e `relogio_s`, 60 s por padrão, em passos de 10 s no "relógio acelerado").
4. **Canal de controle do app de verdade** (`bancada/canal.rs`): `--portatil PERFIL --bancada`. Mesma
   árvore e ações, mais o estado interno e a captura da janela pelo próprio app (PrintWindow).
5. **Mundo falso e cenários** (`bancada/mundo.rs` e a lista em `bancada.py`): cada cenário é uma combinação
   das dimensões; o modo completo cobre os pares, não o produto inteiro (o produto daria milhares).
6. **Um processo e um perfil novo por caso**, em paralelo: nenhum caso vê o que o anterior deixou (diálogo, menu,
   playlist, configuração, variável estática), e a ordem não importa. Abrir o app custa 0,1 a 1 s, então o perfil
   `bancada` compila com `opt-level = 1`. A partir de 50 mil faixas as telas e os diálogos vão em oito grupos por
   cenário (abrir custaria minutos); os fluxos, nunca. Relatório JSON + HTML, cada caso ruim com o comando que o repete.

Por que isto é o estado da arte *para este app*: junta o executor determinístico do próprio GPUI (o que o
Zed usa) com localizadores e ações reais no estilo Playwright, sobre uma árvore que vem do quadro pintado, não
de marcações manuais; é o único jeito de ver 100% da tela num GPUI que quase não expõe acessibilidade.

O que ficou de fora, de propósito: **snapshots de imagem** sem janela (o GPUI de teste no Windows não tem
renderizador sem tela; a árvore cobre o que um diff de imagem pegaria em layout e texto, e a captura real
vem pelo canal). **Encolher** a sequência aleatória que falhou (o proptest faz): o relatório dá semente e
número do passo, e o modo `aleatorio --passos N` repete até ali.

## As dimensões

| Dimensão | Como |
|---|---|
| Janela e escala | `largura`, `altura`, `escala` 1,0 a 2,5 (a janela de teste do GPUI muda o fator de escala) |
| Tema, idioma | `tema` escuro/claro/preto; `idioma` qualquer catálogo ou `longo`: o pseudo-idioma (`i18n::pseudo_longo`), cada frase ~40% maior, acentuada e entre `⟦ ⟧` |
| Tamanho do texto, movimento | `texto` (0,85 a 2,0), `reduzido` |
| Toque, contraste | `toque` auto/sempre/nunca; `contraste` (o alto contraste do app; o do Windows é ignorado, para o resultado não mudar de um PC para outro) |
| Núcleos | `nucleos`: a afinidade do processo (SetProcessAffinityMask) |
| Memória | `memoria_mb`: limite do processo por um Job Object do Windows (a alocação falha como de verdade) |
| Disco | `disco` lento (cada consulta ao SQLite demora mais) ou cheio (`max_page_count`: o SQLite responde como num disco cheio). Variável `AUDIOPHILE_BANCADA_DISCO`, lida só por `core-store` |
| Rede | Nenhum HTTP sai do PC: `HTTP(S)_PROXY` apontam para 127.0.0.1. `rede` cortada (porta fechada; as buscas na internet ficam desligadas, como no padrão), lenta (o proxy falso segura 2 s) ou perda (metade cai no meio com lixo TLS); nas duas as buscas ligam. No executor de teste uma tarefa de fundo roda na linha principal, então esperas de verdade dentro dela (as tentativas do MusicBrainz) seguram a interface: as demoras são encurtadas e o prazo de travamento sobe para 240 s. Rede entre aparelhos desligada |
| Soulseek | `soulseek_falso`: o servidor falso de `slsk-net` em 127.0.0.1 com uma conta; nunca a rede real |
| Biblioteca | 0 a 500 mil faixas geradas no banco (sem áudio), com tags vazias e ilegíveis, nomes de 50 palavras, Unicode combinante, CJK, emoji, escrita da direita, espaços invisíveis, anos 0 e 9999, durações de 0 e 2 dias, capas 1×1, 4000×8 e PNG corrompido. Cache por tamanho e semente em `testes\tmp\bancada\bibliotecas` |
| Relógio | 16 ms por quadro; `relogio_s` (60 s) depois de cada caso, em passos de 10 s; no aleatório, saltos de 1 s a `relogio_s`. Saltos grandes custam caro: o relógio falso dispara cada temporizador periódico uma vez por intervalo (o de 1 s do app roda ~1800 vezes em meia hora) |

Plugins, navegador e celular falsos não estão nos cenários: o app só fala com eles por rede ou processo, e
os testes de código deles (`engine/plugins`, `sync`) já usam servidores falsos. O canal cobre o app inteiro.

## O que cada caso mede

Tempo de cada quadro (p50, p95, máximo), memória (em uso e privada), pânicos (com a pilha), travamentos
(60 s sem quadro), avisos e erros do `tracing`, **texto cortado** (o recorte comeu parte da largura sem
reticências), **texto fora da janela**, **elemento fora da janela** (passou da borda sem estar numa rolagem),
textos encurtados com reticências (contados, não são erro) e elementos cobertos.

**As conferências de acesso** (`bancada/acesso.rs`) valem em todo caso de todo cenário e **reprovam o caso**: `sem_barra`
(conteúdo sobrando numa rolagem sem barra), `barra_cobre` (barra por cima de texto), `sem_nome` (botão que o leitor de tela
diria só "botão"), `sem_teclado` (botão fora do Tab), `alvo_pequeno` (menos de 44 px, só com o modo toque ou os alvos maiores)
e `pouco_contraste` (texto abaixo de 4,5:1, ou 3:1 de 24 px para cima, contra as camadas pintadas embaixo dele). O contraste
não julga texto sobre imagem ou degradê, nem o que está translúcido (desligado ou no meio de uma animação). As exceções
declaradas na tela (`.sem_barra("motivo")`, `.alvo_livre("motivo")`) saem em `excecoes`, com o motivo.

**O juiz do registro** (`tools/dev/juiz.py`) lê, em todo caso de todo modo, o registro que o app deixou no perfil. Tem a
sua seção abaixo.

A varredura passa por todas as telas, todas as seções das configurações e cada diálogo, menu e estado que o
app sabe abrir sozinho (as chaves de `--abrir`). Com `--explorar N`, em cada caso clica em N elementos
sorteados, um de cada vez, voltando ao estado do caso. O sorteio é fixo por caso e muda de um caso para outro, para a
varredura inteira passar por todos; as linhas de uma lista valem por uma, e com um diálogo aberto só clica dentro dele. O aleatório escolhe cliques, rolagens, arrastos,
digitação (com Unicode e texto hostil) e teclas de atalho pela semente.

O **tutorial** tem cinco fluxos (`bancada/fluxos_guia.rs`), como três pessoas novas: `guia_pasta` (tem pasta de
músicas: boas-vindas e um clique no cartão, a música toca; falha com mais de 4 cliques), `guia_sem_nada` (sem música,
conta nem plugin: o cartão leva ao Soulseek, "Criar conta" acende sem ficar coberto e o diálogo abre e fecha com Esc),
`guia_spotify` (a lista de passos leva à tela do Spotify), `guia_retomar` (fechar o cartão e voltar pelo menu do
perfil no mesmo passo) e `guia_alvos`, que falha se algum destino de passo aponta para um elemento que saiu da tela
(`Destino::alvos`, em `guia_ui.rs`): ao mudar um id de botão, atualize os alvos ali.

Os **fluxos** (`fluxo:NOME`, em `bancada/fluxos.rs`) são casos com conferência: cliques de verdade pela árvore e,
no fim, a pergunta "abriu o que devia?". Um fluxo que não confere conta como falha no relatório. **Pular é exceção
declarada**: `fluxos::nao_se_aplica` diz em que cenário um fluxo não cabe (sem biblioteca, banco cheio), e desistir por
qualquer outro motivo é falha. Nos modos `rapido` e `completo`, um fluxo que não conferiu em cenário nenhum e um caso
sem resposta também são falha. Hoje: `pl_album` e `pl_artista` (o álbum e o artista de uma linha da
playlist "Faltando (bancada)" abrem a página certa) e `pop_baixar` ("Mais tocadas" do artista da bancada
mostra as três que faltam e "Baixar" pede na hora, sem diálogo; com a esteira desligada nada é baixado). O mundo falso
guarda a popularidade desse artista como se o ListenBrainz tivesse respondido: nada sai do PC. `nav_ficha`
instala um navegador de mentira no perfil, abre o lápis "Editar a ficha" em Configurações › Plugins e confere o
diálogo dos campos `home_env` e `home_layout`: um valor ruim fica no diálogo com o erro, o bom grava e fecha. `yt_importar`
abre a prévia de uma playlist do YouTube pela página falsa dos testes (`core-meta/testes/youtube_pagina.html`,
dados inventados, nada sai do PC), traz com "Nada agora" e confere a playlist na pasta YouTube; trazer de novo não a
repete. `plugins_playlist` simula a leitura de um link de playlist da aba Plugins que veio no limite (100 do YouTube,
50 do Spotify) e confere o aviso: "Pedir só as N" à vista, Cancelar fecha e, no Spotify, o botão principal abre
"Trazer do Spotify". As capturas `youtube`, `youtube_previa`, `youtube_andamento`, `playlist_grande` e
`playlist_grande_yt` mostram as mesmas telas sem cliques; `youtube:PAGINA` e `youtube_andamento:PAGINA` usam uma
página salva.
`verif_versoes`, `verif_dados` e `verif_letras` são as verificações da biblioteca com os plugins falsos do motor
(`engine::verificacoes::fontes::FontesFalsas`, sem processo nem rede): um de qualidade que oferece "FLAC 24/96" (o
cartão mostra antes → depois; "Trocar" com a esteira desligada não troca e o resultado continua), um de metadados
com divergências (num WAV de verdade no perfil: "Aceitar" só no título grava o título e deixa ano e gênero
pendentes) e um de letras com sincronizada, simples e "instrumental" (a instrumental fica ok; "É instrumental" à mão
e "Guardar" a sincronizada). Os nomes das ações da tela: `verif_agora`, `verif_pausar`, `verif_cancelar`,
`verif_filtro`, `verif_todas-0/1/2` (aceitar, ignorar, nunca mais), `verif_trocar-N`, `verif_campo-K`, `verif_tudo-N`,
`verif_letra-N`, `verif_instr-N`, `verif_ign-N`, `verif_nunca-N`, `verif_desfazer-N`, `verif_ligar-N`,
`verif_sozinho-N`, `verif_agenda`, `verif_hora-0/1`.

`rep_fila`, `rep_lote` e `rep_teclado` são as Repetidas, com 14 grupos de WAVs de verdade no perfil
(`dados/bancada-repetidas`): doze cliques seguidos sem diálogo e sem a lista andar; "Ficar com as sugeridas" com uma
pergunta; só o teclado. Os três desfazem tudo e comparam arquivos, notas, "Amei", playlist e IDs com os de antes. Os
nomes: `rep_ficar-ID`, `rep_ignorar-N`, `rep_voltar-N`, `rep_volta-N`, `rep_comparar-ID`, `rep_sugeridas`, `rep_parar`,
`rep_desfazer`, `rep_mais`; `aviso_desfazer` é o "Desfazer" de qualquer aviso. `sino` (série, não
lidas, dispensar, limpar, desfazer, abrir o lugar certo e reler do banco) e `sino_origens` (o que entra e o que não
entra) são as notificações; `aba_plugins` (remover e desfazer),
`aba_verificador` (pasta de 40 arquivos, ↓, Limpar e desfazer) e `aba_duvidas` (dúvidas de uma playlist trazida: uma
a uma, Ctrl Z e em massa) cobrem as outras abas novas. `listas_sem_leitura`: com a tela da playlist vazia (o banco não
respondeu), "Tirar as que faltam" só tira as que faltam, e pôr e tirar dos Salvos não mexe nas outras.

`trecho_repetidas` e `trecho_verificador` ouvem um trecho para conferir, com a fila tocando (repetir e aleatório ligados):
trocar de cópia, parar, sair da tela, acabar sozinho, arquivo estragado ou sumido e tocar outra coisa no meio. A fila tem de
voltar igual, e nada do trecho vai para o histórico nem para a sessão. O som sai pela saída nula, no tempo de verdade. Os
nomes: `rep_tocar-ID` e `verif_ouvir`.

`letra_palavras` toca um tom com um `.lrc` inventado (linha comprida, árabe, hebraico, japonês sem espaços): o tempo das
palavras entra, clicar numa linha, pular e pausar deixam a linha certa acesa e à vista, e desfazer volta ao tempo por
linha sem mexer no `.lrc`.

`letra_rotulo` confere o rótulo ao lado das abas ("palavra por palavra · arquivo .lrc") em três tamanhos de janela (até
760×700) e em toda origem: inteiro ao lado delas, ou embaixo, onde só então pode ganhar reticências. Existe porque a
varredura só mede `texto_cortado` no quadro que sobra no fim do caso (os fluxos voltam ao Início antes) e só o anota:
ele não reprova.

`saida_faltam` é o "Converter o que falta" de uma saída extra, com WAVs de verdade no perfil (`dados/bancada-saidas`): a
linha conta 2 de 6 (uma solta com outro nome, um arquivo da pessoa no lugar), a dúvida é respondida na prévia, as quatro
convertem, trocar a capa oferece refazer só essas quatro, e os arquivos da pessoa saem com os mesmos bytes. Os nomes:
`saida_converter_N`, `saida_refazer_N`, `saida_pausar_N`, `saida_retomar_N`, `saida_cancelar_N`, `liga_saida_N`,
`emdia_saida_N`; na prévia, `saida_ja-I`, `saida_conv-I`, `saida_duv_ja` e `saida_duv_conv`. As capturas `saidas`,
`saidas_andando`, `saidas_previa` e `saidas_refazer` mostram os mesmos estados sem ler nada.

`verificador_colecao` confere a coleção pela tela, com cinco WAVs gerados no perfil (`dados/bancada-conferencia`: dois
cortados em 16 kHz e um em 20,1 kHz): o atalho das Configurações abre "Minha coleção", a conferência acha dois FLAC
falsos e um suspeito, a coleção montada passa a contar os falsos como com perdas, pedir sem plugin nem Soulseek só avisa,
"Estão bons" e o "Desfazer" vão e voltam, e abrir a tela de novo mostra o guardado sem conferir outra vez. Os nomes:
`cfg_verificador`, `verif_modo`, `verif_colecao`, `verif_novas`, `verif_f_*` (filtros), `verif_marca-N`,
`verif_pedir_falsos`, `verif_pedir_marcados`, `verif_bom_marcados`, `verif_ver_suspeitos`, `verif_copiar`; no arquivo
aberto, `verif_ouvir`, `verif_melhorar`, `verif_buscar` e `verif_bom`.

`dialogos_0` a `dialogos_7` fazem, em cada captura que abre um diálogo, os gestos de quem não queria responder:
arrastar a partir do fundo (e voltar ao ponto), arrastar a janela pela barra de título, apertar antes de ele abrir e
soltar depois, clicar na hora em que ele aparece (em cada botão), o segundo clique de um duplo, arrastar do cartão para
fora, apertar num diálogo e soltar no seguinte. Nada pode fechar nem executar uma ação (`bancada::acoes_feitas`). E o
contrário: o clique simples fora fecha só quem não guarda nada (`Dialogo::regra`), Esc e Cancelar sempre saem (o Esc também com o foco em cada campo e num campo que saiu da tela).
`dialogos_todos` lê as variantes de `enum Dialogo` no código e falha se alguma não tem captura. Os gestos rodam nos
cenários com 1 a 10 mil faixas; nos outros pulam. Um diálogo ignora o mouse nos primeiros 350 ms (`listas::Guarda`): a
`Bancada::acao` espera sozinha; pelo canal, espere meio segundo depois de abrir um.

`acesso_gestos` usa o dedo pela mesma porta do Windows: rolar a partir de uma linha e de um botão não aciona nada, tocar
aciona, segurar abre o menu, puxar o volume muda o volume, e alternar com o mouse liga e desliga o modo toque.
`acesso_foco` confere que o Tab não sai de um diálogo, que um Esc o fecha e que o foco volta a quem estava com ele.
`acesso_opcoes` muda cada opção de Configurações › Acessibilidade e volta ao padrão; `acesso_barra_larga` passa por
todas as telas com a barra de rolagem larga, que não pode cobrir texto. As ações do dedo (`tocar`, `deslizar`,
`segurar`) também existem no canal.

`pl_voltar` abre uma playlist na janela estreita, volta à árvore e chega a uma linha da tabela rolando.
`lateral_guardada` confere que a lateral não reordena a coleção entre um quadro e outro e que já mostra as playlists
enquanto a coleção é montada; `faixas_colunas`, que os cabeçalhos da tabela de Faixas têm lugar e não se sobrepõem;
`config_linha`, que a linha das Configurações aberta pelo mouse não encolhe quando ele desce para a seguinte.
`pairar_firme` passa o mouse, em todas as telas e seções da configuração, pela faixa que um elemento deixa descoberta ao
reagir a ele: quem sobe ou encolhe com a própria área do mouse treme sem parar na beirada (o desenho pode subir; a área
com o `on_hover` fica parada). O defeito aparece como travamento, com o nome do elemento no caso.
`colecao_encolhe` tira um álbum da coleção: o que as telas guardaram da anterior tem de sair (um índice velho
derrubava o Início).

## O juiz do registro

Cada caso e cada gesto da bancada deixam uma marca no registro (`PASSO bancada.marca`), e o juiz sabe o que o app escreveu
em resposta a cada um. **Reprova o caso**:

| Regra | O que é |
|---|---|
| `mudo` | clicou num elemento que aceita clique e não saiu nenhuma linha (com um diálogo aberto, o que é de fora dele não conta) |
| `sem_fim` | a ação começou e nunca disse no que deu, ou ficou `andando` mais de um minuto |
| `calada` | a ação falhou ou foi recusada e a tela não mostrou nada até 1,5 s depois |
| `erro_novo` | um aviso ou erro que a referência não tem nesta condição (disco, rede, Soulseek falso, biblioteca vazia) |
| `laco` | a mesma linha mais de 100 vezes num caso e mais de 3 vezes o máximo da referência |
| `lenta` | a mediana da ação passou do teto da referência, e passou de novo com a ação rodando sozinha (só na máquina de casa) |
| `sem_registro` | o processo não deixou registro: a bancada não pode dizer que ele está bom |

Um erro é reconhecido pela forma: o nome, o arquivo de onde veio, o número do erro do sistema e a ação que o causou, sem
códigos nem números de linha. O que reprova sai no relatório com a **linha do tempo** daquele caso e a linha culpada em
destaque. O relatório traz também a tabela das ações mais lentas ao lado da referência.

**A referência** tem duas partes. Os erros e as repetições são do programa e vão no repositório
(`tools/dev/referencia/pc.json`). Os tempos (`testes\bancada\referencia\`) são desta máquina; o teto é 1,5 vez o p95 ou o
p95 mais 50 ms, o que for maior, e só vale com 20 amostras. `referencia gravar` soma as últimas 5 rodadas sem pânico nem
fluxo quebrado. **Leia o que `mostrar` lista antes de gravar**: gravar um erro é dizer que ele é esperado.

**Um relato vira roteiro**: `bancada.py roteiro` traduz os passos da última abertura do app (ou `--sessao`) e roda. O
elemento de cada passo sai de um mapa que a própria bancada aprende (que elemento deixa que passo). Sem elemento conhecido,
clica no mesmo lugar da janela. Numa sessão sorteada de 78 ações, 64 se repetiram na mesma ordem; as que faltam
dependem de linhas que só existiam naquela hora. Textos digitados viram texto inventado do mesmo tamanho. O que não se sabe refazer é listado
para completar à mão em `testes\relatos\roteiro-*.json`.

## Fora dos pacotes publicados

Decisão do usuário (2026-12-21): a bancada é nossa. Vai ao código aberto (`audiophile-rs`), nunca aos pacotes
do `audiophile-releases` (zip do PC e APK). Tudo dela fica atrás da feature `bancada` do Cargo, desligada por
padrão: o módulo `bancada` do app (canal e varredura), a gravação dos quadros no `vendor/gpui-pre`
(`ligada()` é uma constante falsa sem ela), o disco simulado do `core-store` e o pseudo-idioma do `i18n`. O
`empacotar.ps1` e o APK de release não a ligam. `tools/dev/sem-bancada-no-pacote.py` prova isso em segundos
(as features dos builds do PC e do celular, os scripts de pacote e, com `--exe`, o próprio binário). Ele roda no
`antes-de-enviar` e no CI. Para usar o canal no app inteiro, o agente usa um build próprio com a feature
(`bancada.py app` compila e abre o perfil `bancada`), nunca o pacote publicado. Sem a feature, `--bancada` é
recusado.

## Onde mexer quando o app cresce

- Tela nova (`Tela::TODAS`) e seção nova da configuração entram sozinhas na varredura e na galeria.
- Diálogo ou menu novo: uma chave em `CAPTURAS` (bancada/capturas.rs), junto do seu caso em
  `abrir_para_captura_agora`. O diálogo aparece por `Listas::mostrar` e diz em `Dialogo::regra` se um clique fora o
  fecha (só se não guarda nada da pessoa). A bancada lê a lista de lá (`bancada::casos()`), nos dois modos.
- Fluxo novo (clicar e conferir o resultado): um nome em `FLUXOS` e a função em `bancada/fluxos.rs`.
- Cenário novo: uma linha `cen(...)` em `tools/dev/bancada.py`. Dimensão nova do mundo falso: um campo em
  `Cenario` (`bancada/mundo.rs`) e o que ele faz em `preparar`/`iniciar`.
- O código: `bancada/mod.rs` (árvore, nomes, problemas, ações), `canal.rs` (o app de verdade), `mundo.rs`
  (cenários e bibliotecas sintéticas), `sem_janela.rs` (o app sem janela e o vigia), `modos.rs` (varrer,
  aleatório, roteiro), `maquina.rs` (núcleos, memória, pilha) e `falsos.rs` (proxy e Soulseek falsos).

## A galeria

`bancada.py galeria` abre o app de verdade (build com a feature) em cinco configurações, três de cada vez, com a
janela fora da área visível da tela (`--visivel` para ver), e passa por cada caso pelo canal (`ir`), gravando a
captura, a árvore e os problemas de cada quadro. Sai em `testes\relatorios\galeria-*` (`index.html`, as capturas
lado a lado por caso e configuração; ~280 MB). É o material para revisar a experiência: um agente de UX/UI
olha os quadros e escreve um relatório ao lado. Apague a pasta depois da revisão. Aceita `--cenario` (também os da varredura) e `--filtro`
(vários trechos separados por `|`: `--filtro "repetidas|verificador_pasta"`). `youtube_duvidas`,
`verificador_pasta`, `verificador_colecao`, `plugins` e `notificacoes` (com `_vazia` e `_longa`) são telas já com
conteúdo de exemplo.

## O canal de controle

`--bancada` só funciona junto de `--portatil`, recusa os perfis reais e não existe na configuração (só na
linha de comando). Escuta só em 127.0.0.1, porta livre; a senha (24 bytes do gerador do sistema) é nova a
cada abertura e fica em `PERFIL\bancada.json` com a porta. Uma linha JSON por pedido:
`arvore`, `acao`, `esperar` (até um texto aparecer, com prazo), `estado` (tela, menus, fila, esteira,
Soulseek, configuração), `captura` (PNG em `PERFIL\capturas`), `casos` (a lista da varredura), `ir` (abre um
caso como a varredura: `tela:…`, `abrir:…`), `janela` (posição e tamanho), `cair` (um pânico na linha da interface, para ver o que fica no registro), `sair`. `bancada.py app` monta um perfil de
teste com biblioteca gerada, abre o app e espera o canal; `bancada.py canal ...` fala com ele.

## Limites conhecidos

- Sem janela, o executor de teste roda o trabalho de fundo na linha principal (é o que o torna repetível).
  Trabalho pesado de fundo (montar 100–500 mil faixas com disco lento, gerar o pacote de diagnóstico, simular a
  migração) aparece como "travou" sem ser travamento no app de verdade: confira a pilha (`preso em`) antes de
  tratar como defeito. Os da primeira rodada completa (2026-12-22) eram todos desse tipo.
- Sem janela, o GPUI redesenha dentro do próprio evento até nada mais mudar. Uma tela que pede outro quadro a cada quadro
  trava ali (`flush_effects` e `draw` na pilha, "preso em: entregar o evento"); no app de verdade ela não trava: treme e
  gasta processador. É defeito do app do mesmo jeito.
- O `aleatorio` com a mesma semente sorteia os mesmos números, mas o que está na tela em cada passo varia um pouco com o
  relógio de verdade: para repetir um caso raro, rode a semente umas vinte vezes ou monte um `roteiro` com o alvo pelo nome.
- Uma tarefa que se perdeu (a ação fica `andando` para sempre) só reprova passado um minuto; um caso curto acaba antes.
- O juiz só vê o que o registro conta. Um clique que faz a coisa errada, mas a registra, passa por ele: isso é com os fluxos.
- O roteiro de um relato refaz os gestos, não a biblioteca, o tempo nem a rede da pessoa: não repetir o defeito não prova
  que ele não existe.
- O dedo da bancada entra depois do Windows: a tradução das mensagens de toque, a inércia numa tela de verdade, o teclado na
  tela e o que o leitor de tela fala só se provam num aparelho com toque.
- Áudio de verdade, celular, plugins e navegador falsos, downloads completos do Soulseek, a bandeja e a segunda
  janela (mini) não estão nos cenários. Com a bancada ligada nada sai do processo (Explorer, links, outros
  programas, instalador): fica anotado em `bloqueados` no relatório.

## Achados e correções da primeira rodada (2026-12-22)

- Pânicos: índice em `menu_da_faixa` e no menu da esteira com a coleção vazia, e em `slsk.rs` com a aba do
  usuário fechada entre dois quadros. Corrigidos.
- Desempenho: `agrupar` (core-library) fazia um `contains` por faixa na lista de álbuns do artista, quadrático
  com bibliotecas grandes (500 mil faixas levavam minutos). Agora é linear.
- A janela de teste do GPUI derrubava o teste nos botões da barra de título (`unimplemented!`); a varredura
  completa abria dezenas de janelas do Explorer (agora bloqueado).
- Texto: o marcador do campo do chat da sala ("Mensagem para a sala (/me…") era cortado. Corrigido na revisão
  de UX de 2026-12-22: o campo mostra só "Mensagem para a sala", e a parte entre parênteses vira uma linha de
  dica embaixo dele. Com o pseudo-idioma longo, vários rótulos estouravam (lateral "Arraste para cá para fixar",
  subtítulos do Início, campos de busca); os que ainda estouram saem no relatório.
- Teclas: cada tecla de um pedido desce e sobe, como no sistema (`KeyDown` e `KeyUp`). Um botão com o foco do
  Tab atende Enter e Espaço quando a tecla sobe.
