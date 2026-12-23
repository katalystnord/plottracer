//! The Categories stage of the calibration card (`panels/CategoriesCard.tsx`), and the window where names read off
//! the figure are checked before they are written (`panels/OcrReviewCard.tsx`).

use crate::app::PlotTracerApp;
use crate::calibration::LabelTarget;
use crate::calibration_card::{plain, plain_if, secondary, small, stage_row};
use crate::theme;
use crate::widgets::{automatic, name, radio, warning_line};
use egui::{vec2, Key, RichText, TextEdit, Ui};
use plottracer_core::model::banded_axis::TickConvention;
use plottracer_core::model::math_functions::js;
use plottracer_engine::category_stage_rows::{names_row, NamesRow};
use plottracer_engine::category_tick_overlay::{category_regenerate_warning, CATEGORY_TICK_DRAG_HINT, CONVENTION_LABELS};

impl PlotTracerApp {
    pub(crate) fn category_rows(&mut self, ui: &mut Ui) {
        let ca = self.w.session.get_category_axis();
        let (declared, convention, moved) = (ca.has_declared_count(), ca.get_convention(), ca.has_adjustments());
        if !declared {
            ui.label(secondary("The calibration has not placed the category axis yet - its last two clicks are the axis ends."));
        }
        stage_row(ui, "Ticks at", |ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for (c, words) in [(TickConvention::Edge, CONVENTION_LABELS.edge), (TickConvention::Centered, CONVENTION_LABELS.centred)] {
                if radio(ui, true, convention == c, small(words)).on_hover_text(CATEGORY_TICK_DRAG_HINT).clicked() {
                    self.w.set_tick_convention(c);
                }
            }
            if declared {
                let tip = "Look just outside the axis for the tick marks the figure draws, and move the ticks onto them";
                if automatic(ui, |ui| plain(ui, "Find the figure's own ticks")).on_hover_text(tip).clicked() {
                    self.w.detect_ticks();
                }
            }
        });
        if let Some(n) = self.w.calib.tick_notice.clone() {
            if n.failed {
                warning_line(ui, &mut self.icons, &n.text);
            } else {
                ui.label(secondary(n.text));
            }
        }
        if declared {
            let offered = self.w.calib.name_offer.as_ref().filter(|_| self.w.session.is_calibrated()).map(|o| o.names.len() as f64);
            let armed = self.w.reading_labels() == Some(LabelTarget::Category);
            stage_row(ui, "Names", |ui| match names_row(offered, armed) {
                NamesRow::Offer { text } => {
                    ui.label(small(text));
                    let (used, checked) = (plain(ui, "Use them").clicked(), plain(ui, "Check them").clicked());
                    if used {
                        if let Some(names) = self.w.calib.name_offer.clone() {
                            self.w.use_names(&names);
                        }
                    } else if checked {
                        self.w.calib.checking = self.w.calib.name_offer.clone();
                    }
                }
                NamesRow::Read { label } => {
                    if plain(ui, label).on_hover_text("Read the category names off the figure instead of typing them").clicked() {
                        self.w.arm_labels(LabelTarget::Category);
                    }
                }
            });
        }
        if let Some(t) = category_regenerate_warning(moved) {
            ui.label(secondary(t));
        }
    }

    /// Names read from the figure, each beside how sure the reader was: nothing is written until Apply names.
    pub(crate) fn names_window(&mut self, ctx: &egui::Context) {
        if self.w.calib.checking.is_none() {
            return;
        }
        let busy = self.auto_axes.reading_again();
        let current: Vec<String> = self.w.session.get_category_axis().get_categories().to_vec();
        let (mut apply, mut cancel, mut again) = (false, ctx.input(|i| i.key_pressed(Key::Escape)), None);
        let deg = |d: f64| format!("{}\u{b0}", js::number_to_string(js::round(d)));
        egui::Modal::new(egui::Id::unique("names-read")).frame(crate::theme::question_frame()).show(ctx, |ui| {
            let Some(c) = &mut self.w.calib.checking else { return };
            ui.set_width((ctx.content_rect().width() - 92.0).clamp(200.0, 516.0));
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new("Names read from the figure").font(theme::bold(theme::REGULAR)));
            ui.label(secondary("Check each one against the figure and correct anything misread. Apply puts them on the categories; a row you leave empty is left alone."));
            ui.horizontal(|ui| {
                ui.label(secondary("Read at"));
                ui.label(RichText::new(deg(c.slider)).font(theme::bold(12.0)));
                ui.spacing_mut().slider_width = (ui.available_width() - 100.0).max(120.0);
                // the rail is the fields' white elsewhere, and this window is white
                let slider = egui::Slider::new(&mut c.slider, -90.0..=90.0).step_by(1.0).show_value(false).trailing_fill(true);
                let r = ui
                    .scope(|ui| {
                        ui.visuals_mut().widgets.inactive.bg_fill = theme::BORDER;
                        ui.add_enabled(!busy, slider)
                    })
                    .inner;
                name(ui, &r, "Angle of the labels");
                let moved = js::round(c.slider) != js::round(c.degrees);
                if plain_if(ui, !busy && moved, if busy { "Reading\u{2026}" } else { "Read again" }).clicked() {
                    again = Some(js::round(c.slider));
                }
            });
            ui.horizontal(|ui| {
                let w = ui.available_width();
                for (at, words) in [(egui::Align2::LEFT_TOP, "\u{2212}90\u{b0}"), (egui::Align2::CENTER_TOP, "0\u{b0} (flat)"), (egui::Align2::RIGHT_TOP, "90\u{b0}")] {
                    let r = egui::Rect::from_min_size(ui.max_rect().min, vec2(w, 14.0));
                    ui.painter().text(at.pos_in_rect(&r), at, words, theme::font(11.0), theme::TEXT_LEGEND);
                }
                ui.add_space(w);
            });
            ui.add_space(8.0);
            let legend = |t: String| RichText::new(t).size(12.0).color(theme::TEXT_LEGEND);
            if js::round(c.degrees) != js::round(c.measured) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(legend(format!("These names were read at {}, the angle you set. We measured {}.", deg(c.degrees), deg(c.measured))));
                    if plain_if(ui, !busy, &format!("Back to {}", deg(c.measured))).clicked() {
                        again = Some(js::round(c.measured));
                    }
                });
            } else {
                ui.label(legend(format!(
                    "These names were read at {}, measured by reading the band at each angle and keeping the best. Move the slider if the labels sit at a different angle.",
                    deg(c.degrees)
                )));
            }
            if let Some(n) = &c.notice {
                warning_line(ui, &mut self.icons, n);
            }
            let tall = (ctx.content_rect().height() - 320.0).max(80.0);
            egui::ScrollArea::vertical().max_height(tall).show(ui, |ui| {
                let field = (ui.available_width() - 90.0).max(80.0);
                egui::Grid::new("names").num_columns(3).spacing(vec2(10.0, 4.0)).show(ui, |ui| {
                    ui.label(legend("#".into()));
                    ui.label(legend("name".into()));
                    ui.label(legend("conf.".into()));
                    ui.end_row();
                    for row in &mut c.names {
                        ui.label(legend((row.category_index + 1).to_string()));
                        // what an empty row leaves standing is the category's name now
                        let now = current.get(row.category_index).filter(|n| !n.is_empty() && c.target == LabelTarget::Category);
                        let r = ui.add_sized(vec2(field, 24.0), TextEdit::singleline(&mut row.text).hint_text(now.map_or("not read", String::as_str)));
                        name(ui, &r, &format!("Name {}", row.category_index + 1));
                        ui.label(secondary(js::number_to_string(js::round(row.confidence))));
                        ui.end_row();
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                apply = ui.button("Apply names").clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
        if apply {
            if let Some(c) = self.w.calib.checking.clone() {
                self.w.use_names(&c);
            }
        } else if cancel {
            self.w.calib.checking = None;
            self.w.calib.name_offer = None;
            self.w.calib.label_row = None;
            self.w.calib.refusal = None;
        } else if let (Some(d), Some(c)) = (again, self.w.calib.checking.as_mut()) {
            c.notice = None;
            let (target, band) = (c.target, c.band.clone());
            self.read_names(ctx, target, band, false, Some(d));
        }
    }
}
