#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(cd .. && pwd)"

[[ $(bun --version) == 1.4.0 ]] || { echo 'Bun 1.4.0 required' >&2; exit 1; }
[[ $(wasm-bindgen --version) == 'wasm-bindgen 0.2.130' ]] || { echo 'wasm-bindgen-cli 0.2.130 required' >&2; exit 1; }
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target/wasm-build}"
target=wasm32-unknown-unknown
cargo build -j 3 --locked --lib --release --target "$target"
wasm-bindgen --target web --out-dir web/generated --out-name nanime \
    "$CARGO_TARGET_DIR/$target/release/nanime_rune.wasm"

if [[ "${1:-}" == "--standalone" ]]; then
  ./sample.sh
  cd web
  bun run tsc --noEmit -p tsconfig.json
  bun run vite build --base ./
  cp ../assets/sample.mp4 dist/sample.mp4
else
  cd "$ROOT"
  bun run vite build
fi
