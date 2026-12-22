//! The bar along the bottom: what can be done now, and the state of the view.

use crate::app::PlotTracerApp;
use crate::theme;
use egui::{Align, Layout, RichText, Ui};
use plottracer_engine::calibration_session::GuidanceUi;

impl PlotTracerApp {
    pub(crate) fn tip(&self) -> String {
        let w = &self.w;
        w.session.guidance_tip(&GuidanceUi {
            canvas_has_image: w.image.is_some(),
            marks_hidden: w.marks_hidden,
            heatmap_has_grid: false,
            heatmap_has_cells: false,
            heatmap_cell_picked: false,
            mode: w.mode,
            figure_captured: w.figure_captured,
            eyedropper: None,
            crop_mode: false,
            has_crop_rect: false,
            has_active_measure: false,
            setting_scale: false,
            pending_measure_count: 0,
            has_scale_draft: false,
            measure_error: None,
            measure_tool: None,
            has_colour_key: false,
            measure_scale_unit: None,
            pixel_reused_from: None,
            selected_point_count: w.selected.len(),
            active_point_index: w.active_point,
            has_active_handle: w.active_handle.is_some(),
        })
    }

    pub(crate) fn bottom_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            ui.label("\u{1f4a1}");
            ui.label(self.tip());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let grey = |ui: &mut Ui, t: String| {
                    ui.label(RichText::new(t).color(theme::TEXT_LEGEND));
                };
                let status = if self.w.session.is_calibrated() { "Calibrated" } else { "Not calibrated" };
                grey(ui, format!("{status}{}", if self.w.image.is_some() { "" } else { " \u{b7} no image loaded" }));
                let v = self.w.view;
                grey(ui, format!("scale: {:.3}, offset: ({:.1}, {:.1})", v.scale, v.offset_x, v.offset_y));
                grey(ui, format!("{}%", (v.scale * 100.0).round()));
            });
        });
    }
}
