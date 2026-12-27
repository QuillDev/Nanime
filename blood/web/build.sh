#!/usr/bin/env bash
# Builds the browser client into dist/. --sample adds a made-up clip.
set -euo pipefail
cd "$(dirname "$0")/.."
export BLOOD="${BLOOD:-$HOME/.blood/toolchains/v0.0.24/blood}"
"$BLOOD" pkg fetch
rm -rf web/generated
nako-native/scripts/build-wasm.sh web web/generated nanime.wasm
cp assets/*.ttf web/generated/
cp ../public/* web/generated/
if [[ "${1:-}" == --sample ]]; then
  ./sample.sh
  cp assets/sample.mp4 web/generated/
fi
cd ..
if [[ "${1:-}" == --dev ]]; then exec bun run vite; fi
bun run vite build
