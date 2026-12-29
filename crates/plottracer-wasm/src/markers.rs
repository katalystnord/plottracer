//! Bindings for spiderTrace, challengeScore, markerShape and markerFit.

use crate::check;
use crate::marshal::IndexTest;
use plottracer_core::algorithms::challenge_score::{self as cs, AxisRanges, Pt, RoundScore, ScoreFamily};
use plottracer_core::algorithms::marker_fit::{self as mf, AsBlobPixels, BlobPixels, FittedMarker, MarkerTemplate};
use plottracer_core::algorithms::marker_shape::{self as ms, MarkerShape};
use plottracer_core::algorithms::spider_trace::{self as st, SpiderTraceOptions, SpokeRay};
use wasm_bindgen::prelude::*;

/// `traceSpiderAlongSpokes`: spokes as `[ux, uy, lengthPx]` each, options `[overshoot, step, minRunPx,
/// ignoreCentrePx, crossingMaxFraction]` NaN for the default. Answers, per spoke, `[index, atPx or NaN, reason,
/// runCount]` (reason 0 none, 1 none-found, 2 ambiguous, 3 clipped) then `[fromPx, toPx, atPx]` per run.
#[wasm_bindgen(js_name = traceSpiderAlongSpokes)]
pub fn trace_spider_along_spokes(mask: &[u8], width: usize, height: usize, ox: f64, oy: f64, spokes: &[f64], opts: &[f64]) -> Result<Vec<f64>, JsError> {
    check::mask(mask, width, height)?;
    let opts: [f64; 5] = check::first(opts, "tracing options")?;
    let d = SpiderTraceOptions::default();
    let or = |v: f64, dflt: f64| if v.is_nan() { dflt } else { v };
    let options = SpiderTraceOptions {
        overshoot: or(opts[0], d.overshoot),
        step: or(opts[1], d.step),
        min_run_px: or(opts[2], d.min_run_px),
        ignore_centre_px: or(opts[3], d.ignore_centre_px),
        crossing_max_fraction: or(opts[4], d.crossing_max_fraction),
        ..d
    };
    let rays: Vec<SpokeRay> = spokes.chunks_exact(3).map(|s| SpokeRay { ux: s[0], uy: s[1], length_px: s[2] }).collect();
    let mut out = Vec::new();
    for c in st::trace_spider_along_spokes(mask, width, height, (ox, oy), &rays, &options) {
        let reason = match c.reason {
            None => 0.0,
            Some(st::SpokeReason::NoneFound) => 1.0,
            Some(st::SpokeReason::Ambiguous) => 2.0,
            Some(st::SpokeReason::Clipped) => 3.0,
        };
        out.extend_from_slice(&[c.index as f64, c.at_px.unwrap_or(f64::NAN), reason, c.runs.len() as f64]);
        for r in &c.runs {
            out.extend_from_slice(&[r.from_px, r.to_px, r.at_px]);
        }
    }
    Ok(out)
}

fn pts(xy: &[f64]) -> Vec<Pt> {
    xy.chunks_exact(2).map(|p| Pt { x: p[0], y: p[1] }).collect()
}

/// Series of points as their point counts and the points concatenated.
fn series(counts: &[u32], xy: &[f64]) -> Result<Vec<Vec<Pt>>, JsError> {
    Ok(check::pieces(counts.iter().map(|&n| n as usize), 2, xy, "list of points")?.into_iter().map(pts).collect())
}

/// Lists of numbers as their lengths and the numbers concatenated.
fn lists(counts: &[u32], flat: &[f64]) -> Result<Vec<Vec<f64>>, JsError> {
    Ok(check::pieces(counts.iter().map(|&n| n as usize), 1, flat, "list of numbers")?.into_iter().map(<[f64]>::to_vec).collect())
}

/// A round's score: `[rawSeconds, penaltySeconds, adjustedSeconds, matchedCount, misses, extras, meanErrorFrac,
/// errorSeconds, coverageSeconds, missSeconds, extraSeconds]`.
fn score_flat(s: &RoundScore) -> Vec<f64> {
    let b = &s.breakdown;
    vec![
        s.raw_seconds,
        s.penalty_seconds,
        s.adjusted_seconds,
        b.matched_count as f64,
        b.misses as f64,
        b.extras as f64,
        b.mean_error_frac,
        b.error_seconds,
        b.coverage_seconds,
        b.miss_seconds,
        b.extra_seconds,
    ]
}

/// `interpY`: one number, or empty for null.
#[wasm_bindgen(js_name = interpY)]
pub fn interp_y(sorted_by_x: &[f64], x: f64) -> Vec<f64> {
    cs::interp_y(&pts(sorted_by_x), x).map_or(vec![], |y| vec![y])
}

#[wasm_bindgen(js_name = scoreRound)]
#[allow(clippy::too_many_arguments)]
pub fn score_round(family: &str, user_counts: &[u32], user: &[f64], truth_counts: &[u32], truth: &[f64], x_range: f64, y_range: f64, raw_seconds: f64) -> Result<Vec<f64>, JsError> {
    let family = if family == "scatter" { ScoreFamily::Scatter } else { ScoreFamily::Curve };
    let ranges = AxisRanges { x_range, y_range };
    let truth = series(truth_counts, truth)?;
    if family == ScoreFamily::Curve && !user_counts.is_empty() && truth.iter().any(Vec::is_empty) {
        return Err(JsError::new("A true curve has no points, so nothing can be scored against it."));
    }
    Ok(score_flat(&cs::score_round(family, &series(user_counts, user)?, &truth, &ranges, raw_seconds)))
}

