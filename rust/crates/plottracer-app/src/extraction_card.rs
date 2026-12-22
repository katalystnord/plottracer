//! The Data extraction card (`DataExtractionCard.tsx`): every way to get points, and how the picked one reads.

use crate::app::PlotTracerApp;
use crate::card::{self, small, CardLook};
use crate::rail::RailTool;
use crate::theme;
use egui::{vec2, Color32, Margin, RichText, Ui};
use plottracer_engine::tool_mode::{data_extraction_label, data_extraction_tool_greyed, ToolMode};

/// A small button of the card, filled teal while it is the picked one; greyed in its place with the reason on hover.
pub(crate) fn pick_button(ui: &mut Ui, width: f32, label: &str, on: bool, refused: Option<&str>) -> egui::Response {
    let ink = if on { Color32::WHITE } else { theme::TEXT };
    let mut b = egui::Button::new(RichText::new(label).size(theme::SMALL).color(ink)).min_size(vec2(width, 24.0)).corner_radius(theme::RADIUS);
    if on {
        b = b.fill(theme::PRIMARY).stroke(egui::Stroke::new(1.0, theme::PRIMARY));
    }
    let r = ui.add_enabled(refused.is_none(), b);
    match refused {
        Some(why) => r.on_disabled_hover_text(why),
        None => r,
    }
}

impl PlotTracerApp {
    pub(crate) fn extraction_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::DataExtraction) else { return };
        let look = CardLook { width: 232.0, margin: Margin::symmetric(10, 8), gap: 8.0, click_through: true };
        card::show(ctx, "data-extraction", at, look, |ui| {
            card::title(ui, "Data extraction");
            ui.label(small("Find individual series"));
            self.tool_row(ui, &[ToolMode::FindLines, ToolMode::ColorTrace]);
            self.tool_row(ui, &[ToolMode::SegmentFill, ToolMode::Interpolate]);
            card::divider(ui);
            ui.label(small("Trace by hand"));
            self.tool_row(ui, &[ToolMode::PlacePoint]);
            card::divider(ui);
            self.tool_row(ui, &[ToolMode::Cut]);
        });
    }

    fn tool_row(&mut self, ui: &mut Ui, tools: &[ToolMode]) {
        let config = self.w.session.tool_mode_config();
        let half = (ui.available_width() - 4.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 2.0;
            for &m in tools {
                let greyed = data_extraction_tool_greyed(m, &config, false);
                if pick_button(ui, half, data_extraction_label(m).unwrap_or_default(), self.w.mode == m, greyed.as_deref()).clicked() {
                    self.w.set_mode(m);
                }
            }
        });
    }
}
