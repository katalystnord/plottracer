#!/usr/bin/env bash
# Builds rust/wasm/pkg/: the plottracer-wasm module for the bridge files in rust/wasm/bridge/.
#
# Uses the private toolchain in ~/.local/share/plottracer-rust (rustc 1.93.1 with wasm32-unknown-unknown, and
# wasm-bindgen-cli 0.2.130 to match the crate), kept off PATH so the system rustc is untouched. The wasm is also
# written as base64 in wasmBytes.js, so the bridge can instantiate it synchronously in Node (tests) and in the app.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.local/share/plottracer-rust/rustup}
export CARGO_HOME=${CARGO_HOME:-$HOME/.local/share/plottracer-rust/cargo}
bin=$CARGO_HOME/bin
target=${CARGO_TARGET_DIR:-$HOME/.cache/plottracer-rust-target/wasm}
cd "$here/.."
CARGO_TARGET_DIR=$target "$bin/cargo" build -q --release --target wasm32-unknown-unknown -p plottracer-wasm
rm -rf "$here/pkg"
"$bin/wasm-bindgen" --target web --out-dir "$here/pkg" "$target/wasm32-unknown-unknown/release/plottracer_wasm.wasm"
node -e '
const fs = require("fs");
const b = fs.readFileSync(process.argv[1]).toString("base64");
fs.writeFileSync(process.argv[2], "export const wasmBase64 = \"" + b + "\";\n");
' "$here/pkg/plottracer_wasm_bg.wasm" "$here/pkg/wasmBytes.js"
echo "built $here/pkg ($(du -h "$here/pkg/plottracer_wasm_bg.wasm" | cut -f1) wasm)"
