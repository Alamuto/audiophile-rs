# Lista de afazeres (ordem de implementação)

Planejado em 14/12/2026. Os itens 1 e 2 saíram na 1.0.10 (19/12) e os itens 3, 4 e 4a na 1.1.0 (20/12) e o 4b na 1.1.1 (20/12); ver `docs/SHIP.md`. A R11 está pronta em código desde 21/12. A ordem segue duas regras (atualizada no mesmo dia com logs e feedback): primeiro o que impede uma pessoa
nova de usar o app; depois cada item vem antes dos que dependem dele (o tutorial explica a conta do Soulseek e a
importação do Spotify, então vem depois dos dois).

| # | Item | Por que nesta posição | Versão prevista |
|---|------|------------------------|-----------------|
| 1 | Criar conta do Soulseek pelo próprio app | Hoje quem não tem conta fica sem buscar nada: trava qualquer usuário novo. Dá para começar já, com o log do amigo mandado à mão | 1.0.10 |
| 2 | Logs anônimos e aba de Feedback | Os testadores já estão usando: sem isso, cada problema depende de alguém descrever. Decisões F1–F3 tomadas em 15/12. PC pronto em 18/12, celular em 19/12; receptor no ar | 1.0.10 |
| 3 | Importar a conta do Spotify | Precisa do Soulseek funcionando para baixar o que falta. Pronto no código em 19/12; falta provar com uma exportação real | 1.1 |
| 4 | Tutorial para quem vem do Spotify | Ensina os itens 1, 2 e 3, então precisa deles prontos. Pronto no código em 19/12, no PC e no celular; falta uma pessoa nova fazer os cinco passos na rede de verdade | 1.1 |
| 4a | O celular escolhe o que recebe do PC | Pedido do usuário em 19/12. Pronto no código no mesmo dia (ver o fim de `docs/SHIP.md`); falta ver num celular de verdade | 1.1 |
| 4b | Retorno da 1.1.0 (20/12): buscas automáticas fora da aba Buscar, Trazer do Spotify enxuto, tutorial sem beco para quem chega sem nada, uma pasta da coleção | Pedido do usuário depois de usar a 1.1.0. Publicado em 20/12 (ver "O que entrou na 1.1.1" em `docs/SHIP.md`); tutorial do PC testado de ponta a ponta com servidor falso e corrigido (matriz em `docs/TUTORIAL-TESTE.md`); o Soulseek compartilha só música e o que acompanha o disco (lista única em `core-model/src/arquivos.rs`); falta o celular pareado provar o "Fica para depois" e uma pessoa nova passar pelas boas-vindas novas | 1.1.1 |
| 5 | R11: celular com streaming (2.0) | Publicada em 21/12 (2.0.0); falta a prova no celular real e no 4G (`docs/ROTEIRO-2.0.0.md`). Plano e decisões em `docs/R11.md` | 2.0 |
| 5a | 2.0.1 e 2.1.0: correções, capas e fotos, navegador e lista de bloqueio dos plugins, paridade `.fext` | Publicadas em 21/12 | 2.1 |
| 6 | Resto da R10 (paridade com o SoulSync) | Ver "Plano depois da 2.1.0" abaixo | 3.0 |

O capítulo de streaming do tutorial (item 4, capítulo 6) já está no código da 2.0.

---

## 1. Criar conta do Soulseek pelo próprio app

