# Prova 2 da R0: áudio bit-perfect e sem intervalo

**Pergunta:** dá para tocar FLAC e Opus em Rust puro, emendar faixas sem intervalo e entregar ao driver
exatamente o que está no arquivo, em modo exclusivo do Windows?

**Resposta: sim**, com uma ressalva sobre o Opus que vira requisito da esteira na R4.

## Caminho

`symphonia` 0.6 (FLAC, Ogg) + `symphonia-opus` (Opus em Rust puro, sem libopus nem compilador C) →
fila sem intervalo → empacotador (sem volume, sem mixagem, sem reamostragem, sem *dither*; recusa em vez
de cortar bits) → `wasapi` em modo exclusivo, guiado por evento.

## Resultados (04/12/2026)

| Teste | Resultado |
|---|---|
| FLAC 16 bits/44,1 kHz: decodificado − original | **0** em todas as amostras |
| FLAC 24 bits/96 kHz: decodificado − original | **0** em todas as amostras |
| Empacotar e desempacotar nos contêineres aceitos (16, 24, 24 em 32, 32) | idêntico ao original |
| FLAC cortado em duas faixas no quadro 77 777 (fora da fronteira de 4096), tocado pela fila em blocos de 441, 480, 1024, 4096 e 9999 quadros | **idêntico ao sinal contínuo**, nenhum quadro a mais ou a menos |
| Opus: duração de cada faixa | **exata** (96 123 e 95 877 quadros): pre-skip e corte do fim respeitados |
| Opus: decodificador em Rust × ffmpeg | 112–120 dB de relação sinal/diferença, mesma contagem de amostras |
| Opus: a fila mexe na emenda? | não: diferença para a emenda decodificada pelo ffmpeg < −80 dBFS (só a diferença natural entre decodificadores em ponto flutuante) |
| Saída exclusiva real, saída digital S/PDIF desta máquina, 96 kHz/24 bits, duas faixas emendadas | aberta em contêiner de 32 bits com 24 válidos, período de 10 ms, **0 faltas**, 384 000 de 384 000 quadros, **impressão de cada byte entregue = impressão do arquivo** |

Formatos aceitos em modo exclusivo nesta máquina (`audio-bitperfect dispositivos`):
- Saída digital (High Definition Audio): 44,1/16, 44,1/24, 48/24, 96/24 e 192/24.
- Monitor M28U por HDMI (saída padrão): só 48/24. Com ele o motor real reabre no formato mais próximo e
  avisa que deixou de ser bit-perfect.

## Ressalva: emenda de Opus codificado faixa a faixa

Com um seno contínuo de −6 dBFS cortado em duas faixas Opus, a emenda erra até −30 dBFS por alguns
milissegundos, contra −45 dBFS no meio da faixa. Isso **nasce na codificação**: o codificador começa a
faixa 2 "a frio", no meio de um sinal contínuo. O libopus e o decodificador nativo do ffmpeg medem
exatamente o mesmo, e o player não acrescenta nada. Em álbuns contínuos (ao vivo, ópera, mixagens) pode
virar um estalo fraco.

**Requisito para a esteira (R4):** codificar cada faixa com o fim da faixa anterior como pre-roll
(80 ms ou mais), descartado pelo pre-skip do Ogg Opus. É o que o formato prevê para emenda perfeita. O
ffmpeg não permite isso, mas o codificador próprio da esteira vai permitir. A R4 repete este teste
exigindo que a emenda erre o mesmo que o meio da faixa.

## Limite honesto

"Bit-perfect até o driver" é provado aqui por impressão digital de cada byte entregue. O que o driver e
o DAC fazem depois está fora do software. Para conferir de ponta a ponta sem equipamento de medida:
toque um arquivo **DTS-WAV** pela saída digital até um receiver. Se o receiver mostrar "DTS", nenhum bit
foi alterado no caminho (qualquer mudança vira ruído branco).

## Como rodar

```
cargo test -p audio-bitperfect --release                        # testes (precisam do ffmpeg no PATH)
cargo run -p audio-bitperfect --release -- dispositivos         # saídas e formatos exclusivos aceitos
cargo run -p audio-bitperfect --release -- verificar a.flac b.flac
cargo run -p audio-bitperfect --release -- tocar [--saida N] 01.flac 02.flac 03.flac
```

`tocar` toma a saída só para si enquanto toca: outros apps ficam mudos nesse tempo.
