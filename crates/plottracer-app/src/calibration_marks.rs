//! What the heatmap draws on the figure (its grid with the handles, the picked cell, the color key's marker), and the
//! gestures the calibration card and the heatmap take there. The data area and the ticks are drawn by `canvas.rs`.

use crate::format::fmt_value;
use crate::overlays::{Px, BoxDrag, Gesture, GestureKind, Grip, LineMark, Mark, Overlay};
use crate::theme;
use crate::workspace::Workspace;
use egui::{vec2, Align2, Color32, Shape, Stroke};
use plottracer_core::model::export_precision::round_to_resolution;
use plottracer_engine::canvas_overlays::{CanvasMarker, DragLine};
use plottracer_engine::histogram_glyph::Point2D;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

/// The model's point as a place on the figure.
fn px(p: plottracer_core::algorithms::axis_ticks::Point2D) -> Px {
    (p.x, p.y)
}

const VIOLET: Color32 = Color32::from_rgb(0x7c, 0x3a, 0xed);
const KEY_MARKER: &str = "heatmap-key";

/// The heatmap's grid, its handles, the picked cell, and the color key's reading.
pub fn heatmap_layer(w: &Workspace, o: &mut Overlay) {
    if !w.is_heatmap() {
        return;
    }
    if let Some(c) = w.picked_outline() {
        o.push(Mark::Line(LineMark::new(c.map(px).to_vec()).closed().color(VIOLET).width(2.5)));
    }
    if let Some(s) = w.key_span() {
        let (from, to, thickness) = s.strip;
        let say = |v: f64| fmt_value(round_to_resolution(v, s.half_step));
        let (a, b) = (say(s.from), say(s.to));
        o.push(Mark::Draw(Arc::new(move |place| {
            let (p, q) = (place.at(px(from)), place.at(px(to)));
            let mut out = Vec::new();
            if p.distance(q) < 1.0 {
                return out;
            }
            // outside each end, so it never covers the colors it is about
            let u = (q - p).normalized() * (place.length(thickness) / 2.0 + 10.0).max(16.0);
            place.text(&mut out, p - u, Align2::RIGHT_CENTER, &a, false, theme::OVERLAY_STROKE);
            place.text(&mut out, q + u, Align2::LEFT_CENTER, &b, false, theme::OVERLAY_STROKE);
            out
        })));
    }
    if let Some(s) = w.key_span().filter(|_| !w.key_edges().is_empty()) {
        let (from, to, thickness) = s.strip;
        let at: Vec<f64> = w.key_edges().iter().map(|e| e.t).collect();
        o.push(Mark::Draw(Arc::new(move |place| {
            let (p, q) = (place.at(px(from)), place.at(px(to)));
            let across = (q - p).normalized().rot90() * (place.length(thickness) / 2.0 + 4.0).max(6.0);
            at.iter().map(|t| p + (q - p) * *t as f32).map(|c| Shape::line_segment([c - across, c + across], Stroke::new(1.5, VIOLET))).collect()
        })));
    }
    key_marker(w, o);
    for l in w.grid_lines() {
        o.push(Mark::Line(LineMark::new(l.map(px).to_vec()).dashed().color(VIOLET).width(1.5)));
    }
    let (glyphs, markers) = w.grid_handles();
    for g in glyphs {
        o.push(Mark::Aid(g));
    }
    for m in markers {
        o.push(Mark::Grip(Grip::new(m, |w, id, x, y| w.move_boundary(id, x, y)).clicked(|w, id, _| {
            w.heatmap.boundary = Some(id.to_string());
            w.active_point = None;
            w.active_handle = None;
        })));
    }
}