> **Andamento (15/12, para a 1.0.10).**
> **Causa provável:** a interface não mentia. Tudo o que diz "conectado" exige `Estado::Conectado`, ou seja,
> o login aceito. As mensagens depois do login também são as mesmas do Nicotine+: SetWaitPort, status,
> WatchUser do próprio nome, CheckPrivileges, contagem de pastas, HaveNoParent, BranchRoot/Level e
> AcceptChildren. O hash é o mesmo, MD5 de usuário+senha. A única diferença é a versão: mandamos 177/1,
> a versão "experimental" que o Nicotine+ indica para projetos novos. O Nicotine+ manda 160/3 e o cliente
> oficial manda 157. O que bate com os três sintomas é este caso: o servidor aceita o login de um nome novo
> vindo de versão experimental, mas não registra a conta. O app mostra "Conectado", as buscas voltam vazias
> e o nome não existe depois. Isso só se confirma no servidor real (precisa do sim) ou com o log do amigo.
> Não trocamos para 160, porque isso seria nos passar pelo Nicotine+.
> **Teste real (15/12, com o sim do usuário): a hipótese da versão caiu.** Com o nome descartável
> `audiophile_teste_1215`, o login (versão 177/1) criou a conta, e o servidor confirmou "conta ativa". A busca
> "miles davis kind of blue" trouxe 2.500 resultados de 235 usuários, nesta máquina e sem o cliente oficial.
> Um segundo login com outra senha foi recusado com INVALIDPASS, então a conta ficou gravada no servidor.
> O caminho de conta nova funciona. O problema do amigo deve estar no lado dele: porta 2234 ocupada,
> firewall ou rede (hipótese 3), ou uma busca feita por outro caminho do app. Só o log dele mostra qual.
> Lembrete: "o mesmo login funcionou depois" também é compatível com a conta já criada pelo nosso login.
> **Feito:**
> - o app confere a própria conta depois do login (resposta ao WatchUser do próprio nome →
>   `Evento::Conta { ativa }`). Até a resposta chegar, mostra "Conferindo a conta X…". Com a conta
>   confirmada, mostra "X · Conta ativa na rede ✓". Se o servidor diz que a conta não existe, mostra o erro e
>   um aviso de que as buscas podem voltar vazias;
> - tempo-limite do login (`Opcoes::espera_login`, 20 s): servidor mudo → "O servidor não respondeu: tentando
>   de novo em N s", e a tentativa se repete;
> - mensagens com orientação: INVALIDPASS → "Esse nome já tem dono: escolha outro, ou digite a senha dessa
>   conta"; INVALIDUSERNAME → "Nome inválido: só letras e números, até 30";
> - servidor falso com `mudo()` e `sem_registro()`. Testes: conta nova, nome já usado, nome inválido,
>   servidor mudo e login aceito sem conta (`slsk-net/tests/rede.rs`, `slsk-client/tests/conta.rs`);
> - frases nos 24 idiomas.
> **Log do amigo (15/12, lido; dados dele fora do repositório).** A conta **foi criada pelo Audiophile**: o
> login com o nome novo foi aceito logo no primeiro uso. Uns 3 minutos depois, o servidor derrubou a sessão
> com "a conta entrou em outro lugar": era o cliente oficial entrando com o mesmo nome e senha, o que só
> funciona porque a conta já existia. Na volta, o Audiophile não pegou a porta 2234 porque o cliente oficial
> estava com ela. Fechado o oficial, o login foi aceito de novo, achou pai na rede distribuída e terminou 2
> downloads. O roteador dele não tem UPnP nem NAT-PMP (porta fechada), então só funcionam as conexões
> indiretas. Não dá para saber por que as buscas dos primeiros 3 minutos vieram vazias: a 1.0.9 não
> registrava buscas no log. Agora registra "busca N enviada (tipo)" e "busca N: primeiros resultados", sem o
> termo.
> **Feito em 18/12 (fecha o item):** avisos de conta em outro lugar e de porta ocupada com o nome do programa do
> Soulseek aberto; "Criar conta" e "Já tenho conta"; busca de teste depois de entrar, que abre "A rede do
> Soulseek" se nada voltar em 30 s. A busca de teste ainda não rodou contra o servidor real.
> **Se acontecer de novo:** ler no log se a busca saiu e se chegou resultado; com a porta fechada, investigar as
> conexões indiretas no primeiro minuto (antes de ter pai).

**O que aconteceu (teste de um amigo, 14/12).**
- Sem conta, ele digitou um nome e uma senha novos no Audiophile.
- O app pareceu logado, mas toda busca voltava vazia, e a conta não passou a existir na rede.
- Ele criou a conta no cliente oficial do Soulseek; com essa conta, o Audiophile funcionou.

**Como a rede funciona.** O Soulseek não tem tela de cadastro: o primeiro login com um nome livre cria a conta com
aquela senha. Se o nome já existe, o servidor recusa com senha errada. O cliente oficial e o Nicotine+ funcionam
assim. Então o nosso login já devia criar a conta: alguma coisa no caminho de "conta nova" é diferente.

**Hipóteses, na ordem de checagem:**
1. **O app mostra "logado" sem estar.** A interface pode mostrar a conta gravada como se estivesse conectada,
   enquanto o estado real é "recusado" ou "esperando para reconectar". Exemplos: nome inválido, nome já usado por
   outra pessoa (o servidor responde senha errada) ou o servidor fechando a conexão sem resposta. Conferir em
   `slsk_ui.rs` (`texto_conexao`, `Estado::Recusado`) o que aparece em cada estado.
2. **O login de uma conta nova pede algo que não mandamos.** Comparar, byte a byte, o que o cliente oficial e o
   Nicotine+ mandam no primeiro login: versão do cliente (`versao_major`/`versao_minor` em `slsk-proto`), o hash da
   senha e as mensagens logo depois. Estas incluem status online, pastas compartilhadas, "sem pai" na rede
   distribuída e checagem de privilégios. Uma conta recém-criada pode precisar delas para aparecer como ativa.
