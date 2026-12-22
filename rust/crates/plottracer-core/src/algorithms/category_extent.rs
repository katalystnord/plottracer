//! Rust port of `algorithms/categoryExtent.ts`: the one answer to "are these two pieces the same bar?", shared
//! by `hatch_join` and `rule_join`. Both repair a bar the figure drew something across in a dropped color, and
//! they once carried private copies of this test and its constant under comments claiming it was shared.

use super::blob_detect::Blob;

/// How much of the wider box's category extent two pieces must share before they are called one bar.
///
/// A fraction, not a pixel count, so it means the same on a 900px figure and a 4000px one. The tenth of slack is
/// for the anti-aliased column or two lost at the cut. Tight on purpose: joining two shapes that are not one bar
/// makes a reading that never existed.
pub const SAME_CATEGORY_OVERLAP: f64 = 0.9;

/// Which way the bars run, from the caller's own category axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryAxis {
    X,
    Y,
}

impl CategoryAxis {
    /// `"x"` or `"y"`, the TypeScript's spelling.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            _ => None,
        }
    }
}

/// The four box edges named by what they MEAN rather than by x and y, which is why one set of rules serves
/// vertical and horizontal bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtentReaders {
    pub category_axis: CategoryAxis,
}

/// The readers for `category_axis`.
pub fn extent_readers(category_axis: CategoryAxis) -> ExtentReaders {
    ExtentReaders { category_axis }
}

impl ExtentReaders {
    pub fn value_lo(&self, b: &Blob) -> f64 {
        if self.category_axis == CategoryAxis::X { b.bbox.min_y } else { b.bbox.min_x }
    }
    pub fn value_hi(&self, b: &Blob) -> f64 {
        if self.category_axis == CategoryAxis::X { b.bbox.max_y } else { b.bbox.max_x }
    }
    pub fn cat_lo(&self, b: &Blob) -> f64 {
        if self.category_axis == CategoryAxis::X { b.bbox.min_x } else { b.bbox.min_y }
    }
    pub fn cat_hi(&self, b: &Blob) -> f64 {
        if self.category_axis == CategoryAxis::X { b.bbox.max_x } else { b.bbox.max_y }
    }
}

/// Do these two occupy the same slice of the category axis?
pub fn same_category_extent(a: &Blob, b: &Blob, category_axis: CategoryAxis) -> bool {
    use super::segment_fill::{js_max, js_min};
    let r = extent_readers(category_axis);
    let overlap = js_min(r.cat_hi(a), r.cat_hi(b)) - js_max(r.cat_lo(a), r.cat_lo(b));
    let widest = js_max(r.cat_hi(a) - r.cat_lo(a), r.cat_hi(b) - r.cat_lo(b));
    widest > 0.0 && overlap / widest >= SAME_CATEGORY_OVERLAP
}
