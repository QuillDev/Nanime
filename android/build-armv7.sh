#!/usr/bin/env bash
# Stock Blood 0.0.24 has no 32-bit Android target. Build a private copy for this ABI only.
set -euo pipefail
cd "$(dirname "$0")/../blood"
revision=41b020de0f8213cccfbd1d538d937ca0eb4b9c1a
patch=$PWD/../patches/blood-0.0.24-armv7.patch
if [[ -z ${BLOOD_ARMV7:-} ]]; then
  tool=$(mktemp -d)
  trap 'chmod -R u+w "$tool" && rm -rf "$tool"' EXIT
  git init -q "$tool/source"
  (
    cd "$tool/source"
    git fetch -q --depth=1 https://github.com/anomalyco/blood.git "$revision"
    git checkout -q --detach "$revision"
    git apply "$patch"
    unset BLOOD_STD_STORE
    "$BLOOD" build --dev blood.drive.main -o "$tool/blood"
    ln -s "$(dirname "$(realpath "$BLOOD")")/share" "$tool/share"
    mkdir "$tool/std-store"
    "$tool/blood" build --std-store "$tool/std-store"
  )
  BLOOD_ARMV7=$tool/blood
  BLOOD_ARMV7_STD_STORE=$tool/std-store
fi
export BLOOD=$BLOOD_ARMV7 BLOOD_STD_STORE=${BLOOD_ARMV7_STD_STORE:?Set the matching 32-bit compiler standard library}
export NAKO_ANDROID_DEPS=${NAKO_ANDROID_DEPS_ARMV7:-$HOME/.cache/nako-android-deps-armv7}
bash nako-native/android-view/armv7/build.sh nanime.android android/build/lib/armeabi-v7a
