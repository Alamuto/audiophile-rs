# Prova 1 da R0: "tocando agora" em GPUI

**Pergunta:** o GPUI aguenta a experiência de luxo do design system v2 (molas, capa voando entre telas,
acento vindo da capa, 120 Hz ou mais) no Windows?

**Resposta: sim, com folga no desempenho.** Há duas lacunas do GPUI, cada uma com contorno definido, e
falta a aprovação visual do usuário.

## O que a prova faz

- Coleção com 12 álbuns (capas geradas, sem arte de terceiros), hover com mola `snappy` (a capa cresce
  4% e ganha sombra).
- Clique numa capa: ela **voa** da grade para o palco com a mola `flight` (0,55 s, amortecimento 0,86).
  No caminho mudam o raio (12 → 18) e a sombra em duas camadas (curta e nítida + longa e difusa). A grade
  recua, o fundo nasce das cores da capa e o painel de texto entra deslizando nos 18% finais.
- O **acento** (rótulo, barra de progresso, botão) muda para a cor da capa com a mola `gentle` e tem
  contraste garantido de 4,5:1 (WCAG AA) sobre o fundo.
- **Interrompível:** Esc ou clique no fundo no meio do voo faz a capa voltar sem tranco, preservando a
  velocidade (teste `interromper_preserva_velocidade`).
- **Movimento reduzido:** segue a configuração do Windows (`cx.reduce_motion()`); a tecla R alterna.
- Botão tocar/pausar com pressão em mola, barra de progresso andando, ← → trocam de álbum.
- Medidor no canto com quadros por segundo, p99 e quadros lentos durante o voo.

## Medidas (04/12/2026, monitor de 144 Hz, build release)

`gpui-nowplaying --demo`: 5 voos, um deles interrompido no meio.

| Medida | Resultado | Meta do design system |
|---|---|---|
| Quadros por segundo, média | **144,1** (o máximo do monitor) | ≥ 120 |
| Intervalo entre quadros, p50 / p95 / p99 | 6,94 / 7,26 / **7,50 ms** | p99 ≤ 8,3 ms |
| Pior quadro na sessão inteira | 10,5 ms | nenhum > 16,7 ms durante transição |
| Quadros durante os voos | 813; p99 **7,59 ms**; pior 9,51 ms | — |
| Quadros de voo acima de 8,3 ms / acima de 16,7 ms | **1** / **0** | 0 acima de 16,7 ms |

## Capturas

`capturas/voo-0.png` … `voo-1.png`: o voo congelado em 0, 25, 50, 75 e 100%
(`gpui-nowplaying --estado P`). `capturas/folha-de-contato.png` junta as cinco.

A primeira rodada mostrou três defeitos, corrigidos antes desta versão: a grade ainda aparecia demais no
meio do voo, o fundo ficava turvo e o título surgia por baixo da capa que ainda chegava. Agora a grade
recua numa curva suave até 55% do voo, o fundo ganha força até 70% e o texto só entra a partir de 82%.

## Lacunas do GPUI e contornos

| Lacuna | Contorno |
|---|---|
| Não há desfoque de elemento (*backdrop/filter blur*). Só a janela inteira pode ter fundo desfocado do sistema. | Fundo pré-desfocado: a capa reduzida a 64 px, desfocada na CPU uma vez por álbum (em cache) e ampliada pela GPU, que suaviza naturalmente. É a técnica dos players comerciais. Na R2 isso substitui o gradiente desta prova. |
| Não há transformação (escala, rotação) em elemento. | Escala por tamanho e posição, como no hover e no botão desta prova. Texto não escala: troca com crossfade, como manda o design system. |
| Fonte | A prova usa a Segoe UI Variable. A Inter embutida entra na R1, com os tokens gerados. |

O GPUI tem AccessKit (leitores de tela) e expõe o "movimento reduzido" do sistema, os dois requisitos de
acessibilidade do design system.

## Falta: aprovação do usuário

```
cargo run -p gpui-nowplaying --release
```

Clique numa capa, volte com Esc no meio do voo, passe o mouse na grade, aperte R e repita. A prova está
aprovada quando o movimento parecer de luxo para você.
