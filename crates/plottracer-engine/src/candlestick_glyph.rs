//! Rust port of `engine/candlestickGlyph.ts`: the overlay drawn after a candlestick's four marks, as the box plot's
//! is, with the same (value, cross) trick so one implementation covers both orientations.
//!
//! Direction is drawn, not just recorded: open and close are both body edges, so a wrong click order gives an
//! identical body, and filling a falling candle (the figure's own convention) is what makes the mistake visible.
//! `rising` here is still read off the record.

use crate::box_plot_glyph::{to_vc, to_xy, BoxPlotGlyphSegment, BoxPlotOrientation, Point2D};
use plottracer_core::algorithms::find_lines::geom::js;

/// Pixel positions of a completed candlestick tuple's four points, in Open, High, Low, Close order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandlestickPoints {
    pub open: Point2D,
    pub high: Point2D,
    pub low: Point2D,
    pub close: Point2D,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CandlestickGlyph {
    /// The wick and the body's outline, as plain lines.
    pub segments: Vec<BoxPlotGlyphSegment>,
    /// The body's four corners in draw order, so a falling candle can be filled.
    pub body: Vec<Point2D>,
    /// The body lies inside the low..high range, as a real candle's must. False is reported and drawn loudly,
    /// never refused or repaired.
    pub coherent: bool,
    /// The period closed above where it opened, in the axes' own value direction (not raw pixel y).
    pub rising: bool,
}

/// Half-width of the candle's body, image pixels: narrower than the box plot's 20, because a candlestick chart
/// packs many more periods across the figure.
pub const CANDLE_BODY_HALF: f64 = 12.0;

/// The wick, the body outline, and which way the period moved.
///
/// The body spans open to close and the wick low to high, with min/max so no ordering is assumed. The wick is two
/// stubs, above and below the body; an INCOHERENT candle (body outside its own wick) keeps one line straight
/// through instead, the one drawing that cannot be mistaken for a correct candle.
pub fn compute_candlestick_glyph(points: &CandlestickPoints, orientation: BoxPlotOrientation) -> CandlestickGlyph {
    let vert = orientation == BoxPlotOrientation::Vertical;
    let open = to_vc(points.open, vert);
    let high = to_vc(points.high, vert);
    let low = to_vc(points.low, vert);
    let close = to_vc(points.close, vert);

    // averaged, so a hand that wandered across the category still draws one upright candle
    let cross = (open.1 + high.1 + low.1 + close.1) / 4.0;
    let left = cross - CANDLE_BODY_HALF;
    let right = cross + CANDLE_BODY_HALF;

    let body_near = js::min(open.0, close.0);
    let body_far = js::max(open.0, close.0);
    let body = vec![
        to_xy(body_near, left, vert),
        to_xy(body_near, right, vert),
        to_xy(body_far, right, vert),
        to_xy(body_far, left, vert),
    ];

    let wick_near = js::min(low.0, high.0);
    let wick_far = js::max(low.0, high.0);
    let coherent = wick_near <= body_near && body_far <= wick_far;

    let mut segments: Vec<BoxPlotGlyphSegment> = if coherent {
        [
            BoxPlotGlyphSegment { from: to_xy(wick_near, cross, vert), to: to_xy(body_near, cross, vert) },
            BoxPlotGlyphSegment { from: to_xy(body_far, cross, vert), to: to_xy(wick_far, cross, vert) },
        ]
        .into_iter()
        // a candle that opened at its low or closed at its high draws no wick on that side, as the figure does
        .filter(|s| s.from.x != s.to.x || s.from.y != s.to.y)
        .collect()
    } else {
        vec![BoxPlotGlyphSegment { from: to_xy(wick_near, cross, vert), to: to_xy(wick_far, cross, vert) }]
    };
    for i in 0..4 {
        segments.push(BoxPlotGlyphSegment { from: body[i], to: body[(i + 1) % 4] });
    }

    // vertical: value runs up the figure while pixel y runs down, so a rising candle closes at a smaller y
    let rising = if vert { close.0 < open.0 } else { close.0 > open.0 };

    CandlestickGlyph { segments, body, coherent, rising }
}
