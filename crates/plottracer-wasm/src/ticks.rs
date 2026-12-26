//! Bindings for axisTicks.

use crate::check;
use plottracer_core::algorithms::axis_ticks::{self, DetectTicksOptions, DetectTicksResult, Point2D, TickSide};
use plottracer_core::algorithms::sample_pixel::PixelSource;
use wasm_bindgen::prelude::*;

/// Options as `[bandFrom, bandTo, minContrast, minDepth, mergeWithin, maxWidth]`, NaN for the default (both band
/// ends NaN for no band).
fn options(o: &[f64]) -> Result<DetectTicksOptions, JsError> {
    let o: [f64; 6] = check::first(o, "tick options")?;
    let opt = |v: f64| (!v.is_nan()).then_some(v);
    Ok(DetectTicksOptions {
        band: (!o[0].is_nan() || !o[1].is_nan()).then_some([o[0], o[1]]),
        min_contrast: opt(o[2]),
        min_depth: opt(o[3]),
        merge_within: opt(o[4]),
        max_width: opt(o[5]),
    })
}

/// A result as `[evenness or NaN, pitch or NaN, side]` (side 0 outward, 1 inward), then
/// `[position, x, y, depth]` per candidate.
fn flat(r: &DetectTicksResult, side: f64) -> Vec<f64> {
    let mut out = vec![r.evenness.unwrap_or(f64::NAN), r.pitch.unwrap_or(f64::NAN), side];
    for c in &r.candidates {
        out.extend_from_slice(&[c.position, c.pixel.x, c.pixel.y, c.depth as f64]);
    }
    out
}

/// `detectAxisTicks`: `line` is `[fromX, fromY, toX, toY, outwardX, outwardY]`.
#[wasm_bindgen(js_name = detectAxisTicks)]
pub fn detect_axis_ticks(data: &[u8], width: usize, height: usize, line: &[f64], opts: &[f64]) -> Result<Vec<f64>, JsError> {
    check::image(data, width, height)?;
    let line: [f64; 6] = check::first(line, "axis line")?;
    let src = PixelSource { data, width, height };
    let p = |i: usize| Point2D { x: line[i], y: line[i + 1] };
    Ok(flat(&axis_ticks::detect_axis_ticks(&src, p(0), p(2), p(4), &options(opts)?), f64::NAN))
}

/// `findAxisTicks`, as `detectAxisTicks`.
#[wasm_bindgen(js_name = findAxisTicks)]
pub fn find_axis_ticks(data: &[u8], width: usize, height: usize, line: &[f64], opts: &[f64]) -> Result<Vec<f64>, JsError> {
    check::image(data, width, height)?;
    let line: [f64; 6] = check::first(line, "axis line")?;
    let src = PixelSource { data, width, height };
    let p = |i: usize| Point2D { x: line[i], y: line[i + 1] };
    let r = axis_ticks::find_axis_ticks(&src, p(0), p(2), p(4), &options(opts)?);
    Ok(flat(&r.result, if r.side == TickSide::Inward { 1.0 } else { 0.0 }))
}
