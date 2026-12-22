//! The Image card beside the rail (`ImageEditCard.tsx`): rotate, flip, crop, straighten. What each does is in
//! `image_edits.rs`.

use crate::app::PlotTracerApp;
use crate::card::{self, CardLook};
use crate::icons::Icon;
use crate::overlays::{alpha, BoxDrag, Gesture, GestureKind, LineMark, Mark, Overlay};
use crate::rail::RailTool;
use crate::theme;
use crate::widgets::name;
use crate::workspace::Workspace;
use egui::{vec2, Align, Color32, Layout, Margin, RichText, Ui};
use plottracer_engine::data_area::DataArea;
use plottracer_engine::image_edit::{CropRect, ImageEditOp};
use plottracer_engine::tool_mode::ToolMode;

const EDITS: [(ImageEditOp, Icon, &str); 4] = [
    (ImageEditOp::RotateCcw, Icon::RotateCcw, "Rotate \u{21ba}"),
    (ImageEditOp::RotateCw, Icon::RotateCw, "Rotate \u{21bb}"),
    (ImageEditOp::FlipH, Icon::FlipH, "Flip H"),
    (ImageEditOp::FlipV, Icon::FlipV, "Flip V"),
];

fn half(ui: &Ui) -> egui::Vec2 {
    vec2((ui.available_width() - 3.0) / 2.0, 28.0)
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(theme::SMALL)
}

impl PlotTracerApp {
    pub(crate) fn image_edit_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::ImageEdit) else { return };
        let auto = self.w.auto_straighten_angle();
        let (w, icons) = (&mut self.w, &mut self.icons);
        // while a rectangle is being drawn the drag may start under the card
        let drawing = w.image_editing.crop_armed && w.image_editing.crop_rect.is_none();
        card::show(ctx, "image-edit", at, CardLook { width: 218.0, click_through: drawing, ..Default::default() }, |ui| {
            if drawing {
                ui.set_opacity(0.55);
                // words that can be selected would take the drag
                ui.style_mut().interaction.selectable_labels = false;
            }
            let mut open = !w.image_editing.folded;
            card::folding_title(ui, icons, "Image", &mut open);
            w.image_editing.folded = !open;
            if !open {
                return;
            }
            for pair in EDITS.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let size = half(ui);
                    for (op, icon, label) in pair {
                        let image = icons.image(ui.ctx(), *icon, 15.0).tint(theme::TEXT);
                        if ui.add(egui::Button::image_and_text(image, small(label)).min_size(size)).clicked() {
                            w.edit_image(*op);
                        }
                    }
                });
            }
            let armed = w.image_editing.crop_armed;
            let (fill, ink) = if armed { (theme::PRIMARY, Color32::WHITE) } else { (theme::BG_PRIMARY, theme::TEXT) };
            if ui.add_sized(vec2(ui.available_width(), 26.0), egui::Button::new(small("Crop\u{2026}").color(ink)).fill(fill)).clicked() {
                w.start_crop();
            }
            if armed {
                egui::Frame::new().fill(theme::BG_CANVAS).corner_radius(theme::RADIUS).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
                    match w.image_editing.crop_rect {
                        Some(r) => {
                            let text = format!("Crop to **{}\u{d7}{}** px", r.width.round(), r.height.round());
                            ui.label(crate::help::runs(&text, theme::SMALL, theme::TEXT_SECONDARY, theme::TEXT_SECONDARY))
                        }
                        None => ui.label(small("Drag a rectangle over the area to keep.").color(theme::TEXT_SECONDARY)),
                    };
                    ui.allocate_ui_with_layout(vec2(ui.available_width(), 22.0), Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(small("Cancel")).clicked() {
                            w.image_editing.cancel_crop();
                        }
                        let r = ui.add_enabled(w.image_editing.crop_rect.is_some(), egui::Button::new(small("Apply")));
                        name(ui, &r, "Apply crop");
                        if r.clicked() {
                            w.apply_crop();
                        }
                    });
                });
            } else {
                ui.label(small("Rotate, flip, crop or straighten the image. Calibration and points move with it.").color(theme::TEXT_LEGEND));
            }
            card::divider(ui);
            ui.horizontal(|ui| {
                ui.label(small("Straighten").color(theme::TEXT_SECONDARY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // a hair to the left is still level: never "-0.0"
                    let shown = (w.image_editing.angle * 10.0).round() / 10.0 + 0.0;
                    ui.label(RichText::new(format!("{shown:.1}\u{b0}")).font(theme::bold(theme::SMALL)));
                });
            });
            ui.spacing_mut().slider_width = ui.available_width();
            ui.visuals_mut().widgets.inactive.bg_fill = theme::BORDER;
            ui.visuals_mut().selection.bg_fill = theme::PRIMARY;
            // an angle worked out by Auto-straighten may lie outside the slider's own reach
            let slider = egui::Slider::new(&mut w.image_editing.angle, -15.0..=15.0).step_by(0.1).clamping(egui::SliderClamping::Never).show_value(false).trailing_fill(true).handle_shape(egui::style::HandleShape::Circle);
            let r = ui.add(slider);
            name(ui, &r, "Straighten");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                ui.spacing_mut().button_padding.x = 3.0;
                let size = half(ui);
                let tip = if auto.is_some() { "Level the image using the X-axis calibration handles" } else { "Calibrate an XY chart first - levels the image off the X-axis handles" };
                let r = ui.add_enabled_ui(auto.is_some(), |ui| ui.add_sized(size, egui::Button::new(small("Auto-straighten")))).inner.on_hover_text(tip).on_disabled_hover_text(tip);
                if let (true, Some(a)) = (r.clicked(), auto) {
                    w.image_editing.angle = a;
                }
                let r = ui.add_enabled_ui(w.image_editing.angle != 0.0, |ui| ui.add_sized(size, egui::Button::new(small("Apply")))).inner;
                name(ui, &r, "Apply angle");
                if r.clicked() {
                    w.apply_straighten();
                }
            });
        });
    }
}

/// The rectangle to keep, until it is applied.
pub fn crop_layer(w: &Workspace, o: &mut Overlay) {
    if let Some(r) = w.image_editing.crop_rect.filter(|_| w.mode == ToolMode::ImageEdit) {
        let area = DataArea { x: r.x, y: r.y, width: r.width, height: r.height };
        o.push(Mark::Line(LineMark::rect(area).color(theme::PRIMARY).dashed().fill(alpha(theme::PRIMARY, 0.12))));
    }
}

/// With Crop armed, a drag on the figure marks what to keep; another drag marks it again.
pub fn crop_gesture(w: &Workspace) -> Option<Gesture> {
    let armed = w.mode == ToolMode::ImageEdit && w.image_editing.crop_armed;
    let done = |w: &mut Workspace, b: BoxDrag| {
        if let Some(r) = b.rect() {
            w.crop_drawn(CropRect { x: r.x, y: r.y, width: r.width, height: r.height });
        }
    };
    armed.then(|| Gesture::new(GestureKind::Box { solid: false, done }))
}
