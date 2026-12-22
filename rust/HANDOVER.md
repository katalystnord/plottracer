# Handover: the Rust port moves to brick (2026-12-22)

From now on the Rust and egui work on PlotTracer runs on **brick**, so it is not interrupted by the llama.cpp
work on beast. Beast's copy of `rust-core` stops here: brick's is the one that moves.

## Where things are

- **Checkout:** `brick:~/code/plottracer`, the only PlotTracer checkout on brick. Everything old there is gone
  (old branches, stash, build output, old memory notes): beast's line is the main line.
- **Branches:** `rust-core` (this work) and `master` (tracks GitHub). `rust-core` has a remote, `beast`, which
  it was fetched from; nothing of `rust-core` has been pushed to GitHub or the forge. **Pushing it, or merging
  it into master, needs David's go.**
- **`rust-core` = stage 1 plus master at v2.9.1** (merge 1a5a26e), so it starts from today's app.
- **Memory:** brick's Claude memory for this project (`~/.claude/projects/-home-david-code-plottracer/memory`) is
  a copy of beast's. Start with `rust-port-state.md`, `v2-9-state.md` and `house-rust-gui-egui.md`.
- **Rules:** brick's `~/.claude/CLAUDE.md` now ends with the rules shared with beast (no em or en dashes,
  verify first, co-engineer, American spelling, one checkout per repository). `~/code/CLAUDE.md` holds the
  cross-project notes, and `~/code/policy-on-*.md` the two policies the project's CLAUDE.md points to.

## What exists (stage 1, finished overnight 2026-12-21/22)

- Every module of `core/`, `algorithms/` and `engine/` is ported: about 51,000 lines in three crates
  (`plottracer-core`, `plottracer-engine`, `plottracer-wasm`).
- **Golden vectors are the oracle** (method in `README.md`): over 150,000 cases recorded from the TypeScript, 166
  replay tests, **every one at tolerance 0**. Numbers match bit for bit (V8's `Math` is ported from fdlibm in
  `find_lines::geom::js`, re-exported as `math_functions::js`; `Math.pow` is the platform's libm, as in V8, so
  wasm may differ there in the last bit). Text matches character for character.
- The calibration session is checked by scripts: 931 recorded scripts, 14,911 steps, the whole state compared
  after every step (`rust/golden/gen/engine_calibration_session.gen.ts`).
- **The bridge:** 41 modules can run inside today's Electron app as wasm (`rust/wasm/`, switched on only by
  `PLOTTRACER_RUST=1` at build time). On that build the full e2e suite passed 648 of 648.
- Credits for code copied or ported are in `rust/NOTICE` (fdlibm, fast-xml-parser and its packages, exceljs).

## Toolchain on brick

- `~/.local/share/plottracer-rust`: rustc 1.93.1 with `wasm32-unknown-unknown` and wasm-bindgen-cli 0.2.130,
  copied from beast. Used only by `rust/wasm/build.sh`; brick's own rustup (1.96.1) is untouched and runs the
  native tests.
- Node 24 through nvm: `source ~/.nvm/nvm.sh; nvm use 24` before any npm or vitest command (brick's system
  node is 22; the golden data was generated on 24, keep it that way).

```sh
cd ~/code/plottracer/rust && cargo test --workspace            # all replays
cd ~/code/plottracer && TZ=UTC npx vitest run --config rust/golden/vitest.golden.config.ts rust/golden/gen/<m>.gen.ts
rust/wasm/build.sh                                              # wasm for the bridge
npx vitest run --config rust/wasm/vitest.rust.config.ts         # the swapped modules' own TS tests, on Rust
PLOTTRACER_RUST=1 npm run ui:build                              # the app with Rust underneath
```

Before the Electron e2e on a new machine: `npm run models` (without `detector.onnx`, 18 automatic detection tests
fail). On the Rust build, 2026-12-22 on brick: 481 of 499, and the 18 once the model was there.
Electron e2e on brick: run on a virtual display (`Xvfb :97 &`, then `DISPLAY=:97 PLOTTRACER_OZONE_PLATFORM=x11`),
never on the screen. The GTX 1650 belongs to brick's llama.cpp router; this work needs only the CPU.

## First task: bring the six 2.9.1 fixes into the Rust (DONE on brick, 2026-12-22)

Each fix: golden data regenerated, the Rust replay seen failing, the fix ported, the replay seen passing.
`cargo test --workspace` 168 of 168 at tolerance 0; the bridge tests 929 of 929 (the color key test included).

| Fix | Commit | What else changed |
|---|---|---|
| tar: any negative size refused | 287251e | generator gains negative sizes; refused before the type check, as the TypeScript |
| readColor: a band with a null end is no band | 1f1803b | a band's `value` is `f64` again; the wasm band is four numbers, not five |
| label vetting: the log taken once | cb1e78f | generator gains three log-axis misreads |
| counts in en-US | 2688385 | `locale_string` is `format_count`; the generator runs in any locale and records `formatCount`, which found Intl's "-0" for a negative that rounds to zero |
| slot walks and completeness on own slots | 91795e5 | `HOLE_SENSITIVE` and the deviation note gone (118 steps with holes, 13 walks over them, all matching); the spec's example tables are a Rust test now |

## Then, in this order (each to be agreed with David)

1. **No panics on input a caller can give.** One panic in the wasm blanked the whole window (the bridge bug
   f87ba95). Where the TypeScript throws, the Rust should return an error the app can show.
   **Check:** `rust/wasm/nopanic` (one file at a time under a memory cap, e.g. `systemd-run --user --scope
   -p MemoryMax=6G`; run whole it once took brick out of memory).
   **Done:** the core faults that have an answer of their own (`tests/damaged_input.rs`): no width, walks without an
   end, grids sized by a stray pixel, missing fit parameters, a matrix that does not match. Findings 1842 to 1213,
   hangs 122 to 4.
   **Left, all for one shared check at the wasm boundary:** arrays shorter than their size says (most of it), option
   values no caller passes (`levenbergMarquardt`'s iterations, `readHeatmap`'s samples, `fitPolynomial`'s degree), and
   counts called with directly (`equalDividers`, `generateTickParams`, `reindexLabels`). A count a user types is refused
   before it gets there, in both languages: no more bands than the axis has pixels (`bandsBeyondPixels`, David
   2026-12-22).
2. **The egui app (stage 2).** David's house GUI is egui (pagelifter uses eframe 0.38; on brick a test window
   built and drew on Xvfb with `eframe::run_ui_native`, the 0.38 entry point; `run_simple_native` is gone). Design goes **card by
   card with David**, one labeled suggestion at a time; never write a proposal as his decision
   (`feedback-design-dont-invent.md`). Reuse the engine's own modules for what the screen shows: tool mode,
   guidance tips, canvas overlays and capture progress are already plain data out of the session.
3. **A web version from the same code.** eframe 0.38 has `eframe::WebRunner` for wasm32 (checked in its
   source). Open checks before planning it: whether the `ort` crate runs in wasm (not checked), and the size of
   the page with the models. Hosting: Cloudflare Pages caps a file at 25 MiB and GitHub Pages at 100 MiB, and
   `detector.onnx` is 105 MiB, ChartDete's backbone 41 MiB; Cloudflare's route for big files is R2, and its
   `_headers` file can set the cross-origin isolation headers threaded wasm needs.

## Open with David (not decided)

- The license for the clean code (all shipped npm dependencies are permissive; jszip is MIT or GPL, use MIT;
  `buffers`, pulled in by exceljs, has no license text).
- Typable error cells; a teal tint for the automatic buttons; pasting over a loaded figure / a clear-window
  option.
