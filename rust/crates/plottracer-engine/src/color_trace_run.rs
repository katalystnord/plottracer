//! Rust port of `engine/colorTraceRun.ts`: the color-trace policy on top of `algorithms::color_filter` and
//! `algorithms::segment_fill`. Segment Fill follows CONNECTED pixels from one click; this selects EVERY pixel of
//! the curve's color, so a dashed, marker-only or crossed curve traces in one pass. Both end in the same
//! recording pipeline: one point per run per column, walked into curve order, subsampled.

use plottracer_core::algorithms::color_filter::{color_filter, ColorFilterMode, FilterRegion, Rgb};
use plottracer_core::algorithms::segment_fill::{order_by_nearest_neighbour, points_from_column_runs, subsample, Point2D, DEFAULT_RUN_GAP};

#[derive(Clone, Debug, PartialEq)]
pub struct ColorTraceSuccess {
    pub points: Vec<Point2D>,
    /// Matched-pixel count (before ordering and subsampling), for UI feedback.
    pub matched: usize,
}

const MIN_MATCHED_PIXELS: usize = 3;
pub const DEFAULT_MAX_POINTS: usize = 500;

pub const NO_MATCH: &str = "No pixels matched that colour. Repick the curve colour, or raise the tolerance.";

/// Trace a curve by color: `target` from the eyedropper, `tolerance` a Euclidean RGB distance, `mode`
/// foreground (near the color) or background (everything but it), `region` an optional plot-box restriction.
/// Refuses with a message when too few pixels match, rather than adding a near-empty trace.
pub fn run_color_trace(
    data: &[u8],
    width: usize,
    height: usize,
    target: Rgb,
    tolerance: f64,
    mode: ColorFilterMode,
    region: Option<&FilterRegion>,
    max_points: usize,
) -> Result<ColorTraceSuccess, String> {
    let f = color_filter(data, width, height, target, tolerance, mode, region);
    if f.count < MIN_MATCHED_PIXELS {
        return Err(NO_MATCH.to_string());
    }
    let runs = points_from_column_runs(&f.mask, width, height, DEFAULT_RUN_GAP);
    let ordered = order_by_nearest_neighbour(&runs);
    let points = subsample(&ordered, max_points);
    Ok(ColorTraceSuccess { points, matched: f.count })
}

/// Sum of channel differences above which a picked color counts as a different curve. Deliberately generous:
/// an eyedropper one pixel off an anti-aliased edge picks a slightly different value for the same ink, and
/// nagging about that would be the false positive that kills the offer.
pub const NEW_COLOUR_DISTANCE: f64 = 90.0;

/// Do this series' existing readings come from a DIFFERENT color than the one about to be traced? Tracing a
/// second color into one series is the commonest way to ruin a grouped bar chart, so the offer of a new series
/// belongs at the gesture. Measured from what is recorded: a trace adopts its color onto its series, so the
/// series' swatch is the color that produced its readings. Quiet for an empty series and for a re-trace of the
/// same color.
pub fn tracing_a_different_colour(series_colour: [f64; 3], target: [f64; 3], point_count: usize) -> bool {
    if point_count == 0 {
        return false;
    }
    let apart = (series_colour[0] - target[0]).abs() + (series_colour[1] - target[1]).abs() + (series_colour[2] - target[2]).abs();
    apart > NEW_COLOUR_DISTANCE
}

/// Should picking a color set the active series' color at once? Only while the series is empty: adopting a
/// picked color onto a series that holds readings would overwrite the very evidence
/// [`tracing_a_different_colour`] measures from, and its offer would never appear again.
pub fn picked_colour_adopts(point_count: usize) -> bool {
    point_count == 0
}
