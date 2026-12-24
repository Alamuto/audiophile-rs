# Lista de afazeres

O que vem a seguir, na ordem, sem datas. O que já saiu está em [SHIP.md](SHIP.md); os itens de 14 a 19/12, com as
decisões de cada um, em [arquivo/AFAZERES-1.x.md](arquivo/AFAZERES-1.x.md). A versão publicada é a **2.5.1**.

## Plano depois da 2.5.1

1. **As reformas grandes que faltam**, uma por vez: falta a regra única (a das travas saiu na 2.5.1; a divisão da interface está no `main`, [INTERFACE.md](INTERFACE.md)). Publicar só com o sim do usuário.
2. **Letra palavra por palavra**: feita no `main` (24/12/2026), falta publicar. O app acha o tempo de cada palavra no
   LRCLIB (ao tocar, no menu da faixa, em "Procurar letras" e em segundo plano) e o guarda à parte da letra, que não é
   trocada; no celular também. Numa amostra de 30 músicas, 16 têm. Perguntas em
   `testes\relatorios\perguntas\letra-palavra.md`.
3. **Provar no aparelho e na rede de verdade** (lista abaixo).
4. **Planejar as outras plataformas** (Linux, macOS, iOS), depois da passada de dívida técnica.
5. **Resto da R10** (paridade com o SoulSync, sem vídeo): [R10.md](R10.md). O Bemo foi cortado do projeto em 23/12/2026.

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
