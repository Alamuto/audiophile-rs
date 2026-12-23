# Questionário da R8 — migração

Cada pergunta tem a opção recomendada marcada com ★. Responder "aceito" vale as ★.

**Aceite (09/12/2026):** o usuário aceitou a R8 ("registre o aceite do r8"). As respostas do questionário valem as ★ (3a, 4a, 5a, 6a, 7a, 8a instância única na R9, 9a, 11a, 12a, 13a com a instalação na R9; 2b e 10b ficam para o assistente na R9). Os passos que mexem no PC real ou publicam algo (1a aplicar a migração no perfil real e 9a criar o repositório público `audiophile-releases`) ainda pedem um "sim" explícito antes de rodar, e o 1a só com o app novo fechado.

## A. O que muda no seu PC de verdade

1. **Aplicar a migração no seu perfil real** (`audiophile migrar aplicar`, com o app novo fechado). A simulação
   no real (09/12) dá 44 importados, 5 juntados, 198 já tinha, 74 absorvidos, 140 descartados (cada um com o
   motivo), 0 falhas. Numa cópia do seu perfil: aplicar, simular de novo (nada mais a trazer: o uso não soma
   duas vezes) e desfazer devolveram as 30 tabelas do banco idênticas.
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

## E. Idiomas (R8.10)

11. **Árabe, persa e hebraico no PC.** Na captura, o texto desses três sai com as letras e as palavras em ordem
    invertida: o GPUI desenha tudo da esquerda para a direita (as letras árabes se ligam, mas a frase fica de trás
    para a frente). Por isso o PC **esconde** os três do seletor e, se o Windows estiver num deles, usa inglês.
    No celular os três aparecem e o texto sai certo (o Android cuida da ordem); a tela só espelha quando o
    próprio aparelho está nesse idioma.
    - a) ★ Deixar assim no PC até alguém pedir.
    - b) Fazer agora: reordenar cada frase para a ordem visual (crate `unicode-bidi`) e, no árabe e no persa,
      trocar as letras pelas formas de apresentação já ligadas (como fazem os "reshapers"); a casca continua sem
      espelhar. Precisa baixar duas crates.
12. **Os 23 idiomas novos** foram traduzidos por máquina e aparecem como "· a revisar" no seletor.
    - a) ★ Ficam assim; quem revisar um idioma tira a marca (lista `REVISADOS` no `tools/i18n/extrair.py` e
      `i18n::a_revisar`).
    - b) Mostrar só português e inglês até haver revisão.
13. **Aviso:** o "Iniciar com o Windows" que você ligou no app novo aponta para a pasta de compilação
    (`target\release\build\ui-desktop\…\out\audiophile_desktop.exe`). Essa pasta muda quando o código muda; numa
    compilação ela já estava em uso e eu renomeei o exe antigo para `.velho` (o app aberto continuou aberto). O
    "Instalar neste PC" (item 10) passa a entrada para o lugar fixo.
    - a) ★ Resolver junto com a instalação na R9.
    - b) Eu desligo a entrada agora (precisa do seu sim: mexe no seu Windows).
