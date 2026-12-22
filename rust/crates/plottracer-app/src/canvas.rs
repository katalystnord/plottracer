//! The canvas: the figure, the marks over it, and the pointer. WHAT is drawn comes from the engine
//! (`canvas_markers`, `series_lines`); this is only how, as `ImageCanvas.tsx` draws it.

use crate::theme;
use crate::workspace::Workspace;
use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui};
use plottracer_engine::calibration_session::OverlayUi;
use plottracer_engine::canvas_overlays::{CanvasMarker, MarkerKind};
use plottracer_engine::canvas_view::{image_to_screen, pan_by, screen_to_image, zoom_at, DEFAULT_VIEW_LIMITS};
use plottracer_engine::tool_mode::ToolMode;

/// How near the pointer must be to take hold of a marker.
const GRAB: f32 = 11.0;

struct Drag {
    id: String,
    /// Where the marker is now, in image pixels.
    at: (f64, f64),
}

#[derive(Default)]
pub struct Canvas {
    texture: Option<(u64, TextureHandle)>,
    drag: Option<Drag>,
}

impl Canvas {
    pub fn show(&mut self, ui: &mut Ui, w: &mut Workspace) -> Rect {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, theme::BG_CANVAS);
        w.canvas_size = (rect.width() as f64, rect.height() as f64);
        let Some(img) = w.image.clone() else { return rect };
        if w.fit_pending {
            w.fit();
            w.fit_pending = false;
        }

        // the wheel zooms about the pointer
        if let Some(h) = resp.hover_pos() {
            let dy = ui.input(|i| i.smooth_scroll_delta().y);
            if dy != 0.0 {
                let at = h - rect.min;
                w.view = zoom_at(w.view, at.x as f64, at.y as f64, -dy as f64, DEFAULT_VIEW_LIMITS);
            }
        }

        let markers = if w.marks_hidden { Vec::new() } else { markers(w) };
        self.pointer(ui, &resp, rect, w, &markers);

        // the figure
        if self.texture.as_ref().is_none_or(|(rev, _)| *rev != w.image_revision) {
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &img.rgba);
            // smooth when shrunk, whole pixels when enlarged: a pixel is what is being read
            let opts = TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, ..Default::default() };
            self.texture = Some((w.image_revision, ui.ctx().load_texture("figure", ci, opts)));
        }
        let place = Rect::from_min_size(
            rect.min + vec2(w.view.offset_x as f32, w.view.offset_y as f32),
            vec2((img.width as f64 * w.view.scale) as f32, (img.height as f64 * w.view.scale) as f32),
        );
        p.rect_filled(place, 0.0, Color32::WHITE);
        if let Some((_, t)) = &self.texture {
            p.image(t.id(), place, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        }
        if w.marks_hidden {
            return rect;
        }

        let to_screen = |x: f64, y: f64| {
            let (sx, sy) = image_to_screen(w.view, x, y);
            rect.min + vec2(sx as f32, sy as f32)
        };
        for line in w.session.series_lines("#333333") {
            let stroke = Stroke::new(1.8, theme::hex(&line.color));
            for run in &line.runs {
                p.add(Shape::line(run.iter().map(|q| to_screen(q.x, q.y)).collect(), stroke));
            }
        }
        for m in &markers {
            let (x, y) = match &self.drag {
                Some(d) if d.id == m.id => d.at,
                _ => (m.x, m.y),
            };
            let away = m.label_away.map(|a| to_screen(a.x, a.y));
            draw_marker(&p, m, to_screen(x, y), away);
        }
        rect
    }

    fn pointer(&mut self, ui: &Ui, resp: &egui::Response, rect: Rect, w: &mut Workspace, markers: &[CanvasMarker]) {
        let view = w.view;
        let to_image = |s: Pos2| screen_to_image(view, (s.x - rect.min.x) as f64, (s.y - rect.min.y) as f64);
        let marker_at = |s: Pos2| {
            // the last drawn is on top
            markers.iter().rev().find(|m| {
                let (mx, my) = image_to_screen(view, m.x, m.y);
                m.draggable == Some(true) && (rect.min + vec2(mx as f32, my as f32)).distance(s) <= GRAB
            })
        };
        if resp.drag_started() {
            let from = ui.input(|i| i.pointer.press_origin());
            let left = ui.input(|i| i.pointer.primary_down());
            self.drag = from.filter(|_| left && w.mode != ToolMode::Pan).and_then(&marker_at).map(|m| Drag { id: m.id.clone(), at: (m.x, m.y) });
        }
        if resp.dragged() {
            let d = resp.drag_delta();
            match &mut self.drag {
                Some(drag) => {
                    if let Some(s) = resp.interact_pointer_pos() {
                        drag.at = to_image(s);
                    }
                }
                None => w.view = pan_by(w.view, d.x as f64, d.y as f64),
            }
        }
        if resp.drag_stopped() {
            if let Some(d) = self.drag.take() {
                w.marker_dragged(&d.id, d.at.0, d.at.1);
            }
        }
        if resp.clicked() {
            if let Some(s) = resp.interact_pointer_pos() {
                match marker_at(s) {
                    Some(m) => w.marker_click(&m.id.clone(), ui.input(|i| i.modifiers.shift)),
                    None => {
                        let (x, y) = to_image(s);
                        w.canvas_click(x, y);
                    }
                }
            }
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(match w.mode {
                ToolMode::Pan => egui::CursorIcon::Grab,
                ToolMode::Calibrate | ToolMode::PlacePoint => egui::CursorIcon::Crosshair,
                _ => egui::CursorIcon::Default,
            });
        }
    }
}

