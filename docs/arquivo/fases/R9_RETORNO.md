# R9 — Retorno do uso real (11/12/2026)

Lista do usuário, com as capturas da biblioteca real (não vão para o repositório). Cada ponto tem um número fixo;
o estado fica ao lado. Ordem das etapas: primeiro o que estraga o uso (tocar, digitar), depois navegação, dados,
Soulseek, layout, conteúdo e, por último, a identidade visual (feita junto com o usuário).

| # | Ponto | Etapa | Estado |
| --- | --- | --- | --- |
| 1 | Pausar, esperar e voltar: a música pula o tempo pausado | A | ✅ a rampa da pausa recomeçava a cada bloco e jogava fora ~0,5 s; agora ~0,03 s (medido no WASAPI) |
| 2 | Depois de ~6 h parado: "A saída sumiu ou parou de responder: handle wait time out" | A | ✅ pausa > 5 min reabre a saída ao voltar; erro isolado de escrita não avisa, reabre |
| 3 | Letra: "voltar à linha atual" deixa a linha atrás do botão | A | ✅ o botão não deixa o clique atravessar para a linha de trás |
| 4 | Atalhos (espaço = tocar etc.) disparam enquanto se digita | B | ✅ com um campo em foco, só Ctrl+K/Ctrl+, e Esc (tira o foco) passam |
| 5 | Busca abre na última pesquisa (como navegador) e volta com o texto antigo | B | ✅ a aba Buscar sempre abre limpa, no começo; o texto vai para o histórico |
| 6 | Mini histórico das 3 últimas buscas, sem tapar o conteúdo, e botão "ver tudo" | B | ✅ 3 fichas no Explorar, "Ver todo o histórico", tirar uma e limpar |
| 7 | Clicar no artista (Tocando agora) não abre a página dele | C | ✅ o artista vinha ";Thundercat;" e o primeiro pedaço era vazio; busca sem caixa nem acento |
| 8 | Clicar no álbum dentro de uma playlist não abre o álbum | C | ✅ artista e álbum viram links nas linhas da playlist e da tabela de faixas |
| 9 | "Mais" (…) abre o menu longe do botão | C | ✅ menus de botão abrem junto do cursor (viram para cima se não cabem) |
| 10 | Menu do botão direito grande demais | C | ✅ 6–7 itens; o resto em "Mais opções ›"; "Ir para…" some na própria página |
| 11 | Duplicatas: playlist criada/importada repete faixas; playlists repetidas | D | ✅ cópias da mesma faixa (pastas de playlist) viram uma; importar não duplica playlist; juntar repetidas no motor |
| 12 | Atribuições falsas (Thundercat "aparece em" Test Speakers / Silk Sonic) | D | ✅ a capa da coletânea é a da maioria das faixas, não a da primeira |
| 13 | "Sobre" do artista em português com o app em inglês | D | ✅ resumo no idioma da interface, depois en/pt; cache relido ao trocar de idioma |
| 14 | Álbuns quebrados na tabela de álbuns | D | ✅ mesma causa do 11 (cópias soltas puxando faixas para o álbum) |
| 15 | Verificador de FLAC (lossless de verdade) no que chega do Soulseek | E | ✅ cada download sem perda é analisado ao terminar: selo (sem perda real / suspeito / FLAC falso) e aviso |
| 16 | Botão para verificar as músicas já baixadas | E | ✅ Configurações › Coleção › Qualidade: "Conferir" analisa a coleção em segundo plano e lista os que não passam |
| 17 | Ordenar por qualidade na busca do Soulseek | E | ✅ ficha "Melhor qualidade primeiro" (hi-res > sem perda > kbps) |
| 18 | Pedidos pela esteira: buscar O ÁLBUM, não faixa a faixa; UX melhor; download mais esperto | E | ✅ "Completar o álbum" vira UM pedido que busca o álbum e baixa só as faixas que faltam; título claro na Esteira; escolha automática só se a pasta tem todas |
| 19 | Playlists repetidas na tela (lateral + coluna do meio) | F | ✅ na tela Playlists a lateral não repete a lista; "Juntar N repetidas" no menu + |
| 20 | Tela cheia em 4K: coisas demais, não adapta ao DPI | F | ✅ "Tamanho da interface" (Automático cresce em tela larga: 2560 px → 115%); troca ao vivo |
| 21 | Player e capas desalinhados, não acompanham a janela; duração com largura fixa | F | ✅ laterais da barra com a mesma largura (centro no meio) e crescendo com a janela; tempos largos para > 1 h |
| 22 | Painéis redimensionáveis (Sua biblioteca etc.) | F | ✅ a lateral se arrasta por uma alça própria no vão (200–520 px, lembrada; duplo clique volta ao padrão). 12/12: a 1ª versão cobria a barra de rolagem da lateral; agora o trilho fica dentro dela e o arrasto vale na janela inteira (testado na tela) |
| 23 | Configurações "busy" demais | F | ✅ linhas mais calmas: ícone sem caixa e explicação numa linha (inteira ao passar o mouse) |
| 24 | Álbum vazio por dentro: breve história do álbum, se houver fonte | G | ✅ "Sobre o álbum": MusicBrainz → Wikidata → resumo da Wikipédia no idioma do app (senão inglês/português), guardado em historias/; sem fonte, nada aparece |
| 25 | Identidade visual (ícone/marca): várias ideias para o usuário escolher | H | ✅ escolhido o 7, Monograma âmbar (12/12): .exe (`recursos/audiophile.ico`, 16–256 px, gerado por `tools/dev/icone_app.py`), barra de título e ícone adaptativo do celular |
