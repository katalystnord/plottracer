//! Rust port of `core/heatmapGrid.ts`: the heatmap grid, an adjustable list of DIVIDERS per axis.
//!
//! One mechanism for both kinds of figure: a divider is a POSITION, never a drawn region, whether it was snapped to
//! printed cell borders or laid down as a virtual lattice over a continuous field. Every divider is stored on its
//! own, because published heatmaps have unequal rows and columns.
//!
//! The functions here work on divider lists in data coordinates; the STORE is parametric (`grid_params_from` and
//! `dividers_from_params`), against the axis's two calibration points, so moving a calibration point moves the grid
//! and retyping a calibration value does not. Data coordinates are derived on every read, never stored.

use super::banded_axis::{band_index_in, param_of_span, value_of_span, Outside};

/// The least gap two dividers may have: below it a cell has no interior to sample.
const DIVIDER_EPS: f64 = 1e-9;

/// Is `t` a position ON the color key, the strip itself (0..1)?
///
/// The bound is the strip, not the labeled ticks: the ramp may run past them, and a reading beyond the top label off
/// real ink is legitimate. Shared by the load door and the interactive ones, so a hand-edited file cannot place a
/// cell anywhere along an infinite key, where `valueAtPosition` would extrapolate an ordinary-looking number from
/// ink that does not exist.
pub fn is_position_on_key(t: f64) -> bool {
    t.is_finite() && (0.0..=1.0).contains(&t)
}

/// One cell of the grid, in data coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeatmapCell {
    pub col: usize,
    pub row: usize,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
}

/// Why a divider list is unusable. Codes, not sentences: the sentence belongs where it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridRefusal {
    /// Fewer than two dividers: one boundary bounds nothing.
    TooFew,
    /// A value that is not a finite number.
    NotANumber,
    /// Two dividers within `DIVIDER_EPS`, which would make a cell with no interior.
    Coincident,
}

impl GridRefusal {
    /// The TypeScript's code.
    pub fn as_str(self) -> &'static str {
        match self {
            GridRefusal::TooFew => "too-few",
            GridRefusal::NotANumber => "not-a-number",
            GridRefusal::Coincident => "coincident",
        }
    }
}

