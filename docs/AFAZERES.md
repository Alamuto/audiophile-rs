# Lista de afazeres (ordem de implementação)

Planejado em 14/12/2026. Nada aqui foi implementado. A ordem segue duas regras: primeiro o que impede uma pessoa
nova de usar o app; depois cada item vem antes dos que dependem dele (o tutorial explica a conta do Soulseek e a
importação do Spotify, então vem depois dos dois).

| # | Item | Por que nesta posição | Versão prevista |
|---|------|------------------------|-----------------|
| 1 | Criar conta do Soulseek pelo próprio app | Hoje quem não tem conta fica sem buscar nada: trava qualquer usuário novo | 1.0.10 |
| 2 | Importar a conta do Spotify | Precisa do Soulseek funcionando para baixar o que falta | 1.1 |
| 3 | Tutorial para quem vem do Spotify | Ensina os itens 1 e 2, então precisa deles prontos | 1.1 |
| 4 | R11: celular com streaming (2.0) | Guardada pelo usuário em 14/12 para depois; só começa quando ele pedir. Plano em `docs/R11.md` | 2.0 |
| 5 | Resto da R10 (paridade com o SoulSync) | Como já estava em `docs/R10.md` | depois |

Quando a 2.0 sair, o tutorial ganha um capítulo novo sobre streaming (item 3, capítulo 7).

---

## 1. Criar conta do Soulseek pelo próprio app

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

## 2. Importar a conta do Spotify

**Caminho padrão: o arquivo de dados do Spotify.** Funciona para qualquer pessoa, sem login e sem chave de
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

## 3. Tutorial para quem vem do Spotify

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
   - Seguir artista → Seguindo (com aviso de lançamento);
   - Letras → Letras;
   - Fila → Fila;
   - Equalizador → EQ paramétrico;
   - modo offline → aqui tudo já é offline.
6. **O celular.**
   - Parear pelo QR e sincronizar.
   - Pedir do celular, que baixa no PC.
   - Fora de casa (relay), Android Auto, a pasta de sincronia.
   - Na 2.0, este capítulo ganha o streaming.
7. **Trazer sua conta do Spotify.** O item 2, passo a passo, incluindo pedir o .zip já no primeiro dia.
8. **Descobrir música nova sem o algoritmo do Spotify.** Descobrir, rádio por artista, ListenBrainz e Last.fm.
9. **Quando algo não funciona.**
   - Busca vazia, download parado, celular que não sincroniza.
   - Onde fica o Diagnóstico e como mandar o log.

**Pronto quando:**
- cada capítulo foi conferido na tela real, em claro e escuro;
- "Agora não" nunca bloqueia nada e o lembrete aparece uma vez só;
- o progresso sobrevive a fechar o app;
- o texto está nos 24 idiomas, revisado;
- o celular tem a versão curta.