fn markers(w: &Workspace) -> Vec<CanvasMarker> {
    w.session.canvas_markers(&OverlayUi {
        mode: w.mode.as_str(),
        calibration_card_open: w.calib_expanded,
        active_handle_key: w.active_handle.as_deref(),
        active_point_index: w.active_point,
        selected_point_indices: &w.selected,
        error_target_index: w.session.get_active_dataset_index() as i64,
        pending_pixel_color: theme::PENDING_MARKER_FILL,
        fallback_color: "#333333",
    })
}

/// Where a marker's label goes: up and right of it, below it, or outward from a radial chart's center.
fn label_place(at: Pos2, gap: f32, away: Option<Pos2>, below: bool) -> (Pos2, Align2) {
    if below {
        return (at + vec2(gap, 8.0), Align2::LEFT_TOP);
    }
    let plain = (at + vec2(gap, -20.0), Align2::LEFT_TOP);
    let Some(away) = away else { return plain };
    let d = at - away;
    if d.length() < 1e-6 {
        return plain;
    }
    let u = d.normalized();
    (at + u * (gap + 6.0) - vec2(0.0, 7.0), if u.x < 0.0 { Align2::RIGHT_TOP } else { Align2::LEFT_TOP })
}

fn draw_marker(p: &egui::Painter, m: &CanvasMarker, at: Pos2, away: Option<Pos2>) {
    let color = theme::hex(&m.color);
    let selected = m.selected == Some(true);
    let ring = Stroke::new(2.5, theme::PRIMARY);
    let gap = match m.kind {
        // drawn by the whisker and by the axis mark they belong to: here they are only grips
        Some(MarkerKind::Cap | MarkerKind::Aid) => return,
        Some(MarkerKind::Calibration) => {
            if selected {
                p.circle_stroke(at, 11.0, ring);
            }
            p.circle_stroke(at, 7.0, Stroke::new(2.0, color));
            p.circle_filled(at, 1.6, color);
            for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                p.line_segment([at + d * 8.0, at + d * 12.0], Stroke::new(1.6, color));
            }
            12.0
        }
        _ => {
            let r = m.radius.unwrap_or(5.0) as f32;
            if selected {
                p.circle_stroke(at, r + 4.0, ring);
            }
            let edge = if selected { Stroke::new(2.0, theme::PRIMARY) } else { Stroke::new(1.0, theme::OVERLAY_STROKE) };
            p.circle(at, r, color, edge);
            8.0
        }
    };
    if !m.label.is_empty() {
        let (q, align) = label_place(at, gap, away, m.label_below == Some(true));
        p.text(q, align, &m.label, theme::font(12.0), theme::OVERLAY_STROKE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_leans_away_from_the_center_it_flees() {
        let (q, a) = label_place(pos2(10.0, 50.0), 8.0, Some(pos2(50.0, 50.0)), false);
        assert!(q.x < 10.0 && a == Align2::RIGHT_TOP);
        let (q, a) = label_place(pos2(90.0, 50.0), 8.0, Some(pos2(50.0, 50.0)), false);
        assert!(q.x > 90.0 && a == Align2::LEFT_TOP);
    }
}
