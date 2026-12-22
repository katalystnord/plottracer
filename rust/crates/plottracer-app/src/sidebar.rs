//! The sidebar: messages, the series, and the table of what was read.

use crate::app::PlotTracerApp;
use crate::widgets::{name, warning_line};
use crate::theme;
use egui::{vec2, RichText, Stroke, Ui};
use plottracer_engine::spreadsheet_model::{build_spreadsheet_series, spreadsheet_max_rows};

impl PlotTracerApp {
    pub(crate) fn sidebar(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 8.0;
        if let Some(e) = self.w.error.clone() {
            warning_line(ui, &mut self.icons, &e);
        }
        if let Some(n) = &self.w.notice {
            ui.label(RichText::new(n).color(theme::TEXT_SECONDARY));
        }
        heading(ui, "Series");
        self.series_panel(ui);
        if let Some(e) = self.w.session.get_calibration_error().map(str::to_string) {
            warning_line(ui, &mut self.icons, &e);
        }
        if self.w.session.is_calibrated() || self.w.session.shows_last_calibration() {
            heading(ui, "Data points");
            self.table(ui);
        }
    }

    pub(crate) fn series_panel(&mut self, ui: &mut Ui) {
        let infos = self.w.session.get_dataset_infos();
        let counts = self.w.session.records_points();
        let title = |i: &plottracer_engine::calibration_session::DatasetInfo| if counts { format!("{} ({})", i.name, i.point_count) } else { i.name.clone() };
        let Some(active) = infos.iter().find(|i| i.active).cloned() else { return };
        let list = egui::ComboBox::from_id_salt("series").width(ui.available_width() - 4.0).selected_text(title(&active)).show_ui(ui, |ui| {
            for i in &infos {
                if ui.selectable_label(i.active, title(i)).clicked() {
                    self.w.session.set_active_dataset(i.index as i64);
                    self.w.clear_selection();
                }
            }
            if ui.selectable_label(false, "+ Add series").clicked() {
                self.w.session.add_dataset(None);
                self.w.clear_selection();
                self.w.commit();
            }
        });
        name(ui, &list.response, "Series");
        ui.horizontal(|ui| {
            let mut c = [active.color[0].round() as u8, active.color[1].round() as u8, active.color[2].round() as u8];
            let color = ui.color_edit_button_srgb(&mut c);
            name(ui, &color, "Series color");
            if color.changed() {
                self.w.session.set_dataset_color(active.index, c.map(f64::from));
                self.w.commit();
            }
            let id = egui::Id::unique(("series-name", active.index));
            let mut draft = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| active.name.clone());
            let r = ui.add(egui::TextEdit::singleline(&mut draft).desired_width(ui.available_width() - 64.0));
            name(ui, &r, "Series name");
            if r.changed() {
                ui.data_mut(|d| d.insert_temp(id, draft.clone()));
            }
            if r.lost_focus() {
                ui.data_mut(|d| d.remove::<String>(id));
                if draft != active.name {
                    self.w.error = self.w.session.rename_dataset(active.index, &draft);
                    self.w.commit();
                }
            }
            if ui.add_enabled(infos.len() > 1, egui::Button::new("Delete")).clicked() {
                self.w.session.remove_dataset(active.index as i64);
                self.w.clear_selection();
                self.w.commit();
            }
        });
    }

    pub(crate) fn table(&mut self, ui: &mut Ui) {
        let greyed = self.w.session.shows_last_calibration();
        let (series, labels) = self.w.session.quiet().read_with_last_calibration(|s| {
            (build_spreadsheet_series(&s.spreadsheet_points(), &s.sheet_dataset_infos(), s), s.get_table_value_labels())
        });
        let rows = spreadsheet_max_rows(&series);
        if rows == 0 {
            ui.label(RichText::new("No points yet").color(theme::TEXT_LEGEND));
            return;
        }
        let ink = if greyed { theme::TEXT_LEGEND.gamma_multiply(0.55) } else { theme::TEXT };
        let picked = self.w.active_point.or(if self.w.selected.len() == 1 { self.w.selected.first().copied() } else { None });
        let mut choose = None;
        egui::Frame::new().fill(theme::BG_PRIMARY).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(theme::RADIUS).inner_margin(6).show(ui, |ui| {
            egui::ScrollArea::both().auto_shrink([false, true]).max_height((ui.available_height() - 12.0).max(80.0)).show_rows(ui, 16.0, rows + 2, |ui, range| {
                egui::Grid::new("points").num_columns(1 + series.len() * labels.len()).min_row_height(16.0).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                    for r in range {
                        match r {
                            0 => {
                                ui.label("");
                                for s in &series {
                                    let name = RichText::new(format!("\u{25a0} {}", s.name)).font(theme::bold(12.0)).color(if s.active { theme::PRIMARY } else { theme::TEXT });
                                    ui.add(egui::Label::new(name).extend());
                                    for _ in 1..labels.len() {
                                        ui.label("");
                                    }
                                }
                            }
                            1 => {
                                ui.label(RichText::new("#").color(theme::TEXT_LEGEND));
                                for _ in &series {
                                    for l in &labels {
                                        ui.label(RichText::new(l).size(12.0).color(theme::TEXT_SECONDARY));
                                    }
                                }
                            }
                            _ => {
                                let row = r - 2;
                                ui.label(RichText::new((row + 1).to_string()).color(theme::TEXT_LEGEND));
                                for s in &series {
                                    for dim in 0..labels.len() {
                                        let v = s.display.get(row).and_then(|d| d.as_ref()).and_then(|d| d.get(dim));
                                        let text = v.map_or(String::new(), |v| plottracer_core::model::math_functions::js::number_to_string(*v));
                                        let here = s.active && picked.is_some() && s.pixel_indices.get(row).copied() == picked;
                                        let mut t = RichText::new(text).color(ink);
                                        if here {
                                            t = t.background_color(theme::SELECTED_ROW);
                                        }
                                        if ui.add(egui::Label::new(t).sense(egui::Sense::click())).clicked() {
                                            choose = s.pixel_indices.get(row).map(|&p| (s.index, p));
                                        }
                                    }
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
            });
        });
        if let Some((series, point)) = choose {
            self.w.session.set_active_dataset(series as i64);
            self.w.clear_selection();
            self.w.active_point = Some(point);
            self.w.selected = vec![point];
        }
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::bold(theme::SMALL)).color(theme::TEXT_LEGEND));
}