3. **A conta foi criada, mas a busca não chega a ninguém.** Por exemplo: porta fechada sem conexões indiretas,
   nenhum pai na rede distribuída, ou firewall do Windows no primeiro uso. Aí a busca volta vazia em qualquer conta,
   então esta hipótese só vale se a conta do cliente oficial também falhar na mesma máquina.

**Diagnóstico.**
- Pedir ao amigo o log do Audiophile da primeira tentativa. O app já registra "login aceito" ou "login recusado:
  motivo" e "reconectando em N s".
- Reproduzir no servidor falso (`slsk-net/src/falso.rs`) o caminho de conta nova.
- Teste real, só com o sim do usuário: um login com um nome descartável no servidor de verdade. É só login e busca,
  sem baixar nada.

**O que entra no app:**
- **"Criar conta" de verdade** no primeiro uso e em Soulseek › Conta, separado de "Já tenho conta". O texto explica que
  o nome é público e que a senha não tem como ser recuperada. "Esqueci a senha" leva a criar outra conta.
- **Confirmação de que a conta existe:** depois do login, o app pede ao servidor o status da própria conta e mostra
  "Conta ativa na rede ✓". Só então diz que está pronto.
- **Erros que dizem o que fazer:**
  - "Esse nome já tem dono: escolha outro, ou digite a senha dessa conta";
  - "Nome inválido: só letras e números, até 30";
  - "O servidor não respondeu: tentando de novo em 20 s".
- **Nunca mostrar "logado" sem o login aceito pelo servidor.**
- **Teste da busca no primeiro uso:** uma busca comum. Se voltar vazia em 30 s, abre o Diagnóstico da rede
  (porta, firewall, conexões indiretas) com o que fazer.

**Pronto quando:**
- um nome novo vira conta no servidor falso e no real, e a busca traz resultados, sem usar o cliente oficial;
- cada recusa mostra a mensagem certa;
- os testes cobrem conta nova, nome já usado, nome inválido e servidor mudo;
- as mensagens estão traduzidas para os 24 idiomas.

---

## 2. Logs anônimos e aba de Feedback

> **Estado em 19/12/2026.** Pronto no celular (Você › Feedback, envio direto ao receptor, trilha própria, queda,
> travamento pelo registro do Android) e com **uma chave só por aparelho**, "Enviar dados anônimos": vale para os
> passos nos relatos e para a queda, e fica como a pessoa deixar. Pronto no PC: trilha de passos, relato anônimo com prévia, fila, envio automático
> opcional, aba de Feedback, "Relatar isso", cartão dos 7 dias e receptor (testado neste computador com um GitHub
> de mentira).
>
> **Receptor no ar desde 18/12**, com os relatos em `Alamuto/audiophile-feedback` (privado). Trocar a chave do GitHub
> antes de vencer: `tools/receptor-feedback/publicar.ps1`.
>
> **Falta fazer:**
> - captura da janela como anexo;
> - ideias parecidas já enviadas (mostraria texto privado de outras pessoas: precisa de outra forma);
> - "Melhorias que vieram de vocês" (só faz sentido depois dos primeiros relatos);
> - resumo de memória, disco, rede e firewall no retrato.

**Por quê.** O projeto tem um desenvolvedor só. Sem retorno de fora, problemas como o da conta do Soulseek só
aparecem quando alguém por acaso conta. O app precisa pedir retorno de forma clara e tornar o envio fácil.

**O que já existe e é reaproveitado.**
- PC: `engine/src/diagnostico.rs` monta um .zip com logs, configuração e estatísticas, sem senhas e sem e-mails
  (`sem_segredos`, `sem_emails`).
- Celular: `Diagnostico.kt` grava a última falha e oferece mandar pelo compartilhar do Android.
- Pendência antiga, "mandar diagnóstico ao PC" pelo celular (SHIP), entra aqui.

### 2a. Envio anônimo de logs

**Para onde vai (decisão F1, do usuário).** O app não pode guardar chave nenhuma, então precisa de um receptor:

| Opção | Como funciona | Custo | Observação |
|-------|---------------|-------|------------|
| **★ A: receptor próprio gratuito** | Um Cloudflare Worker (plano grátis, 100 mil pedidos por dia) recebe o envio e cria uma issue num repositório **privado** do GitHub, com o log como arquivo. A chave do GitHub fica só no Worker, nunca no app | Zero, sem cartão | É um servidor do projeto, ainda que mínimo: exceção à regra de não ter servidor próprio (R-D12 tratava do relay). Precisa do seu sim |
| B: sem servidor | O app salva o .zip e abre a página de "nova issue" do GitHub já preenchida; a pessoa anexa o arquivo | Zero | Exige conta no GitHub e não é anônimo: muita gente desiste no meio |
| C: serviço de terceiros (Sentry e parecidos) | SDK no app | Grátis com limite | Manda dados para terceiros e põe chave no app: fora das regras do projeto |

