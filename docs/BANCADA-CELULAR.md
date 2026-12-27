# A bancada do celular

O par de [BANCADA.md](BANCADA.md) para o app Android: abre cada tela, toca em cada peça, sorteia sequências, gira, mata,
corta a rede, troca o decodificador por um que mente, e julga tudo por três lados: **o olho** (nomes, tamanhos, cortes),
**o app** (quedas, travadas, invariantes) e **o registro** ([REGISTRO.md](REGISTRO.md), com o mesmo juiz do PC,
`tools/dev/juiz.py`). Pesquisa e desenho: `testes\relatorios\bancada-celular-plano.md`.

```powershell
python -X utf8 tools/dev/bancada-celular.py rapido        # antes de enviar o que toca no celular (já no antes-de-enviar.ps1)
python -X utf8 tools/dev/bancada-celular.py completo      # 10 cenários, ~2.900 casos: ~45 min, antes de versões x.y
python -X utf8 tools/dev/bancada-celular.py varrer --cenario pequeno-letra-grande --filtro ver:player
python -X utf8 tools/dev/bancada-celular.py encolher "aleatorio:7:60" --cenario comum   # os passos que bastam
python -X utf8 tools/dev/bancada-celular.py referencia mostrar|gravar --so EXPR

python -X utf8 tools/dev/bancada-emulador.py sistema      # girar, matar, permissão, notificação, fone, chamada, disco: ~3 min
python -X utf8 tools/dev/bancada-emulador.py rede         # um PC de verdade do outro lado de uma rede ruim: ~6 min
python -X utf8 tools/dev/bancada-emulador.py som          # tons conhecidos, medidor e decodificadores que mentem: ~4 min
python -X utf8 tools/dev/bancada-emulador.py casos --max 100   # os mesmos casos da JVM no Android de verdade
python -X utf8 tools/dev/bancada-emulador.py horas --ciclos 60 # uso longo: memória, quadros, descritores
```

`--avd` escolhe o Android: `bancada_37` (17, padrão), `r11_teste` (15) e `bancada_26` (8).

## As duas camadas

| | A: na JVM | B: no emulador |
|---|---|---|
| O que é | o app inteiro no Robolectric (SDK 36), com o núcleo Rust de verdade, num contêiner sem rede | o pacote `app.audiophile.bancada`, separado do app da pessoa, dirigido por `adb` |
| Pega | tela, toque, fila, letra grande, idioma, tamanho, sequências sorteadas, 20 mil faixas | o que só o Android faz: girar, matar, permissão, foco de áudio, decodificador, rede, disco |
| Velocidade | 300 casos em 3 min; 2.900 em 45 min | ~10 s por caso |

Os casos são os mesmos (`android/app/src/bancada`): `ver:LUGAR` abre e olha, `tocar:LUGAR:K:N` toca nas peças da fatia K
de N, `fluxo:NOME` é um roteiro com o fim conferido, `aleatorio:SEMENTE:PASSOS` sorteia. Um lugar ou roteiro novo entra em
`Lugares.kt` / `Fluxos.kt` e vale para as duas.

## O que cada peça faz

- `Olho.kt` lê a árvore de semântica: peça sem nome para o leitor de tela, alvo menor que 40 dp, texto cortado sem
  reticências, texto fora da tela, um em cima do outro, tela vazia. Na JVM mede também o contraste do que está desenhado
  (4,5; 3 nas letras grandes), nos três temas. As cores secundárias seguem os mínimos do PC, em `tools/android/gerar.py`.
- `Motor.kt` toca, arrasta, escreve e volta; depois de cada caso cobra que voltar leve ao Início, que a fila e o que a
  tela diz tocar concordem, e que a coleção não tenha sumido.
- `Cabo.kt` fica entre o app e o PC: corta, atrasa, treme e perde pacotes, com semente. O PC é o motor do programa
  (`crates/mobile-ffi/examples/bancada.rs`), preso a 127.0.0.1.
- `Som.kt` entra por `ganchosDoSom` (no app, sempre `null`): um medidor na saída (altura, pico, ritmo de cada canal) e um
  decodificador que diz uma coisa e faz outra, como o do Galaxy que motivou a 2.6.2.
- Tarefa que a pessoa começou e nunca acaba: no fim do processo a JVM dá 10 s às que ainda andam; a que sobrar reprova.
- `sistema` e `rede` julgam também o registro da rodada inteira (`julgar_rodada`): ação sem fim, falha que a tela não mostrou,
  erro que ninguém conhece. A tela parada por um instante depende do peso da máquina e sai só como medida.
- `tools/dev/referencia/celular.json` guarda os avisos já conhecidos de cada condição; um erro novo reprova.

## A prova de som no celular da pessoa

`bash tools/android/bancada.sh prova` monta `prova-de-som.apk` (pacote `app.audiophile.prova`), com os tons de
`testes\tmp\bancada-celular\prova\sons` dentro. A pessoa instala, toca em "Começar", ouve ~1 min e meio e copia o resultado: o
que o decodificador daquele aparelho entregou ao Android em cada formato. Não tem permissão de internet, de músicas nem de
arquivos, e não mexe no Audiophile instalado. Quem instala é sempre a pessoa.

## Fora dos pacotes

Os tipos de build `bancada` e `prova` só existem com `-Pbancada`. `tools/dev/sem-bancada-no-pacote.py` prova pelo código e, com `--apk`,
no arquivo pronto; o `antes-de-enviar.ps1` e o CI rodam.

## Bom saber

- `horas` só vale com 60 ciclos ou mais: a memória nativa sobe nos primeiros 40 (caches do Android) e depois para.
- O Android 8.0 não lê FLAC: `tocar/FlacNoAndroid8.kt` decodifica ali, com teste bit a bit. O Kotlin do UniFFI também usa
  uma chamada que só existe do Android 9 em diante; `tools/android/kotlin-do-nucleo.sh` a troca ao gerar.
- Formato que o aparelho não lê (prova `sem_leitor`): o app diz, pula, e para depois de uma volta sem nada tocável.
- Na JVM o relógio é de mentira e não há decodificador: `som.parou_para_carregar` ali é esperado e está na referência.

## A prova da bancada

Em 27/12/2026, 25 defeitos plantados numa cópia à parte: os 5 que já aconteceram de verdade (chave repetida, posição velha,
decodificador que mente, laço de reconexão, endereço direto ignorado) foram todos achados, e 19 dos 20 inventados. Na primeira
passada escaparam 12. Nove viraram conferências que valem para o app inteiro, e não só para aquele defeito. Em dois a prova
escolhida era a errada (o endereço direto é de `sync --test canal`; o pulo, de `fluxo:pular_na_musica`). O que falta, um botão
desenhado com 32 dp, não chega à pessoa: o Compose estica a área de toque para 48 dp.

## Limites, ditos às claras

- O emulador não tem o decodificador de cada fabricante, nem Bluetooth, nem antena: o som num celular de verdade e o 4G
  continuam precisando de um celular de verdade. O que se prova é que o app aguenta um decodificador que mente.
- O relay (longe de casa) não passa por aqui: é coberto por `crates/sync/tests/relay.rs` e `tools/rede/`.
- "Formato que muda no meio da faixa" ainda não está entre as mentiras do decodificador.
- A JVM mede texto igual ao aparelho a menos de 1 px, fora hebraico e emoji (até 2%): `bancada-emulador.py larguras`.
- Tela deitada, dobrável e tablet são cobradas só no "sem defeito": nada cortado, tudo alcançável.
