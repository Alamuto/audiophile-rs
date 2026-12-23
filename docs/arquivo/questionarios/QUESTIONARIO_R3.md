# Questionário do fim da R3

> **Respondido em 06/12/2026:** aplicar as recomendadas (3b, 7b, 14a, 18b e 21b); o resto fica como
> está. O que mudou está em `R3.md`, "Respostas do questionário".

Juntei aqui as decisões que tomei sozinho durante a R3 (R3.1 a R3.8) porque você pediu para não parar a
cada etapa. Todas já estão no código com a opção marcada **(atual)**. Para responder, basta dizer o número e a
letra do que quer mudar, por exemplo: "tudo como está, menos 4b e 12c". O que você não citar fica como está.

## A. Rede e identidade

**1. Versão anunciada ao servidor.** O Nicotine+ se apresenta como 160/3. Nós usamos 177 com minor própria,
para não fingir ser o Nicotine+ (P5).
- a) 177 com minor própria **(atual)**
- b) Copiar 160/3 do Nicotine+ (alguns usuários bloqueiam clientes desconhecidos, mas isso é raro)

**2. Teste de porta.** O botão "testar porta" abre a página de teste do slsknet.org no navegador.
- a) Abrir o slsknet.org **(atual)**
- b) Não ter o botão (nada sai do app sem você clicar, mas sem um jeito fácil de saber se a porta está aberta)

**3. Dados de país (IP2Location LITE, licença CC BY-SA).** O bloqueio por país e a bandeira dos resultados
usam essa base, que exige crédito visível.
- a) Manter, com o crédito só no arquivo junto da tabela **(atual)**
- b) Manter e mostrar o crédito também numa tela "Sobre" (recomendo; a licença pede crédito visível)
- c) Tirar o bloqueio por país e as bandeiras

## B. Busca e downloads

**4. Tamanho sem unidade no filtro.** No Nicotine+, `>500` quer dizer bytes. Aqui quer dizer MiB.
- a) MiB **(atual)**
- b) Bytes, como no Nicotine+

**5. Resultados privados** (pastas que o outro só mostra a amigos dele e que você não pode baixar).
- a) Escondidos por padrão, com uma ficha para mostrar **(atual)**
- b) Mostrados por padrão, com o cadeado

**6. Wishlist.** Quando um desejo encontra algo, abre uma aba de busca sozinha.
- a) Abrir a aba **(atual)**
- b) Só avisar com o número de resultados no próprio desejo

**7. Download interrompido ao fechar o app.** Hoje ele é marcado como Cancelado. O Nicotine+ volta com ele na
fila ao abrir.
- a) Cancelado **(atual)**
- b) Voltar para a fila ao abrir (recomendo esta: é o que se espera de um gerenciador de downloads)

**8. Pastas padrão.** Hoje ficam em `Música\Soulseek` (`downloads`, `incompletos` e `recebidos`). Quando a
R4 (esteira) chegar, o que for baixado vai para a coleção.
- a) `Música\Soulseek` **(atual)**
- b) `Downloads\Soulseek` do Windows, longe da coleção até a esteira organizar

**9. Comando ao terminar um download.** Roda o programa e os argumentos sem shell (`$` vira o caminho). Assim
não dá para usar `&&`, pipes ou redirecionamento.
- a) Sem shell, mais seguro **(atual)**
- b) Pelo `cmd /c`, como no Nicotine+

**10. Nomes de arquivo com acento quebrado.** Alguns clientes antigos mandam latin-1. O Nicotine+ tenta de
novo nessa codificação; nós mostramos o que chegou.
- a) Mostrar como chegou **(atual)**
- b) Tentar latin-1 quando o texto não for UTF-8 válido

## C. Compartilhamento e envios

**11. Ler as pastas ao abrir o app.** Sempre acontece, sem opção, e há a leitura diária na hora escolhida.
- a) Sempre ao abrir **(atual)**
- b) Ter a opção de desligar (útil se a biblioteca for muito grande no HDD)

