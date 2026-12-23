# Questionário da R5 (rede e sincronização)

Decisões que tomei sozinho durante a R5, com a opção que está no código marcada **(atual)**. Responda
"tudo como está", ou só as exceções (por exemplo "tudo como está, menos 2b").

**Resposta (06/12/2026):** "Questionário R5 ok": as perguntas 1 a 11 ficam como estão. As que surgirem
na R5.4 em diante vão no fecho.

**Resposta (07/12/2026):** "Tudo como está": as perguntas 12 a 22 ficam como estão. A R5 está aceita.

## A. Pareamento e aparelhos (R5.1)

**1. Código de pareamento.** O QR leva a chave do PC e um código.
- a. **(atual)** 6 dígitos, vale 24 h, troca a cada uso, 5 erros em 5 minutos bloqueiam (igual ao Python).
  A trava de verdade é o "Permitir" no PC.
- b. Código longo (só pelo QR), vale 15 minutos.

**2. Permissões de um aparelho novo.**
- a. **(atual)** Pedir, controlar a reprodução e receber músicas. Você tira o que quiser na tela Aparelhos.
- b. Só pedir e receber; controlar a reprodução você liga à mão.

**3. Aparelho já permitido que lê o QR de novo** (reinstalou o app, por exemplo, mas a chave é a mesma).
- a. **(atual)** Continua permitido, com as permissões que tinha.
- b. Volta a esperar o "Permitir".

**4. Aparelho revogado.**
- a. **(atual)** As conexões caem na hora; se ele voltar, toda chamada recebe "revogado no PC; pareie de novo"
  (o app mostra o motivo).
- b. O PC nem responde (parece fora do ar).

**5. Canal dos aparelhos.**
- a. **(atual)** Desligado até você ligar (Configurações ou `audiophile aparelhos ligar`), como o "acesso do
  celular" do Python.
- b. Ligado desde o começo.

## B. Operações (R5.2)

**6. Progresso do download no celular.**
- a. **(atual)** Vem quando o celular lê o pedido (a tela do pedido aberta lê a cada poucos segundos). Nada é
  gravado por segundo.
- b. Um evento por segundo empurrado para o celular (como o SSE do Python).

**7. Estatísticas e playlists que chegam do celular** quando não existe a pasta `do-celular` ao lado dos
prontos (a do Syncthing).
- a. **(atual)** Vão para `do-celular` dentro dos dados do app (fora da coleção e dos prontos).
- b. Criar `do-celular` ao lado dos prontos.

## C. Sincronização (R5.3)

**8. Remoção grande no celular** (o PC apagou muitos álbuns de uma vez).
- a. **(atual)** Acima de 200 arquivos, o celular espera você confirmar; abaixo disso, apaga sozinho.
- b. Sempre perguntar.
- c. Nunca perguntar.

**9. Versão anterior de um arquivo trocado** (versão melhor, metadados corrigidos).
- a. **(atual)** Fica em `.audiophile/versoes/<dia>` no celular por 30 dias, depois some.
- b. Apagar na hora (economiza espaço).

**10. Álbum que o conversor ainda está escrevendo.**
- a. **(atual)** Arquivo mexido há menos de 60 s adia o álbum para a próxima rodada.
- b. Esperar mais (5 min).

**11. Quando o pedido vira "No celular".**
- a. **(atual)** Quando **um** aparelho que recebe tem todos os arquivos.
- b. Só quando **todos** os aparelhos que recebem têm.

## D. O que vai para o aparelho (R5.4)

**12. Playlist escolhida para o aparelho.**
- a. **(atual)** Leva os álbuns inteiros das faixas dela (a regra "álbum só completo" da sincronização).
- b. Só as faixas da playlist (o álbum chega pela metade no celular).

**13. Ordem quando não cabe tudo no limite de espaço.**
- a. **(atual)** Primeiro o que você escolheu à mão (álbuns, artistas, playlists), depois as mais tocadas,
  depois o resto; dentro de cada grupo, do mais tocado para o menos.
- b. Do mais recente (convertido por último) para o mais antigo.

**14. Favoritas do celular.**
- a. **(atual)** Viram "amei" no PC (só soma: desmarcar no celular não tira o "amei" do PC).
- b. Ficam só como informação (não mexem no "amei" do PC).

**15. Artista na escolha.** É a pasta de primeiro nível dos prontos (o padrão de nomes da esteira põe
`Artista/Álbum`).
- a. **(atual)** Assim.
- b. Pelo artista das tags (acha o artista mesmo em coletâneas, mas é mais lento).

**16. Limpeza do que não toca** (desligada por padrão). Quando ligada com N meses: só o que veio por "tudo",
que chegou ao aparelho há mais de N meses e não tocou nele desde então (1 mês = 30 dias).
- a. **(atual)** Assim.
- b. Contar também o que tocou no PC (não tira o que você ouve no PC).

## E. A tela Aparelhos (R5.5)

**17. Atalho da tela Aparelhos.**
- a. **(atual)** `Ctrl D` (os números já são das outras telas; `Ctrl E` é a Esteira).
- b. Outro (diga qual).

**18. Aparelho novo pedindo para parear com outra tela aberta.**
- a. **(atual)** Um aviso ("X quer parear: abra Aparelhos (Ctrl D) para permitir").
- b. Abrir a tela Aparelhos sozinho.
- c. Nada (só aparece quando você abrir a tela).

**19. Aparelho revogado.**
- a. **(atual)** Fica recolhido na lista, com "Permitir de novo" e "Esquecer".
- b. Sai da lista ao revogar (para voltar, pareia de novo pelo QR).

**20. Controle remoto pelo celular.**
- a. **(atual)** Toca, pausa, pula e muda o volume sem aviso no PC.
- b. Mostrar um aviso curto no PC a cada comando ("Meu celular pausou").

## F. Aparelho de teste e API do celular (R5.6)

**21. Como o app chama o PC pelo `mobile-ffi`.**
- a. **(atual)** Cada operação vai como o JSON do fio (`{"op": "pedir", "consulta": "..."}`) e a resposta
  volta em JSON: o app reaproveita o código da API v1 do hub (Auxio) e uma operação nova não muda a API.
- b. Uma função tipada por operação (mais segura no Kotlin, mas a API cresce a cada operação).

**22. Teste no celular de verdade.**
- a. **(atual)** Fica para a R6, junto com o app: emulador, aparelho Android, troca Wi-Fi ↔ 4G no meio da
  sincronização e o app em segundo plano. Na R5 o E2E foi PC ↔ PC pela internet (direto, só relay e fila
  sem rede).
- b. Fazer já um teste no emulador com o `.so` (como a prova 5 da R0), antes de começar a R6.
