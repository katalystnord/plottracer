//! Bindings for segmentFill and blobDetect.

use crate::check;
use crate::marshal::{blobs, flat_points, opt, points, BlobList};
use plottracer_core::algorithms::{blob_detect, segment_fill};
use wasm_bindgen::prelude::*;

/// `floodFill`'s result.
#[wasm_bindgen]
pub struct FloodFillResult {
    mask: Vec<u8>,
    filled: usize,
}

#[wasm_bindgen]
impl FloodFillResult {
    #[wasm_bindgen(getter)]
    pub fn mask(&self) -> Vec<u8> {
        self.mask.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn filled(&self) -> usize {
        self.filled
    }
}

/// A JavaScript number as an index: anything that is not a whole number in range lands past the image.
fn index(v: f64) -> usize {
    if v >= 0.0 && v.fract() == 0.0 && v < usize::MAX as f64 { v as usize } else { usize::MAX }
}

/// `floodFill`: `bounds` is `[x0, y0, x1, y1]`, or empty for the whole image.
#[wasm_bindgen(js_name = floodFill)]
pub fn flood_fill(data: &[u8], width: usize, height: usize, seed_x: f64, seed_y: f64, threshold: f64, bounds: &[f64]) -> Result<FloodFillResult, JsError> {
    check::image(data, width, height)?;
    let bounds = (bounds.len() == 4).then(|| segment_fill::FillBounds { x0: bounds[0], y0: bounds[1], x1: bounds[2], y1: bounds[3] });
    let r = segment_fill::flood_fill(data, width, height, index(seed_x), index(seed_y), threshold, bounds);
    Ok(FloodFillResult { mask: r.mask, filled: r.filled })
}

#[wasm_bindgen(js_name = pointsFromColumnRuns)]
pub fn points_from_column_runs(mask: &[u8], width: usize, height: usize, gap: f64) -> Result<Vec<f64>, JsError> {
    check::mask(mask, width, height)?;
    Ok(flat_points(&segment_fill::points_from_column_runs(mask, width, height, gap)))
}

#[wasm_bindgen(js_name = nearestNeighbourOrder)]
pub fn nearest_neighbour_order(xy: &[f64]) -> Vec<u32> {
    segment_fill::nearest_neighbour_order(&points(xy)).into_iter().map(|i| i as u32).collect()
}

#[wasm_bindgen(js_name = orderByNearestNeighbour)]
pub fn order_by_nearest_neighbour(xy: &[f64]) -> Vec<f64> {
    flat_points(&segment_fill::order_by_nearest_neighbour(&points(xy)))
}

#[wasm_bindgen(js_name = bestInsertionIndex)]
pub fn best_insertion_index(xy: &[f64], qx: f64, qy: f64) -> u32 {
    segment_fill::best_insertion_index(&points(xy), segment_fill::Point2D { x: qx, y: qy }) as u32
}

/// `subsample` on `n` points, answered as the indices it keeps, so the bridge can return the caller's own point
/// objects (and the caller's own array when nothing is dropped) as the TypeScript does.
#[wasm_bindgen]
pub fn subsample(n: usize, max_points: f64) -> Result<Vec<u32>, JsError> {
    check::room::<segment_fill::Point2D>(n as f64, "points")?;
    let max = if max_points.is_nan() || max_points <= 0.0 { 0 } else { max_points.min(usize::MAX as f64) as usize };
    let stand_ins: Vec<segment_fill::Point2D> = (0..n).map(|i| segment_fill::Point2D { x: i as f64, y: 0.0 }).collect();
    Ok(segment_fill::subsample(&stand_ins, max).iter().map(|p| p.x as u32).collect())
}

/// `detectBlobs`: `min` and `max` NaN for the defaults.
#[wasm_bindgen(js_name = detectBlobs)]
pub fn detect_blobs(mask: &[u8], width: usize, height: usize, track_membership: bool, min_diameter: f64, max_diameter: f64) -> Result<BlobList, JsError> {
    check::mask(mask, width, height)?;
    let opts = blob_detect::BlobDetectOptions { track_membership, min_diameter: opt(min_diameter), max_diameter: opt(max_diameter) };
    Ok(BlobList::of(&blob_detect::detect_blobs(mask, width, height, opts)))
}

/// `markerCentres`: the blob as one `BLOB_STRIDE` record and its members; options NaN for the defaults.
#[wasm_bindgen(js_name = markerCentres)]
pub fn marker_centres(meta: &[f64], members: &[i32], width: usize, radius: f64, keep: f64, min_diameter: f64) -> Result<Vec<f64>, JsError> {
    let [blob] = &check::first(&blobs(meta, members)?, "blob list")?;
    let opts = blob_detect::MarkerCentresOptions { radius: opt(radius), keep: opt(keep), min_diameter: opt(min_diameter) };
    Ok(flat_points(&blob_detect::marker_centres(blob, width, opts)))
}
