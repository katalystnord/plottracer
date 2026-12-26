//! Rust port of `algorithms/categoryAxisFromFragments.ts`: read the CATEGORY AXIS off a figure's own fragments.
//!
//! `join_across_hatch` needs to know which way the categories run, and a histogram (or a bar chart extracted
//! before its calibration walk is done) has nothing to declare it with.
//!
//! The rule is a fact about hatches, not a heuristic: every slab of a shredded bar is a slice of the same
//! rectangle, so all carry that bar's two edges across it, while read the wrong way round each slab has its own
//! band. The correct axis is the one with FEWER DISTINCT PERPENDICULAR EXTENTS, and the ratio of the two counts
//! is the confidence. (The tightest shared baseline was tried first and refuted: a hatch out-votes the baseline.)
//!
//! It refuses rather than guessing. A wrong axis is inert where there are no fragments to join, which is why a
//! refusal costs little; a defaulted one cost real bars on published figures.

/// A detected fragment's bounding box, in image pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FragmentBox {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// How decisive the reading must be before it is used at all. Chosen against the real-figure control (PMC split
/// 4, confirmed on the held-out split 5), not the hatched corpus it helps; and above 1.91, the ratio of the PMC
/// figure a defaulted axis took from 21 bars to 9.
pub const MIN_EXTENT_RATIO: f64 = 3.0;

/// Fewer fragments than this cannot show a repeat, so they are not evidence.
pub const MIN_FRAGMENTS: usize = 4;

/// How far apart two fragment edges may sit and still be the same edge: half a percent of the smaller dimension,
/// so a chart reads the same at two resolutions, with a floor of 2px for anti-aliasing wobble.
pub fn fragment_edge_tolerance_px(width: f64, height: f64) -> f64 {
    use super::segment_fill::{js_max, js_min, js_round};
    js_max(2.0, js_round(0.005 * js_min(width, height)))
}

/// A decisive reading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasuredCategoryAxis {
    pub category_axis: super::category_extent::CategoryAxis,
    /// The larger count over the smaller.
    pub ratio: f64,
    /// Distinct extents across the chosen axis.
    pub distinct_along_category: usize,
    /// Distinct extents across the other, losing, reading.
    pub distinct_across: usize,
}

/// How many distinct extents the fragments have across `x` (or y): greedy first-match clustering, since the
/// question is only how many DIFFERENT extents there are.
fn distinct_extents(boxes: &[FragmentBox], along_x: bool, tol_px: f64) -> usize {
    let mut seen: Vec<(f64, f64)> = Vec::new();
    for b in boxes {
        let (l, h) = if along_x { (b.min_x, b.max_x) } else { (b.min_y, b.max_y) };
        if !seen.iter().any(|&(sl, sh)| (sl - l).abs() <= tol_px && (sh - h).abs() <= tol_px) {
            seen.push((l, h));
        }
    }
    seen.len()
}

/// Which way the categories run, or `None` when the fragments do not say (too few, or neither reading decisive).
/// A refusal means "do nothing", never a default. `tol_px` is how far apart two edges may sit and be one edge.
pub fn measure_category_axis_from_fragments(boxes: &[FragmentBox], tol_px: f64) -> Option<MeasuredCategoryAxis> {
    use super::category_extent::CategoryAxis;
    if boxes.len() < MIN_FRAGMENTS {
        return None;
    }
    let as_x = distinct_extents(boxes, true, tol_px);
    let as_y = distinct_extents(boxes, false, tol_px);
    if as_x == 0 || as_y == 0 {
        return None;
    }
    let ratio = as_x.max(as_y) as f64 / as_x.min(as_y) as f64;
    if ratio < MIN_EXTENT_RATIO {
        return None;
    }
    // Categories run along the axis whose extent the fragments SHARE: the one with fewer distinct values.
    Some(MeasuredCategoryAxis {
        category_axis: if as_x <= as_y { CategoryAxis::X } else { CategoryAxis::Y },
        ratio,
        distinct_along_category: as_x.min(as_y),
        distinct_across: as_x.max(as_y),
    })
}