/// The picked cell's place on the color key: a caliper straddling the strip, which it cannot leave.
fn key_marker(w: &Workspace, o: &mut Overlay) {
    let Some(k) = w.key_cursor() else { return };
    let (dx, dy) = (k.to.x - k.from.x, k.to.y - k.from.y);
    let len = dx.hypot(dy);
    if !len.is_finite() || len <= 0.0 {
        return;
    }
    let at = (k.from.x + dx * k.t, k.from.y + dy * k.t);
    o.push(Mark::Draw(Arc::new(move |place| {
        let c = place.at(place.live(KEY_MARKER).unwrap_or(at));
        let along = vec2(dx as f32, dy as f32).normalized();
        let across = along.rot90();
        let h = (place.length(k.thickness) / 2.0).max(5.0);
        let tick = (h * 0.5).max(5.0);
        let ink = Stroke::new(2.0, theme::OVERLAY_STROKE);
        let corners = [(-5.0, -h), (5.0, -h), (5.0, h), (-5.0, h)].map(|(a, b)| c + along * a + across * b);
        vec![
            Shape::closed_line(corners.to_vec(), Stroke::new(1.5, theme::OVERLAY_STROKE)),
            Shape::line_segment([c - across * (h + tick), c - across * h], ink),
            Shape::line_segment([c + across * h, c + across * (h + tick)], ink),
            Shape::line_segment([c - across * h, c + across * h], Stroke::new(2.0, VIOLET)),
        ]
    })));
    // the caliper is drawn above; this only takes the pointer
    let mut m = CanvasMarker::new(KEY_MARKER.into(), at.0, at.1, String::new(), "#7c3aed".into());
    m.kind = Some(plottracer_engine::canvas_overlays::MarkerKind::Cap);
    m.draggable = Some(true);
    m.drag_line = Some(DragLine { origin: Point2D { x: k.from.x, y: k.from.y }, direction: Point2D { x: dx / len, y: dy / len } });
    let mut g = Grip::new(m, |w, _, x, y| {
        if let Some(t) = along_key(w, x, y) {
            w.commit_key_cursor(t);
        }
    });
    g.limits = Some((0.0, len));
    g.reach = Some(14.0);
    g.on.moved = Some(|w, _, x, y| {
        if let Some(t) = along_key(w, x, y) {
            w.preview_key_cursor(t);
        }
    });
    o.push(Mark::Grip(g));
}

fn along_key(w: &Workspace, x: f64, y: f64) -> Option<f64> {
    let k = w.key_cursor()?;
    let (dx, dy) = (k.to.x - k.from.x, k.to.y - k.from.y);
    Some((((x - k.from.x) * dx + (y - k.from.y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0))
}

/// Reading a row of printed labels: a box round them, whatever else the walk is asking for.
pub fn label_box_gesture(w: &Workspace) -> Option<Gesture> {
    w.reading_labels()?;
    let done: fn(&mut Workspace, BoxDrag) = |w, b| {
        let (Some(target), Some(r)) = (w.calib.reading, b.rect()) else { return };
        w.calib.reading = None;
        w.calib.label_box = Some((target, CropRect { x: r.x, y: r.y, width: r.width, height: r.height }));
    };
    let hint = "Reading labels - drag a box round the row of category labels";
    let g = Gesture::new(GestureKind::Box { solid: false, done }).hint(hint, |w| w.calib.reading = None);
    // the category ends' handles stand where the labels are
    Some(Gesture { over_grips: true, ..g })
}

/// The walk's first step: a box round the plot. A click there does nothing.
pub fn data_area_gesture(w: &Workspace) -> Option<Gesture> {
    let done: fn(&mut Workspace, BoxDrag) = |w, b| {
        if let Some(r) = b.rect() {
            w.mark_data_area(r.x, r.y, r.width, r.height);
        }
    };
    w.data_area_step().then(|| Gesture::new(GestureKind::Box { solid: false, done }))
}

/// Select over a heatmap takes cells: every one whose center is in the box, or the one under a click.
pub fn cells_gesture(w: &Workspace) -> Option<Gesture> {
    let done: fn(&mut Workspace, BoxDrag) = |w, b| match b.rect() {
        Some(r) => w.pick_cells_in(r.x, r.y, r.width, r.height),
        None => w.pick_cell_at(b.to.0, b.to.1),
    };
    let on = w.is_heatmap() && w.mode == ToolMode::Select && w.canvas.select == crate::canvas_ui::SelectWay::Rectangle;
    on.then(|| Gesture::new(GestureKind::Box { solid: false, done }))
}

/// The color key's two corners in one drag; a click gives the first alone.
pub fn key_corners_gesture(w: &Workspace) -> Option<Gesture> {
    let done: fn(&mut Workspace, BoxDrag) = |w, b| {
        w.session.handle_calibration_click(b.from.0, b.from.1);
        if !b.click {
            w.session.handle_calibration_click(b.to.0, b.to.1);
        }
        w.prefill_values();
        w.commit();
    };
    w.dragging_key_corners().then(|| Gesture::new(GestureKind::Box { solid: true, done }))
}
