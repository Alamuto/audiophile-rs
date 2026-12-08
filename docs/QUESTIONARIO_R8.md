# Questionário da R8 — migração

Cada pergunta tem a opção recomendada marcada com ★. Responder "aceito" vale as ★.

## A. O que muda no seu PC de verdade

1. **Aplicar a migração no seu perfil real** (`audiophile migrar aplicar`, com o app novo fechado). A simulação
   no real dá 42 importados, 5 juntados, 0 falhas; numa cópia, aplicar e desfazer voltaram byte a byte.
   - a) ★ Eu aplico no fecho da R8 (R8.11), com o ponto de volta guardado.
   - b) Você aplica quando quiser, pelo assistente do PC.
2. **A troca** (`migrar trocar confirmar`): o Nicotine+ para de entrar sozinho, o app novo inicia com o Windows no
   lugar do Audiophile antigo e entra no "Abrir com". Tudo volta com `desfazer`.
   - a) Eu faço junto com a 1.
   - b) ★ Você faz pelo assistente quando for largar os apps antigos (R9), para não brigarem pela conta.

## B. Regras da migração

3. **Configurações do Dopamine que você mudou lá** (ex.: tema escuro fixo, "seguir a cor da capa" desligado,
   amei escondido) entram onde o app novo ainda está no padrão.
   - a) ★ Assim mesmo (o que você escolheu antes vale; o que já escolheu no novo fica).
   - b) Não trazer aparência; só biblioteca, áudio e serviços.
4. **Os 24 pedidos antigos do hub** entram no histórico de pedidos do app novo (os 15 de lá continuam).
   - a) ★ Trazer (com a linha do tempo).
   - b) Não trazer.
5. **Pastas do Nicotine+** (incompletos, recebidos) substituem as padrão do app novo quando ele ainda está no
   padrão.
   - a) ★ Sim.
   - b) Ficar com as do app novo.
6. **Last.fm**: a sessão do Dopamine é da chave dele e não serve; o nome de usuário vem, mas é preciso entrar de
   novo em Configurações › Serviços.
   - a) ★ Ok, entro de novo.

## C. Celular

7. **Backup do Auxio Plus**: as estatísticas entram uma vez só (um segundo backup não soma de novo, mesmo mais
   novo).
   - a) ★ Uma vez só (evita contar em dobro).
   - b) Somar só a diferença em relação à importação anterior.
8. **Abrir com no PC**: com o app aberto, abrir outro arquivo abre uma segunda janela (não há instância única).
   - a) ★ Fazer instância única na R9 (o arquivo vai para a janela aberta).
   - b) Deixar assim.

## D. Instalação e atualizações

9. **Onde publicar as versões**: o repositório `audiophile-rs` é privado, então o app não consegue ler os
   lançamentos dele sem senha. O endereço das atualizações fica vazio (nada é procurado) até isto ser decidido.
   - a) ★ Um repositório público só de lançamentos (`audiophile-releases`, sem código), com o zip e o SHA-256
     de cada versão; o app já vem com o endereço dele. Eu crio na R8.11 se você disser sim.
   - b) Tornar o `audiophile-rs` público.
   - c) Deixar vazio; você coloca um endereço quando quiser.
10. **Instalar no seu PC de verdade** (`%LOCALAPPDATA%\Programs\Audiophile`, Menu Iniciar e "Aplicativos
    instalados"): mexe no seu Windows.
    - a) Eu instalo na R8.11.
    - b) ★ Você instala pelo botão "Instalar neste PC" (Configurações › Sistema) quando fizer a troca na R9.
