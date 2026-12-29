//! PlotTracer's pure layers in Rust: `model` is the TypeScript `core/` (calibration, axes, data model, project
//! file), `algorithms` is `algorithms/` (extraction and analysis on pixels). One module per TypeScript file, of
//! the same name in snake_case, so either side can be found from the other.
//!
//! Checked against the TypeScript: `rust/golden/gen/*.gen.ts` run the TypeScript on seeded and fixture inputs and
//! write `golden/data/*.json`; `tests/*.rs` replay them here (see `docs/development.md`).

pub mod algorithms;
pub mod given_up;
pub mod model;
pub mod reading_record;
