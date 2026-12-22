//! Rust port of `engine/boxPlotGlyph.ts`: pure geometry for the box-and-whisker glyph, in image pixels.
//!
//! Everything is computed in abstract (value, cross) coordinates so one implementation covers both orientations:
//! vertical (value along pixel y, category along pixel x) and horizontal (the other way round).

pub use crate::histogram_glyph::Point2D;

/// The TypeScript declares a structurally identical `{from, to}`; here it is the one engine segment type.
pub type BoxPlotGlyphSegment = crate::histogram_glyph::GlyphSegment;

/// Pixel positions of a completed box-plot tuple's five points, in Whisker Lo, Q1, Median, Q3, Whisker Hi order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxPlotPoints {
    pub min: Point2D,
    pub q1: Point2D,
    pub median: Point2D,
    pub q3: Point2D,
    pub max: Point2D,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxPlotOrientation {
    Vertical,
    Horizontal,
}

impl BoxPlotOrientation {
    pub fn code(self) -> &'static str {
        match self {
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
        }
    }
}

/// Half-width of the box, image pixels.
pub const BOX_HALF: f64 = 20.0;
/// Half-width of the end caps, image pixels.
pub const CAP_HALF: f64 = 10.0;

/// (value, cross) of a pixel position for an orientation.
pub(crate) fn to_vc(p: Point2D, vertical: bool) -> (f64, f64) {
    if vertical { (p.y, p.x) } else { (p.x, p.y) }
}

/// The pixel position of a (value, cross) pair.
pub(crate) fn to_xy(v: f64, c: f64, vertical: bool) -> Point2D {
    if vertical { Point2D { x: c, y: v } } else { Point2D { x: v, y: c } }
}

/// The nine segments of a box-and-whisker glyph: two whiskers, two end caps, four box sides and the median line.
pub fn compute_box_plot_glyph(points: &BoxPlotPoints, orientation: BoxPlotOrientation) -> Vec<BoxPlotGlyphSegment> {
    let vert = orientation == BoxPlotOrientation::Vertical;
    let min = to_vc(points.min, vert);
    let q1 = to_vc(points.q1, vert);
    let median = to_vc(points.median, vert);
    let q3 = to_vc(points.q3, vert);
    let max = to_vc(points.max, vert);
    let cross = (min.1 + q1.1 + median.1 + q3.1 + max.1) / 5.0;

    let mut segments = Vec::with_capacity(9);
    let mut line = |v1: f64, c1: f64, v2: f64, c2: f64| {
        segments.push(BoxPlotGlyphSegment { from: to_xy(v1, c1, vert), to: to_xy(v2, c2, vert) });
    };

    // whiskers (box edge to min/max) and end caps
    line(min.0, cross, q1.0, cross);
    line(q3.0, cross, max.0, cross);
    line(min.0, cross - CAP_HALF, min.0, cross + CAP_HALF);
    line(max.0, cross - CAP_HALF, max.0, cross + CAP_HALF);

    // the box: four sides between Q1 and Q3
    line(q1.0, cross - BOX_HALF, q1.0, cross + BOX_HALF);
    line(q1.0, cross + BOX_HALF, q3.0, cross + BOX_HALF);
    line(q3.0, cross + BOX_HALF, q3.0, cross - BOX_HALF);
    line(q3.0, cross - BOX_HALF, q1.0, cross - BOX_HALF);

    // the median line
    line(median.0, cross - BOX_HALF, median.0, cross + BOX_HALF);

    segments
}
