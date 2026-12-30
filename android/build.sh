#!/usr/bin/env bash
# One debug ABI, or both phone and TV libraries in the release APK.
set -euo pipefail
cd "$(dirname "$0")/../blood"
export ANDROID_HOME=${ANDROID_HOME:-$HOME/.local/share/android-toolchain/sdk}
export BLOOD=${BLOOD:-$HOME/.blood/toolchains/v0.0.27/blood}
abi=arm64-v8a
release=0
native_only=0
sample=0
for arg in "$@"; do
  case "$arg" in
    --release) release=1 ;;
    --native-only) native_only=1 ;;
    --armv7) abi=armeabi-v7a ;;
    --sample) sample=1 ;;
    *) echo "Usage: $0 [--release | --armv7] [--native-only] [--sample]" >&2; exit 2 ;;
  esac
done
if ((release)) && [[ $sample == 1 || $abi != arm64-v8a ]]; then
  echo "--sample and --armv7 are debug-only" >&2
  exit 2
fi
"$BLOOD" pkg fetch
lib=android/build/lib
if ((release)) || [[ $abi == arm64-v8a ]]; then
  bash nako-native/android-view/build.sh nanime.android "$lib/arm64-v8a"
fi
if ((release)) || [[ $abi == armeabi-v7a ]]; then
  bash ../android/build-armv7.sh
fi
if ((native_only)); then exit 0; fi
if ((release)); then
  exec ../android/gradlew -p ../android assembleRelease
fi
rm -f ../android/app/build/sample/sample.mp4
if ((sample)); then
  ./sample.sh
  mkdir -p ../android/app/build/sample
  cp assets/sample.mp4 ../android/app/build/sample/
fi
exec ../android/gradlew -p ../android -PnanimeAbi="$abi" assembleDebug
