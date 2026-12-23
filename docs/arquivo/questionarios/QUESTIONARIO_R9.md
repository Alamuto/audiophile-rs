# Questionário da R9 (Aceite)

Cada pergunta tem a opção recomendada marcada com ★. Responder "aceito" vale as ★.

**Respostas (11/12/2026):** "Aceito essas 5 coisas" = as ★. Feito: 1a repositório `Alamuto/audiophile-releases`
criado (público, só um README; o app já procura nele); 2a fica com você no vídeo; 3a botão em Configurações ›
Sistema (a parte do celular, "Mandar diagnóstico ao PC", vai para o começo da R10: precisa de uma operação nova no
canal e de um build do celular, que não deu para conferir aqui); 4a feito; 5a feito já (a aura respira 12 s e
para).

## A. O que ainda pede o seu "sim"

1. **Onde publicar as versões** (questionário R8, item 9, aceito com a ★, mas criar um repositório público
   precisa de um "sim" explícito). Sem isso o app não procura atualizações.
   - a) ★ Sim: eu crio `audiophile-releases` (público, só os pacotes e o SHA-256, sem código) e ponho o
     endereço no app.
   - b) Ainda não; fica vazio.
2. **Migração, troca e instalação no seu PC**: o roteiro do vídeo (`docs/ACEITE.md`, passos 1 a 4) faz as três
   pelo próprio app, por você.
   - a) ★ Você faz no vídeo, pelo app (nada é aplicado por mim).
   - b) Eu aplico a migração antes (com o app fechado e o ponto de volta guardado).

## B. Achados da R9

3. **Pacote de diagnóstico** só existe pela linha de comando (`audiophile diagnostico`); o Audiophile antigo
   tinha o botão. Agora ele também tira os e-mails (antes ia o contato do MusicBrainz).
   - a) ★ Pôr o botão "Exportar diagnóstico" em Configurações › Sistema (e no celular, "Mandar diagnóstico ao
     PC").
   - b) Deixar só na linha de comando.
4. **Abrir com, vários arquivos de uma vez** (instância única, R9): selecionar 3 faixas no Explorer e abrir
   faz tocar a última (cada uma substitui a fila).
   - a) ★ Tocar a primeira e pôr as outras logo depois na fila.
   - b) Deixar assim.
5. **CPU**: parado fica em 1,1–1,4% de um núcleo (meta < 0,5%) e com o visualizador em 3–5% (meta < 2%); a
   tela de boas-vindas, enquanto aberta, gasta 5–9%. O resto é o GPUI apresentando a janela a cada quadro.
   - a) ★ Parar a animação das boas-vindas quando ela termina (barato, faço já na R10) e aceitar o resto como
     está até uma versão nova do GPUI.
   - b) Investigar agora a fundo o laço do GPUI (pode levar dias, sem garantia).
