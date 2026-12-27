#!/bin/bash
# O Kotlin que liga o app ao núcleo (UniFFI), a partir de uma biblioteca com símbolos.
#   bash tools/android/kotlin-do-nucleo.sh CAMINHO/libaudiophile_nucleo.so
set -euo pipefail
cd "$(dirname "$0")/../.."
PARA=android/app/src/main/java
cargo run -q -p mobile-ffi --features bindgen --bin uniffi-bindgen -- generate --library "$1" --language kotlin --no-format --out-dir "$PARA"
# o UniFFI chama Reference.reachabilityFence, que só existe a partir do Android 9: no 8 o app fechava ao abrir
G="$PARA/uniffi/audiophile_nucleo/audiophile_nucleo.kt"
sed -i 's/java\.lang\.ref\.Reference\.reachabilityFence(/app.audiophile.manterVivo(/' "$G"
grep -q 'app.audiophile.manterVivo(' "$G" || { echo "o UniFFI mudou: confira se o código dele ainda abre no Android 8"; exit 1; }
