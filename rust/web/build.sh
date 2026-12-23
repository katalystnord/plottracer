#!/usr/bin/env bash
# Builds the web version into rust/dist/web: static files that any web server can hand out.
#
#   rust/web/build.sh && python3 -m http.server --bind 127.0.0.1 --directory rust/dist/web 8377
#
# Needs `rustup target add wasm32-unknown-unknown` and the wasm-bindgen of Cargo.lock's version (WASM_BINDGEN).
set -euo pipefail
cd "$(dirname "$0")/.."
bindgen=${WASM_BINDGEN:-$HOME/.local/share/plottracer-rust/cargo/bin/wasm-bindgen}
cargo build --release --target wasm32-unknown-unknown -p plottracer-app --bin plottracer
rm -rf dist/web
mkdir -p dist/web
"$bindgen" --target web --no-typescript --out-dir dist/web target/wasm32-unknown-unknown/release/plottracer.wasm
cp web/index.html dist/web/
du -h dist/web/plottracer_bg.wasm
