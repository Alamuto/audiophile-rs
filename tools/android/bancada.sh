#!/bin/bash
# A bancada do celular na JVM (docs/BANCADA-CELULAR.md), do lado de dentro do Docker. Quem chama é tools/dev/bancada-celular.py.
#   bash tools/android/bancada.sh nucleo                  # o núcleo e o PC inventado, para o Linux do Docker
#   bash tools/android/bancada.sh dados PERFIL FAIXAS     # um celular pareado com um PC, no volume da bancada
#   bash tools/android/bancada.sh dados-aparelho FAIXAS   # o mesmo, com os caminhos do Android, em saida/perfil-aparelho.tar
#   bash tools/android/bancada.sh compila                 # o app e a bancada; deixa o classpath em saida/classpath.txt
#   bash tools/android/bancada.sh nucleo-aparelho         # o núcleo em x86_64, para o emulador
#   bash tools/android/bancada.sh apk                     # o pacote app.audiophile.bancada, para o emulador
#   bash tools/android/bancada.sh prova                   # a prova de som que a pessoa instala, com os sons de saida/prova
#   bash tools/android/bancada.sh unidade                 # os testes de unidade do Kotlin
#   bash tools/android/bancada.sh fica                    # um contêiner sem rede, de pé, para os processos da rodada
set -euo pipefail
if [ "${NO_DOCKER:-}" != 1 ]; then
  R="$(cd "$(dirname "$0")/../.." && (pwd -W 2>/dev/null || pwd))"
  T="${AUDIOPHILE_TESTES:-$R/../testes}/tmp/bancada-celular"; mkdir -p "$T"
  T="$(cd "$T" && (pwd -W 2>/dev/null || pwd))"
  REDE=(); [ "$1" = fica ] && REDE=(--network none -d --name audiophile-bancada-celular --memory 11g)
  MSYS_NO_PATHCONV=1 exec docker run --rm ${REDE[@]+"${REDE[@]}"} --cpus="${CPUS:-16}" -e NO_DOCKER=1 -v "$R:/src" -v "$T:/saida" \
    -v audiophile-rustup:/root/.rustup -v audiophile-cargo:/root/.cargo -v audiophile-target:/target \
    -v auxio-gradle:/root/.gradle -v audiophile-android-home:/root/.android -v auxio-sdk:/opt/android-sdk \
    -v audiophile-robolectric:/root/.m2 -v audiophile-bancada-perfis:/perfis \
    audiophile-android bash /src/tools/android/bancada.sh "$@"
fi
export PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/target
P="${BANCADA_PERFIL_CARGO:-release-celular}"; D="$P"; [ "$P" = dev ] && D=debug
o="$1"; shift
case "$o" in
  nucleo) cd /src; cargo build -p mobile-ffi --profile "$P" --lib --example bancada ;;
  dados) "/target/$D/examples/bancada" dados "/perfis/$1" "$2" ;;
  dados-aparelho)
    (cd /src; cargo build -q -p mobile-ffi --profile release-celular --example bancada)
    M=/storage/emulated/0/Music/Bancada; mkdir -p "$M"
    BANCADA_MUSICA="$M" /target/release-celular/examples/bancada dados /perfis/aparelho "$1"
    rm -rf /perfis/aparelho/musica; ln -s "$M" /perfis/aparelho/musica
    tar chf /saida/perfil-aparelho.tar -C /perfis/aparelho files musica; ls -la /saida/perfil-aparelho.tar ;;
  compila) cd /src/android; ./gradlew --no-daemon --console=plain -q -Pbancada classpathDaBancada ;;
  nucleo-aparelho)
    cd /src; cargo ndk --platform 26 -t x86_64 -o /tmp/jni build -p mobile-ffi --profile release-celular --lib
    "$ANDROID_HOME"/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip --strip-all /tmp/jni/x86_64/libaudiophile_nucleo.so
    mkdir -p android/app/src/main/jniLibs/x86_64; cp /tmp/jni/x86_64/libaudiophile_nucleo.so android/app/src/main/jniLibs/x86_64/ ;;
  apk) cd /src/android; ./gradlew --no-daemon --console=plain -q -Pbancada assembleBancada; ls -la app/build/outputs/apk/bancada/*.apk ;;
  prova)
    cd /src; cargo ndk --platform 26 -t arm64-v8a -t x86_64 -o /tmp/jni build -p mobile-ffi --profile release-celular --lib
    for a in arm64-v8a x86_64; do
      "$ANDROID_HOME"/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip --strip-all /tmp/jni/$a/libaudiophile_nucleo.so
      mkdir -p android/app/src/main/jniLibs/$a; cp /tmp/jni/$a/libaudiophile_nucleo.so android/app/src/main/jniLibs/$a/
    done
    cd android; ./gradlew --no-daemon --console=plain -q -Pbancada -Psons=/saida/prova assembleProva
    cp app/build/outputs/apk/prova/*.apk /saida/prova-de-som.apk; ls -la /saida/prova-de-som.apk ;;
  unidade) cd /src/android; ./gradlew --no-daemon --console=plain -q testDebugUnitTest ;;
  fica) sleep infinity ;;
  *) echo "nucleo | dados PERFIL FAIXAS | dados-aparelho FAIXAS | compila | nucleo-aparelho | apk | fica"; exit 2 ;;
esac
