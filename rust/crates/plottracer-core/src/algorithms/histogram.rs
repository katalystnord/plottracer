//! Rust port of `algorithms/histogram.ts`: histogram bin geometry.
//!
//! A bin is an INTERVAL plus a magnitude, a different target from a bar (a category plus a magnitude) and from
//! an XY point (no extent). The user clicks a bar's two top corners: both edges come from their x, the height
//! from their y, which survives bins that do not tile the axis and keeps each bin independent.
//!
//! True edges are the point: a record of centers cannot say how wide a bin is unless every bin is the same
//! width, so it cannot regenerate the figure it came from.

/// One captured top corner of a bar, in DATA space (already through the axes), not pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BinCorner {
    pub x: f64,
    pub y: f64,
}

/// One bin: the interval `[bin_start, bin_end)` and its magnitude. `value_err` is part of the record before
/// anything writes it (Poisson or replicate spread per bin), because adding an error field after data has been
/// exported is the expensive, migration-shaped failure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistogramBin {
    pub bin_start: f64,
    pub bin_end: f64,
    pub value: f64,
    pub value_err: Option<f64>,
}

/// A bin from a bar's two top corners, in either click order: ordered by x (a NaN x keeps `b` first, as the
/// TypeScript's `a.x <= b.x` test does), the height the mean of the two y, which halves the click error.
/// Assumes a vertical histogram.
pub fn bin_from_corners(a: BinCorner, b: BinCorner) -> HistogramBin {
    let (left, right) = if a.x <= b.x { (a, b) } else { (b, a) };
    HistogramBin { bin_start: left.x, bin_end: right.x, value: (left.y + right.y) / 2.0, value_err: None }
}

/// Captured corner pairs as bins, preserving order and length. A tuple without both of its first two corners
/// placed yields `None` at its own index rather than being dropped, so a half-captured bin can still show as a
/// partial table row; the order is capture order, never re-sorted.
pub fn bins_from_corners(tuples: &[Vec<Option<BinCorner>>]) -> Vec<Option<HistogramBin>> {
    tuples
        .iter()
        .map(|corners| match (corners.first().copied().flatten(), corners.get(1).copied().flatten()) {
            (Some(a), Some(b)) => Some(bin_from_corners(a, b)),
            _ => None,
        })
        .collect()
}
