#!/bin/bash
# Uso (Git Bash, na pasta audiophile-rs):  bash tools/android/docker.sh [apk | app | testes | release | release-emulador]
# Compila o núcleo para Android (arm64 e x86_64) na imagem auxio-build, gera o Kotlin (UniFFI) e,
# com "apk", monta o app de prova; "app" só remonta o app (Kotlin), sem recompilar o núcleo; "testes" roda os de
# unidade do Kotlin. "release" é o que se publica (só arm64); "release-emulador" é o mesmo com a x86_64, em
# android/app/build/emulador/, só para testar no r11_teste (nunca em dist/). Rust, alvo e cache do Gradle ficam em volumes do Docker.
# Imagem: docker build -t audiophile-android tools/android  (depende da auxio-build do app3).
R="$(cd "$(dirname "$0")/../.." && pwd -W 2>/dev/null || pwd)"
# L2: a chave de lançamento (fora do repositório), só leitura; sem a pasta, o release falha
A="${AUDIOPHILE_ASSINATURA:-$HOME/.audiophile-assinatura}"
ASS=(); [ -d "$A" ] && ASS=(-v "$(cd "$A" && pwd -W 2>/dev/null || pwd):/assinatura:ro")
MSYS_NO_PATHCONV=1 docker run --rm --cpus=24 -v "$R:/src" "${ASS[@]}" \
  -v audiophile-rustup:/root/.rustup -v audiophile-cargo:/root/.cargo -v audiophile-target:/target \
  -v auxio-gradle:/root/.gradle -v audiophile-android-home:/root/.android -v auxio-sdk:/opt/android-sdk \
  audiophile-android bash /src/tools/android/dentro.sh "$@"
