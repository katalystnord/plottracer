# plottracer-app: how to work on it

The desktop app in Rust (egui 0.38) over `plottracer-engine`. **It copies today's app (`ui/src/`): the same controls,
words, order, colors and behavior.** Nothing is designed here. Where egui cannot do what the web app does, take the
nearest thing and list it in your report; do not invent, and do not write a proposal of yours as a decision.

## Where things go

- `workspace.rs`: the document and its actions, no drawing. New state gets its own struct in its own file, held as ONE
  field of `Workspace` (document state and actions) or `PlotTracerApp` (window state), with its `impl` in that file.
- `app.rs`: the frame. `top_bar`, `rail`, `calibration_card`, `sidebar`, `tips_bar`, `canvas`: one area each.
- `widgets.rs`, `theme.rs`, `icons.rs`: shared looks. Use them, never a look-alike.
- What is shown or decided is usually already in the engine (`tool_mode`, `guidance_tip`, `keyboard_actions`,
  `canvas_overlays`, `calibration_card_model`, ...). Look there first. The engine and core match the TypeScript
  exactly: do not change their behavior.
- Undo: one `commit()` per user action. The document snapshot is `Doc` in `workspace.rs`: state that undo must bring
  back goes in it, as in `captureDoc` in `Workspace.tsx`.

## Several people work here at once, in this one checkout

- No worktree, no branch switch, no stash, no `git add -A`, no reset, no checkout of files, no formatter over the crate.
- Keep to your own files. In a shared file make the smallest edit that hooks yours in, re-reading it just before.
- Keep the crate compiling: write a new file whole, build at once. If an error is in someone else's file, wait a
  minute and build again; do not fix it for them.
- Commit small and often, naming your paths: `git commit -m "..." -- path path`. The hook runs a typecheck (Node 24:
  `source ~/.nvm/nvm.sh; nvm use 24`); never bypass it. End messages with
  `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Never push.

## Memory: this machine was brought down once

On 2026-12-22 at 23:22 seven builds at once closed the terminal everybody ran in. So:

- EVERY cargo, vitest, npm or Electron command goes through `rust/capped` (one at a time, with its own memory limit):
  `rust/capped cargo test -p plottracer-app --test paged`. It waits for its turn; do not go round it.
- One target folder, `rust/target`: no `--target-dir`, no `CARGO_TARGET_DIR` of your own.
- Nothing big in `/tmp` or the scratchpad: that is memory. No copies of the repository for mutation runs. To see a test
  fail, break the code in place in YOUR OWN file, run that one test, and put it back at once.

## Tests

- Rules: unit tests beside the code, without a window. Walks: your own `tests/<area>.rs` with `egui_kittest`, as in
  `tests/walk.rs`: they click only what is on screen, and save pictures to `rust/target/screenshots`. LOOK at the
  pictures, beside the web app's code and `docs/assets/shot-*.png`.
- A test counts once it has been seen failing without the code it covers.
- Every control needs an accessible name (`widgets::name`); the harness checks it.
- Run `cargo test -p plottracer-app --test <yours>` while working; the whole crate before each commit.
- Never open a window on the screen, and stop only processes you started.

## Rules of the house

No em or en dashes anywhere. American spelling. No panic a user can cause: errors are said on screen, with the warning
triangle (`widgets::warning_line`). Slow work runs off the drawing thread. No third-party credit in About; libraries
copied from are credited in `rust/NOTICE`. A new dependency must be AGPL-compatible: say which and why.
