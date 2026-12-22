//! Bindings for gridDetect and heatmapRead.

use crate::check;
use crate::color::scale;
use crate::marshal::Axes2;
use plottracer_core::algorithms::color_bar::Point2D;
use plottracer_core::algorithms::grid_detect::{self, DetectDividersOptions, DividerCandidate, ScanAxis};
use plottracer_core::algorithms::heatmap_read::{self, PixelProjector, ReadHeatmapOptions};
use wasm_bindgen::prelude::*;

fn candidates(flat: &[f64]) -> Vec<DividerCandidate> {
    flat.chunks_exact(2).map(|c| DividerCandidate { position: c[0], strength: c[1] }).collect()
}

/// `detectDividers`'s result: the candidates `[position, strength]` flat, and the profile.
#[wasm_bindgen]
pub struct DividerScan {
    candidates: Vec<f64>,
    profile: Vec<f64>,
}

#[wasm_bindgen]
impl DividerScan {
    #[wasm_bindgen(getter)]
    pub fn candidates(&self) -> Vec<f64> {
        self.candidates.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn profile(&self) -> Vec<f64> {
        self.profile.clone()
    }
}

/// `detectDividers`: the box's four corners flat, `axis` "x" or "y", options `[crossSamples, mergeWithin,
/// minStrength]` with NaN for the default.
#[wasm_bindgen(js_name = detectDividers)]
pub fn detect_dividers(src: &[u8], width: usize, height: usize, corners: &[f64], axis: &str, opts: &[f64]) -> Result<DividerScan, JsError> {
    check::image(src, width, height)?;
    let corners: [f64; 8] = check::first(corners, "plot box")?;
    let opts: [f64; 3] = check::first(opts, "divider options")?;
    let p = |i: usize| Point2D { x: corners[2 * i], y: corners[2 * i + 1] };
    let opt = |v: f64| (!v.is_nan()).then_some(v);
    let options = DetectDividersOptions { cross_samples: opt(opts[0]), merge_within: opt(opts[1]), min_strength: opt(opts[2]) };
    let axis = if axis == "y" { ScanAxis::Y } else { ScanAxis::X };
    let r = grid_detect::detect_dividers(src, width, height, &[p(0), p(1), p(2), p(3)], axis, &options);
    Ok(DividerScan { candidates: r.candidates.iter().flat_map(|c| [c.position, c.strength]).collect(), profile: r.profile })
}

/// `reconcileWithCount`: `[agrees, found, expected, missing]`.
#[wasm_bindgen(js_name = reconcileWithCount)]
pub fn reconcile_with_count(c: &[f64], expected_cells: f64) -> Vec<f64> {
    let r = grid_detect::reconcile_with_count(&candidates(c), expected_cells);
    vec![if r.agrees { 1.0 } else { 0.0 }, r.found as f64, r.expected as f64, r.missing as f64]
}

/// `proposeDividers`: the dividers, or undefined for null.
#[wasm_bindgen(js_name = proposeDividers)]
pub fn propose_dividers(c: &[f64], expected_cells: f64) -> Option<Vec<f64>> {
    grid_detect::propose_dividers(&candidates(c), expected_cells)
}

#[wasm_bindgen(js_name = proposeAllDividers)]
pub fn propose_all_dividers(c: &[f64]) -> Vec<f64> {
    grid_detect::propose_all_dividers(&candidates(c))
}

struct Projector<'a>(&'a Axes2);

impl PixelProjector for Projector<'_> {
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D {
        let p = self.0.to_pixel(x, y);
        Point2D { x: p.first().copied().unwrap_or(f64::NAN), y: p.get(1).copied().unwrap_or(f64::NAN) }
    }
}

/// Numbers per cell reading in `readHeatmap`'s answer.
const READING_STRIDE: usize = 15;

/// `readHeatmap`: the scale as colorScale's bindings take it, options `[inset, maxSamplesPerAxis, tolerance]` NaN
/// for the default. Answers undefined for null, else fifteen numbers per cell: col, row, xMin, xMax, yMin, yMax,
/// xCentre, yCentre, r, g, b, hasValue, value, uniformity, samples.
#[wasm_bindgen(js_name = readHeatmap)]
#[allow(clippy::too_many_arguments)]
pub fn read_heatmap(
    src: &[u8],
    width: usize,
    height: usize,
    axes: &Axes2,
    x_dividers: &[f64],
    y_dividers: &[f64],
    samples: &[f64],
    geometry: &[f64],
    log: bool,
    opts: &[f64],
) -> Result<Option<Vec<f64>>, JsError> {
    check::image(src, width, height)?;
    let opts: [f64; 3] = check::first(opts, "heatmap options")?;
    if !opts[1].is_nan() {
        check::room::<[f64; 3]>((opts[1] * opts[1]).min(f64::MAX), "samples per cell")?; // endless is too many as well
    }
    let opt = |v: f64| (!v.is_nan()).then_some(v);
    let options = ReadHeatmapOptions { inset: opt(opts[0]), max_samples_per_axis: opt(opts[1]), tolerance: opt(opts[2]) };
    let s = scale(samples, geometry, log)?;
    let Some(cells) = heatmap_read::read_heatmap(src, width, height, &Projector(axes), x_dividers, y_dividers, &s, &options) else { return Ok(None) };
    let mut out = Vec::with_capacity(cells.len() * READING_STRIDE);
    for c in &cells {
        out.extend_from_slice(&[
            c.col as f64,
            c.row as f64,
            c.x_min,
            c.x_max,
            c.y_min,
            c.y_max,
            c.x_centre,
            c.y_centre,
            c.rgb[0],
            c.rgb[1],
            c.rgb[2],
            if c.value.is_some() { 1.0 } else { 0.0 },
            c.value.unwrap_or(f64::NAN),
            c.uniformity,
            c.samples as f64,
        ]);
    }
    Ok(Some(out))
}