#[wasm_bindgen(js_name = scoreOrderedRound)]
pub fn score_ordered_round(user_counts: &[u32], user: &[f64], truth_counts: &[u32], truth: &[f64], value_range: f64, raw_seconds: f64) -> Result<Vec<f64>, JsError> {
    Ok(score_flat(&cs::score_ordered_round(&lists(user_counts, user)?, &lists(truth_counts, truth)?, value_range, raw_seconds)))
}

fn pixels(pix: &[f64]) -> Vec<i64> {
    pix.iter().map(|&p| p as i64).collect()
}

/// `markerShape`: `[size, fill, mass, area, ...reach]`, or empty for null.
#[wasm_bindgen(js_name = markerShape)]
pub fn marker_shape(pix: &[f64], w: f64) -> Vec<f64> {
    ms::marker_shape(&pixels(pix), w as i64).map_or(vec![], |s| {
        let mut out = vec![s.size, s.fill, s.mass, s.area as f64];
        out.extend(s.reach);
        out
    })
}

fn shape(f: &[f64]) -> Result<MarkerShape, JsError> {
    let [size, fill, mass, area, reach @ ..]: [f64; 4 + ms::DIRS] = check::first(f, "marker shape")?;
    Ok(MarkerShape { size, fill, mass, area: area as usize, reach: reach.to_vec() })
}

/// `markerDistance`: two shapes as `markerShape` answers them.
#[wasm_bindgen(js_name = markerDistance)]
pub fn marker_distance(a: &[f64], b: &[f64]) -> Result<f64, JsError> {
    Ok(ms::marker_distance(&shape(a)?, &shape(b)?))
}

/// `templateOf`: the offsets flat, `[dx, dy]` each.
#[wasm_bindgen(js_name = templateOf)]
pub fn template_of(pix: &[f64], w: f64) -> Vec<f64> {
    mf::template_of(&pixels(pix), w as i64).offsets.iter().flat_map(|&(x, y)| [x as f64, y as f64]).collect()
}

/// Templates as their offset counts and the offsets concatenated.
fn templates(counts: &[u32], offsets: &[f64]) -> Result<Vec<MarkerTemplate>, JsError> {
    Ok(check::pieces(counts.iter().map(|&n| n as usize), 2, offsets, "list of template offsets")?
        .into_iter()
        .map(|t| MarkerTemplate { offsets: t.chunks_exact(2).map(|o| (o[0] as i64, o[1] as i64)).collect() })
        .collect())
}

fn fitted_flat(f: &[FittedMarker]) -> Vec<f64> {
    f.iter().flat_map(|m| [m.x, m.y, m.template as f64]).collect()
}

/// `fitMarkers`: `[x, y, template]` per marker.
#[wasm_bindgen(js_name = fitMarkers)]
pub fn fit_markers(blob: &[f64], w: f64, counts: &[u32], offsets: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(fitted_flat(&mf::fit_markers(&pixels(blob), w as i64, &templates(counts, offsets)?)))
}

/// `splitBlob`: as `fitMarkers`, or undefined for null.
#[wasm_bindgen(js_name = splitBlob)]
pub fn split_blob(blob: &[f64], w: f64, counts: &[u32], offsets: &[f64], explained_share: f64) -> Result<Option<Vec<f64>>, JsError> {
    Ok(mf::split_blob(&pixels(blob), w as i64, &templates(counts, offsets)?, explained_share).map(|f| fitted_flat(&f)))
}

fn blob_pixels(f: &[f64]) -> Result<BlobPixels, JsError> {
    let [area, min_x, min_y, max_x, max_y] = check::first(f, "blob")?;
    Ok(BlobPixels { area, min_x, min_y, max_x, max_y })
}

/// `compactBlob`: the blob as `[area, minX, minY, maxX, maxY]`.
#[wasm_bindgen(js_name = compactBlob)]
pub fn compact_blob(b: &[f64], fill: bool) -> Result<bool, JsError> {
    Ok(mf::compact_blob(&blob_pixels(b)?, fill))
}

struct Indexed {
    px: BlobPixels,
    i: usize,
}

impl AsBlobPixels for Indexed {
    fn blob_pixels(&self) -> BlobPixels {
        self.px
    }
}

/// `typicalMarker`: blobs as `compactBlob` takes them, five numbers each, `keep` asked by index. Answers the
/// chosen blob's index, or -1 for null.
#[wasm_bindgen(js_name = typicalMarker)]
pub fn typical_marker(blobs: &[f64], keep: &IndexTest, least: usize) -> Result<i32, JsError> {
    let all: Vec<Indexed> = blobs.chunks_exact(5).enumerate().map(|(i, b)| Ok(Indexed { px: blob_pixels(b)?, i })).collect::<Result<_, JsError>>()?;
    Ok(mf::typical_marker(&all, |b| keep.test(b.i), least).map_or(-1, |b| b.i as i32))
}
