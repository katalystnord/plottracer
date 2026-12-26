//! Rust port of `engine/segmentFillRun.ts`: the Segment Fill click policy on top of `algorithms::segment_fill`.
//! Clamp the seed to the image, flood fill, refuse a near-empty fill rather than silently adding a trace of one
//! or two pixels, then order and subsample to at most `max_points`.

use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::segment_fill::{
    flood_fill_up_to, order_by_nearest_neighbour, points_from_column_runs, subsample, FillBounds, FloodFillResult, Point2D, DEFAULT_RUN_GAP, MAX_FILL_PX,
};

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentFillSuccess {
    pub points: Vec<Point2D>,
    /// The raw flood-fill pixel count before ordering and subsampling, for UI feedback.
    pub filled: usize,
}

/// A rectangle in image pixels (the data area).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

const MIN_FILLED_PIXELS: usize = 3;
pub const DEFAULT_MAX_POINTS: usize = 500;

pub const OUTSIDE_DATA_AREA: &str = "That click is outside the data area. Fill a region reads only inside it: click the curve inside the box, or move the data area\u{2019}s corners on the calibration card.";
pub const NO_CURVE: &str = "No curve found at the clicked point. Try clicking closer to the curve, or increase the threshold.";

/// Runs a Segment Fill trace from one seed click. The seed is in image pixels, not necessarily whole or inside
/// the image: it is rounded and clamped before any pixel is read. `region` (the data area) is where the fill may
/// spread; the whole image when None. The error is the message the user is shown.
pub fn run_segment_fill(
    data: &[u8],
    width: usize,
    height: usize,
    seed_x: f64,
    seed_y: f64,
    threshold: f64,
    max_points: usize,
    region: Option<Region>,
) -> Result<SegmentFillSuccess, String> {
    let result = filled_from(data, width, height, seed_x, seed_y, threshold, region, MAX_FILL_PX)?;
    // One point per run per column (both branches of a doubling-back curve survive), walked into curve order,
    // subsampled last so it thins a real curve rather than an arbitrary point cloud.
    let runs = points_from_column_runs(&result.mask, width, height, DEFAULT_RUN_GAP);
    let ordered = order_by_nearest_neighbour(&runs);
    let points = subsample(&ordered, max_points);
    Ok(SegmentFillSuccess { points, filled: result.filled })
}

/// The pixels of the region at a click, for its outline; refused as a trace from there would be.
pub fn fill_region(data: &[u8], width: usize, height: usize, seed_x: f64, seed_y: f64, threshold: f64, region: Option<Region>) -> Result<Vec<u8>, String> {
    filled_from(data, width, height, seed_x, seed_y, threshold, region, usize::MAX).map(|r| r.mask)
}

#[allow(clippy::too_many_arguments)]
fn filled_from(data: &[u8], width: usize, height: usize, seed_x: f64, seed_y: f64, threshold: f64, region: Option<Region>, most: usize) -> Result<FloodFillResult, String> {
    let sx = js::max(0.0, js::min(width as f64 - 1.0, js::round(seed_x)));
    let sy = js::max(0.0, js::min(height as f64 - 1.0, js::round(seed_y)));
    let bounds = region.map(|r| FillBounds {
        x0: r.x.ceil(),
        y0: r.y.ceil(),
        x1: (r.x + r.width).floor(),
        y1: (r.y + r.height).floor(),
    });
    if let Some(b) = bounds {
        if sx < b.x0 || sx >= b.x1 || sy < b.y0 || sy >= b.y1 {
            return Err(OUTSIDE_DATA_AREA.to_string());
        }
    }
    let result = flood_fill_up_to(data, width, height, sx as usize, sy as usize, threshold, bounds, most);
    if result.filled < MIN_FILLED_PIXELS {
        return Err(NO_CURVE.to_string());
    }
    Ok(result)
}
