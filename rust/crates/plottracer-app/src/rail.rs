//! The tool rail floating at the canvas's left edge.

use crate::app::PlotTracerApp;
use crate::icons::Icon;
use crate::widgets::{tool_button, ToolButton};
use crate::theme;
use egui::{vec2, Rect};
use plottracer_engine::tool_mode::{ToolMode, DATA_EXTRACTION_MODES};

impl PlotTracerApp {
    pub(crate) fn rail(&mut self, ctx: &egui::Context, canvas: Rect) {
        let mode = self.w.mode;
        let groups: [&[(Icon, &str, &str, ToolMode, bool)]; 2] = [
            &[(Icon::Hand, "Pan", "0", ToolMode::Pan, false), (Icon::PlacePoint, "Calibrate", "2", ToolMode::Calibrate, false)],
            &[
                (Icon::AutoTrace, "Data extraction", "4", ToolMode::PlacePoint, false),
                (Icon::SelectBox, "Select - Del removes", "5", ToolMode::Select, false),
                (Icon::Erase, "Erase - click a point", "", ToolMode::Eraser, false),
            ],
        ];
        let mut picked = None;
        egui::Area::new(egui::Id::unique("rail")).order(egui::Order::Middle).pivot(egui::Align2::LEFT_CENTER).fixed_pos(canvas.left_center() + vec2(8.0, 0.0)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for g in groups {
                theme::floating_card(false).fill(theme::BG_PANEL).inner_margin(4).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.vertical(|ui| {
                        for &(icon, label, shortcut, m, foldout) in g {
                            let pressed = mode == m || (m == ToolMode::PlacePoint && DATA_EXTRACTION_MODES.contains(&mode));
                            let refused = self.refusal(m);
                            if tool_button(ui, &mut self.icons, ToolButton { icon, label, shortcut, pressed, refused, foldout }).clicked() {
                                picked = Some(m);
                            }
                        }
                    });
                });
            }
        });
        if let Some(m) = picked {
            self.pick_tool(m);
        }
    }
}
