//! Rust port of `algorithms/barSplit.ts`: splitting a merged run of bars at declared category dividers.
//!
//! Touching bars of one color flood into ONE blob and read as one oversized bar (the largest fixable limit on
//! the corpus, about 11 points of real-figure recall). The user declares where the categories divide and the run
//! is cut there. A declared divider, not a height tolerance: grouping columns by similar height keys the split on
//! the very quantity being measured, so it fails exactly for neighbors of similar height.
//!
//! The expected count governs when to stop and when to report a miss, never how far to relax until the count is
//! satisfied. Nothing here invents a bar to fill a band: a band with no ink comes back empty and says so.

use super::category_extent::CategoryAxis;
use super::hatch_join::sort_by_key_js;
use super::segment_fill::{js_max, js_min};

/// Ink in one column across the run, in the direction the VALUE is measured. `at` is the position along the
/// CATEGORY axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunColumn {
    pub at: f64,
    /// Nearest edge of the ink in the value direction (smallest coordinate).
    pub min: f64,
    /// Farthest edge (largest coordinate).
    pub max: f64,
}

/// One band's piece of the run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitPiece {
    /// The band, along the category axis.
    pub from: f64,
    pub to: f64,
    /// The INK's own extent along the category axis within the band. Not `from`/`to`: a bar is normally narrower
    /// than its band, and a piece boxed at the band edges misses the bar it describes. The band says where to
    /// cut; the ink says how wide the bar is.
    pub at_from: f64,
    pub at_to: f64,
    /// The value extent, the median of the band's columns. `None` only for a band with no columns at all, which
    /// `min_columns` 0 admits (the TypeScript then yields `undefined`).
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// How many ink columns it was measured from: a thin piece is worth doubting, and the caller can see it.
    pub columns: usize,
}

/// The result of [`split_run_at_dividers`].
#[derive(Debug, Clone, PartialEq)]
pub struct SplitReport {
    pub pieces: Vec<SplitPiece>,
    /// Bands, by index, that held no ink. Reported, never filled.
    pub empty_bands: Vec<usize>,
}

/// Options of [`split_run_at_dividers`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SplitOptions {
    /// Ink columns a band needs to count as a bar, default 2: a single column is as likely an anti-aliased edge
    /// bleeding across a slightly misplaced divider.
    pub min_columns: Option<usize>,
}

/// The median; even lengths take the LOWER middle, since an average of two columns is a value no column had.
/// `None` for an empty list.
fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sort_by_key_js(&mut sorted, |&v| v);
    if sorted.is_empty() {
        None
    } else {
        Some(sorted[(sorted.len() - 1) / 2])
    }
}

/// Cut a run of columns at `dividers` (ascending) and measure each piece on its own.
///
/// Each piece is measured by the MEDIAN of its columns, never the extreme: with two touching bars of different
/// heights, a divider a few pixels into the taller neighbor would drag the shorter bar's reading up to its
/// neighbor's. The median ignores a contaminated edge column, which is what makes tick placement an aid rather
/// than a measurement. Bands are half-open `[from, to)`, as `bandIndexForParam` assigns them, except the last,
/// which includes its closing divider so the run's final column is not lost.
pub fn split_run_at_dividers(columns: &[RunColumn], dividers: &[f64], options: SplitOptions) -> SplitReport {
    let min_columns = options.min_columns.unwrap_or(2);
    let mut pieces = Vec::new();
    let mut empty_bands = Vec::new();
    if dividers.len() < 2 {
        return SplitReport { pieces, empty_bands };
    }
    for band in 0..dividers.len() - 1 {
        let (from, to) = (dividers[band], dividers[band + 1]);
        let last = band == dividers.len() - 2;
        let in_band: Vec<&RunColumn> =
            columns.iter().filter(|c| c.at >= from && if last { c.at <= to } else { c.at < to }).collect();
        if in_band.len() < min_columns {
            empty_bands.push(band);
            continue;
        }
        let mins: Vec<f64> = in_band.iter().map(|c| c.min).collect();
        let maxs: Vec<f64> = in_band.iter().map(|c| c.max).collect();
        pieces.push(SplitPiece {
            from,
            to,
            at_from: in_band.iter().fold(f64::INFINITY, |m, c| js_min(m, c.at)),
            at_to: in_band.iter().fold(f64::NEG_INFINITY, |m, c| js_max(m, c.at)),
            min: median(&mins),
            max: median(&maxs),
            columns: in_band.len(),
        });
    }
    SplitReport { pieces, empty_bands }
}

/// The result of [`reconcile_with_expected`].
#[derive(Debug, Clone, PartialEq)]
pub struct ExpectationReport {
    pub expected: usize,
    pub found: usize,
    /// True when every declared category got a bar. Not "the counts match": counts agree when two bars land in
    /// one band and another is empty, the exact answer this exists to prevent.
    pub complete: bool,
    /// Bands that came back empty, so a caller can name them.
    pub empty_bands: Vec<usize>,
}

/// Check a split against the declared structure. This REPORTS; it does not retry, relax or fill. Takes only
/// the count of pieces found and the empty bands, structurally minimal on purpose: demanding a full report
/// pushed a caller into fabricating placeholder pieces.
pub fn reconcile_with_expected(found: usize, empty_bands: &[usize], expected: usize) -> ExpectationReport {
    ExpectationReport { expected, found, complete: empty_bands.is_empty(), empty_bands: empty_bands.to_vec() }
}

/// The per-column ink extents of a run, from the blob's OWN pixels (member indices in an image `width` wide),
/// sorted by `at`. From membership, not a bounding box: a box also reads any other same-colored ink inside it (a
/// legend swatch, a speck, a second bar), and where that covers half a band the median stops protecting. The
/// returned `min`/`max` are just the two ends, never "top" and "bottom".
pub fn run_columns_from_members(members: &[i32], width: usize, category_axis: CategoryAxis) -> Vec<RunColumn> {
    if width == 0 {
        return Vec::new();
    }
    let width = width as i64;
    let mut by_column: Vec<(i64, i64, i64)> = Vec::new();
    let mut index: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    for &p in members {
        let p = p as i64;
        let px = p % width;
        let py = (p - px) / width;
        let (at, across) = if category_axis == CategoryAxis::X { (px, py) } else { (py, px) };
        match index.get(&at) {
            None => {
                index.insert(at, by_column.len());
                by_column.push((at, across, across));
            }
            Some(&k) => {
                let e = &mut by_column[k];
                e.1 = e.1.min(across);
                e.2 = e.2.max(across);
            }
        }
    }
    by_column.sort_by_key(|e| e.0);
    by_column.into_iter().map(|(at, min, max)| RunColumn { at: at as f64, min: min as f64, max: max as f64 }).collect()
}
