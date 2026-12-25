#!/usr/bin/env bash
# Builds the web version into rust/dist/web: static files that any web server can hand out.
#
#   rust/web/build.sh && rust/web/serve.py
#
# The models read several times faster on several threads, which a browser gives a page only when its server sends
#   Cross-Origin-Opener-Policy: same-origin
#   Cross-Origin-Embedder-Policy: require-corp
# with every file, as serve.py does. Without them all works, on one thread.
#
# The models (42 MB) and their runtime come from models/ and npm (web/package.json); a browser fetches
# each when it is first needed, and keeps it.
#
# Needs `rustup target add wasm32-unknown-unknown` and the wasm-bindgen of Cargo.lock's version (WASM_BINDGEN).
set -euo pipefail
cd "$(dirname "$0")/.."
bindgen=${WASM_BINDGEN:-$HOME/.local/share/plottracer-rust/cargo/bin/wasm-bindgen}
cargo build --release --target wasm32-unknown-unknown -p plottracer-app --bin plottracer
rm -rf dist/web
mkdir -p dist/web
"$bindgen" --target web --no-typescript --out-dir dist/web target/wasm32-unknown-unknown/release/plottracer.wasm
cp web/index.html web/ort.mjs web/models.js dist/web/
[ -d web/node_modules/onnxruntime-web ] || (cd web && npm ci --ignore-scripts --no-audit --no-fund)
runtime=web/node_modules/onnxruntime-web
mkdir -p dist/web/ort dist/web/models
cp "$runtime"/dist/ort-wasm-simd-threaded.{mjs,wasm} dist/web/ort/
cp models/NOTICE dist/web/models/
for m in ocr-model figtype-model figdet-model; do
  cp -r "models/$m" dist/web/models/
done
du -h dist/web/plottracer_bg.wasm
