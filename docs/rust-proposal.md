# Rebuilding PlotTracer in Rust: a proposal

Proposed by Claude, not agreed. Written 2026-12-20, after David said the program is to be rebuilt in Rust. This
page is about how, not whether. Each fact below says whether it was measured here, read from a source, or not
checked.

## Where the code is today (measured on v2.9, 2026-12-20)

| Layer | What it is | Lines (excluding tests) |
|---|---|---|
| `core/` | calibration and data model math, pure | 7,577 |
| `algorithms/` | extraction and analysis, pure | 11,207 |
| `engine/` | session, project files, exports, rendering glue; no React | 33,319 |
| `ui/src/` | the React app | 31,612 |
| `ui/*.cjs` | the Electron shell, OCR and model workers | 2,546 |
| tests | unit and e2e | 96,403 |

The Linux package unpacks to 431 MB, of which the app itself is 163 MB and the Electron runtime the other 268 MB.
The .deb is 234 MB and the AppImage 260 MB (2.9.0-dev.2ad8d2f). The WebPlotDigitizer-derived code is about
5,100 lines in 18 files, about 6% (counted for the v2.9 study).

The layering is what makes a staged rebuild possible: `core/` and `algorithms/` are pure functions with no DOM, and
`engine/` has no React. About 52,000 lines can move without touching the screen.

## Proposed: three stages, each shippable

### Stage 1: the pure layers become a Rust crate, checked against today's tests

- `core/` and `algorithms/` rewritten as one crate, compiled twice: native, and to wasm for the current app.
- The wasm build replaces the TypeScript modules one at a time inside today's Electron app, so every step ships and
  David can test it in his hands, as now.
- **The 96,000 lines of tests are the oracle.** Each module is swapped only when the existing tests pass against
  the Rust version. This is the main reason to start here: the expected behavior is already written down.
- Rebuilt as our own code (Tenets 3 to 5); the license stays AGPL-3.0, so nothing about attribution changes.

### Stage 2: Tauri instead of Electron, with the same React UI

- Tauri 2 draws the UI in the system's own web view (WebKitGTK on Linux, WebView2 on Windows, WKWebView on macOS),
  so the 268 MB Electron runtime leaves the package. Read from Tauri's documentation; package size after the
  change not measured.
- The Rust crate from stage 1 runs natively behind it: files, project format, exports, and the models.
- The React UI (31,612 lines) moves largely as is. That is the reason to keep a web UI here rather than a native
  toolkit: rewriting the UI at the same time as everything else is where a rebuild usually stalls.
- **The risk is three web views instead of one.** Today every user runs the same Chromium. Tauri's own Linux docs
  warn that canvas content on WebKitGTK can silently land on a slow path, and that some NVIDIA setups need
  workarounds. The canvas (Konva) is the heart of PlotTracer, so this stage needs the e2e walks run on all three
  platforms before it is believed.

### Stage 3: the models in Rust

- The `ort` crate wraps the same ONNX Runtime the app now uses through onnxruntime-node, so the models, and the
  v2.9 rule (native CPU first, the GPU kept only where a trial measures it faster), carry over unchanged.
- **Not checked yet:** `ort` 2.0 is still a release candidate (2.0.0-rc.13 on docs.rs), and which execution
  providers its prebuilt downloads include (WebGPU, DirectML, CoreML) was not confirmed. Older docs said only CUDA
  and TensorRT were prebuilt, the rest built from source. This has to be measured before stage 3 is planned.
- The onnxruntime-node work in v2.9 is not wasted: the same runtime, models and measurements.

## The alternative not proposed: a native Rust UI (egui, iced, Slint)

One toolkit on every platform and the smallest package, but the whole UI rewritten at once, and the canvas
interactions (zoom loupe, constrained handles, marquee selection) rebuilt from scratch. It could follow stage 2
later if the web views prove troublesome; starting with it puts the riskiest part first.

## What David would decide

1. Whether to start with stage 1 (the pure layers, inside today's app).
2. Whether the UI stays web (Tauri) or goes native.
3. When: after v2.9 ships, or alongside it.

## Sources

- Tauri, Linux graphics issues: https://v2.tauri.app/develop/debug/linux-graphics/
- Tauri 2 moving to webkit2gtk-4.1: https://v2.tauri.app/blog/tauri-2-0-0-alpha-3/
- `ort` crate on docs.rs: https://docs.rs/crate/ort/latest
- Older `ort` README on prebuilt providers: https://docs.rs/crate/ort/1.14.2/source/README.md
