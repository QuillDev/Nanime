#!/usr/bin/env bash
# Builds the debug APK of the Blood app. Needs the Android SDK, its NDK and Java 21. --sample adds the made-up clip.
set -euo pipefail
cd "$(dirname "$0")/../blood"
export ANDROID_HOME=${ANDROID_HOME:-$HOME/.local/share/android-toolchain/sdk}
lib=android/build/lib/arm64-v8a
mkdir -p "$lib" ../android-blood/app/build/sample
rm -f ../android-blood/app/build/sample/sample.mp4
if [[ ${1:-} == --sample ]]; then
  ../clients/sample.sh
  cp ../clients/assets/sample.mp4 ../android-blood/app/build/sample/
fi
bash nako-native/android-view/build.sh nanime.android "$lib"
../android/gradlew -p ../android-blood --no-daemon assembleDebug
