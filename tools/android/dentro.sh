#!/bin/bash
# Roda dentro da imagem auxio-build (ver docker.sh). Compila o núcleo para Android e gera o Kotlin.
set -euo pipefail
export PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/target
NDK=$ANDROID_HOME/ndk/28.2.13676358
if ! command -v rustup >/dev/null; then
  curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
fi
gradle() { (cd /src/android && ./gradlew --no-daemon --console=plain "$@"); }
if [ "${1:-}" = "app" ]; then gradle assembleDebug; exit; fi
# os testes de unidade do Kotlin (JVM, sem emulador); precisam do Kotlin gerado por um build anterior
if [ "${1:-}" = "testes" ]; then gradle testDebugUnitTest; exit; fi
cd /src
rustup target add aarch64-linux-android x86_64-linux-android >/dev/null
command -v cargo-ndk >/dev/null || cargo install cargo-ndk --locked --version 4.1.2
SAIDA=/src/android/app/src/main
cargo ndk --platform 26 -t arm64-v8a -t x86_64 -o "$SAIDA/jniLibs" build -p mobile-ffi --profile release-celular --lib
cargo run -q -p mobile-ffi --features bindgen --bin uniffi-bindgen -- generate \
  --library "/target/x86_64-linux-android/release-celular/libaudiophile_nucleo.so" \
  --language kotlin --no-format --out-dir "$SAIDA/java"
rm -f "$SAIDA"/jniLibs/*/libiroh*.so  # iroh também se declara cdylib; só o núcleo vai no app
# os metadados do UniFFI moram nos símbolos: gera o Kotlin antes e só então tira os símbolos das cópias
"$NDK"/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip --strip-all "$SAIDA"/jniLibs/*/libaudiophile_nucleo.so
ls -la "$SAIDA/jniLibs"/*/
if [ "${1:-}" = "apk" ]; then gradle assembleDebug; fi
# o APK de lançamento: só arm64, assinado com a chave de lançamento (sem ela, falha). Recompila o núcleo antes:
# até a 1.0.6 o "release" só remontava o Kotlin e levava o núcleo do último build
if [ "${1:-}" = "release" ]; then gradle assembleRelease; fi
# o mesmo release, com a x86_64 a mais, para o emulador. Sai da pasta do release, para nunca ir a dist/ por engano
if [ "${1:-}" = "release-emulador" ]; then
  gradle assembleRelease -Pemulador
  FORA=/src/android/app/build/emulador
  mkdir -p "$FORA"
  mv /src/android/app/build/outputs/apk/release/app-release.apk "$FORA/Audiophile-so-emulador.apk"
  ls -la "$FORA"
fi
