# Handover: the Rust port moves to brick (2026-12-22)

From now on the Rust and egui work on PlotTracer runs on **brick**, so it is not interrupted by the llama.cpp
work on beast. Beast's copy of `rust-core` stops here: brick's is the one that moves.

## Where things are

- **Checkout:** `brick:~/code/plottracer`, the only PlotTracer checkout on brick. Everything old there is gone
  (old branches, stash, build output, old memory notes): beast's line is the main line.
- **Branches:** `rust-core` (this work) and `master` (tracks GitHub). `rust-core` is pushed to
  the forge (see "Where the branch lives"), not to GitHub. **Pushing it there, or merging it into master, needs David's
  go.**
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

## Where the branch lives

Temporarily in a private repository of its own on the forge (David, 2026-12-23): `katalystnord/plottracer-rust`, branch
`rust-core`, the remote `forge` here. Push there after every commit: `git push forge rust-core`. `origin` is the public
GitHub repository and takes `master` only, until David says otherwise.

## Toolchain on brick

- `~/.local/share/plottracer-rust`: rustc 1.93.1 with `wasm32-unknown-unknown` and wasm-bindgen-cli 0.2.130,
  copied from beast. Used only by `rust/wasm/build.sh`; brick's own rustup (1.96.1) runs the native
  tests, and builds the web version (its wasm target was added on 2026-12-23).
- Node 24 through nvm: `source ~/.nvm/nvm.sh; nvm use 24` before any npm or vitest command (brick's system
  node is 22; the golden data was generated on 24, keep it that way).

```sh
cd ~/code/plottracer/rust && cargo test --workspace            # all replays
cd ~/code/plottracer && TZ=UTC npx vitest run --config rust/golden/vitest.golden.config.ts rust/golden/gen/<m>.gen.ts
rust/wasm/build.sh                                              # wasm for the bridge
npx vitest run --config rust/wasm/vitest.rust.config.ts         # the swapped modules' own TS tests, on Rust
PLOTTRACER_RUST=1 npm run ui:build                              # the app with Rust underneath
```

The Rust app reads its own packed models, `rust/models` (`build.sh` there makes them from `ui/`).
Before the Electron e2e on a new machine: `npm run models` (without `detector.onnx`, 18 automatic detection tests
fail). On the Rust build, 2026-12-22 on brick: 481 of 499, and the 18 once the model was there.
With the boundary check in: 498 of 499, the last one passing when run again. That is an intermittent timeout in the
suite itself, a different test each time, not the Rust: running the project save/load group under the same load, it
hit 1 run of 8 on the plain TypeScript build and 1 of 4 on the Rust. Cause not found yet.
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

1. **No panics on input a caller can give. DONE 2026-12-22.** One panic in the wasm blanked the whole window (the
   bridge bug f87ba95). `rust/wasm/nopanic` damages one argument at a time of every exported function (165) and every
   exported class: 29,982 damaged calls, findings 1842 at first, none now.
   - Faults with an answer of their own are in the core (`tests/damaged_input.rs`).
   - Everything else is one shared check, `crates/plottracer-wasm/src/check.rs`: an array shorter than its size or its
     counts, or a count there is no memory for, is thrown as an Error. It sets no limit of its own choosing. A new
     binding that takes an array with a size beside it goes through it.
   - A new export no swapped module's test calls gets an ordinary call in `nopanic/unreached.test.ts`.
   - A count a user types is refused before any of this, in both languages: no more bands than the axis has pixels
     (`bandsBeyondPixels`, David 2026-12-22).
   - Run one test file at a time under a memory cap (`systemd-run --user --scope -p MemoryMax=5G`), a few at once.
   - **Still true of both builds:** the app has no React error boundary, so an Error thrown while the screen is being
     DRAWN (not in a click handler) still empties the window. What it should show instead is a design question.
2. **The egui app (stage 2). BUILT overnight 2026-12-22/23, not yet tried by David.** On his word the night before
   ("burn through as many tokens as you can") it copies today's screen, nothing designed anew. See the next section.
3. **A web version from the same code. BUILT 2026-12-23, models included;** see its own section. Not on the internet.
   Hosting: Cloudflare Pages caps a file at 25 MiB and GitHub Pages at 100 MiB, and
   `detector.onnx` is 105 MiB, ChartDete's backbone 41 MiB; Cloudflare's route for big files is R2, and its
   `_headers` file can set the cross-origin isolation headers threaded wasm needs.

## The app (stage 2)

`crates/plottracer-app` (egui 0.38), `crates/plottracer-models` (the ONNX models through `ort`) and
`crates/plottracer-pdf` (PDF through `hayro`, pure Rust, and TIFF). How to work on it: `crates/plottracer-app/BRIEF.md`.

```sh
rust/capped cargo test -p plottracer-app        # every heavy command goes through rust/capped (one at a time, own limit)
rust/packaging/build-deb.sh                     # rust/dist/plottracer-rust_<version>_amd64.deb
```

