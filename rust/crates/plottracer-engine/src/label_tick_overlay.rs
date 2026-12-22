//! Rust port of `engine/labelTickOverlay.ts`: the tick marks read with an axis's labels (`label_calibration`),
//! drawn with the app's own tick mark graphics, `category_aid_glyphs`, the marks the bar categories and the heatmap
//! grid already use.
//!
//! Read tick marks and category ticks are the same thing, so they look the same AND behave the same: each mark
//! carries its grip, and `label_tick_markers` gives it the same draggable handle, bound on screen to its axis, that
//! `category_tick_markers` gives a category tick. A drop moves the tick by the category ticks' rules
//! (`move_label_tick`): projected onto the axis line, and never across a neighbor. A refused axis draws nothing: it
//! is not offered.

use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::model::banded_axis::{param_at_point, point_at_param, CategoryAxisPoint};

use crate::canvas_overlays::CanvasMarker;
use crate::category_tick_overlay::{category_aid_glyphs, category_tick_markers, AidGlyph, CategoryOverlayInput};
use crate::label_calibration::{AxesFromLabels, AxisFromLabels, Side};

type P = CategoryAxisPoint;

/// The axis's two ends, ordered so `outward_normal` points away from the plot, toward the labels: an axis along
/// the bottom runs left to right (marks stand down), the top right to left (up), the left top to bottom (left), the
/// right bottom to top (right). Where the read placed calibration points on the data area's corners, the axis runs
/// corner to corner, not only across its ticks.
fn edges_for(a: &AxisFromLabels, corners: Option<&[crate::label_calibration::CalPoint]>) -> Option<[P; 2]> {
    let side = a.outcome.as_ref().ok()?.side;
    let mut pts: Vec<P> = a.pairs.iter().map(|p| P { x: p.tick[0], y: p.tick[1] }).collect();
    if let Some(c) = corners {
        let origin = c.first();
        let x_end = c.get(1);
        let y_top = c.get(3);
        let end = if a.axis == 'x' { x_end } else { y_top };
        if let (Some(o), Some(e)) = (origin, end) {
            pts.push(P { x: o.px, y: o.py });
            pts.push(P { x: e.px, y: e.py });
        }
    }
    if pts.len() < 2 {
        return None;
    }
    let along = |p: &P| if a.axis == 'x' { p.x } else { p.y };
    v8::sort_by(&mut pts, |p, q| along(p) - along(q));
    let lo = pts[0];
    let hi = pts[pts.len() - 1];
    Some(if matches!(side, Side::Bottom | Side::Left) { [lo, hi] } else { [hi, lo] })
}

fn tick_id(axis: char, i: usize) -> String {
    format!("labelTick:{axis}:{i}")
}

struct Overlay {
    axis: char,
    edges: [P; 2],
    tick_points: Vec<P>,
}

/// The overlay input of each read axis: its ends, and one tick point per pair, in the pairs' order.
fn overlays(read: &AxesFromLabels) -> Vec<Overlay> {
    let mut out = Vec::new();
    for a in [&read.x, &read.y] {
        if !a.ok() {
            continue;
        }
        let Some(edges) = edges_for(a, read.points.as_deref()) else { continue };
        out.push(Overlay { axis: a.axis, edges, tick_points: a.pairs.iter().map(|p| P { x: p.tick[0], y: p.tick[1] }).collect() });
    }
    out
}

fn with_input<T>(o: &Overlay, f: impl FnOnce(&CategoryOverlayInput) -> Vec<T>) -> Vec<T> {
    let axis = o.axis;
    let id = move |i: usize| tick_id(axis, i);
    let input = CategoryOverlayInput { edges: Some(o.edges), tick_points: &o.tick_points, tick_id: Some(&id), color: None, offered_names: None };
    f(&input)
}

/// The marks, each with its grip: `category_aid_glyphs`, unchanged.
pub fn label_tick_glyphs(read: &AxesFromLabels) -> Vec<AidGlyph> {
    overlays(read).iter().flat_map(|o| with_input(o, category_aid_glyphs)).collect()
}

/// Their draggable handles: `category_tick_markers`, unchanged, so each is bound to its axis on screen.
pub fn label_tick_markers(read: &AxesFromLabels) -> Vec<CanvasMarker> {
    overlays(read).iter().flat_map(|o| with_input(o, category_tick_markers)).collect()
}

/// Which read tick a handle id names (`labelTick:<x|y>:<digits>`), or None for any other handle. The index is the
/// number the digits spell (as JavaScript's `Number`), so an absurdly long one names no pair rather than wrapping.
pub fn label_tick_from_id(id: &str) -> Option<(char, f64)> {
    let rest = id.strip_prefix("labelTick:")?;
    let mut chars = rest.chars();
    let axis = chars.next()?;
    if axis != 'x' && axis != 'y' {
        return None;
    }
    let digits = chars.as_str().strip_prefix(':')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((axis, plottracer_core::model::math_functions::js::string_to_number(digits)))
}

/// The read with one tick moved to where its handle was dropped, by the category ticks' rules: the drop projected
/// onto the axis line (the grip stands square off it), and kept strictly between the tick's neighbors along the
/// axis (by 1e-3 of the axis). None when the id is not a read tick, the axis was refused, or the drop projects to
/// no finite place.
pub fn move_label_tick(read: &AxesFromLabels, id: &str, drop: P) -> Option<AxesFromLabels> {
    let (axis, index) = label_tick_from_id(id)?;
    let a = if axis == 'x' { &read.x } else { &read.y };
    if !a.ok() {
        return None;
    }
    let edges = edges_for(a, read.points.as_deref())?;
    if index >= a.pairs.len() as f64 {
        return None;
    }
    let index = index as usize;
    let pair = &a.pairs[index];
    let mut t = param_at_point(&edges, drop);
    if !t.is_finite() {
        return None;
    }
    let at = |p: &crate::label_calibration::LabelPair| param_at_point(&edges, P { x: p.tick[0], y: p.tick[1] });
    let own = at(pair);
    let params: Vec<Option<f64>> = a.pairs.iter().enumerate().map(|(i, p)| if i == index { None } else { Some(at(p)) }).collect();
    let below: Vec<f64> = params.iter().flatten().copied().filter(|&v| v < own).collect();
    let above: Vec<f64> = params.iter().flatten().copied().filter(|&v| v > own).collect();
    const EPS: f64 = 1e-3;
    if !below.is_empty() {
        t = v8::max(t, v8::max_of(below) + EPS);
    }
    if !above.is_empty() {
        t = v8::min(t, v8::min_of(above) - EPS);
    }
    let p = point_at_param(&edges, t);
    let mut moved = a.clone();
    moved.pairs[index].tick = [p.x, p.y];
    let mut out = read.clone();
    if axis == 'x' {
        out.x = moved;
    } else {
        out.y = moved;
    }
    Some(out)
}
