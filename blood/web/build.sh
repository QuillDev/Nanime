#!/usr/bin/env bash
# Builds the browser client into blood/web/dist. --sample adds a made-up clip.
set -euo pipefail
cd "$(dirname "$0")/.."
export BLOOD="${BLOOD:-$HOME/.blood/toolchains/v0.0.24/blood}"
rm -rf web/generated
nako-native/scripts/build-wasm.sh web web/generated nanime.wasm
cp ../clients/assets/*.ttf web/generated/
cp ../public/* web/generated/
if [[ "${1:-}" == --sample ]]; then
  ../clients/sample.sh
  cp ../clients/assets/sample.mp4 web/generated/
fi
cd ..
bun run vite build --config blood/web/vite.config.ts
