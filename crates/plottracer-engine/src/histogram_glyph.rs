//! Rust port of `engine/histogramGlyph.ts`: the on-canvas staple that makes a captured histogram bin look like a
//! bin. Without it a bin renders as two unrelated dots, and the interval (the point of capturing a histogram) is
//! the one thing not visible.
//!
//! Also home of the engine's [`Point2D`] and [`GlyphSegment`], which the other glyph modules import from here so
//! a segment can be handed from one to another.

/// A position in image pixels: the core crate's type, so the engine and the algorithms share one.
pub use plottracer_core::algorithms::segment_fill::Point2D;

/// One straight stroke of a glyph, in image pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphSegment {
    pub from: Point2D,
    pub to: Point2D,
}

/// Length of the downward edge ticks, image pixels: short enough not to bury the bar, long enough to read as an
/// edge.
pub const EDGE_TICK: f64 = 12.0;

fn seg(fx: f64, fy: f64, tx: f64, ty: f64) -> GlyphSegment {
    GlyphSegment { from: Point2D { x: fx, y: fy }, to: Point2D { x: tx, y: ty } }
}

/// A bin drawn as a staple: the top span between the two captured corners, plus a short tick dropping at each
/// edge.
///
/// Deliberately not a rectangle down to the baseline: the bar's foot is not captured and need not be at y=0, so
/// drawing it would assert something the data does not say. Corners come in click order.
pub fn compute_bin_glyph(a: Point2D, b: Point2D) -> Vec<GlyphSegment> {
    vec![seg(a.x, a.y, b.x, b.y), seg(a.x, a.y, a.x, a.y + EDGE_TICK), seg(b.x, b.y, b.x, b.y + EDGE_TICK)]
}
