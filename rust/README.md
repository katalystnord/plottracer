# PlotTracer in Rust

Stage 1 of `docs/rust-proposal.md`: the pure layers, `core/` and `algorithms/`, as one crate,
`crates/plottracer-core`. One Rust module per TypeScript file, the same name in snake_case
(`core/axes/logScale.ts` is `model::axes::log_scale`; `core/` is `model` because `core` is a Rust crate name).

## How a module is checked: golden vectors

The TypeScript is the oracle. For each module:

1. `golden/gen/<module>.gen.ts` calls the TypeScript on seeded random inputs (mulberry32, `rng(seed)`) and on the
   repository's own figures, and writes `golden/data/<module>.json`: `{ fn, input, output }` per case.
2. `crates/plottracer-core/tests/<module>.rs` replays every case through the Rust and compares
   (`tests/common/mod.rs`: numbers to a stated relative tolerance, NaN equal to NaN, everything else exactly).
   A case the Rust does not handle fails; none is skipped.
3. A port is done when its replay passes and has been seen to fail with the port broken.

```sh
npx vitest run --config rust/golden/vitest.golden.config.ts <module>   # regenerate one module's cases
cd rust && cargo test                                                  # replay all
```

Images are read from the PNGs in the repository on both sides; the generator records the path, not the pixels.

The system rustc on beast is 1.93 (`rust-version` in Cargo.toml), as the house's other Rust projects use.
