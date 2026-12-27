#!/usr/bin/env bash
# Builds the debug APK of the Blood app. Needs the Android SDK, its NDK and Java 21. --sample adds the made-up clip.
set -euo pipefail
cd "$(dirname "$0")/../blood"
export ANDROID_HOME=${ANDROID_HOME:-$HOME/.local/share/android-toolchain/sdk}
abi=arm64-v8a
builder=android-view/build.sh
sample=0
for arg in "$@"; do
  case "$arg" in
    --sample) sample=1 ;;
    --armv7) abi=armeabi-v7a; builder=android-view/armv7/build.sh ;;
    *) echo "Usage: $0 [--sample] [--armv7]" >&2; exit 2 ;;
  esac
done
mkdir -p ../android-blood/app/build/sample
rm -f ../android-blood/app/build/sample/sample.mp4
if ((sample)); then
  ../clients/sample.sh
  cp ../clients/assets/sample.mp4 ../android-blood/app/build/sample/
fi
bash "nako-native/$builder" nanime.android "android/build/lib/$abi"
../android/gradlew -p ../android-blood --no-daemon -PnanimeAbi="$abi" assembleDebug