A opção B fica sempre como reserva, por exemplo quando o receptor estiver fora do ar.

**O que é "anônimo" aqui (vale para tudo o que sai):**
- nenhum dado da conta:
  - sem nome de usuário do Soulseek, do Last.fm e do ListenBrainz;
  - sem e-mail;
  - sem nome do PC ou do celular;
- caminhos com o nome do usuário viram `<home>`; IPs, IDs de aparelho do iroh e nomes de outros usuários da rede
  viram códigos (o mesmo nome vira sempre o mesmo código no mesmo envio, para o log continuar legível);
- nomes de músicas, artistas e arquivos viram códigos por padrão. Uma caixa opcional, desmarcada, permite incluí-los
  quando o problema é com uma faixa específica;
- um código de instalação aleatório, que a pessoa pode trocar a qualquer momento, só para juntar envios da mesma
  instalação; versão do app, sistema e idioma;
- tudo passa pelos mesmos filtros de senha e e-mail que já existem, e por um teste que procura dados pessoais
  conhecidos no pacote antes de sair.

**Quando envia:**
- **sempre com a pessoa vendo:** uma prévia mostra exatamente o texto que vai sair, com "Enviar" e "Cancelar";
- **depois de uma falha:** na próxima abertura, "O app fechou sozinho da última vez. Mandar o relatório anônimo?"
  (sim, não, "sempre sim");
- **"Enviar automaticamente quando der erro"**: desligado por padrão, ligável em Configurações › Privacidade.
  Para testadores, o primeiro uso sugere ligar;
- sem internet: fica numa fila e sai depois; o celular pode mandar pelo PC.

**Limites:** até 2 MB por envio (os logs são cortados nas últimas horas relevantes), até 10 envios por dia por
instalação, e o receptor recusa o excesso.

### 2b. Aba de Feedback

**Onde fica.**
- PC: uma aba fixa "Feedback" no menu lateral, que não some com a personalização das abas, com um ícone próprio.
- Celular: em Mais › Feedback.

**O topo da aba deixa claro o motivo.** Um texto curto e direto, por exemplo: "O Audiophile é feito por uma pessoa
só. Cada bug relatado e cada ideia decide o que vem na próxima versão. Seu retorno é o que faz o projeto
crescer." Abaixo, "Melhorias que vieram de vocês", com as últimas mudanças sugeridas por usuários.

**Três caminhos, cada um com poucos campos:**
1. **Relatar um problema:** o que você fazia, o que esperava e o que aconteceu. "Anexar log anônimo" vem marcado,
   com prévia. A captura da janela do app é opcional e mostrada antes. Um campo diz quanto atrapalha: "impede
   usar", "incomoda" ou "detalhe".
2. **Sugerir uma ideia:** o que você queria fazer e por quê. Mostra as ideias parecidas já enviadas, para evitar
   repetição.
3. **Dizer o que achou:** de 1 a 5 e um comentário livre; pergunta o que mais faz falta, vindo do Spotify ou de outro
   app.

**Contato:** um campo de e-mail opcional, vazio e explicado ("só se quiser resposta"). Sem ele, o envio é anônimo.

**Depois de enviar:**
- um número de acompanhamento;
- a lista "Meus envios", guardada no aparelho, mostra o estado de cada um (recebido, em andamento, resolvido na
  versão X);
- isso depende da opção A: o Worker devolve o estado quando o app pergunta pelo número.

**Pedir retorno sem incomodar:**
- todo aviso de erro do app ganha "Relatar isso", que abre o formulário já preenchido com o erro;
- depois de 7 dias de uso, um cartão no Início pede a opinião, uma única vez;
- as notas de cada versão citam o que veio de sugestão ("sugerido por testadores");
- o tutorial (item 4) termina pedindo opinião.

**Para você, o desenvolvedor:**
- cada envio vira uma issue no repositório privado, com etiquetas (bug, ideia, opinião, gravidade, versão,
  sistema);
- um comando `tools/dev/feedback.ps1` lista o que chegou e baixa os logs para uma pasta fora do repositório.

**Pronto quando:**
- um envio do PC e um do celular chegam como issue, com o log, sem nenhum dado pessoal: há um teste com
  nome, e-mail, caminho e IP falsos semeados que confere que nada vaza;
- a prévia mostra exatamente o que sai;
- a fila sem internet funciona;
- "Relatar isso" sai preenchido a partir de um erro;
- os textos estão nos 24 idiomas.

**Decisões do usuário (15/12):**
- **F1: receptor próprio gratuito (opção A).** Cloudflare Worker no plano grátis, criando issues num repositório
  privado do GitHub. É uma exceção aceita à regra de não ter servidor próprio.
