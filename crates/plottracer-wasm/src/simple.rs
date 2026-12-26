//! Bindings for the small algorithm modules: interpolate, histogram, samplePixel, gridRemoval.
//!
//! An absent value crosses as NaN or as an empty array, and the bridge turns it back into what the TypeScript
//! returns.

use crate::check;
use crate::marshal::points;
use plottracer_core::algorithms::{grid_removal, histogram, interpolate, sample_pixel};
use wasm_bindgen::prelude::*;

/// `interpolateCurveOrdered`: `[x, y, anchor]` per sample, anchor 1 or 0.
#[wasm_bindgen(js_name = interpolateCurveOrdered)]
pub fn interpolate_curve_ordered(anchors: &[f64], spacing: f64) -> Vec<f64> {
    interpolate::interpolate_curve_ordered(&points(anchors), spacing)
        .iter()
        .flat_map(|s| [s.x, s.y, if s.anchor { 1.0 } else { 0.0 }])
        .collect()
}

fn bin_flat(b: &histogram::HistogramBin) -> [f64; 4] {
    [b.bin_start, b.bin_end, b.value, b.value_err.unwrap_or(f64::NAN)]
}

/// `binFromCorners`: `[binStart, binEnd, value, valueErr or NaN]`.
#[wasm_bindgen(js_name = binFromCorners)]
pub fn bin_from_corners(ax: f64, ay: f64, bx: f64, by: f64) -> Vec<f64> {
    bin_flat(&histogram::bin_from_corners(histogram::BinCorner { x: ax, y: ay }, histogram::BinCorner { x: bx, y: by })).to_vec()
}

/// `binsFromCorners`: each tuple as `[ax, ay, bx, by]`, a missing corner as NaN coordinates (`present` says which
/// corners exist: bit 0 the first, bit 1 the second). Four numbers per result, all NaN plus a 0 in `kept` for a
/// null bin.
#[wasm_bindgen(js_name = binsFromCorners)]
pub fn bins_from_corners(corners: &[f64], present: &[u8]) -> Vec<f64> {
    let tuples: Vec<Vec<Option<histogram::BinCorner>>> = corners
        .chunks_exact(4)
        .zip(present)
        .map(|(c, &p)| {
            vec![
                (p & 1 != 0).then_some(histogram::BinCorner { x: c[0], y: c[1] }),
                (p & 2 != 0).then_some(histogram::BinCorner { x: c[2], y: c[3] }),
            ]
        })
        .collect();
    histogram::bins_from_corners(&tuples)
        .iter()
        .flat_map(|b| match b {
            Some(b) => {
                let [s, e, v, err] = bin_flat(b);
                [1.0, s, e, v, err]
            }
            None => [0.0, f64::NAN, f64::NAN, f64::NAN, f64::NAN],
        })
        .collect()
}

/// `samplePixelRgb`: three channels, or empty where the TypeScript reads `undefined`.
#[wasm_bindgen(js_name = samplePixelRgb)]
pub fn sample_pixel_rgb(data: &[u8], width: usize, height: usize, x: f64, y: f64) -> Vec<f64> {
    sample_pixel::sample_pixel_rgb(&sample_pixel::PixelSource { data, width, height }, x, y).map(|c| c.to_vec()).unwrap_or_default()
}

/// `sampleInkRgb`: three channels, or empty where the TypeScript reads `undefined`.
#[wasm_bindgen(js_name = sampleInkRgb)]
pub fn sample_ink_rgb(data: &[u8], width: usize, height: usize, x: f64, y: f64, radius: i32) -> Result<Vec<f64>, JsError> {
    check::image(data, width, height)?;
    Ok(sample_pixel::sample_ink_rgb(&sample_pixel::PixelSource { data, width, height }, x, y, radius as i64)
        .map(|c| c.to_vec())
        .unwrap_or_default())
}

/// `removeGridLinesOp`: the new RGBA bytes.
#[wasm_bindgen(js_name = removeGridLinesOp)]
#[allow(clippy::too_many_arguments)]
pub fn remove_grid_lines_op(src: &[u8], width: usize, height: usize, gr: f64, gg: f64, gb: f64, rr: f64, rg: f64, rb: f64, tolerance: f64) -> Result<Vec<u8>, JsError> {
    check::image(src, width, height)?;
    Ok(grid_removal::remove_grid_lines_op(src, width, height, [gr, gg, gb], [rr, rg, rb], tolerance).data)
}

/// `hexToRGB`: three bytes, or empty for null.
#[wasm_bindgen(js_name = hexToRGB)]
pub fn hex_to_rgb(hex: &str) -> Vec<u8> {
    grid_removal::hex_to_rgb(hex).map(|c| c.to_vec()).unwrap_or_default()
}
