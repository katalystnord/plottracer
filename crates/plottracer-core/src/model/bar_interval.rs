//! Rust port of `core/barInterval.ts`: a captured bar read as an INTERVAL, and the one measurement several
//! features need: does this bar's near end SIT on the baseline, within resolution?
//!
//! Not "was a baseline declared": a floating bar's value is an interval (Min/Max), not a quantity; stacked
//! segments and legend swatches legitimately do not touch the baseline; and "always use the span" is wrong too,
//! since a bar drawn down from zero to -20 has the value -20 while its span has lost the sign. The ends are read
//! off pixels, so "on the baseline" means within the figure's own resolution, never exactly equal.

use super::export_precision::{half_pixel_resolution, PixelReadableAxes};

/// The two measured ends of one bar, read as an interval rather than as a start and an end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarInterval {
    /// The lower end. Which corner was dragged first is the operator's hand, and the record does not keep it.
    pub min: f64,
    /// The upper end.
    pub max: f64,
    /// Whichever end lies nearer the baseline IN VALUE (never in pixels: `pixel_to_data` has already encoded
    /// orientation and direction).
    pub near: f64,
    /// The other end: the one a baseline-relative value is read at.
    pub far: f64,
    /// MEASURED: is `near` on the baseline, to within the figure's own resolution?
    pub on_baseline: bool,
}

/// How far from the baseline still counts as SITTING ON IT, in pixels.
///
/// One question, one tolerance: the bar detector already states this number (a bar's ink stops where it was
/// drawn, and the axis line, its stroke and anti-aliasing sit between the two), and the derived value must answer
/// the same question the same way. Measured: hand-clicked near ends on a 0..10 axis over 546 px read 0.03 to 0.05,
/// where half a pixel is 0.0092 and two pixels 0.0366; at half a pixel every ordinary bar read as floating.
pub const BASELINE_TOLERANCE_PX: f64 = 2.0;

/// Which of the two captured ends lies nearer the baseline in value (ties go to the first). Public so a caller
/// picks the PIXEL to measure resolution at by the same rule, rather than re-deriving it.
pub fn near_end_is_first(v1: f64, v2: f64, baseline: f64) -> bool {
    (v1 - baseline).abs() <= (v2 - baseline).abs()
}

/// Read one bar's two measured values as an interval against `baseline`. `resolution` is the tolerance for "sits
/// on"; a non-finite or non-positive one (a degenerate calibration) makes `on_baseline` false: an unanswerable
/// measurement must not read as a positive one. None when an end or the baseline is not finite.
pub fn bar_interval(v1: f64, v2: f64, baseline: f64, resolution: f64) -> Option<BarInterval> {
    if !v1.is_finite() || !v2.is_finite() || !baseline.is_finite() {
        return None;
    }
    let near_is_v1 = near_end_is_first(v1, v2, baseline);
    let near = if near_is_v1 { v1 } else { v2 };
    let far = if near_is_v1 { v2 } else { v1 };
    let usable = resolution.is_finite() && resolution > 0.0;
    Some(BarInterval {
        min: js_min(v1, v2),
        max: js_max(v1, v2),
        near,
        far,
        on_baseline: usable && (near - baseline).abs() <= resolution,
    })
}

/// `Math.min` for finite inputs, where -0 is below +0.
fn js_min(a: f64, b: f64) -> f64 {
    if a < b || (a == b && a.is_sign_negative()) { a } else { b }
}

fn js_max(a: f64, b: f64) -> f64 {
    if a > b || (a == b && a.is_sign_positive()) { a } else { b }
}

/// One captured end of a bar: its reading, and the pixel it was read at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarEnd {
    pub value: f64,
    pub px: f64,
    pub py: f64,
}

/// The seating measurement in one place, shared by the derived value and the bar table's "why no value", so the
/// two cannot answer differently. The tolerance is read at the near end's own pixel: that is the end the question
/// is about, and a log axis's resolution differs between the two ends of one bar.
pub fn bar_seating<A: PixelReadableAxes + ?Sized>(a: BarEnd, b: BarEnd, baseline: f64, axes: &A) -> Option<BarInterval> {
    let near = if near_end_is_first(a.value, b.value, baseline) { a } else { b };
    // `half_pixel_resolution` returns HALF a pixel, so a whole pixel is twice it.
    let half_px = half_pixel_resolution(axes, near.px, near.py).first().copied().unwrap_or(f64::NAN);
    bar_interval(a.value, b.value, baseline, half_px * 2.0 * BASELINE_TOLERANCE_PX)
}