**12. Quem pode baixar** (opção extra que o Nicotine+ não tem como um único seletor: todos, só amigos,
ninguém).
- a) Manter o seletor **(atual)**
- b) Tirar e deixar só os níveis por pasta

## D. Conversas e Comunidade

**13. Comunidade como tela própria** (Ctrl 0), separada da tela Soulseek, com salas, mensagens, amigos e
interesses.
- a) Tela própria **(atual)**
- b) Dentro da tela Soulseek, como uma aba

**14. Clicar no nome de quem escreveu numa sala.** Hoje não faz nada.
- a) Abrir o perfil da pessoa (recomendo)
- b) Inserir `@nome` no campo de mensagem
- c) Não fazer nada **(atual)**

**15. Histórico ao abrir uma conversa.** Lemos as últimas 200 linhas do arquivo.
- a) 200 **(atual)**
- b) Tudo, com rolagem que carrega aos poucos

**16. Feed global das salas** (uma janela com mensagens de todas as salas públicas, recurso do servidor que
quase ninguém usa). Não fizemos.
- a) Deixar de fora **(atual)**
- b) Fazer

**17. `/np` (tocando agora).** Hoje manda só o texto do formato, por exemplo "Artista - Faixa (Álbum)", sem
prefixo.
- a) Sem prefixo **(atual)**
- b) Com prefixo "tocando agora:" (como o `/me` do Nicotine+)

**18. Notificações.** Hoje são os avisos do próprio app, com som. Não há notificação do Windows.
- a) Só no app **(atual)**
- b) Também no Windows quando o app estiver minimizado (recomendo; é o que você espera de mensagem privada)

## E. Configurações

**19. Listas separadas por vírgula** (palavras vigiadas, filtros, países). Por isso um padrão não pode conter
vírgula.
- a) Vírgula **(atual)**
- b) Uma por linha (precisa do campo de várias linhas, o mesmo do item 20)

**20. Descrição do perfil.** Hoje numa linha só, porque o campo de várias linhas do GPUI é outro componente.
- a) Uma linha **(atual)**
- b) Várias linhas (eu troco o componente)

**21. Opções sem tela, só no `config.toml`.** Funcionam e têm teste: servidor e porta, IP local, faixa de
portas, pastas de incompletos e de recebidos, filtros do compartilhamento, listas de IPs, motivo do bloqueio
por país, limite alternativo de velocidade, máximo de resultados guardados, liga e desliga de cada filtro de
download.
- a) Deixar só no arquivo **(atual)**
- b) Criar um bloco "Avançado", fechado por padrão, com todas elas

**22. Ausente automático.** Conta só o uso dentro do app (teclado e mouse na janela).
- a) Só dentro do app **(atual)**
- b) Uso do Windows inteiro (fica ausente quando você sai do computador, não quando só troca de janela)

**23. Estatísticas.** O total de bytes conta só arquivos concluídos.
- a) Só concluídos **(atual)**
- b) Também o que foi transferido de downloads cancelados

## F. Aceite da R3

**24. Semana de uso real.** O aceite pede uma semana na rede sem erro de protocolo. Você usa a mesma conta do
Nicotine+, então precisa fechar o Nicotine+ enquanto usa o Audiophile (a mesma conta nos dois derruba uma
das sessões).
- a) Você começa agora e me conta o que der errado **(atual)**
- b) Seguir para a R4 já e fazer o aceite da R3 em paralelo

## O que não precisa de resposta

Ficou descartado ou absorvido por ser da janela GTK do Nicotine+ ou por ter lugar melhor no app: CTCP,
corretor ortográfico, modos de agrupar transferências, busca em salas, idioma (vai para a R7), plugins (depois
da R9). A lista completa está em `paridade.md`. Se quiser algum de volta, é só citar.