- **F2: logs privados.** Nada do que chega fica público.
- **F3: envio automático desligado por padrão, mas incentivado.** O app pede com textos humanos, sem exagero (2d).
- **Logs robustos:** o log tem de mostrar exatamente os passos até o problema (2c).

### 2c. Logs que contam os passos até o problema

Objetivo: ao abrir um relato, dar para ler o que a pessoa fez e o que o app fez, na ordem, sem precisar perguntar.
O caso da conta do Soulseek teria sido resolvido só com isso.

- **Trilha de passos.** Cada entrada tem horário, um número de sessão e o tipo:
  - cada tela aberta e cada ação: botão, atalho e menu, pelo nome do elemento. O texto digitado nunca entra;
  - cada mudança de estado das partes que costumam falhar:
    - Soulseek: conectando, login enviado (com a versão), resposta do servidor, reconexão, porta aberta ou não;
    - esteira: cada estado de cada pedido;
    - sincronia: caminho direto ou relay, velocidade, troca de rede;
    - player: tocar, pular, erro de leitura, troca de saída de áudio;
    - atualizador, migração, importações;
  - erros e avisos com o contexto em que aconteceram.
- **Memória de bordo.** As últimas ~2.000 entradas ficam em memória num nível detalhado, mesmo com o log do arquivo
  em nível normal. O arquivo não cresce, e o detalhe existe quando precisa. São gravadas em disco a cada poucos
  segundos, para sobreviver a um fechamento inesperado.
- **Quando o app cai:** grava o rastro da falha (panic e, no Windows, exceção não tratada) junto com a memória de
  bordo. No celular, junto com o `Diagnostico.kt` que já existe.
- **Números que atravessam tudo:** o número do pedido, da conexão e do aparelho aparecem em todas as linhas
  relacionadas. No envio pelo PC, a trilha do celular entra junto, na mesma linha do tempo.
- **Retrato do sistema** em cada envio:
  - versão, sistema, idioma, memória e espaço livre;
  - tipo de rede (sem IP), porta do Soulseek aberta ou não, firewall;
  - estado de cada serviço ligado.
- **Linha do tempo legível.** O receptor monta, no topo da issue, um resumo como:
  `10:02:11 abriu Soulseek › 10:02:15 Criar conta › 10:02:16 login enviado (v160) › 10:02:17 servidor: aceito ›
  10:02:40 busca › 0 resultados em 30 s › porta 2234 fechada, sem conexões indiretas`. O log completo vem anexo.
- **Anonimização:** a de 2a, aplicada também à trilha. Termos de busca e nomes de faixas viram códigos, salvo
  quando a pessoa marca a caixa para incluir.
- **Pronto quando:** num teste que provoca falhas conhecidas (login recusado, busca vazia, pedido travado,
  sincronia caindo, app fechando sozinho), o relato recebido mostra a sequência certa até o erro, sem nenhum dado
  pessoal.

### 2d. Textos que pedem o envio

Regras:
- primeira pessoa, porque é o desenvolvedor falando;
- dizer por que ajuda e o que vai junto; sem culpa, sem drama e sem pedir duas vezes na mesma situação;
- depois de "Agora não", a mesma pergunta só volta em outra situação.

Rascunhos (revisar na hora de traduzir para os 24 idiomas):

- **Topo da aba Feedback:**
  "O Audiophile é feito por uma pessoa só, no tempo livre. Não tenho equipe de testes e não vejo o que acontece no
  seu computador: só fico sabendo de um problema quando alguém me conta. Cada relato, mesmo pequeno, me ajuda a
  consertar e a escolher o que fazer em seguida. Obrigado por estar aqui."
- **No primeiro uso, ao apresentar o envio automático:**
  "Se algo der errado, o app pode me mandar um relatório anônimo, com os passos até o erro. Vem desligado. Se você
  puder ligar, me ajuda muito: a maior parte dos problemas nunca chega até mim, porque ninguém tem tempo de
  escrever." [Ligar] [Agora não]
- **Depois de o app fechar sozinho:**
  "O app fechou sozinho da última vez. Desculpe por isso. Se você mandar o relatório, consigo ver o que levou ao
  erro e corrigir. Ele não leva seu nome, suas senhas nem suas músicas." [Mandar] [Agora não] [Sempre mandar]
- **Em qualquer aviso de erro:** botão "Relatar isso", com a linha "Leva 10 segundos e vai com o relatório anônimo".
- **Cartão no Início, depois de 7 dias de uso:**
  "Você já usa o Audiophile há uma semana. O que está funcionando e o que atrapalha? Dois minutos da sua opinião
  valem mais do que qualquer teste que eu consiga fazer sozinho." [Dar opinião] [Agora não]
