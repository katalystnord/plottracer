//! The bar along the bottom: what can be done now, and the state of the view.

use crate::app::PlotTracerApp;
use crate::theme;
use crate::widgets::warning_line;
use egui::{Align, Layout, RichText, Ui};
use plottracer_engine::calibration_session::GuidanceUi;
use plottracer_engine::canvas_click_route::EyedropperTarget;
use plottracer_engine::guidance_tip::Eyedropper;

impl PlotTracerApp {
    pub(crate) fn tip(&self) -> String {
        let w = &self.w;
        if w.data_area_step() {
            return crate::calibration::DATA_AREA_TIP.into();
        }
        let reused = w.pixel_reused_from();
        w.session.guidance_tip(&GuidanceUi {
            canvas_has_image: w.image.is_some(),
            marks_hidden: w.marks_hidden,
            heatmap_has_grid: w.shown_grid().is_some(),
            heatmap_has_cells: !w.heatmap.cells.is_empty(),
            heatmap_cell_picked: w.picked_cell().is_some(),
            mode: w.mode,
            figure_captured: w.figure_captured,
            eyedropper: w.eyedropper.map(|e| match e {
                EyedropperTarget::Grid => Eyedropper::Grid,
                EyedropperTarget::Series => Eyedropper::Series,
                EyedropperTarget::Trace => Eyedropper::Trace,
                EyedropperTarget::FindOne => Eyedropper::FindOne,
            }),
            crop_mode: w.image_editing.crop_armed,
            has_crop_rect: w.image_editing.crop_rect.is_some(),
            has_active_measure: w.ruler.active.is_some(),
            setting_scale: w.ruler.setting_scale,
            pending_measure_count: w.ruler.pending.len(),
            has_scale_draft: w.ruler.scale_px.is_some(),
            measure_error: w.ruler.error.as_deref(),
            measure_tool: Some(w.ruler.guidance_tool()),
            has_colour_key: w.color_key().is_some(),
            measure_scale_unit: w.measures.scale.as_ref().map(|s| s.unit.as_str()),
            pixel_reused_from: reused.as_deref(),
            selected_point_count: w.selected_count(),
            active_point_index: w.active_point,
            has_active_handle: w.active_handle.is_some(),
        })
    }

    pub(crate) fn bottom_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            let tip = self.tip();
            // the tip gives way, never the state on the right: what that took a frame ago is kept free
            let kept = egui::Id::unique("bottom-bar-kept");
            let room = ui.available_width() - ui.data(|d| d.get_temp::<f32>(kept)).unwrap_or(0.0);
            ui.scope(|ui| {
                ui.set_max_width(room.max(60.0));
                if let Some(why) = self.w.calib.refusal.clone() {
                    warning_line(ui, &mut self.icons, &why);
                } else if let Some(t) = crate::legend_card::legend_tip(&self.w) {
                    ui.label("\u{1f4a1}");
                    ui.add(egui::Label::new(t).truncate());
                } else if self.w.ruler.error.as_ref() == Some(&tip) {
                    warning_line(ui, &mut self.icons, &tip);
                } else {
                    ui.label("\u{1f4a1}");
                    ui.add(egui::Label::new(tip).truncate());
                }
            });
            let from = ui.cursor().left();
            self.alt_hint(ui);
            if let Some(stale) = self.w.geometry_stale() {
                ui.add_space(12.0);
                warning_line(ui, &mut self.icons, &stale);
            }
            let hints = ui.cursor().left() - from;
            let end = ui.max_rect().right();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                self.status_ring(ui);
                let grey = |ui: &mut Ui, t: String| {
                    ui.label(RichText::new(t).color(theme::TEXT_LEGEND));
                };
                let status = if self.w.session.is_calibrated() { "Calibrated" } else { "Not calibrated" };
                grey(ui, format!("{status}{}", if self.w.image.is_some() { "" } else { " \u{b7} no image loaded" }));
                let v = self.w.view;
                grey(ui, format!("scale: {:.3}, offset: ({:.1}, {:.1})", v.scale, v.offset_x, v.offset_y));
                grey(ui, format!("{}%", (v.scale * 100.0).round()));
                self.document_status(ui);
                self.pager(ui);
                let state = end - ui.cursor().right();
                ui.data_mut(|d| d.insert_temp(kept, hints + state + 12.0));
            });
        });
    }

    /// The key tips' own sign: what appears only on a key would else be known only to who was told. It steps aside,
    /// keeping its place, while they are shown.
    fn alt_hint(&self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if crate::keys::tips_shown(ui.ctx()) {
                ui.set_opacity(0.0);
            }
            let small = |t: &str| RichText::new(t).size(theme::SMALL).color(theme::TEXT_LEGEND);
            ui.label(small("Hold"));
            egui::Frame::new().stroke(egui::Stroke::new(1.0, theme::BORDER)).corner_radius(3).inner_margin(egui::Margin::symmetric(4, 0)).show(ui, |ui| ui.label(small("Alt")));
            ui.label(small("for shortcuts"));
        });
    }
}
