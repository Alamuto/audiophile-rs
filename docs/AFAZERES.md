# Lista de afazeres

O que vem a seguir, na ordem, sem datas. O que já saiu está em [SHIP.md](SHIP.md); os itens de 14 a 19/12, com as
decisões de cada um, em [arquivo/AFAZERES-1.x.md](arquivo/AFAZERES-1.x.md). A versão publicada é a **2.6.0**.

## Plano depois da 2.6.0

1. **Provar no aparelho e na rede de verdade** (lista abaixo).
2. **Planejar as outras plataformas** (Linux, macOS, iOS): as reformas saíram na 2.6.0. Antes delas, as três perguntas de
   chaves em `testes\relatorios\perguntas\divida-i2.md`.
3. **Resto da R10** (paridade com o SoulSync, sem vídeo): [R10.md](R10.md). O Bemo foi cortado do projeto em 23/12/2026.

## Relatos de 23 a 25/12 (18, 19 e 20)

- **20, o app caía na tela do PC: corrigido.** Eventos seguidos do mesmo pedido, com a lista relida no meio, usavam uma
  posição calculada antes da resposta do PC e punham o pedido duas vezes. A lista agora é a `ListaDoPc`: cada leitura tem
  número, a posição só se calcula depois da resposta, uma resposta velha não desfaz uma nova e id vazio ou repetido não
  chega à tela. O mesmo cuidado foi para os candidatos, os álbuns que faltam, os amigos, as playlists do PC e a
  importação do Auxio (duas playlists com o mesmo nome).
- **19, "estourado e acelerado" no celular: em aberto, causa não provada.** Não se reproduz no emulador (FLAC 16/44,1,
  16/48 e 24/96, MP3, Opus e AAC, com troca, pausa e pulo: frequência, duração e pico certos na saída gravada). As cópias
  da música no PC decodificam inteiras, sem erro. Suspeita, sem prova: com o bit-perfect ligado, mesmo sem DAC, o app pede
  float ao decodificador, e um que diga float e entregue 16 bits tocaria assim. O registro agora diz, por faixa, "som
  medido" (decodificador, formato, pico, amostras inválidas, duração) e "som na saída" (formato, aparelho, ritmo,
  velocidade, ganho). No próximo relato: duração de 50% ou muitas inválidas confirma; tudo certo, com o ritmo perto de
  100%, aponta para depois do app. Não se testou o som vindo do PC pela rede no emulador.
- **18, "tentativa de conexão ilegível": inofensivo.** São pacotes que não abrem e nunca viram conexão; quem os manda
  não se sabe. Saem calados e contados por origem, sem o aviso do iroh a cada um, que enchia os relatos.

## Falta provar

- **Celular real, 4G, relay público e Android Auto** com a 2.x: [ROTEIRO-2.0.0.md](ROTEIRO-2.0.0.md).
- **Spotify:** uma exportação real de uma conta grande, um download real saído dessa fila e as playlists no celular.
- **Tutorial:** uma pessoa nova fazer os passos na rede de verdade.
- **Soulseek:** a busca de teste depois de entrar contra o servidor real; o log da conta que parou de achar.
- **Toque e acessibilidade no PC:** uma tela de toque (com a troca entre dedo e mouse), o teclado na tela e um leitor de tela.
- **Letra palavra por palavra:** no celular real, com músicas da pessoa (o tempo das palavras bate com a voz?).
- **Sino:** avisos vindos da Esteira, do Soulseek e do celular de verdade.
- **Plugins:** o navegador dos plugins com um navegador de verdade e downloads reais.

## Ficou de fora

Dos logs e do Feedback (lista de 19/12):

- captura da janela como anexo;
- ideias parecidas já enviadas (mostraria texto privado de outras pessoas: precisa de outra forma);
- "Melhorias que vieram de vocês";
- resumo de memória, disco, rede e firewall no retrato.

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
