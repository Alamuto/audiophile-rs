# App Android (Kotlin + Compose sobre o núcleo Rust)

O app do celular: Compose sobre o núcleo Rust (`crates/mobile-ffi`, por UniFFI), com a experiência de um app de
streaming (Início, Buscar e Sua biblioteca, mini-player, telas de álbum e artista tingidas pela capa). A coleção
inteira do PC aparece no celular e toca pela rede, em casa e fora; as 200 mais ouvidas, as "Amei" e o que a pessoa
escolher ficam baixadas e tocam sem o PC. Os pedidos de música nova ficam no PC. Sem anúncios. O desenho está em
[`docs/R11.md`](../docs/R11.md) (streaming) e [`docs/arquivo/fases/R6.md`](../docs/arquivo/fases/R6.md) (o app). A
prova 5 (R0), que veio antes, está registrada abaixo.

Os tokens (`tema/Tokens.kt`), os ícones (`tema/Icones.kt`, Lucide, os mesmos do desktop) e as fontes
(Figtree) são gerados de `design/tokens.toml` e dos recursos do desktop:

```
python tools/android/gerar.py              # regenera
python tools/android/gerar.py --conferir   # falha se os .kt gerados estiverem velhos
```

## Como compilar

Tudo roda em Docker, sem JDK nem NDK no Windows. A imagem `audiophile-android` é a `auxio-build` do
app3 (`app3/tools/auxio-docker`) mais o compilador C do Linux. Os volumes reaproveitam o SDK, o NDK e
o cache do Gradle do Auxio Plus.

```
docker build -t audiophile-android tools/android     # uma vez
bash tools/android/docker.sh apk                     # núcleo (arm64 + x86_64) + Kotlin gerado + APK
bash tools/android/docker.sh app                     # só o app, sem recompilar o núcleo
bash tools/android/docker.sh testes                  # testes de unidade do Kotlin (depois de um dos de cima)
bash tools/android/docker.sh release                 # o que se publica: só arm64, com a chave de lançamento
bash tools/android/docker.sh release-emulador        # o mesmo release com a x86_64 a mais, para o emulador
```

O APK de prova sai em `android/app/build/outputs/apk/debug/` e o de lançamento em `.../apk/release/`. Sem a chave
de lançamento o release falha (para só medir, `-Pmedida` no Gradle aceita a de depuração). O emulador `r11_teste` é
x86_64 e não abre o APK publicado: teste o lançamento com o `release-emulador`, que tem o mesmo código e a mesma
assinatura, sai em `android/app/build/emulador/Audiophile-so-emulador.apk` e nunca vai para `dist/`. O `.so` do núcleo e o Kotlin gerado pelo UniFFI
não vão para o git; o script os recria.

## Prova 5 (04/12/2026, emulador `auxio_test`, Android 15, x86_64)

A folha de contato fica em `android/capturas/`, fora do git.

| O que | Resultado |
|---|---|
| Compilar o núcleo para Android (arm64-v8a e x86_64), iroh incluído | ✅ de primeira, NDK 28 na imagem do Auxio |
| Tamanho do núcleo sem símbolos | 10,9 MB (arm64), 12,4 MB (x86_64), com iroh, rustls e tokio |
| Tipos do núcleo no Kotlin (17 estados com nome e tom do `core-model`) | ✅ |
| Comando checado contra as permissões do aparelho, erro tipado (`ErroNucleo.SemPermissao`) | ✅ |
| Notícias do núcleo chegando ao Kotlin a partir de uma thread do Rust (callback) | ✅ |
| Função assíncrona do Rust vista como `suspend fun` no Kotlin (`abrirReceptor`) | ✅ |
| Custo de uma chamada vazia Kotlin → Rust → Kotlin | 1,2 a 2,3 µs no emulador |
| Trazer os 17 estados (lista de registros) | 57 a 183 µs no emulador |
| **Prova 4 do lado do celular:** PC → celular só pela chave pública | conectou em 1,1 s pelo relay e migrou para o caminho direto |
| 300 MB PC → celular | 35 s, 8,5 MB/s, BLAKE3 igual nos dois lados |

**Leitura dos números.** O emulador passa a rede por uma pilha de usuário que limita a vazão (os mesmos
~9 MB/s com 200 e 300 MB). Num celular de verdade, no mesmo Wi-Fi, a vazão é a do Wi-Fi. O custo de
chamada vem do JNA, que o UniFFI usa no Kotlin. 2 µs cabem milhares de vezes num quadro de 8 ms, mas
pedem uma regra para a R6: **o núcleo manda lotes e mudanças, nunca uma chamada por item de lista.**

**Decisões de construção:**
- runtime tokio próprio no núcleo, com duas threads; o Kotlin espera por corrotina;
- os metadados do UniFFI moram nos símbolos: o Kotlin é gerado antes, e só as cópias que vão no
  APK perdem os símbolos;
- Compose BOM 2026.09.00: as versões de novembro e dezembro exigem a API 37.1, que o SDK compartilhado
  com o Auxio ainda não tem;
- a chave de depuração fica no volume `audiophile-android-home`, para reinstalar sem desinstalar.
