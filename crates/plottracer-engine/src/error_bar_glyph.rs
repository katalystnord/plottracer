//! Rust port of `engine/errorBarGlyph.ts`: one whisker of a recorded error relation, the bar from a datum out to
//! its cap plus the tick across the cap.
//!
//! Required, not decorative: which datum a cap belongs to is resolved, not stored, and a cap attached to the
//! neighbouring point looks exactly like a correct one unless the resolution is drawn per point.

use crate::histogram_glyph::{GlyphSegment, Point2D};

/// Half-length of the cap tick, image pixels. Chosen to be legible against the datum's marker (a ring of radius
/// 7 plus crosshair arms); the inherited 8 made the cap disappear into the marker.
pub const CAP_HALF: f64 = 13.0;

/// One whisker with its two parts named: the bar takes the series' color and the cap is black, so the parts are a
/// contract rather than array positions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WhiskerShape {
    /// The bar from the datum out to the cap; zero length when the cap sits on its datum.
    pub bar: GlyphSegment,
    /// The tick across the cap, which IS the cap: there is no second object to drift away from it.
    pub cap: GlyphSegment,
}

/// The whisker from `datum` to `cap`. The tick is normal to the bar's own direction, so a rotated or skewed
/// calibration that leans the bar keeps the cap attached.
///
/// A cap on its datum (zero error, a claim of perfect certainty) still draws a horizontal tick, with an empty bar
/// beside it, so it is visible rather than nothing.
pub fn compute_whisker_glyph(datum: Point2D, cap: Point2D) -> WhiskerShape {
    let dx = cap.x - datum.x;
    let dy = cap.y - datum.y;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1e-9 {
        return WhiskerShape {
            bar: GlyphSegment { from: datum, to: datum },
            cap: GlyphSegment {
                from: Point2D { x: datum.x - CAP_HALF, y: datum.y },
                to: Point2D { x: datum.x + CAP_HALF, y: datum.y },
            },
        };
    }
    let nx = -dy / length;
    let ny = dx / length;
    WhiskerShape {
        bar: GlyphSegment { from: datum, to: cap },
        cap: GlyphSegment {
            from: Point2D { x: cap.x - nx * CAP_HALF, y: cap.y - ny * CAP_HALF },
            to: Point2D { x: cap.x + nx * CAP_HALF, y: cap.y + ny * CAP_HALF },
        },
    }
}
