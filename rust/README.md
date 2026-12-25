# PlotTracer's code

The crates are listed in `../CLAUDE.md`, under Architecture. Needs Rust 1.96 or newer.

```sh
./capped cargo run --release -p plottracer-app --bin plottracer    # start the app
PLOTTRACER_ORT=cpu ./capped cargo test --release --workspace        # every test
```

`capped` gives a build a memory limit, and lets one run at a time.

## Checked against PlotTracer 2

The core and the engine were ported from PlotTracer 2's TypeScript, which is in
[plottracer-ts](https://github.com/katalystnord/plottracer-ts).

- **`golden/data`** holds what it answered: more than 150,000 cases, each `{ fn, input, output }`. The tests of
  `plottracer-core` and `plottracer-engine` replay every case and compare numbers exactly. PlotTracer 2 no longer
  changes, so neither do these files, except where PlotTracer 3 is meant to answer something else.
- **Its own tests on this code:** `plottracer-ts` can run its unit tests with the Rust in place of its modules, through
  `plottracer-wasm`. How is in `rust/README.md` there.

`fixtures/` holds the figures the tests read, by the part of PlotTracer 2 they came from.