- **Depois de enviar:**
  "Recebido, obrigado. O número do seu relato é #123; o andamento aparece em Meus envios."
- **Na opção em Configurações › Privacidade:**
  "Mandar relatórios anônimos quando der erro. Você pode ver cada um em Feedback › Meus envios."

---

## 3. Importar a conta do Spotify

> **Feito no PC em 19/12/2026 (não publicado).** Tela "Trazer do Spotify" (menu Você, cartão no Início, Playlists e fim
> das boas-vindas), com o fluxo abaixo. Código: `engine::spotify` (`ler.rs`, `casar.rs`, `mod.rs`),
> `core_store::spotify` (migração 0011), `spotify_ui.rs` e `render/spotify.rs`.
>
> **Decisões tomadas ao implementar:**
> - O CSV do Exportify é lido pela posição das colunas, porque os títulos vêm traduzidos em 15 idiomas. O nome da
>   playlist só existe no nome do arquivo, em minúsculas e com `_`: a tela avisa, e renomear aqui é respeitado.
> - As playlists trazidas nascem na pasta "Spotify". Uma apagada no app só volta se for marcada na prévia; uma faixa
>   tirada pela pessoa não volta.
> - A fila faz até 6 pedidos de cada vez, com limite de 50, 100, 200 ou 500 faixas por dia (padrão 100): curtidas,
>   depois playlists, depois álbuns salvos. Para com menos de 5 GB livres. Pausa e continua depois de reabrir.
> - Os álbuns salvos viram pedidos da lista de desejos aos poucos, dentro do limite do dia, e não todos de uma vez.
> - O histórico entra com o aparelho "spotify" e nunca vai ao Last.fm nem ao ListenBrainz.
> - Artistas seguidos ficam de fora: o app não tem "Seguindo".
>
> **Falta provar:** uma exportação real de uma conta grande, um download real saído desta fila e as playlists no
> celular depois da sincronia.

> **Revisto em 19/12/2026 (proposta): o caminho padrão passa a ser o Exportify**, em minutos e não em dias. O .zip
> oficial vira complemento, para o histórico.
>
> **Por quê.** `https://exportify.app` (código aberto, MIT, ativo em 12/2026) roda no navegador da pessoa, com leitura
> apenas, e o "Export All" baixa um .zip com um CSV por playlist, mais as curtidas e os álbuns salvos
> (`saved_albums.csv`). Traz ISRC e duração, que o arquivo oficial não garante. Não traz histórico nem artistas seguidos.
> Login próprio do app está fora: o acesso aberto a qualquer pessoa é só para empresa registrada, e a chave pessoal
> exige criar um app de desenvolvedor.
>
> **Fluxo, no PC:**
> 1. "Trazer do Spotify" (primeiro uso, Início e Playlists) abre o Exportify e mostra ali mesmo os dois cliques de lá,
>    dizendo que é um site de terceiros e que o Audiophile não vê a senha.
> 2. O app vigia a pasta Downloads só enquanto essa tela está aberta, reconhece o .zip pelo conteúdo e lê sozinho.
>    Arrastar ou escolher o arquivo também serve.
> 3. Uma prévia única: quanto já está na coleção, quanto falta e o espaço estimado. Padrão: trazer tudo e baixar
>    primeiro as curtidas. Um botão confirma; nada muda antes dele.
> 4. Associação: ISRC; depois artista, título e duração; o duvidoso vai para uma lista de conferência.
> 5. As playlists aparecem na hora, com as faltantes marcadas, e se completam conforme os downloads chegam.
> 6. Um cartão oferece pedir o histórico ao Spotify e reconhece esse .zip quando a pessoa o trouxer.
>
> **Reserva:** se o Exportify sair do ar, o .zip oficial abaixo entra pela mesma tela.

**Caminho de reserva e histórico: o arquivo de dados do Spotify.** Funciona para qualquer pessoa, sem login e sem chave de
desenvolvedor (a regra A8 da R10 proíbe embutir chave de terceiros).
- No site do Spotify, em Conta › Privacidade, a pessoa pede "Dados da conta". Chega um .zip por e-mail, em geral em
  poucos dias.
- O "histórico estendido" (desde a criação da conta) demora até cerca de 30 dias e é opcional.
- O app tem um botão que abre essa página e explica a espera.

**O que o app lê do .zip (os nomes dos arquivos variam: o leitor procura pelo conteúdo, não só pelo nome):**
- Playlists, com faixa, artista e álbum.
- Biblioteca: curtidas, álbuns salvos, artistas seguidos.
- Histórico de reprodução (do último ano, ou o estendido).

**Como vira coisa do Audiophile:**
- **Prévia antes de aplicar:** "312 playlists, 4.210 curtidas, 380 álbuns, 95 artistas, 61 mil reproduções; 2.900 já
  estão na sua coleção, 1.310 faltam".
