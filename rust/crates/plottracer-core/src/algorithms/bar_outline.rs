//! Rust port of `algorithms/barOutline.ts`: measure a bar to the outside of its own OUTLINE.
//!
//! A stroked bar's outline is drawn in a color the trace does not match, so the fill stops just inside it and
//! the bar reads LOW (measured: six bars low by a mean of 0.99px, every one negative; to the stroke's outer edge
//! they read +0.01px, scattered). To the OUTER edge, not the stroke's center (which still reads -0.49px).
//!
//! Self-limiting, which is what lets it run on every bar ungated: an outline is DARKER than its fill, an
//! anti-aliased edge against paper is LIGHTER, so an unstroked bar measures a 0px band. And only the VALUE edges
//! move: a bar's width is not its datum, and stepping sideways walks toward its neighbors.

use super::category_extent::CategoryAxis;
use super::segment_fill::js_round;

/// The widest stroke still read as an outline rather than another object.
pub const MAX_OUTLINE_PX: usize = 3;

/// How much darker than the fill a pixel must be to be that fill's own stroke: a step DOWN from the fill, so a
/// pale bar with a gray stroke works like a navy bar with a black one.
const DARKER_THAN_FILL: f64 = 15.0;

/// A box in image pixels, `max` one past the last pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// Luminance at (x, y); NaN where the TypeScript would read past the pixels (a NaN coordinate).
fn luma_at(data: &[u8], width: usize, x: f64, y: f64) -> f64 {
    let i = (y * width as f64 + x) * 4.0;
    if !(i >= 0.0) || i.fract() != 0.0 || i as usize + 2 >= data.len() {
        return f64::NAN;
    }
    let i = i as usize;
    0.299 * data[i] as f64 + 0.587 * data[i + 1] as f64 + 0.114 * data[i + 2] as f64
}

/// How many pixels of stroke sit outside `from`, walking in `step`. Sampled at three places across the edge and
/// the median taken: one column can land on a hatch line, a label, or a break in the stroke. A band deeper than
/// a stroke is another object touching the bar, and absorbing it would invent extent, so it counts as none.
#[allow(clippy::too_many_arguments)]
fn stroke_depth(
    data: &[u8],
    width: usize,
    height: usize,
    from: f64,
    step: f64,
    across_lo: f64,
    across_hi: f64,
    vertical: bool,
    fill_luma: f64,
) -> usize {
    let span = across_hi - across_lo;
    if span <= 0.0 {
        return 0;
    }
    let mut depths: Vec<usize> = [0.25, 0.5, 0.75]
        .iter()
        .map(|f| {
            let across = js_round(across_lo + span * f);
            let mut depth = 0;
            for n in 1..=MAX_OUTLINE_PX + 1 {
                let along = from + step * n as f64;
                let (x, y) = if vertical { (across, along) } else { (along, across) };
                if x < 0.0 || y < 0.0 || x >= width as f64 || y >= height as f64 {
                    break;
                }
                if luma_at(data, width, x, y) >= fill_luma - DARKER_THAN_FILL {
                    break;
                }
                depth += 1;
            }
            depth
        })
        .collect();
    depths.sort_unstable();
    let median = depths[1];
    if median > MAX_OUTLINE_PX {
        0
    } else {
        median
    }
}

/// Grow a bar's box outward across its own stroke, along the VALUE axis only. `category_axis` names the axis the
/// categories run along, so the values run along the other one (down the image on an upright chart).
/// `fill_luma` is the luminance of the color the user picked.
pub fn extend_across_outline(
    data: &[u8],
    width: usize,
    height: usize,
    b: Box,
    category_axis: CategoryAxis,
    fill_luma: f64,
) -> Box {
    let vertical = category_axis == CategoryAxis::X;
    let (lo, hi) = if vertical { (b.min_y, b.max_y) } else { (b.min_x, b.max_x) };
    let (across_lo, across_hi) = if vertical { (b.min_x, b.max_x) } else { (b.min_y, b.max_y) };
    let before = stroke_depth(data, width, height, js_round(lo), -1.0, across_lo, across_hi, vertical, fill_luma) as f64;
    // `max` is one past the last matched pixel, so the last row of ink is `hi - 1` and the stroke begins beyond.
    let after = stroke_depth(data, width, height, js_round(hi) - 1.0, 1.0, across_lo, across_hi, vertical, fill_luma) as f64;
    if vertical {
        Box { min_y: b.min_y - before, max_y: b.max_y + after, ..b }
    } else {
        Box { min_x: b.min_x - before, max_x: b.max_x + after, ..b }
    }
}
