# Teste do tutorial, de ponta a ponta (20/12/2026, antes da 1.1.1)

O app de verdade (build de depuração), em perfis descartáveis (`--portatil`), com o servidor Soulseek falso e um par
que compartilha música (`cargo run -p slsk-client --example palco`), cliques por mensagem na janela e a tela conferida
por captura. Nada passou pelo servidor real, pela biblioteca real nem pela conta de ninguém.

Perfis e capturas de teste ficam em `testes\` (ver `docs/TESTES.md`).

Gravidade: **alta** = a pessoa para ou corre risco; **média** = confunde ou engana; **baixa** = acabamento.
"Como": **tela** = rodado no app; **teste** = provado por teste automático; **código** = só lido no código.

## Boas-vindas

| Caso | Como | O que achei | Gravidade | Correção |
|---|---|---|---|---|
| Primeira vez, sem música | tela | Passa; o Início vazio leva ao tutorial | — | — |
| Trocar o idioma na primeira tela | tela | O menu abre atrás das boas-vindas: não dá para escolher | alta | O menu fica por cima |
| Clique duplo em "escolher a pasta" | tela | Abrem duas janelas do Windows | média | Uma por vez |
| Pasta com acento, espaço e ♫ | tela | Passa (grava, compartilha, baixa e toca) | — | — |
| Pasta vazia | tela | Passa, mas o aviso diz "nada mudou nas pastas" | baixa | Sem esse aviso ao escolher |
| Pasta com caminho comprido | tela | O nome da pasta some no corte | baixa | Mostra o fim do caminho |
| Documentos, Downloads, Área de Trabalho, `C:\` | código | O Soulseek compartilha tudo o que houver na pasta, não só música, e nada avisa | alta | O app recusa e explica |
| Pasta sem permissão de gravar | código | Aceita calado; os downloads falhariam depois | média | Avisa na escolha |
| Só com o teclado | tela | Só Esc funciona: não dá para seguir | média | Enter segue, ← volta |
| Texto e acabamento | tela | Diz "dois passos" e são cinco telas; um "0:00" aparece no canto | baixa | Texto certo; relógio escondido |

## Passo 1: Trazer do Spotify

| Caso | Como | O que achei | Gravidade | Correção |
|---|---|---|---|---|
| CSV válido; .zip com nomes estranhos; faixa sem artista | tela | Passa | — | — |
| CSV de 5 mil faixas | tela | Passa em menos de 1 s | — | — |
| Vazio, só cabeçalho, outro formato, binário, zip sem CSV | tela | Não trava, mas só diz "não reconheci este arquivo" | média | Diz qual arquivo serve |
| .zip corrompido | tela | Erro em inglês ("Could not find EOCD") | média | A mesma mensagem clara |
| Exporta uma playlist só (.csv) | código | O app só procura .zip em Downloads e espera para sempre | média | Reconhece o .csv do Exportify |
| Clicar duas vezes em "Trazer" | tela | Passa (aplica uma vez) | — | — |
| Desistir: cancelar a prévia, "Não uso o Spotify" | tela | Passa | — | — |
| Prévia aberta | tela | O cartão continua falando do site | baixa | Diz para conferir e trazer |

## Passo 2: Conta do Soulseek

| Caso | Como | O que achei | Gravidade | Correção |
|---|---|---|---|---|
| Conta nova, com o cliente parado | tela | Passa | — | — |
| Conta nova depois de escolher a pasta; ou corrigir a senha errada | tela | O pedido de conexão se perde: fica "Desconectado", sem aviso | alta | Conecta logo depois de desligar, na ordem |
| Senha errada | tela | Passa: explica e oferece "Corrigir a conta" | — | — |
| Servidor fora, sem internet | tela | "Entrando na rede…" sem fim, sem botão nenhum | alta | Diz o que houve e quando tenta; "Tentar agora", "Trocar de conta" |
| Queda no meio e volta | tela | Reconecta sozinho | — | — |
| Conta aberta noutro programa; portas ocupadas | código | Diz só "falta conectar" | média | Diz o motivo |
| Não quer Soulseek | tela | Não há como pular: o tutorial nunca termina | alta | "Não quero usar o Soulseek" resolve os passos 2, 3 e 4 |
| Busca de teste | tela | "love" entra nas buscas recentes da pessoa | baixa | Fora do histórico |

## Passo 3: Compartilhar uma pasta

| Caso | Como | O que achei | Gravidade | Correção |
|---|---|---|---|---|
| Pasta vazia | tela | Passa, com explicação | — | — |
| Pasta apagada, movida, ou pen drive fora | tela | "A pasta está vazia, e tudo bem", com o passo feito | alta | Avisa que não achou a pasta e o que fazer |
| Pasta renomeada com o app fechado (achado na segunda rodada) | tela | A Esteira recria a pasta vazia ao abrir: a biblioteca conta tudo como apagado, e a remoção iria até o celular | alta | A Esteira não sobe sem a pasta; nada é recriado |
| "Ver a pasta" com o passo feito | tela | Abre as configurações no topo, longe da pasta | baixa | Rola até ela |
| Não quer compartilhar | tela | Não há como pular | média | "Agora não" |

## Passo 4: Primeiro download

| Caso | Como | O que achei | Gravidade | Correção |
|---|---|---|---|---|
| Buscar, baixar uma faixa, tocar | tela | Passa, mas por 2 min (a Esteira espera a pasta sossegar) o passo volta a "procure uma música" | alta | Diz que chegou e que a Esteira arruma em uns 2 min |
| Sem conta ou sem conexão | tela | Manda buscar; o clique dá só um aviso de erro | média | Manda antes à conta |
| Esteira desligada, pedido parado, baixando | código | "Não preciso agora" some | média | Sempre dá para pular |

## Passo 5: Levar para o celular

| Caso | Como | O que achei | Gravidade | Correção |
|---|---|---|---|---|
| Sem celular | tela | Passa ("Não uso celular") | — | — |
| Não sabe onde baixar o app do celular | tela | Nada diz | alta | O endereço e um botão para a página |
| Canal desligado | tela | Fala do "código que aparece aqui", mas ele só aparece depois de ligar o canal | média | Diz para ligar primeiro |
| Pareou e desistiu | código | "Não uso celular" some | baixa | Sempre dá para pular |
| QR e código | tela | Aparecem, com "Novo código" | — | — |
| Pareamento, permissão e sincronização | teste | `engine/tests/ensaio.rs`, com um celular simulado | — | — |

## O tutorial inteiro

| Caso | Como | O que achei | Gravidade | Correção |
|---|---|---|---|---|
| Fechar no meio e reabrir | tela | Retoma onde parou | — | — |
| "Voltar ao tutorial" | tela | Abre o passo 1, não o que a pessoa fazia | média | Volta ao mesmo passo |
| Terminar um passo com o Spotify por fazer | tela | Volta sempre ao Spotify | média | Abre o seguinte |
| Refazer depois | tela | Ajuda › Tutorial; cada passo pode ser refeito | — | — |
| Janela pequena (960 × 600) | tela | O passo aberto fica fora da vista | média | Rola até ele |
| Escala do Windows acima de 150% | tela | Passa (a máquina do teste usa 184%) | — | — |
| Só com o teclado | tela | Nada responde | média | ↑ ↓ escolhem, Enter faz |
| Teclado ao voltar da busca (segunda rodada) | tela | O foco fica no campo de busca escondido, e as setas não respondem | baixa | O foco volta para o tutorial |
| Quem já tinha pastas separadas (1.0) | tela | Passa: nada muda sozinho | — | — |
| Dúvidas rápidas | tela | Diz que as Estatísticas só existem no celular (o PC tem desde a 1.1.0) | baixa | Corrigido |

## Depois das correções (20/12/2026)

Todas as correções das tabelas estão no código. Vistas de novo no app, em perfis novos: idioma na primeira tela, uma
janela de pasta por vez, Documentos recusado, boas-vindas e tutorial só no teclado, conta criada depois da pasta, servidor
mudo e de volta, download até "Tocar agora", "Não quero usar o Soulseek", voltar ao mesmo passo, pasta renomeada e
devolvida, zip corrompido, canal do celular desligado, janela pequena, alemão e tema claro.

Só por teste automático ou leitura do código: pasta sem permissão de gravar, conta aberta noutro programa, portas
ocupadas, .csv solto em Downloads, "Não preciso agora" com um download em andamento.

Não provado: a rede de verdade do Soulseek, um celular de verdade (só o simulado do ensaio), uma pessoa nova fazendo os
cinco passos, um pen drive tirado de verdade (só a pasta renomeada), a escala de 150% exata (a máquina usa 184%).
