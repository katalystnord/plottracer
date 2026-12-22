//! The window: top bar, canvas with its floating rail and calibration card, sidebar, tips bar (`layout.tsx`).

use crate::canvas::Canvas;
use crate::icons::{graph_type_icon, Icon, Icons};
use crate::raster::Raster;
use crate::widgets::{bar_button, chip, ending_button, name, tool_button, warning_line, ToolButton};
use crate::workspace::{Confirm, Workspace};
use crate::theme;
use egui::{vec2, Align, Color32, Key, Layout, Modifiers, Rect, RichText, Stroke, Ui};
use plottracer_engine::axes_type_configs::{all_axes_type_configs, common_origin_pairs, option_bool, AxesOptionKind};
use plottracer_engine::calibration_session::GuidanceUi;
use plottracer_engine::marks_visibility::{inert_while_marks_hidden, marks_toggle_label, MARKS_HIDDEN_REASON};
use plottracer_engine::spreadsheet_model::{build_spreadsheet_series, spreadsheet_max_rows};
use plottracer_engine::tool_mode::{ToolMode, DATA_EXTRACTION_MODES};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

const IMAGE_EXTENSIONS: [&str; 9] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "svg"];

#[derive(Default)]
pub struct PlotTracerApp {
    pub w: Workspace,
    icons: Icons,
    canvas: Canvas,
    picking: Option<Receiver<Option<PathBuf>>>,
    canvas_rect: Option<Rect>,
}

