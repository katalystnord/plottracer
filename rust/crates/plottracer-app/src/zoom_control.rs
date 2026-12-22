//! The zoom button of the top bar and what it folds out (`ZoomControls.tsx`): a slider and the four zoom actions,
//! each with its key. It stays open while it is used.

use crate::icons::{Icon, Icons};
use crate::keys::shortcut;
use crate::theme;
use crate::widgets::name;
use crate::workspace::Workspace;
use egui::{pos2, vec2, Align2, Popup, PopupCloseBehavior, Rect, Sense, Stroke, Ui};
use plottracer_engine::canvas_view::{scale_to_slider, slider_to_scale, DEFAULT_VIEW_LIMITS};

const WIDTH: f32 = 180.0;

pub fn show(ui: &mut Ui, icons: &mut Icons, w: &mut Workspace) {
    let enabled = w.image.is_some();
    let ink = if enabled { theme::TEXT } else { theme::TEXT.gamma_multiply(0.4) };
    let text = format!("{}%", (w.view.scale * 100.0).round());
    let g = ui.painter().layout_no_wrap(text.clone(), theme::font(theme::REGULAR), ink);
    let (r, b) = ui.allocate_exact_size(vec2(g.size().x + 4.0 + 24.0 + 18.0, 30.0), if enabled { Sense::click() } else { Sense::hover() });
    b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, format!("Zoom {text}")));
    if enabled && b.hovered() {
        ui.painter().rect_filled(r, theme::RADIUS, theme::BG_CANVAS);
    }
    ui.painter().galley(r.left_center() + vec2(9.0, -g.size().y / 2.0), g, ink);
    icons.image(ui.ctx(), Icon::ChevronDown, 24.0).tint(ink).paint_at(ui, Rect::from_center_size(r.right_center() - vec2(21.0, 0.0), vec2(24.0, 24.0)));

    let id = Popup::default_response_id(&b);
    if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false)))) {
        Popup::close_id(ui.ctx(), id);
    }
    // the buttons keep it open: zooming takes several presses
    let frame = egui::Frame::popup(ui.style()).inner_margin(0).corner_radius(4).stroke(Stroke::NONE);
    Popup::menu(&b).frame(frame).gap(0.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.spacing_mut().slider_width = WIDTH - 32.0;
            // on its own steps already: else the slider would set it there, and call that a change
            let mut at = scale_to_slider(w.view.scale, DEFAULT_VIEW_LIMITS).round().clamp(0.0, 100.0);
            // egui's slider takes the hand and the keys; the line and the knob are drawn as the web app draws them
            let s = ui.scope(|ui| {
                ui.set_opacity(0.0);
                ui.add(egui::Slider::new(&mut at, 0.0..=100.0).step_by(1.0).show_value(false))
            });
            let s = s.inner;
            let line = s.rect.shrink2(vec2(6.0, 0.0));
            let knob = pos2(egui::lerp(line.x_range(), at as f32 / 100.0), line.center().y);
            let p = ui.painter();
            p.hline(s.rect.x_range(), knob.y, Stroke::new(4.0, theme::BORDER));
            p.hline(s.rect.left()..=knob.x, knob.y, Stroke::new(4.0, theme::PRIMARY));
            if s.hovered() || s.has_focus() || s.dragged() {
                p.circle_filled(knob, 12.0, theme::PRIMARY.gamma_multiply(0.13));
            }
            p.circle_filled(knob, 6.0, theme::BG_PRIMARY);
            p.circle_filled(knob, 4.0, theme::PRIMARY);
            name(ui, &s, "Zoom");
            if s.changed() {
                w.zoom_to(slider_to_scale(at, DEFAULT_VIEW_LIMITS));
            }
        });
        ui.add_space(6.0);
        let (line, _) = ui.allocate_exact_size(vec2(WIDTH, 9.0), Sense::hover());
        ui.painter().hline(line.x_range(), line.center().y, Stroke::new(1.0, theme::BORDER));
        let actions: [(&str, &str, fn(&mut Workspace)); 4] = [
            ("Zoom In", "=", |w| w.zoom(1.25)),
            ("Zoom Out", "-", |w| w.zoom(0.8)),
            ("Fit to Window", "0", Workspace::fit),
            ("Actual Size", "1", |w| w.zoom_to(1.0)),
        ];
        for (label, key, act) in actions {
            let (r, b) = ui.allocate_exact_size(vec2(WIDTH, 38.0), Sense::click());
            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            if b.hovered() || b.has_focus() {
                ui.painter().rect_filled(r, 0.0, theme::BG_CANVAS);
            }
            ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, label, theme::font(theme::REGULAR), theme::TEXT);
            ui.painter().text(r.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, shortcut(key, false), theme::font(theme::SMALL), theme::TEXT_LEGEND);
            if b.clicked() {
                act(w);
            }
        }
        ui.add_space(4.0);
    });
}
