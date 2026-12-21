#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
ANDROID_DIR="$PWD"
CLIENTS_DIR="$(cd ../clients && pwd)"

mode="debug"
native_only=0
check_only=0
bundle_sample=1
abis=()

while [[ $# -gt 0 ]]; do
    case "$1" in
        --release)
            mode="release"
            bundle_sample=0
            shift
            ;;
        --debug)
            mode="debug"
            shift
            ;;
        --native-only)
            native_only=1
            shift
            ;;
        --check-only)
            check_only=1
            shift
            ;;
        --no-sample)
            bundle_sample=0
            shift
            ;;
        --abi)
            IFS=',' read -r -a split <<< "${2:?Missing ABI after --abi}"
            abis+=("${split[@]}")
            shift 2
            ;;
        -h|--help)
            cat <<'EOF'
Usage: ./build.sh [--debug|--release] [--abi arm64-v8a|armeabi-v7a|x86_64] [--native-only] [--check-only] [--no-sample]

Builds the native Rune Rust library for Android and (unless --native-only or
--check-only is set) assembles the Android APK with Gradle.
EOF
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

if [[ ${#abis[@]} -eq 0 ]]; then
    if [[ "$mode" == "release" || $check_only -eq 1 ]]; then
        abis=(arm64-v8a armeabi-v7a)
    else
        abis=(arm64-v8a)
    fi
fi

SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
if [[ -z "$SDK" || ! -d "$SDK" ]]; then
    echo "Set ANDROID_HOME (or ANDROID_SDK_ROOT) to the Android SDK directory" >&2
    exit 1
fi

NDK="${ANDROID_NDK_LATEST_HOME:-${ANDROID_NDK_HOME:-}}"
if [[ -z "$NDK" && -d "$SDK/ndk" ]]; then
    NDK="$(ls -1d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -n 1)"
fi
if [[ -z "$NDK" || ! -d "$NDK" ]]; then
    echo "Android NDK not found under $SDK/ndk (set ANDROID_NDK_HOME)" >&2
    exit 1
fi

case "$(uname -s)" in
    Linux) host="linux-x86_64" ;;
    Darwin) host="darwin-x86_64" ;;
    *) echo "Unsupported host OS: $(uname -s)" >&2; exit 1 ;;
esac

NDK_BIN="$NDK/toolchains/llvm/prebuilt/$host/bin"
if [[ ! -d "$NDK_BIN" ]]; then
    echo "Android NDK toolchain directory not found: $NDK_BIN" >&2
    exit 1
fi

if [[ $mode == debug && -z ${CI:-} && -z ${RUSTC_WRAPPER+x} ]] && command -v kache >/dev/null; then
    export RUSTC_WRAPPER=kache
fi
RUNE_ROOT="$(
    cd "$CLIENTS_DIR" && cargo metadata --locked --format-version 1 | python3 -c '
import json, pathlib, sys
print(next(pathlib.Path(p["manifest_path"]).parents[2] for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"))
'
)"
CHECK_SO="$RUNE_ROOT/scripts/check_android_so.py"
RUNE_SOURCES="$RUNE_ROOT/crates/rune/android/src/main/java"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$CLIENTS_DIR/target}"

native_dir="$ANDROID_DIR/app/build/native/$mode"
if [[ $check_only -eq 0 ]]; then
    rm -rf "$native_dir"
fi

for abi in "${abis[@]}"; do
    case "$abi" in
        arm64-v8a)
            target="aarch64-linux-android"
            clang_prefix="aarch64-linux-android"
            ;;
        armeabi-v7a)
            target="armv7-linux-androideabi"
            clang_prefix="armv7a-linux-androideabi"
            ;;
        x86_64)
            target="x86_64-linux-android"
            clang_prefix="x86_64-linux-android"
            ;;
        *)
            echo "Unsupported ABI: $abi (expected arm64-v8a, armeabi-v7a, or x86_64)" >&2
            exit 2
            ;;
    esac

    clang="$NDK_BIN/${clang_prefix}29-clang"
    if [[ ! -x "$clang" ]]; then
        clang="$(ls -1 "$NDK_BIN/${clang_prefix}"*-clang 2>/dev/null | sort -V | tail -n 1)"
    fi
    if [[ -z "$clang" || ! -x "$clang" ]]; then
        echo "Android NDK clang not found for $abi in $NDK_BIN" >&2
        exit 1
    fi

    key="${target//-/_}"
    upper="$(echo "$key" | tr '[:lower:]' '[:upper:]')"
    export "CC_$key=$clang"
    export "AR_$key=$NDK_BIN/llvm-ar"
    export "CARGO_TARGET_${upper}_LINKER=$clang"

    if [[ $check_only -eq 1 ]]; then
        (cd "$CLIENTS_DIR" && cargo check --locked --lib --target "$target")
        continue
    fi

    cargo_args=(build --locked --lib --target "$target")
    profile_dir="debug"
    if [[ "$mode" == "release" ]]; then
        cargo_args+=(--release)
        profile_dir="release"
    fi
    (cd "$CLIENTS_DIR" && cargo "${cargo_args[@]}")

    so="$CARGO_TARGET_DIR/$target/$profile_dir/libnanime_rune.so"
    mkdir -p "$native_dir/$abi"
    staged="$native_dir/$abi/libnanime_rune.so"
    cp "$so" "$staged"
    if [[ "$mode" == "release" && -x "$NDK_BIN/llvm-strip" ]]; then
        "$NDK_BIN/llvm-strip" --strip-unneeded "$staged"
    fi
    python3 "$CHECK_SO" \
        --so "$staged" \
        --clang "$clang" \
        --nm "$NDK_BIN/llvm-nm" \
        --readelf "$NDK_BIN/llvm-readelf" \
        --require-symbol JNI_OnLoad \
        --require-symbol Java_dev_nanime_android_shell_MainActivity_bind
done

if [[ $check_only -eq 1 || $native_only -eq 1 ]]; then
    exit 0
fi

if [[ "$mode" == "debug" && $bundle_sample -eq 1 ]]; then
    (cd "$CLIENTS_DIR" && ./sample.sh)
    mkdir -p "$ANDROID_DIR/app/build/sample"
    cp "$CLIENTS_DIR/assets/sample.mp4" "$ANDROID_DIR/app/build/sample/sample.mp4"
fi

gradle_args=(--no-daemon "-PruneSources=$RUNE_SOURCES")
if [[ ${#abis[@]} -eq 1 ]]; then
    gradle_args+=("-Pabi=${abis[0]}")
fi
if [[ "$mode" == "release" ]]; then
    gradle_args+=(assembleRelease)
else
    gradle_args+=(assembleDebug)
fi

./gradlew "${gradle_args[@]}"