/// Check a divider list and return it ascending, or say why not.
///
/// Sorting happens here and nowhere else, which is what lets `move_divider` REFUSE to drag past a neighbor instead
/// of re-sorting: re-sorting would keep the values right and file them under the wrong column.
pub fn check_dividers(values: &[f64]) -> Result<Vec<f64>, GridRefusal> {
    if values.iter().any(|v| !v.is_finite()) {
        return Err(GridRefusal::NotANumber);
    }
    if values.len() < 2 {
        return Err(GridRefusal::TooFew);
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
    if sorted.windows(2).any(|w| w[1] - w[0] < DIVIDER_EPS) {
        return Err(GridRefusal::Coincident);
    }
    Ok(sorted)
}

/// `count` equal cells from `from` to `to`, as `count + 1` dividers: the virtual lattice for a figure that draws no
/// boundaries. A starting point, not a model: the result is an ordinary, individually adjustable divider list.
pub fn equal_dividers(from: f64, to: f64, count: f64) -> Option<Vec<f64>> {
    if !from.is_finite() || !to.is_finite() {
        return None;
    }
    if !(count.is_finite() && count.fract() == 0.0) || count < 1.0 {
        return None;
    }
    if from == to {
        return None;
    }
    let n = count as usize;
    Some((0..=n).map(|i| from + ((to - from) * i as f64) / count).collect())
}

fn index_in(index: f64, len: usize) -> Option<usize> {
    (index.is_finite() && index.fract() == 0.0 && index >= 0.0 && index < len as f64).then_some(index as usize)
}

/// Move one divider, refusing to take it past (or within `DIVIDER_EPS` of) either neighbor. The outer dividers
/// move outward without limit.
pub fn move_divider(dividers: &[f64], index: f64, value: f64) -> Option<Vec<f64>> {
    if !value.is_finite() {
        return None;
    }
    let i = index_in(index, dividers.len())?;
    let lower = if i > 0 { dividers[i - 1] + DIVIDER_EPS } else { f64::NEG_INFINITY };
    let upper = if i < dividers.len() - 1 { dividers[i + 1] - DIVIDER_EPS } else { f64::INFINITY };
    if value < lower || value > upper {
        return None;
    }
    let mut next = dividers.to_vec();
    next[i] = value;
    Some(next)
}

/// Add a boundary, splitting the cell it lands in; refused when not finite or within `DIVIDER_EPS` of one already
/// there. A heatmap can take an added divider where a category axis cannot: here a divider is a boundary the figure
/// drew, not a mark whose meaning comes from a declared count.
pub fn insert_divider(dividers: &[f64], value: f64) -> Option<Vec<f64>> {
    if !value.is_finite() {
        return None;
    }
    if dividers.iter().any(|d| (d - value).abs() < DIVIDER_EPS) {
        return None;
    }
    let mut next = dividers.to_vec();
    next.push(value);
    js_sort_numbers(&mut next);
    Some(next)
}

/// JavaScript's `sort((a, b) => a - b)` on a list that may hold NaN: a comparator returning NaN counts as "equal",
/// which a stable merge sort then treats like any tie. Rust's stable sort does the same with this comparator.
fn js_sort_numbers(v: &mut [f64]) {
    v.sort_by(|a, b| {
        let d = a - b;
        if d < 0.0 {
            std::cmp::Ordering::Less
        } else if d > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
}

/// Remove a divider, merging the two cells it separated. Refuses to go below two dividers (one cell).
pub fn remove_divider(dividers: &[f64], index: f64) -> Option<Vec<f64>> {
    let i = index_in(index, dividers.len())?;
    if dividers.len() <= 2 {
        return None;
    }
    let mut next = dividers.to_vec();
    next.remove(i);
    Some(next)
}

/// Cells one grid may have, a thousand each way: a file can name any number of boundaries, and every cell is read.
pub const MOST_CELLS: usize = 1_000_000;

/// Every cell, row-major, with its bounds in data coordinates. `None` when either axis is unusable, never half a
/// grid: an incomplete lattice would export cells silently wrong at the edges.
pub fn cells_of(x_dividers: &[f64], y_dividers: &[f64]) -> Option<Vec<HeatmapCell>> {
    let xs = check_dividers(x_dividers).ok()?;
    let ys = check_dividers(y_dividers).ok()?;
    if (xs.len() - 1).saturating_mul(ys.len() - 1) > MOST_CELLS {
        return None;
    }
    let mut cells = Vec::with_capacity((xs.len() - 1) * (ys.len() - 1));
    for row in 0..ys.len() - 1 {
        for col in 0..xs.len() - 1 {
            cells.push(HeatmapCell { col, row, x_min: xs[col], x_max: xs[col + 1], y_min: ys[row], y_max: ys[row + 1] });
        }
    }
    Some(cells)
}

/// Which cell a data coordinate falls in, as (col, row), or `None` outside the grid. Outside is refused here
/// where a category axis clamps: a point outside the MATRIX has no row, and inventing one would put a value in a
/// cell the figure does not have. A coordinate on a boundary belongs to the cell above it; the far edge to the last.
pub fn cell_index_at(x_dividers: &[f64], y_dividers: &[f64], x: f64, y: f64) -> Option<(usize, usize)> {
    let xs = check_dividers(x_dividers).ok()?;
    let ys = check_dividers(y_dividers).ok()?;
    let col = band_index_in(&xs, x, Outside::Refuse)?;
    let row = band_index_in(&ys, y, Outside::Refuse)?;
    Some((col, row))
}

/// The metric the parameter is measured in: the AXIS, when the caller can offer one.
///
/// A fraction of the data span is a position on the figure only on a linear axis; on a log axis, retyping the far
/// tick walked a boundary off the rule it was measured from. `model` never sees a projector, so the engine injects
/// this, built from the axes in force. Both directions travel together: a `to_param` along the ink against a
/// `to_value` interpolated in data would drift on every save.
pub trait SpanMap {
    /// A data coordinate as a position along the axis: 0 at `v1`, 1 at `v2`.
    fn to_param(&self, v: f64) -> f64;
    /// The data coordinate at a position.
    fn to_value(&self, t: f64) -> f64;
}

/// Dividers (data coordinates) as parameters against the calibration points `v1` and `v2`: retype a calibration
/// VALUE and the parameters stay, so the grid stays on its ink; move a calibration POSITION and the grid moves
/// with the axis. `None` for a degenerate span, a non-finite divider, or a map that answers non-finite.
pub fn grid_params_from(dividers: &[f64], v1: f64, v2: f64, map: Option<&dyn SpanMap>) -> Option<Vec<f64>> {
    if !usable_span(v1, v2) || dividers.iter().any(|d| !d.is_finite()) {
        return None;
    }
    finite_or_none(dividers.iter().map(|&d| map.map_or_else(|| param_of_span(d, v1, v2), |m| m.to_param(d))).collect())
}

/// The inverse: what those parameters are worth under the calibration in force NOW.
pub fn dividers_from_params(params: &[f64], v1: f64, v2: f64, map: Option<&dyn SpanMap>) -> Option<Vec<f64>> {
    if !usable_span(v1, v2) || params.iter().any(|t| !t.is_finite()) {
        return None;
    }
    finite_or_none(params.iter().map(|&t| map.map_or_else(|| value_of_span(t, v1, v2), |m| m.to_value(t))).collect())
}

/// A map can answer NaN where the arithmetic could not (the log of a divider at or below zero); refusing says so,
/// where a grid of NaN dividers would silently draw nothing.
fn finite_or_none(values: Vec<f64>) -> Option<Vec<f64>> {
    values.iter().all(|v| v.is_finite()).then_some(values)
}

/// Two calibration values with no span between them cannot define a parameter; refused rather than nudged.
fn usable_span(v1: f64, v2: f64) -> bool {
    v1.is_finite() && v2.is_finite() && v2 - v1 != 0.0
}