impl PlotTracerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        PlotTracerApp::default()
    }

    /// Where the canvas starts in the window, for a test that clicks on the figure.
    pub fn canvas_origin(&self) -> egui::Pos2 {
        self.canvas_rect.map_or(egui::Pos2::ZERO, |r| r.min)
    }

    pub fn open_path(&mut self, path: &Path) {
        match Raster::open(path) {
            Ok(r) => self.w.request_open_image(r, path.file_name().unwrap_or_default().to_string_lossy().into_owned()),
            Err(e) => self.w.error = Some(format!("Could not open the image: {e}")),
        }
    }

    fn pick_image(&mut self, ctx: &egui::Context) {
        if self.picking.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        // the dialog waits for the user: never on the thread that draws
        std::thread::spawn(move || {
            let _ = tx.send(rfd::FileDialog::new().add_filter("Images", &IMAGE_EXTENSIONS).pick_file());
            ctx.request_repaint();
        });
        self.picking = Some(rx);
    }

    fn incoming_files(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.picking {
            match rx.try_recv() {
                Ok(p) => {
                    self.picking = None;
                    if let Some(p) = p {
                        self.open_path(&p);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.picking = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            self.open_path(&p);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let ctrl = Modifiers::COMMAND;
        if ctx.input_mut(|i| i.consume_key(ctrl | Modifiers::SHIFT, Key::Z) || i.consume_key(ctrl, Key::Y)) {
            self.w.redo();
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, Key::Z)) {
            self.w.undo();
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, Key::O)) {
            self.pick_image(ctx);
        }
        if ctx.egui_wants_keyboard_input() || self.w.confirm.is_some() {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k) && i.modifiers.is_none());
        if pressed(Key::H) && self.w.image.is_some() {
            self.w.marks_hidden = !self.w.marks_hidden;
        }
        for (key, mode) in [(Key::Num0, ToolMode::Pan), (Key::Num2, ToolMode::Calibrate), (Key::Num4, ToolMode::PlacePoint), (Key::Num5, ToolMode::Select)] {
            if pressed(key) && self.refusal(mode).is_none() {
                self.pick_tool(mode);
            }
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.w.delete_selected();
        }
        if pressed(Key::Escape) {
            self.w.clear_selection();
        }
    }

    /// Why a tool cannot be used now, in the rail's own words.
    fn refusal(&self, mode: ToolMode) -> Option<&'static str> {
        let w = &self.w;
        if inert_while_marks_hidden(mode.as_str(), w.marks_hidden) {
            return Some(MARKS_HIDDEN_REASON);
        }
        let has_points = w.session.get_dataset_infos().iter().any(|d| d.point_count > 0);
        match mode {
            ToolMode::Pan => None,
            ToolMode::ImageEdit => w.image.is_none().then_some("Open an image first"),
            ToolMode::Calibrate | ToolMode::Legend => (!w.figure_captured).then_some(if w.image.is_some() { "Capture the figure first" } else { "Open an image first" }),
            ToolMode::ErrorBars => w.session.get_config().error_bars_refusal.or((!has_points).then_some("Add data points first")),
            ToolMode::Eraser => (!has_points).then_some("Add data points first"),
            _ => (!w.session.is_calibrated()).then_some("Calibrate the axes first"),
        }
    }

    fn pick_tool(&mut self, mode: ToolMode) {
        self.w.mode = mode;
        if mode == ToolMode::Calibrate {
            self.w.calib_expanded = true;
        }
    }

    // ---------------------------------------------------------------- top bar

    fn top_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let has_image = self.w.image.is_some();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let icons = &mut self.icons;
            let has_points = !self.w.session.get_data_points().is_empty();
            theme::group_frame().show(ui, |ui| {
                if bar_button(ui, icons, Icon::Delete, "", false, has_points, "Clear all points in the active series").clicked() {
                    self.w.confirm = Some(Confirm::ClearPoints);
                }
            });
            let mut open = false;
            theme::group_frame().show(ui, |ui| {
                open = bar_button(ui, icons, Icon::Image, "Open Image", false, true, "Open an image to digitize (or drag and drop one)").clicked();
            });
            theme::group_frame().show(ui, |ui| graph_type_picker(ui, icons, &mut self.w));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::group_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let redo = ToolButton { icon: Icon::Redo, label: "Redo (Ctrl+Y or Ctrl+Shift+Z)", shortcut: "", pressed: false, refused: (!self.w.can_redo()).then_some("Nothing to redo"), foldout: false };
                    if tool_button(ui, icons, redo).clicked() {
                        self.w.redo();
                    }
                    let undo = ToolButton { icon: Icon::Undo, label: "Undo (Ctrl+Z)", shortcut: "", pressed: false, refused: (!self.w.can_undo()).then_some("Nothing to undo"), foldout: false };
                    if tool_button(ui, icons, undo).clicked() {
                        self.w.undo();
                    }
                });
                theme::group_frame().show(ui, |ui| {
                    let hidden = self.w.marks_hidden;
                    let label = format!("{} (H)", marks_toggle_label(hidden));
                    let marks = ToolButton {
                        icon: if hidden { Icon::MarksHidden } else { Icon::MarksVisible },
                        label: &label,
                        shortcut: "",
                        pressed: hidden,
                        refused: (!has_image).then_some("Open an image first"),
                        foldout: false,
                    };
                    if tool_button(ui, icons, marks).clicked() {
                        self.w.marks_hidden = !hidden;
                    }
                    ui.add_enabled_ui(has_image, |ui| {
                        ui.menu_button(format!("{}%", (self.w.view.scale * 100.0).round()), |ui| {
                            for (label, scale) in [("Zoom in", None), ("Zoom out", None), ("Fit", None), ("50%", Some(0.5)), ("100%", Some(1.0)), ("200%", Some(2.0)), ("400%", Some(4.0))] {
                                if ui.button(label).clicked() {
                                    match (label, scale) {
                                        ("Zoom in", _) => self.w.zoom(1.25),
                                        ("Zoom out", _) => self.w.zoom(0.8),
                                        (_, Some(s)) => self.w.zoom_to(s),
                                        _ => self.w.fit(),
                                    }
                                    ui.close();
                                }
                            }
                        });
                    });
                });
            });
            if open {
                self.pick_image(&ctx);
            }
        });
    }

    // ---------------------------------------------------------------- rail

    fn rail(&mut self, ctx: &egui::Context, canvas: Rect) {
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

    // ---------------------------------------------------------------- calibration card

    fn calibration_card(&mut self, ctx: &egui::Context, canvas: Rect) {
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

    fn capture_prompt(&mut self, ui: &mut Ui) {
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

    fn card_heading(&mut self, ui: &mut Ui, calibrated: bool) {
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

    fn walk(&mut self, ui: &mut Ui, calibrated: bool) {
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

    fn repeats(&mut self, ui: &mut Ui, calibrated: bool) {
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

    fn shared_corner(&mut self, ui: &mut Ui, calibrated: bool) {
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

    fn options(&mut self, ui: &mut Ui) {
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

    fn global_fields(&mut self, ui: &mut Ui) {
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

    // ---------------------------------------------------------------- sidebar

    fn sidebar(&mut self, ui: &mut Ui) {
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

    fn series_panel(&mut self, ui: &mut Ui) {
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

    fn table(&mut self, ui: &mut Ui) {
        let greyed = self.w.session.shows_last_calibration();
        let (series, labels) = self.w.session.read_with_last_calibration(|s| {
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

    // ---------------------------------------------------------------- tips bar

    fn tip(&self) -> String {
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

    fn bottom_bar(&mut self, ui: &mut Ui) {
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

    fn question(&mut self, ctx: &egui::Context) {
        let Some(q) = &self.w.confirm else { return };
        let text = match q {
            Confirm::Capture => "Capture the figure to work from.\n\nIs the ENTIRE figure - plot, axes, tick labels and title - clearly visible in the view? Zoom or pan first if any of it is off-screen or too small.\n\nThe captured figure becomes the image you calibrate and trace on.",
            Confirm::ClearPoints => "Clear every point in the active series? This can be undone with Ctrl+Z.",
            Confirm::ResetCalibration => "Reset calibration will also clear every data point, series and measurement - the values depend on the calibration. This can be undone with Ctrl+Z. Continue?",
            Confirm::Discard(_) => "You have unsaved work. Continue and lose it?",
        };
        let mut answer = None;
        let shown = egui::Modal::new(egui::Id::unique("question")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(text);
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ending_button(ui, "OK").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if shown.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(a) = answer {
            self.w.answer(a);
        }
    }

    fn empty_canvas(&mut self, ctx: &egui::Context, canvas: Rect) {
        let mut open = false;
        egui::Area::new(egui::Id::unique("empty")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_CENTER).fixed_pos(canvas.center()).show(ctx, |ui| {
            let image = self.icons.image(ui.ctx(), Icon::Image, 18.0).tint(Color32::WHITE);
            let text = RichText::new("Open an image").color(Color32::WHITE);
            open = ui.add(egui::Button::image_and_text(image, text).fill(theme::PRIMARY).corner_radius(theme::RADIUS).min_size(vec2(0.0, 32.0))).clicked();
        });
        if open {
            self.pick_image(ctx);
        }
    }
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::bold(theme::SMALL)).color(theme::TEXT_LEGEND));
}

fn graph_type_picker(ui: &mut Ui, icons: &mut Icons, w: &mut Workspace) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(8.0);
        ui.label("Graph type");
        let label = w.session.get_config().label;
        let r = bar_button(ui, icons, graph_type_icon(&w.config_id), label, true, true, "Choose the graph type");
        let mut pick = None;
        egui::Popup::menu(&r).show(|ui| {
            egui::Grid::new("types").num_columns(3).spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                for (n, c) in all_axes_type_configs().iter().enumerate() {
                    let on = c.id == w.config_id;
                    let (rect, card) = ui.allocate_exact_size(vec2(108.0, 56.0), egui::Sense::click());
                    card.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, c.label));
                    let ink = if on { Color32::WHITE } else { theme::TEXT };
                    let edge = if on || card.hovered() { theme::PRIMARY } else { theme::BORDER };
                    ui.painter().rect(rect, theme::RADIUS, if on { theme::PRIMARY_CLICKED } else { theme::BG_PRIMARY }, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
                    let at = Rect::from_center_size(rect.center_top() + vec2(0.0, 19.0), vec2(22.0, 22.0));
                    icons.image(ui.ctx(), graph_type_icon(c.id), 22.0).tint(ink).paint_at(ui, at);
                    ui.painter().text(rect.center_bottom() - vec2(0.0, 8.0), egui::Align2::CENTER_BOTTOM, c.label, theme::font(11.0), ink);
                    if card.clicked() {
                        pick = Some(c.id);
                    }
                    if n % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        });
        if let Some(id) = pick {
            w.request_type(id);
        }
    });
}

impl eframe::App for PlotTracerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // a name can hold any character: one that no font draws is a box, never the end of the program
        ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        self.incoming_files(&ctx);
        self.keys(&ctx);
        let bar = |x, y| egui::Frame::new().fill(theme::BG_PANEL).inner_margin(egui::Margin::symmetric(x, y));
        egui::Panel::top("top").frame(bar(10, 5)).show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("bottom").frame(bar(12, 5)).show(ui, |ui| self.bottom_bar(ui));
        egui::Panel::right("right").frame(bar(12, 10)).default_size(320.0).size_range(240.0..=900.0).show(ui, |ui| self.sidebar(ui));
        let canvas = egui::CentralPanel::no_frame().show(ui, |ui| self.canvas.show(ui, &mut self.w)).inner;
        self.canvas_rect = Some(canvas);
        self.rail(&ctx, canvas);
        if self.w.image.is_some() {
            self.calibration_card(&ctx, canvas);
        } else {
            self.empty_canvas(&ctx, canvas);
        }
        self.question(&ctx);
    }
}
