//! The Legend card (`LegendCard.tsx`): detect the legend, mark it, or mask an area. Nothing read from the legend is
//! shown here; the figure shows its rectangle, with corners to move while the card is open.

use crate::app::PlotTracerApp;
use crate::card::{self, CardLook};
use crate::extraction::RunKind;
use crate::extraction_card::pick_button;
use crate::overlays::{BoxDrag, Gesture, GestureKind};
use crate::rail::RailTool;
use crate::theme;
use crate::widgets::auto_button;
use crate::workspace::Workspace;
use egui::{vec2, Margin, RichText};
use plottracer_core::model::plot_data_format::NotDataRegion;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::image_edit::{clamp_crop_rect, CropRect};
use plottracer_engine::tool_mode::ToolMode;

/// What the next box dragged on the figure records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegendDrag {
    Legend,
    Mask,
    /// A bubble chart's size key.
    SizeKey,
}

/// The armed drag. It answers only while the Legend card is open, so folding the card puts it down.
pub fn legend_gesture(w: &Workspace) -> Option<Gesture> {
    (w.mode == ToolMode::Legend && w.legend_drag.is_some()).then(|| Gesture::new(GestureKind::Box { solid: false, done: Workspace::legend_dragged }))
}

impl Workspace {
    fn legend_dragged(&mut self, b: BoxDrag) {
        let Some(rect) = b.rect() else { return };
        match self.legend_drag.take() {
            Some(LegendDrag::Legend) => self.mark_legend(rect),
            Some(LegendDrag::Mask) => self.mask_area(rect),
            Some(LegendDrag::SizeKey) => self.ask_run(RunKind::ReadSizeKey([rect.x, rect.y, rect.width, rect.height])),
            None => {}
        }
    }

    pub fn mark_legend(&mut self, rect: DataArea) {
        self.session.set_legend_region(rect);
        self.commit();
    }

    /// Mask an area: recorded, never painted. Every reader sees it blanked.
    pub fn mask_area(&mut self, r: DataArea) {
        let Some(img) = &self.image else { return };
        let rect = CropRect { x: r.x, y: r.y, width: r.width, height: r.height };
        let Some(c) = clamp_crop_rect(&rect, img.width as f64, img.height as f64) else {
            self.calib.refusal = Some("That area is not inside the figure.".into());
            return;
        };
        let mut all = self.session.get_not_data_regions();
        all.push(NotDataRegion { x: c.x, y: c.y, width: c.width, height: c.height, legend: false });
        self.session.set_not_data_regions(&all);
        self.commit();
    }
}

/// The bottom bar's words while a box is waited for.
pub fn legend_tip(w: &Workspace) -> Option<&'static str> {
    match w.legend_drag.filter(|_| w.mode == ToolMode::Legend)? {
        LegendDrag::Legend => Some("Mark the legend: drag a box from one corner of it to the opposite corner."),
        LegendDrag::SizeKey => Some("Mark the size key: drag a box round its circles and the numbers beside them."),
        LegendDrag::Mask => Some("Mask an area: drag a box from one corner of it to the opposite corner. Every tool leaves it out."),
    }
}

impl PlotTracerApp {
    pub(crate) fn legend_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::Legend) else { return };
        let look = CardLook { width: 198.0, margin: Margin::symmetric(10, 8), gap: 6.0, click_through: true };
        card::show(ctx, "legend", at, look, |ui| {
            card::title(ui, "Legend");
            let wide = ui.available_width();
            let detecting = self.w.extraction.run.as_ref().is_some_and(|r| r.kind == RunKind::DetectLegend);
            let label = if detecting { "Detecting\u{2026}" } else { "Auto detect legend" };
            if auto_button(ui, !self.w.extraction.busy(), vec2(wide, 24.0), RichText::new(label).size(theme::SMALL)).clicked() {
                self.w.legend_drag = None;
                self.w.ask_run(RunKind::DetectLegend);
            }
            let bubbles = self.w.reads_bubbles();
            for (label, drag) in [("Mark legend", LegendDrag::Legend), ("Mask an area", LegendDrag::Mask), ("Mark size key", LegendDrag::SizeKey)] {
                if drag == LegendDrag::SizeKey && !bubbles {
                    continue;
                }
                if pick_button(ui, wide, label, self.w.legend_drag == Some(drag), None).clicked() {
                    self.w.legend_drag = Some(drag);
                }
            }
            if bubbles {
                self.size_key_part(ui);
            }
        });
    }
}
