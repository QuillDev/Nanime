#!/usr/bin/env bash
# The 32-bit libraries, built with the patched compiler from armv7-compiler.sh unless BLOOD_ARMV7 names another.
set -euo pipefail
cd "$(dirname "$0")/../blood"
if [[ -z ${BLOOD_ARMV7:-} ]]; then
  BLOOD_ARMV7=$(../android/armv7-compiler.sh)/blood
  BLOOD_ARMV7_STD_STORE=${BLOOD_ARMV7%/blood}/std-store
fi
export BLOOD=$BLOOD_ARMV7 BLOOD_STD_STORE=${BLOOD_ARMV7_STD_STORE:?Set the matching 32-bit compiler standard library}
export NAKO_ANDROID_DEPS=${NAKO_ANDROID_DEPS_ARMV7:-$HOME/.cache/nako-android-deps-armv7}
bash nako-native/android-view/armv7/build.sh nanime.android android/build/lib/armeabi-v7a
