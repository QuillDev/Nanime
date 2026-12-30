#!/usr/bin/env bash
# Stock Blood 0.0.27 has no 32-bit Android target. Prints the folder of a patched copy and its standard library, built once.
# --key prints only what that copy was built from, as a hash.
set -euo pipefail
cd "$(dirname "$0")/.."
revision=635fdfc3b31d20361847ba01d5da6d3fd8193937
patch=$PWD/patches/blood-0.0.27-armv7.patch
BLOOD=$(realpath "$(command -v "${BLOOD:-$HOME/.blood/toolchains/v0.0.27/blood}")")
unset BLOOD_STD_STORE BLOOD_ARMV7 BLOOD_ARMV7_STD_STORE
inputs() {
  sha256sum <android/armv7-compiler.sh
  sha256sum <"$patch"
  sha256sum <"$BLOOD"
  uname -m
  getconf GNU_LIBC_VERSION
  # Blood picks the newest Clang it finds unless one of its settings says otherwise.
  for cc in clang $(compgen -c clang- | grep -E '^clang-[0-9]+$' | sort -u); do "$cc" --version 2>/dev/null || true; done
  env | grep '^BLOOD_' | sort || true
}
key=$(inputs | sha256sum | cut -d' ' -f1)
if [[ ${1:-} == --key ]]; then echo "$key"; exit 0; fi

cache=${XDG_CACHE_HOME:-$HOME/.cache}/nanime-blood-armv7
tool=$cache/$key
if [[ ! -d $tool ]]; then
  mkdir -p "$cache"
  tmp=$(mktemp -d "$cache/tmp.XXXXXX")
  trap 'chmod -R u+w "$tmp" && rm -rf "$tmp"' EXIT
  git init -q "$tmp/source"
  mkdir -p "$tmp/tool/std-store"
  (
    cd "$tmp/source"
    git fetch -q --depth=1 https://github.com/anomalyco/blood.git "$revision"
    git checkout -q --detach "$revision"
    git apply "$patch"
    "$BLOOD" build --dev blood.drive.main -o "$tmp/tool/blood"
    cp -r "$(dirname "$BLOOD")/share" "$tmp/tool/share"
    "$tmp/tool/blood" build --std-store "$tmp/tool/std-store"
  ) >&2
  # Moved into place whole, so a stopped build is never reused. Another build may have finished first.
  mv -T "$tmp/tool" "$tool" 2>/dev/null || [[ -d $tool ]]
fi
echo "$tool"