- **Associação com a coleção:**
  - por artista, título e álbum normalizados;
  - os casos duvidosos ficam numa lista para conferir;
  - nada é associado no chute.
- **Curtidas → "Amei"**; **playlists → playlists**, que se completam sozinhas conforme as faixas chegam; **álbuns
  salvos e artistas seguidos → lista de desejos e "Seguindo"**.
- **Histórico → estatísticas e "mais ouvidas"**, marcado como vindo do Spotify, sem duplicar se for importado de novo.
  Alimenta também as 200 mais ouvidas da 2.0.
- **O que falta vai para a fila de pedidos do PC**, em lotes, com escolha do que baixar: só curtidas, certas
  playlists ou tudo, com limite por dia.
- **Importar de novo** atualiza sem duplicar e respeita o que a pessoa mudou no app.

**Opcional, depois: login no Spotify** com a chave de desenvolvedor da própria pessoa (R10, A8), para quem quiser
atualizar sem esperar o .zip. Fica em Avançado.

**Pronto quando:**
- um .zip de teste montado à mão (nunca dados reais no repositório) importa tudo com a prévia certa;
- importar de novo não duplica nada;
- as faltantes viram pedidos;
- as playlists aparecem no celular depois da sincronia;
- as mensagens estão traduzidas para os 24 idiomas.

---

## 4. Tutorial para quem vem do Spotify

> **Revisto em 19/12/2026 (proposta): de dez capítulos de leitura para cinco passos feitos no app.** Cada passo se marca
> sozinho quando o app vê que deu certo, e diz o que fazer quando não dá.
> 1. Trazer do Spotify (item 3), que já dá à pessoa algo para baixar.
> 2. Conta do Soulseek, concluído só com a busca de teste respondida.
> 3. Compartilhar uma pasta, com o porquê em uma frase.
> 4. O primeiro download, do pedido até tocar, mostrando a esteira.
> 5. O celular: parear, ver a primeira sincronia terminar e testar fora do Wi-Fi.
>
> **Base.** O caso do amigo (conta que parecia criada e buscas vazias; nenhuma pasta compartilhada) e as falhas entre
> celular e PC. Em 19/12 a caixa do Feedback só tinha relatos de teste: revisar os passos com os relatos que chegarem
> depois da 1.0.10.
>
> **Pronto no código em 19/12/2026**, no PC e no celular. A regra de cada passo e as decisões estão no bloco abaixo; os
> capítulos antigos, mais adiante, ficam como registro e viraram ajuda curta.

**Como cada passo se marca** (regras e testes em `crates/engine/src/guia.rs`; tela em `crates/ui-desktop/src/guia_ui.rs`):

| Passo | Feito quando |
|-------|--------------|
| Trazer do Spotify | Há algo importado. "Não uso o Spotify" pula o passo, e ele deixa de contar como pendente |
| Conta do Soulseek | Alguém respondeu a uma busca feita **com a conta atual**. Trocar de conta volta o passo. Sem resposta, o botão principal abre o diagnóstico |
| Compartilhar uma pasta | O cliente contou pelo menos um arquivo compartilhado |
| Primeiro download | Uma música pedida pela rede tocou depois do pedido (metade dela ou 4 minutos, a regra do histórico), no PC ou num aparelho |
| Levar para o celular | Um aparelho permitido terminou uma rodada com música; arquivo interno, capa, letra e playlist não contam (`aparelhos.rodada`, migração 0012) |

- **Estado real antes de marca.** Só o que some da memória fica guardado (`esteira_meta`, chave `guia`): para qual conta a
  rede respondeu, se já houve arquivo compartilhado, se já tocou um download, quando o convite foi feito e se o lembrete
  já apareceu.
- **Quem já usa o app** vê como feito o que os dados provam. Uma conta antiga conta como provada se já entregou um
  download.
- **Convite:** último passo das boas-vindas. **Lembrete:** um só, no Início, três dias depois, com a janela em primeiro
  plano; não aparece se só falta o Spotify. Ele substituiu o cartão "Vem do Spotify?".
- **Sempre à mão:** menu do topo › Ajuda › Tutorial (no celular, Você › Tutorial).
- **Nas telas reais:** o botão certo ganha um anel, e um cartão pequeno acompanha a pessoa com o que o app vê agora.
- **Celular:** parear e receber contam; escolher o que vem e usar fora de casa são sugestões. "Fora de casa" só se marca
  quando o PC responde com o celular nos dados móveis.
- **Provado de ponta a ponta** com o PC sem janela (perfil de teste) e o emulador: parear, permitir, rodada sem música (o
  passo espera), rodada com música (marca nos dois lados), reabrir, lembrete único. O Soulseek foi simulado.
