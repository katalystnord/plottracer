//! Rust port of `engine/barGlyph.ts`: a captured bar's own mark, drawn down to the figure's common origin.
//!
//! Unlike the histogram bin's staple it reaches the baseline: for a Bar the origin is DECLARED by the user and the
//! value is measured from it, so drawing down to it is the measurement made visible. A bar whose ink stops well
//! above the drawn foot then tells the user, without a sentence, that they may want a Span chart. Not for a stack:
//! a stacked segment sits on the one below it, and a leg to the baseline would misstate what was measured.

pub use crate::histogram_glyph::{GlyphSegment, Point2D};

fn seg(fx: f64, fy: f64, tx: f64, ty: f64) -> GlyphSegment {
    GlyphSegment { from: Point2D { x: fx, y: fy }, to: Point2D { x: tx, y: ty } }
}

/// The bar between two captured corners as a staple standing on the origin: the span across the far corners and
/// a leg from each end down to the baseline pixel. Open at the bottom, so the figure's own bar stays readable and
/// the baseline is not drawn twice.
///
/// `baseline_at_pixel` is the origin's pixel along the VALUE direction; `rotated` means the categories run down
/// the side, so the staple lies on its side. A non-finite baseline draws nothing.
pub fn compute_bar_glyph(a: Point2D, b: Point2D, baseline_at_pixel: f64, rotated: bool) -> Vec<GlyphSegment> {
    if !baseline_at_pixel.is_finite() {
        return Vec::new();
    }
    if rotated {
        // The far end is the one further from the origin in PIXELS: both corners are read on the same axis, so
        // this is a drawing question; the reading's sign lives in data space.
        let far = if (a.x - baseline_at_pixel).abs() >= (b.x - baseline_at_pixel).abs() { a.x } else { b.x };
        return vec![
            seg(far, a.y, far, b.y),
            seg(far, a.y, baseline_at_pixel, a.y),
            seg(far, b.y, baseline_at_pixel, b.y),
        ];
    }
    let far = if (a.y - baseline_at_pixel).abs() >= (b.y - baseline_at_pixel).abs() { a.y } else { b.y };
    vec![seg(a.x, far, b.x, far), seg(a.x, far, a.x, baseline_at_pixel), seg(b.x, far, b.x, baseline_at_pixel)]
}
