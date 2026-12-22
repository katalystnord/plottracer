//! The calibration card at the top of the canvas: capture first, then the walk, then one folded line.

use crate::app::PlotTracerApp;
use crate::icons::Icon;
use crate::widgets::{chip, ending_button, name};
use crate::workspace::Confirm;
use crate::theme;
use egui::{vec2, Color32, Key, Rect, RichText, Ui};
use plottracer_engine::axes_type_configs::{common_origin_pairs, option_bool, AxesOptionKind};

impl PlotTracerApp {
    pub(crate) fn calibration_card(&mut self, ctx: &egui::Context, canvas: Rect) {
        let calibrated = self.w.session.is_calibrated();
        egui::Area::new(egui::Id::unique("calibration")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_TOP).fixed_pos(canvas.center_top() + vec2(0.0, 8.0)).show(ctx, |ui| {
            theme::floating_card(calibrated).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                if !self.w.figure_captured {
                    self.capture_prompt(ui);
                    return;
                }
                self.card_heading(ui, calibrated);
                if self.w.calib_expanded {
                    self.walk(ui, calibrated);
                }
            });
        });
    }

    pub(crate) fn capture_prompt(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new("Capture figure first").font(theme::bold(theme::REGULAR)));
                ui.label(RichText::new("What you see in the window is what you capture.").size(theme::SMALL).color(theme::TEXT_SECONDARY));
            });
            let image = self.icons.image(ui.ctx(), Icon::Camera, 18.0).tint(Color32::WHITE);
            let text = RichText::new("Capture figure").font(theme::bold(theme::REGULAR)).color(Color32::WHITE);
            if ui.add(egui::Button::image_and_text(image, text).fill(theme::PRIMARY).corner_radius(theme::RADIUS).min_size(vec2(0.0, 28.0))).clicked() {
                self.w.confirm = Some(Confirm::Capture);
            }
        });
    }

    pub(crate) fn card_heading(&mut self, ui: &mut Ui, calibrated: bool) {
        ui.horizontal(|ui| {
            let open = self.w.calib_expanded;
            let (r, fold) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::click());
            let tip = if open { "Fold calibration" } else { "Unfold calibration" };
            fold.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
            self.icons.image(ui.ctx(), Icon::ChevronDown, 16.0).tint(theme::ICON).rotate(turn, vec2(0.5, 0.5)).paint_at(ui, r);
            if fold.on_hover_text(tip).clicked() {
                self.w.calib_expanded = !open;
            }
            ui.label(RichText::new("Calibration").font(theme::bold(theme::REGULAR)));
            let steps = self.w.session.get_steps().len();
            let placed = self.w.session.get_placed_points().0.len();
            let (status, color) = if calibrated { ("Calibrated \u{2713}".to_string(), theme::PRIMARY) } else { (format!("{placed}/{steps} set"), theme::TEXT_LEGEND) };
            ui.label(RichText::new(status).size(theme::SMALL).color(color));
            if !calibrated && self.w.session.get_current_step().is_none() && ending_button(ui, "Calibrate").clicked() {
                self.w.run_calibration();
            }
            if ui.button(RichText::new("Reset calibration").size(12.0)).clicked() {
                self.w.request_reset();
            }
        });
    }

    pub(crate) fn walk(&mut self, ui: &mut Ui, calibrated: bool) {
        let steps = self.w.session.get_steps();
        let current = self.w.session.get_current_step().map(|s| s.key);
        let pending = self.w.session.get_pending_pixel().is_some();
        let mut choose = None;
        let mut confirm = false;
        egui::Grid::new("walk").num_columns(2).spacing(vec2(16.0, 5.0)).show(ui, |ui| {
            for (n, step) in steps.iter().enumerate() {
                let placed = self.w.session.get_placed_points().get(&step.key).cloned();
                let active = current.as_deref() == Some(step.key.as_str());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let r = chip(ui, &step.label, theme::hex(&step.color), placed.is_some(), active);
                    if r.on_hover_text(format!("Place {}: then click its position on the figure", step.label)).clicked() {
                        choose = Some(step.key.clone());
                    }
                    let grey = |ui: &mut Ui, t: &str| {
                        ui.label(RichText::new(t).size(12.0).color(theme::TEXT_LEGEND));
                    };
                    if step.value_fields.is_empty() {
                        grey(ui, if placed.is_some() { "placed" } else if active { "click image" } else { "-" });
                    } else if active && pending {
                        let n_fields = step.value_fields.len();
                        self.w.value_inputs.resize(n_fields, String::new());
                        for (i, f) in step.value_fields.iter().enumerate() {
                            let id = egui::Id::unique(("value", i));
                            let edit = egui::TextEdit::singleline(&mut self.w.value_inputs[i]).id(id).desired_width(56.0).hint_text(&f.label);
                            let r = ui.add(edit);
                            name(ui, &r, &format!("{} {}", step.label, f.label));
                            if i == 0 && std::mem::take(&mut self.w.focus_value) {
                                r.request_focus();
                            }
                            // Enter goes to the next box, and confirms from the last
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                if i + 1 < n_fields {
                                    ui.memory_mut(|m| m.request_focus(egui::Id::unique(("value", i + 1))));
                                } else {
                                    confirm = true;
                                }
                            }
                        }
                        confirm |= ui.button("OK").clicked();
                    } else if let Some(p) = &placed {
                        ui.label(RichText::new(p.values.join(", ")).size(12.0));
                    } else {
                        grey(ui, if active { "click image" } else { "-" });
                    }
                });
                if n % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if let Some(k) = choose {
            self.w.choose_step(&k);
        }
        if confirm {
            self.w.confirm_value();
        }
        self.repeats(ui, calibrated);
        self.shared_corner(ui, calibrated);
        self.options(ui);
        self.global_fields(ui);
    }

    pub(crate) fn repeats(&mut self, ui: &mut Ui, calibrated: bool) {
        let Some(rep) = self.w.session.get_repeating_step_info().cloned() else { return };
        if calibrated {
            return;
        }
        ui.horizontal(|ui| {
            let n = self.w.session.get_repeat_count();
            if ui.button(RichText::new(format!("+ Add {}", rep.noun)).size(12.0)).clicked() && self.w.session.add_repeat() {
                self.w.commit();
            }
            let remove = egui::Button::new(RichText::new(format!("\u{2212} Remove {}", rep.noun)).size(12.0));
            if ui.add_enabled(n > rep.min, remove).clicked() && self.w.session.remove_repeat() {
                self.w.commit();
            }
            let noun = if n == 1 { rep.noun } else { rep.noun_plural };
            ui.label(RichText::new(format!("{n} {noun} - {}", rep.hint)).size(12.0).color(theme::TEXT_LEGEND));
        });
    }

    pub(crate) fn shared_corner(&mut self, ui: &mut Ui, calibrated: bool) {
        let c = self.w.session.get_config();
        if c.common_origin.is_none() || c.common_origin_always == Some(true) || calibrated {
            return;
        }
        let steps = self.w.session.get_steps();
        let name = |k: &str| steps.iter().find(|s| s.key == k).map_or(k.to_string(), |s| s.label.clone());
        let pairs = common_origin_pairs(c);
        let shared = pairs.iter().map(|p| format!("{} & {}", name(p.from), name(p.to))).collect::<Vec<_>>().join(", ");
        let text = if pairs.len() > 1 { format!("Shared corners - {shared} are the same points") } else { format!("Common origin - {shared} are the same point") };
        let mut on = self.w.common_origin;
        if ui.checkbox(&mut on, RichText::new(text).size(12.0).color(theme::TEXT_SECONDARY)).changed() {
            self.w.set_common_origin(on);
        }
    }

    pub(crate) fn options(&mut self, ui: &mut Ui) {
        let options = self.w.session.get_config().options.clone().unwrap_or_default();
        let values = self.w.session.get_options().clone();
        let mut change: Option<(&'static str, String)> = None;
        ui.horizontal(|ui| {
            for o in &options {
                if o.only_when.is_some_and(|k| !option_bool(&values, k)) {
                    continue;
                }
                let label = RichText::new(o.label).size(12.0).color(theme::TEXT_SECONDARY);
                ui.add_enabled_ui(o.active_when.is_none_or(|k| option_bool(&values, k)), |ui| match &o.kind {
                    AxesOptionKind::Checkbox { .. } => {
                        let mut on = option_bool(&values, o.key);
                        if ui.checkbox(&mut on, label).changed() {
                            change = Some((o.key, on.to_string()));
                        }
                    }
                    AxesOptionKind::Choice { choices, default } => {
                        let now = values.get(o.key).map_or(*default, String::as_str);
                        ui.label(label);
                        let list = egui::ComboBox::from_id_salt(o.key).selected_text(choices.iter().find(|c| c.0 == now).map_or(now, |c| c.1)).show_ui(ui, |ui| {
                            for (v, text) in choices {
                                if ui.selectable_label(*v == now, *text).clicked() {
                                    change = Some((o.key, v.to_string()));
                                }
                            }
                        });
                        name(ui, &list.response, o.label);
                    }
                    AxesOptionKind::Text { placeholder, .. } => {
                        let mut text = values.get(o.key).cloned().unwrap_or_default();
                        ui.label(label);
                        let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(80.0).hint_text(placeholder.unwrap_or("")));
                        name(ui, &r, o.label);
                        if r.changed() {
                            change = Some((o.key, text));
                        }
                    }
                });
            }
        });
        if let Some((k, v)) = change {
            self.w.session.set_option(k, &v);
            self.w.commit();
        }
    }

    pub(crate) fn global_fields(&mut self, ui: &mut Ui) {
        let fields = self.w.session.get_config().global_fields.clone();
        for f in fields {
            let mut text = self.w.session.get_global_field_values().get(f.key).cloned().unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(RichText::new(f.label).size(12.0).color(theme::TEXT_SECONDARY));
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(110.0));
                name(ui, &r, f.label);
                if r.changed() {
                    self.w.session.set_global_field_value(f.key, &text);
                }
                if r.lost_focus() {
                    self.w.commit();
                }
            });
        }
    }
}
