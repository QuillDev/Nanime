#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
: "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK directory}"
abi=${1:-arm64-v8a}
case "$abi" in
    arm64-v8a) target=aarch64-linux-android ;;
    x86_64) target=x86_64-linux-android ;;
    *) echo 'Usage: build.sh [arm64-v8a|x86_64]' >&2; exit 2 ;;
esac
case $(uname -s) in
    Linux) host=linux-x86_64 ;;
    Darwin) host=darwin-x86_64 ;;
    *) echo 'Use Linux or macOS' >&2; exit 2 ;;
esac
bin=$ANDROID_HOME/ndk/29.0.14206865/toolchains/llvm/prebuilt/$host/bin
clang=$bin/${target}29-clang
key=${target//-/_}
upper=$(echo "$key" | tr '[:lower:]' '[:upper:]')
export "CC_$key=$clang" "AR_$key=$bin/llvm-ar" "CARGO_TARGET_${upper}_LINKER=$clang"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$PWD/build/target}
cargo build --locked --lib --target "$target" -j 3
# Use the Kotlin host sources from the same locked checkout as the Rust renderer.
rune=$(cargo metadata --locked --format-version 1 --filter-platform "$target" | python3 -c '
import json, pathlib, sys
print(next(pathlib.Path(p["manifest_path"]).parents[2] for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"))')
lib=$CARGO_TARGET_DIR/$target/debug/libnanime_rune.so
python3 "$rune/scripts/check_android_so.py" --so "$lib" --clang "$clang" \
    --nm "$bin/llvm-nm" --readelf "$bin/llvm-readelf" --require-symbol JNI_OnLoad \
    --require-symbol Java_dev_nanime_rune_preview_PreviewActivity_bind
(cd .. && ./sample.sh)
mkdir -p "build/native/$abi" build/sample
cp ../assets/sample.mp4 build/sample/
cp "$lib" "build/native/$abi/"
../../android/gradlew --no-daemon -Pabi="$abi" -PruneSources="$rune/crates/rune/android/src/main/java" assembleDebug
