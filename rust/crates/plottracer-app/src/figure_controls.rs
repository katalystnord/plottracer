//! The two controls that stand on the figure because they are judged by looking at it: "Exploded slice" on a pie
//! (`ExplodedSliceControl.tsx`), and which way the candles read (`candle-flip-card` in `Workspace.tsx`).

use crate::app::PlotTracerApp;
use crate::theme;
use crate::widgets::checkbox;
use egui::{vec2, Align2, Color32, CornerRadius, Id, Margin, Rect, RichText, Shadow, Stroke, Ui};
use plottracer_engine::calibration_session::ExplodedStage;
use plottracer_engine::tool_mode::ToolMode;

fn shadow(y: i8, blur: u8, alpha: u8) -> Shadow {
    Shadow { offset: [0, y], blur, spread: 0, color: Color32::from_black_alpha(alpha) }
}

/// What was read, before the offer to swap it: all one way is also what a failed reading looks like.
fn candle_reading(rising: usize, all: usize) -> String {
    let word = if rising == 0 { "falling" } else { "rising" };
    match all {
        1 => format!("This candle reads as {word}"),
        _ if rising == 0 || rising == all => format!("All {all} read as {word} - one body color in this figure"),
        _ => format!("Read from the figure: {rising} rising, {} falling", all - rising),
    }
}

impl PlotTracerApp {
    pub(crate) fn figure_controls(&mut self, ctx: &egui::Context, canvas: Rect) {
        if self.w.image.is_none() || !self.w.session.is_calibrated() {
            return;
        }
        match self.w.config_id.as_str() {
            "pie" if self.w.mode == ToolMode::PlacePoint => self.exploded_slice(ctx, canvas),
            "candlestick" => self.candle_card(ctx, canvas),
            _ => {}
        }
    }

    fn exploded_slice(&mut self, ctx: &egui::Context, canvas: Rect) {
        let stage = self.w.session.get_exploded_stage();
        let armed = stage != ExplodedStage::Off;
        let corner = canvas.max - vec2(16.0, 16.0);
        let button = egui::Area::new(Id::unique("exploded-slice")).order(egui::Order::Middle).pivot(Align2::RIGHT_BOTTOM).fixed_pos(corner).show(ctx, |ui| {
            let text = RichText::new(if armed { "Exploded slice - cancel" } else { "Exploded slice" }).font(theme::bold(theme::REGULAR)).color(Color32::WHITE);
            egui::Frame::new().corner_radius(8).shadow(shadow(2, 8, 71)).show(ui, |ui| {
                let b = egui::Button::new(text)
                    .fill(if armed { theme::PRIMARY_HOVER } else { theme::PRIMARY })
                    .stroke(Stroke::new(2.0, if armed { theme::PRIMARY_CLICKED } else { Color32::TRANSPARENT }))
                    .corner_radius(8)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .min_size(vec2(0.0, 36.0))
                    .selected(armed);
                ui.spacing_mut().button_padding = vec2(16.0, 9.0);
                let r = ui.add(b).on_hover_text("This slice is pulled out of the pie - click its tip first, then its two edges");
                if r.clicked() {
                    self.w.toggle_exploded_slice();
                }
                r.rect
            })
            .inner
        });
        if !armed {
            return;
        }
        let reached = if stage == ExplodedStage::Apex { 0 } else { 1 + self.w.session.get_exploded_edges_placed() };
        // the three clicks land under it: only text, and no click stops here
        let above = button.inner.right_top() - vec2(0.0, 8.0);
        egui::Area::new(Id::unique("exploded-guide")).order(egui::Order::Middle).interactable(false).pivot(Align2::RIGHT_BOTTOM).fixed_pos(above).show(ctx, |ui| {
            let frame = egui::Frame::new().fill(theme::BG_PRIMARY).stroke(theme::line(theme::BORDER)).corner_radius(8).inner_margin(Margin::symmetric(14, 12)).shadow(shadow(4, 16, 46));
            frame.show(ui, |ui| guide(ui, reached));
        });
    }

    fn candle_card(&mut self, ctx: &egui::Context, canvas: Rect) {
        let glyphs = self.w.session.get_candlestick_glyphs();
        if glyphs.is_empty() {
            return;
        }
        let text = candle_reading(glyphs.iter().filter(|g| g.rising).count(), glyphs.len());
        // clear of the armed pipette's own line
        let up = 10.0 + if self.w.eyedropper.is_some() { 42.0 } else { 0.0 };
        let was = self.w.session.candles_flipped();
        let id = Id::unique("candle-card");
        // the card belongs to the canvas but for its checkbox: it takes the pointer only over that
        let over = ctx.data(|d| d.get_temp::<Rect>(id)).zip(ctx.pointer_hover_pos()).is_some_and(|(r, p)| r.contains(p));
        egui::Area::new(id).order(egui::Order::Middle).interactable(over).pivot(Align2::CENTER_BOTTOM).fixed_pos(canvas.center_bottom() - vec2(0.0, up)).show(ctx, |ui| {
            let frame = egui::Frame::new().fill(theme::BG_PRIMARY).stroke(theme::line(theme::BORDER)).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(12, 6)).shadow(shadow(2, 6, 46));
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    let small = |t: &str| RichText::new(t).size(theme::SMALL).color(theme::TEXT_SECONDARY);
                    ui.add(egui::Label::new(small(&text)).extend());
                    let mut flipped = was;
                    let r = checkbox(ui, true, &mut flipped, small("Swap which color rises"));
                    ctx.data_mut(|d| d.insert_temp(id, r.rect));
                    if flipped != was {
                        self.w.session.set_candles_flipped(flipped);
                        self.w.commit();
                    }
                });
            });
        });
    }
}

fn guide(ui: &mut Ui, reached: usize) {
    ui.set_width(240.0);
    ui.spacing_mut().item_spacing.y = 3.0;
    let small = |t: &str| RichText::new(t).size(theme::SMALL);
    ui.label(RichText::new("Exploded slice").font(theme::bold(theme::REGULAR)).color(theme::TEXT));
    ui.add_space(3.0);
    ui.label(small("A slice pulled out of the pie has its own tip, so its edges no longer point at the pie's center. Clicked here, it is measured about that tip.").color(theme::TEXT_SECONDARY));
    ui.add_space(5.0);
    for (i, text) in ["Click the slice\u{2019}s tip", "Click its first edge", "Click its second edge"].into_iter().enumerate() {
        let (done, now) = (i < reached, i == reached);
        ui.horizontal(|ui| {
            let mark = if done { "\u{2713}".to_string() } else { format!("{}.", i + 1) };
            let ink = if done || now { theme::TEXT } else { theme::TEXT_SECONDARY };
            let font = if now { theme::bold(theme::SMALL) } else { theme::font(theme::SMALL) };
            ui.label(RichText::new(mark).font(font.clone()).color(if done { theme::PRIMARY } else { ink }));
            ui.label(RichText::new(text).font(font).color(ink));
        });
    }
    ui.add_space(5.0);
    ui.label(small("This slice only - the next sector goes back to the pie's center.").color(theme::TEXT_SECONDARY));
}

#[cfg(test)]
mod tests {
    use super::candle_reading;

    #[test]
    fn the_reading_is_said_before_the_offer_to_swap_it() {
        assert_eq!(candle_reading(1, 1), "This candle reads as rising");
        assert_eq!(candle_reading(0, 8), "All 8 read as falling - one body color in this figure");
        assert_eq!(candle_reading(5, 8), "Read from the figure: 5 rising, 3 falling");
    }
}