- **The package is a preview** of its own name, installed beside today's PlotTracer, with its own settings folder
  (`~/.config/plottracer-rust`). It needs the C library of the system it was built on or newer (brick: 2.43).
- **`rust/packaging/build-appimage.sh`** makes the same app as one file that runs without installing, on glibc 2.35 or
  newer (started in an Ubuntu 22.04 system folder: figure, PDF, capture, automatic axis detection).
- **`rust/vendor/smithay-clipboard`** is a changed copy: winit 0.30 has no file drop on Wayland. Remove it once egui
  is on winit 0.31.
- **Checked against today's app:** the pictures side by side (`rust/target/compare/pairs`, not in git) and today's
  window tests case by case (`crates/plottracer-app/tests/WEB_CASES.md`).
- **State on 2026-12-23, with the fixes of 2.9.3 to 2.9.5 and the whole review list:** 898 Rust tests pass (2
  ignored), 941 bridge tests pass.
- **Bars by their fill, and a legend's names one by one** (`bar_fill.rs`, `legend_read::legend_pairs`, `Workspace::bars_by_fill`):
  new in the Rust app, today's app does neither. Scored with `rust/benchmark/score_series.py` (`jobs ... bar`,
  `score ... bar`) over `examples/extract_figures`. The benchmark's truth has some figures' series swapped, so a figure
  scoring 0 with every bar read is worth a look before it is called wrong.
- **Can the app's tests fail?** 537 deliberate mistakes in `src` were tried; 34 go unnoticed, 28 of them harmless by
  reading. Open: a legend swatch held back from bars read off a PDF's drawing, series order when Auto-extract runs
  again, a spider's off-axis note carried to the next figure, and three that only change looks. The agents' server
  (`src/mcp`), the engine and the core were not part of it.
- **Off or missing:** the models on the GPU (the rule is ported, never run), three TIFF forms, PDF annotation
  appearances, right-to-left text order. Never run on Windows or macOS.

### Faults found in today's app on the way (2.9.2, not fixed there)

Reproduced in the running app:
- **Data loss:** points on a figure from a PDF, "+ Extract another graph", then another image or closing the window:
  no question, both figures gone. The first figure is stashed and the document marked clean.
- **A heatmap's Cells matrix prints upside down** when row 1 is the top row: `HeatmapCellsTable.tsx` does not hand
  `orderReversed` to its two views.

By reading only: a figure removed or renamed is not unsaved work; exports can carry the previous image's name after
opening a project or PDF; a foreign project without a readable image keeps the old picture; a stale heatmap value
error survives a good key drag; deleting a closed line's last point throws; the color picker takes a data dot instead
of its color; a recorder with straight time lines refuses three points exactly in line; the agents' `open_figure` says
"Opened" for a file it could not read.

### Faults fixed in 2.9.3 (2026-12-23), and the review

The two reproduced faults above, places to check without error bars, and Del leaving a point's error caps are fixed in
today's app. The full review of the Rust code is in `REVIEW-2026-12-23.md`, a list to tick off; "Both" marks what today's
app has too.

### The web version (first build 2026-12-23)

`rust/web/build.sh` builds the same app for a browser into `rust/dist/web` (25 MB). `src/web.rs` is the browser's side of
files (a picked file is read into memory and has a path there; writing is a download), `src/background.rs` of work off the
drawing thread (none in a browser: the page stands still meanwhile). Driven in Chromium: open, calibrate, place points,
CSV, save, open the project again. Not there yet: kept settings, agents. It needs the `wasm32-unknown-unknown` target, added to brick's stable rustup on 2026-12-23. Pictures and text paste (egui's browser side takes text only, `web::take_pastes` the rest). Not tried: PDF, drop, a snapshot, phones. Its fonts are Noto Sans (OFL).

**The models in the browser** (2026-12-23). A worker (`rust/web/models.js`) runs the same wasm and answers
`plottracer_models::Question`s with the same `Reader` as the desktop; ONNX Runtime's browser build is called without
waiting (`ort.mjs`; its internal functions, so tied to onnxruntime-web 1.31.1: check it when that is updated). A model's
file is fetched when a question first needs it and kept by the browser. A run (Auto-extract, Find lines) cannot wait on
the page's own thread, so it notes what it has to know, the worker reads that, and the run goes again
(`extraction::go_until_known`). Driven in Chromium: graph type, axes, category names, legend, bars, contour labels.
Several threads need two headers from the server (`rust/web/serve.py` sends them); measured on brick while busy, the
detector took 15 s on one thread and 5.5 s on four. With the packed models (`rust/models`) the folder is 80 MB. Firefox 162 runs it all; not tried: Safari.

## Open with David (not decided)

- Typable error cells; pasting over a loaded figure / a clear-window
  option.