- **Tabela Spotify → Audiophile:** cada linha foi conferida no código. "Seguir artistas" aparece como "ainda não existe
  aqui", e a retrospectiva existe só no celular (Estatísticas).

**Proposta original (registro).**

**Forma.**
- Imagens e texto (a decisão da R9 trocou vídeo por kit de imagem e texto), com botões "Fazer agora" que abrem a tela
  real e destacam onde clicar.
- **Fortemente recomendado, nunca obrigatório:**
  - no fim do primeiro uso, um cartão grande diz "Recomendado para quem vem do Spotify · cerca de 10 min", com
    "Começar" em destaque e "Agora não" discreto;
  - se a pessoa pular, um lembrete aparece uma única vez, alguns dias depois, no Início;
  - fica sempre em Ajuda › Tutorial.
- Capítulos curtos e independentes; o progresso fica salvo e cada capítulo pode ser refeito.
- Versão curta no celular, só com os capítulos 6 e 7.
- Traduzido para os 24 idiomas.

**Capítulos:**
0. **A ideia em um minuto.** No Spotify a música mora no servidor deles e você aluga o acesso. Aqui ela é sua: mora
   no seu PC, que busca, baixa, arruma e toca. O celular puxa do PC. Um desenho mostra PC, rede Soulseek e celular.
1. **O que é o Soulseek.**
   - É uma rede de pessoas que compartilham as próprias coleções.
   - Não há catálogo central: cada resultado é um arquivo no computador de alguém.
   - Por que compartilhar de volta e o que o app compartilha por padrão; boas maneiras da rede.
2. **Sua conta.** Criar dentro do app (item 1); nome público; guardar a senha.
3. **Buscar e baixar.**
   - Diferenças em relação à busca do Spotify.
   - Como ler um resultado: formato (FLAC ou MP3), qualidade, velocidade, fila, usuário fora do ar.
   - "Pedir", que escolhe o melhor arquivo sozinho.
   - O que fazer quando não acha.
4. **A esteira.** O que acontece depois do download, sem você fazer nada: conferir o arquivo, converter, corrigir
   etiquetas, pôr capa e letra, e guardar na pasta certa.
5. **Do Spotify para cá: onde está cada coisa.** Uma tabela de equivalências:
   - Curtir → Amei;
   - Playlists → Playlists;
   - Daily Mix e Rádio → Descobrir e Rádio;
   - Wrapped → Estatísticas;
   - Letras → Letras;
   - Fila → Fila;
   - Equalizador → EQ paramétrico;
   - modo offline → aqui tudo já é offline.
6. **O celular.**
   - Parear pelo QR e sincronizar.
   - Pedir do celular, que baixa no PC.
   - Fora de casa (relay), Android Auto, a pasta de sincronia.
   - Na 2.0, este capítulo ganha o streaming.
7. **Trazer sua conta do Spotify.** O item 3, passo a passo, incluindo pedir o .zip já no primeiro dia.
8. **Descobrir música nova sem o algoritmo do Spotify.** Descobrir, rádio por artista, ListenBrainz e Last.fm.
9. **Quando algo não funciona.**
   - Busca vazia, download parado, celular que não sincroniza.
   - Onde fica o Diagnóstico, e a aba Feedback (item 2) para contar o que aconteceu: o tutorial termina
     pedindo a opinião da pessoa sobre o próprio tutorial.

**Pronto quando:**
- cada capítulo foi conferido na tela real, em claro e escuro;
- "Agora não" nunca bloqueia nada e o lembrete aparece uma vez só;
- o progresso sobrevive a fechar o app;
- o texto está nos 24 idiomas, revisado;
- o celular tem a versão curta.

## Ferramentas novas da 2.0 (21/12/2026)

Prontos: plugins, Verificador, editor de informações, repetidas, exportar, plano da fila, catálogo, link, pastas e
nomes com prévia e seis temas. Os textos estão nos 24 idiomas (só o inglês é considerado revisado).

Como funciona:
- Um link segue esta ordem: site do link (só se ele oferece o arquivo) → plugins de baixar → Soulseek.
- A única trava sobre o que um plugin pode baixar é o `regras.toml` do app, mais o `plugins/regras.toml` da pessoa.
  O pacote ainda precisa estar íntegro (ficha válida, SHA-256, nada fora da pasta).
- Os plugins falam com o app por linhas `@audiophile {json}` na saída.

Falta conferir na tela, no claro e no escuro:
- [ ] Capas guardadas com sobra e o botão Limpar; editor salvando pela tela; aviso de pouco espaço.
- [ ] Estados vazio, carregando e erro do Catálogo, das Repetidas e do Verificador.
- [ ] Celular: Cores, link em Pedir e receber pelo Compartilhar.
