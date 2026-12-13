#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

echo "==> building game wasm (release)"
cargo build -p game --release --target wasm32-unknown-unknown

echo "==> assembling web/dist"
rm -rf web/dist
mkdir -p web/dist
cp target/wasm32-unknown-unknown/release/game.wasm web/dist/game.wasm
cp web/mq_js_bundle.js web/dist/mq_js_bundle.js
cp web/index.html web/dist/index.html
cp web/style.css web/dist/style.css
# The Warden's cloud-downloadable small model (hot-swappable in-game).
if [[ -f assets/guardian.json ]]; then
  cp assets/guardian.json web/dist/guardian.json
else
  echo "!! warning: assets/guardian.json missing - the warden falls back to the compiled-in model"
fi
# The official 8-brain fleet pack (same-origin cloud copy for the FLEET
# MODEL LINK preset — the whole-league hot-swap path).
if [[ -f assets/weights.json ]]; then
  cp assets/weights.json web/dist/weights.json
else
  echo "!! warning: assets/weights.json missing - the fleet preset falls back to the compiled-in brains"
fi
mkdir -p web/dist/assets/fonts
cp web/assets/favicon.svg web/dist/assets/
cp web/assets/fonts/*.ttf web/assets/fonts/*.woff2 web/dist/assets/fonts/ 2>/dev/null || cp web/assets/fonts/* web/dist/assets/fonts/

ls -lh web/dist web/dist/assets/fonts
echo "==> ready: web/dist"
