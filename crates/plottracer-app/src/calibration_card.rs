//! The calibration card at the top of the canvas (`Workspace.tsx`, `calibration-bar`): capture first, then the walk,
//! then the type's second stage, then one folded line. What it shows is the engine's `calibration_card_model`.

use crate::app::PlotTracerApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{auto_button, checkbox, chip, name, radio};
use crate::workspace::Confirm;
use egui::{vec2, Color32, Id, Key, Rect, Response, RichText, TextEdit, Ui};
use plottracer_engine::axes_type_configs::{common_origin_pairs, option_bool, AxesOption, AxesOptionKind, CalibStepInfo, ValueSlot};
use plottracer_engine::calibration_card_model::{CalibrationCardModel, CardStage};
use plottracer_engine::category_tick_overlay::category_stage_line;
use plottracer_engine::heatmap_run::heatmap_grid_summary;

/// Said on hover of the greyed button.
pub const AUTO_AXES_GREYED: &str = "Reads the axes of an XY, contour, heatmap, histogram, bar-family or spider figure and the outline of a pie; this graph type is calibrated by hand.";

/// The size of everything on the card but its headings.
const TEXT: f32 = 12.0;

/// How wide the card's rows were when last drawn: a row that fills the card is as wide as the widest of the others.
#[derive(Clone, Copy, Default)]
struct Widths {
    rows: f32,
    /// The widest row that cannot be broken in two.
    whole: f32,
    ending: f32,
}

pub(crate) fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(TEXT)
}

pub(crate) fn grey(text: impl Into<String>) -> RichText {
    small(text).color(theme::TEXT_LEGEND)
}

pub(crate) fn secondary(text: impl Into<String>) -> RichText {
    small(text).color(theme::TEXT_SECONDARY)
}

/// A plain button of the card.
pub(crate) fn plain(ui: &mut Ui, text: &str) -> Response {
    ui.button(small(text))
}

pub(crate) fn plain_if(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    ui.add_enabled(enabled, egui::Button::new(small(text)))
}

/// One row of a second stage: what it is about on the left, its controls on the right.
pub(crate) fn stage_row(ui: &mut Ui, title: &str, controls: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        named_column(ui, title, 84.0, false);
        controls(ui);
    });
}

fn named_column(ui: &mut Ui, title: &str, width: f32, bold: bool) {
    let font = if bold { theme::bold(TEXT) } else { theme::font(TEXT) };
    let r = ui.label(RichText::new(title).font(font).color(theme::TEXT_SECONDARY));
    ui.add_space((width - r.rect.width()).max(0.0));
}

/// Put the keyboard in a box with its text selected, so typing replaces what is there.
pub(crate) fn focus_whole(ui: &Ui, id: Id, text: &str) {
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let end = egui::text::CCursor::new(text.chars().count());
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)));
    state.store(ui.ctx(), id);
    ui.memory_mut(|m| m.request_focus(id));
}

/// What became of an [`editable`] text this frame.
pub(crate) enum Edited {
    No,
    /// Pressed once: what stands behind it may want that.
    Pressed,
    Open,
    Keep,
    Cancel,
}

/// Text edited where it is shown: over a dashed rule at rest, opened by a double click; Enter or a press elsewhere
/// keeps what was typed and Escape puts it back. `open` is the text being typed, while it is open.
pub(crate) fn editable(ui: &mut Ui, id: Id, label: &str, tip: &str, shown: RichText, open: Option<(&mut String, &str)>, width: f32) -> Edited {
    let Some((text, placeholder)) = open else {
        let r = ui
            .scope(|ui| {
                ui.set_min_width(width);
                ui.add(egui::Label::new(shown).selectable(false).sense(egui::Sense::click()))
            })
            .inner;
        let rule = Rect::from_min_max(r.rect.left_bottom(), egui::pos2(r.rect.left() + width.max(r.rect.width()), r.rect.bottom()));
        ui.painter().extend(egui::Shape::dashed_line(&[rule.left_top(), rule.right_top()], theme::line(theme::BORDER), 3.0, 2.0));
        // the whole width of the rule takes the double click, as the cell it stands for
        let hit = ui.interact(r.rect.union(rule), id.with("rest"), egui::Sense::click());
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let hit = hit.on_hover_cursor(egui::CursorIcon::Text).on_hover_text(tip);
        // egui counts a press made just before, elsewhere, as the first of three
        return if hit.double_clicked() || hit.triple_clicked() {
            Edited::Open
        } else if hit.clicked() {
            Edited::Pressed
        } else {
            Edited::No
        };
    };
    let opening = !ui.memory(|m| m.has_focus(id)) && ui.data(|d| d.get_temp::<bool>(id)).is_none();
    let r = ui.add(TextEdit::singleline(text).id(id).font(theme::font(TEXT)).hint_text(placeholder).desired_width(width).margin(vec2(3.0, 1.0)));
    name(ui, &r, label);
    if opening {
        ui.data_mut(|d| d.insert_temp(id, true));
        let whole = text.clone();
        focus_whole(ui, id, &whole);
        return Edited::No;
    }
    if r.has_focus() && !ui.input(|i| i.key_pressed(Key::Escape)) {
        return Edited::No;
    }
    ui.data_mut(|d| d.remove::<bool>(id));
    if ui.input(|i| i.key_pressed(Key::Escape)) { Edited::Cancel } else { Edited::Keep }
}

impl PlotTracerApp {
    pub(crate) fn calibration_card(&mut self, ctx: &egui::Context, canvas: Rect) {
        let calibrated = self.w.session.is_calibrated();
        let memory = Id::unique("calibration-widths");
        let was = ctx.data(|d| d.get_temp::<Widths>(memory)).unwrap_or_default();
        let mut now = Widths::default();
        egui::Area::new(Id::unique("calibration")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_TOP).fixed_pos(canvas.center_top() + vec2(0.0, 8.0)).show(ctx, |ui| {
            theme::floating_card(calibrated).show(ui, |ui| {
                // half the canvas, as the web app's, unless a row needs more: long rows go on below
                ui.set_max_width((canvas.width() / 2.0 - 22.0).max(was.whole).min(canvas.width() - 38.0).max(120.0));
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                if !self.w.figure_captured {
                    self.capture_prompt(ui);
                    return;
                }
                let model = self.w.card_model();
                self.card_heading(ui, calibrated, &model, was, &mut now);
                let mut walk = 0.0;
                let mut row = |ui: &mut Ui, app: &mut Self, draw: &dyn Fn(&mut Self, &mut Ui)| {
                    let r = ui.scope(|ui| draw(app, ui)).response.rect;
                    now.rows = now.rows.max(r.width());
                };
                let c = self.w.session.get_config();
                let repeats = !calibrated && self.w.session.get_repeating_step_info().is_some();
                let corner = !calibrated && !self.w.has_names_axis() && c.common_origin.is_some() && c.common_origin_always != Some(true);
                let has_options = c.options.iter().flatten().any(|o| o.only_when.is_none_or(|k| option_bool(self.w.session.get_options(), k)));
                let has_globals = !c.global_fields.is_empty();
                if model.shows_walk {
                    self.auto_axes_button(ui, was.rows);
                    if self.page_drawings.line().is_some() {
                        row(ui, self, &|a, ui| a.figure_kind_note(ui));
                    }
                    row(ui, self, &|a, ui| a.data_area_chip(ui));
                    walk = self.walk(ui, was.rows);
                    if repeats {
                        row(ui, self, &|a, ui| a.repeats(ui));
                    }
                    if corner {
                        row(ui, self, &|a, ui| a.shared_corner(ui));
                    }
                    if has_options {
                        row(ui, self, &|a, ui| a.options(ui));
                    }
                }
                if model.shows_second_stage {
                    if self.w.is_heatmap() {
                        row(ui, self, &|a, ui| a.heatmap_rows(ui));
                    } else if self.w.shows_category_stage() {
                        row(ui, self, &|a, ui| a.category_rows(ui));
                    }
                }
                if calibrated && self.w.calib_expanded && self.w.has_names_axis() {
                    row(ui, self, &|a, ui| a.axis_names_row(ui));
                }
                if let Some(line) = &model.next_stage_line {
                    row(ui, self, &|_, ui| {
                        ui.label(grey(line));
                    });
                }
                if model.shows_walk && has_globals {
                    row(ui, self, &|a, ui| a.global_fields(ui));
                }
                (now.rows, now.whole) = (now.rows.max(walk), now.whole.max(walk));
            });
        });
        if (was.rows - now.rows).abs() > 0.5 || (was.ending - now.ending).abs() > 0.5 || (was.whole - now.whole).abs() > 0.5 {
            ctx.request_repaint();
        }
        ctx.data_mut(|d| d.insert_temp(memory, now));
    }

    pub(crate) fn capture_prompt(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new("Capture figure first").font(theme::bold(theme::REGULAR)));
                ui.label(RichText::new("What you see in the window is what you capture.").size(theme::SMALL).color(theme::TEXT_SECONDARY));
            });
            let image = self.icons.image(ui.ctx(), Icon::Camera, 24.0).tint(Color32::WHITE);
            let text = RichText::new("Capture figure").font(theme::bold(theme::REGULAR)).color(Color32::WHITE);
            let b = ui.add(egui::Button::image_and_text(image, text).fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY)).corner_radius(theme::RADIUS).min_size(vec2(0.0, 28.0)));
            let b = b.on_hover_text("Frame the whole figure (plot, axes, tick labels, title) in the window, then capture it as the image you calibrate and trace on");
            if b.clicked() {
                self.w.confirm = Some(Confirm::Capture);
            }
        });
    }

    /// The fold arrow, what is done, and on the right what ends the step in hand, then Reset.
    fn card_heading(&mut self, ui: &mut Ui, calibrated: bool, model: &CalibrationCardModel, was: Widths, now: &mut Widths) {
        ui.horizontal(|ui| {
            let left = ui.cursor().left();
            let open = self.w.calib_expanded;
            let (r, fold) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
            let tip = if open { "Fold calibration" } else { "Unfold calibration" };
            fold.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
            let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
            self.icons.image(ui.ctx(), Icon::ChevronDown, 24.0).tint(theme::ICON).rotate(turn, vec2(0.5, 0.5)).paint_at(ui, Rect::from_center_size(r.center(), vec2(24.0, 24.0)));
            if fold.on_hover_text(tip).clicked() {
                self.w.open_card(!open);
            }
            ui.label(RichText::new("Calibration").font(theme::bold(theme::REGULAR)));
            ui.add_space(8.0);
            let line = |ui: &mut Ui, text: &str, color| ui.label(RichText::new(text).size(theme::SMALL).color(color));
            if calibrated {
                line(ui, "Calibrated \u{2713}", theme::PRIMARY);
            } else {
                let (placed, steps) = (self.w.session.get_placed_points().0.len(), self.w.session.get_steps().len());
                line(ui, &format!("{placed}/{steps} set"), theme::TEXT_LEGEND);
            }
            if let Some(done) = &model.folded_line.second_stage {
                line(ui, done, theme::PRIMARY);
            }
            let categories = self.w.shows_category_stage();
            if model.heading_shows_count {
                if categories {
                    let ca = self.w.session.get_category_axis();
                    line(ui, &category_stage_line(ca.get_category_count() as f64, ca.has_declared_count()), theme::TEXT_SECONDARY);
                } else if self.w.is_heatmap() {
                    line(ui, &heatmap_grid_summary(self.w.shown_grid().as_ref()), theme::TEXT_SECONDARY);
                }
            }
            let said = ui.min_rect().right() - left;
            now.whole = said + 16.0 + was.ending;
            now.rows = now.rows.max(now.whole);
            ui.add_space((was.rows - said - was.ending - 8.0).max(8.0));
            let start = ui.cursor().left();
            self.ending(ui, calibrated, model, categories);
            if plain(ui, "Reset calibration").clicked() {
                self.w.request_reset();
            }
            now.ending = ui.min_rect().right() - start;
        });
    }

    /// The button that finishes the step in hand: always in the same place, folded or not.
    fn ending(&mut self, ui: &mut Ui, calibrated: bool, model: &CalibrationCardModel, categories: bool) {
        match &model.ending {
            Some(words) if model.stage != CardStage::Calibrating && categories => {
                let ready = self.w.session.get_category_axis().has_geometry();
                let tip = if ready {
                    "Accept these ticks as the figure\u{2019}s category boundaries and finish this step"
                } else {
                    "This figure was calibrated before the category axis was part of the walk. Press Reset calibration to place it - the values will need re-reading."
                };
                if ends_step(ui, words, ready, tip) {
                    self.w.mark_categories();
                }
            }
            Some(words) if model.stage != CardStage::Calibrating && self.w.is_heatmap() => {
                let ready = self.w.shown_grid().is_some();
                let tip = if ready {
                    "Read every cell through the color key - the cells appear in the Cells panel"
                } else {
                    "Detect the grid first, or overlay an even one - there are no cells to read yet"
                };
                if ends_step(ui, words, ready, tip) {
                    self.w.finish_heatmap();
                }
            }
            _ => {
                if !calibrated && self.w.session.get_current_step().is_none() && ends_step(ui, "Calibrate", true, "") {
                    self.w.run_calibration();
                }
            }
        }
    }

    /// [Automatic axis detection], as wide as the card.
    fn auto_axes_button(&mut self, ui: &mut Ui, width: f32) {
        let applies = self.w.auto_axes_apply();
        let busy = self.auto_axes.busy();
        let words = if busy { "Detecting the axes\u{2026}" } else if self.w.is_pie() { "Automatic outline detection" } else { "Automatic axis detection" };
        let r = auto_button(ui, applies && !busy, vec2(width.max(160.0), 20.0), small(words));
        let r = if applies { r } else { r.on_disabled_hover_text(AUTO_AXES_GREYED) };
        if r.clicked() {
            let ctx = ui.ctx().clone();
            self.detect_axes(&ctx);
        }
    }

    /// The walk's first step: where the plot is.
    fn data_area_chip(&mut self, ui: &mut Ui) {
        let asked = self.w.data_area_step();
        let marked = self.w.session.get_data_area().is_some();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let r = chip(ui, "Data area", theme::DATA_AREA, marked, asked);
            if r.on_hover_text("Mark the data area: then drag a box round the plot on the figure").clicked() {
                self.w.choose_data_area();
            }
            ui.label(grey(if asked { "drag on image" } else if marked { "marked" } else { "-" }));
        });
    }

    /// The points, two to a row, so an XY figure reads as one row an axis; each takes half the card. Returns the width
    /// they need.
    fn walk(&mut self, ui: &mut Ui, card: f32) -> f32 {
        const GAP: f32 = 16.0;
        let steps = self.w.session.get_steps();
        let current = self.w.session.get_current_step().map(|s| s.key).filter(|_| !self.w.data_area_step());
        let mut widest = 0.0f32;
        egui::Grid::new("walk").num_columns(2).min_col_width(((card - GAP) / 2.0).max(0.0)).spacing(vec2(GAP, 5.0)).show(ui, |ui| {
            for (n, step) in steps.iter().enumerate() {
                let active = current.as_deref() == Some(step.key.as_str());
                let r = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    self.step(ui, step, active);
                });
                widest = widest.max(r.response.rect.width());
                if n % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        2.0 * widest + GAP
    }

    fn step(&mut self, ui: &mut Ui, step: &CalibStepInfo, active: bool) {
        let placed = self.w.session.get_placed_points().get(&step.key).cloned();
        let r = chip(ui, &step.label, theme::hex(&step.color), placed.is_some(), active);
        if r.on_hover_text(format!("Place {}: then click its position on the figure", step.label)).clicked() {
            self.w.choose_step(&step.key);
            return;
        }
        if step.value_fields.is_empty() {
            ui.label(grey(if placed.is_some() { "placed" } else if active { "click image" } else { "-" }));
        } else if active && self.w.session.get_pending_pixel().is_some() {
            self.value_boxes(ui, step);
        } else if let Some(p) = placed {
            for (i, v) in p.values.iter().enumerate() {
                let field = step.value_fields.get(i).map_or("", |f| f.label.as_str());
                let label = format!("{} {field}", step.label);
                let open = self.w.calib.editing.as_mut().filter(|e| e.key == step.key && e.index == i).map(|e| (&mut e.text, ""));
                let id = Id::unique(("placed-value", &step.key, i));
                match editable(ui, id, &label, "Double-click to edit - re-reads every value through the corrected calibration", small(v), open, 52.0) {
                    Edited::Open => self.w.begin_value_edit(&step.key, i, v),
                    Edited::Keep => self.w.commit_value_edit(),
                    Edited::Cancel => self.w.calib.editing = None,
                    Edited::No | Edited::Pressed => {}
                }
            }
        } else {
            ui.label(grey(if active { "click image" } else { "-" }));
        }
    }

    /// The pending point's values. Enter goes to the next box, and confirms from the last.
    fn value_boxes(&mut self, ui: &mut Ui, step: &CalibStepInfo) {
        ui.spacing_mut().item_spacing.x = 3.0;
        let n = step.value_fields.len();
        self.w.value_inputs.resize(n, String::new());
        let id = |i: usize| Id::unique(("value", i));
        // boxes that were not there a frame ago take the keyboard
        let asked = (step.key.clone(), self.w.session.get_pending_pixel().map(|(x, y)| (x.to_bits(), y.to_bits())));
        let shown_for = Id::unique("value-boxes");
        let fresh = ui.data(|d| d.get_temp::<(String, Option<(u64, u64)>)>(shown_for)).as_ref() != Some(&asked);
        if std::mem::take(&mut self.w.focus_value) || fresh {
            // the press that placed the point is also a press outside the box, which takes the keyboard away in the
            // same frame: ask until the box has it
            if ui.memory(|m| m.has_focus(id(0))) {
                ui.data_mut(|d| d.insert_temp(shown_for, asked));
            }
            ui.ctx().request_repaint();
            focus_whole(ui, id(0), &self.w.value_inputs[0]);
        }
        let (mut confirm, mut next) = (false, None);
        for (i, f) in step.value_fields.iter().enumerate() {
            let r = ui.add(TextEdit::singleline(&mut self.w.value_inputs[i]).id(id(i)).font(theme::font(TEXT)).desired_width(46.0).margin(vec2(3.0, 2.0)).hint_text(&f.label));
            name(ui, &r, &format!("{} {}", step.label, f.label));
            let entered = r.lost_focus() && ui.input(|k| k.key_pressed(Key::Enter));
            let takes = match (f.field, self.w.config_id.as_str()) {
                (ValueSlot::Dz, _) => "",
                (ValueSlot::Dx, "polar") => ": a number",
                (_, "xy" | "contour") => ": a number, a date or time (2020/01/31, 12:30), or degrees (12\u{b0}30'15\", 45\u{b0}W)",
                _ => ": a number, or degrees (12\u{b0}30'15\")",
            };
            r.on_hover_text(format!("{}{takes}", f.label));
            if entered {
                next = Some((i + 1).min(n - 1));
                // refused, the last box keeps the keyboard: there is still a value to give
                confirm = i + 1 == n;
            }
        }
        // after the boxes, or the next one would answer the same Enter
        if let Some(i) = next {
            focus_whole(ui, id(i), &self.w.value_inputs[i]);
        }
        let ok = ui.add(egui::Button::new(RichText::new("\u{2713}").size(theme::SMALL)));
        name(ui, &ok, "Confirm value");
        if confirm || ok.clicked() {
            ui.data_mut(|d| d.remove::<(String, Option<(u64, u64)>)>(shown_for));
            self.w.confirm_value();
        }
    }

    /// A chart with as many axes as its author drew: the user says how many.
    fn repeats(&mut self, ui: &mut Ui) {
        let Some(rep) = self.w.session.get_repeating_step_info().cloned() else { return };
        ui.horizontal(|ui| {
            let n = self.w.session.get_repeat_count();
            if plain(ui, &format!("+ Add {}", rep.noun)).clicked() && self.w.session.add_repeat() {
                self.w.commit();
            }
            let least = n <= rep.min;
            let r = plain_if(ui, !least, &format!("\u{2212} Remove {}", rep.noun));
            let r = r.on_disabled_hover_text(format!("A spider chart needs at least {} axes.", rep.min)).on_hover_text(format!("Remove the last {}, and anything placed for it.", rep.noun));
            if r.clicked() && self.w.session.remove_repeat() {
                self.w.commit();
            }
            let noun = if n == 1 { rep.noun } else { rep.noun_plural };
            ui.add(egui::Label::new(grey(format!("{n} {noun} - {}", rep.hint))).wrap());
        });
    }

    fn shared_corner(&mut self, ui: &mut Ui) {
        let c = self.w.session.get_config();
        let steps = self.w.session.get_steps();
        let name = |k: &str| steps.iter().find(|s| s.key == k).map_or(k.to_string(), |s| s.label.clone());
        let pairs = common_origin_pairs(c);
        let shared = pairs.iter().map(|p| format!("{} & {}", name(p.from), name(p.to))).collect::<Vec<_>>().join(", ");
        let text = if pairs.len() > 1 { format!("Shared corners - {shared} are the same points") } else { format!("Common origin - {shared} are the same point") };
        let mut on = self.w.common_origin;
        if checkbox(ui, true, &mut on, secondary(text)).changed() {
            self.w.set_common_origin(on);
        }
    }

    /// The graph type's settings: under the axis they are about where the type says so, else in one line.
    fn options(&mut self, ui: &mut Ui) {
        let values = self.w.session.get_options();
        let shown: Vec<AxesOption> = self.w.session.get_config().options.iter().flatten().filter(|o| o.only_when.is_none_or(|k| option_bool(values, k))).cloned().collect();
        let mut groups: Vec<&'static str> = Vec::new();
        for g in shown.iter().filter_map(|o| o.group) {
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        for g in groups {
            let mut lines: Vec<Vec<&AxesOption>> = Vec::new();
            for o in shown.iter().filter(|o| o.group == Some(g)) {
                match lines.last_mut() {
                    Some(line) if !o.new_row => line.push(o),
                    _ => lines.push(vec![o]),
                }
            }
            for (i, line) in lines.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    named_column(ui, if i == 0 { g } else { "" }, 74.0, true);
                    self.option_controls(ui, line);
                });
            }
        }
        let rest: Vec<&AxesOption> = shown.iter().filter(|o| o.group.is_none()).collect();
        if !rest.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                self.option_controls(ui, &rest);
            });
        }
    }

    fn option_controls(&mut self, ui: &mut Ui, options: &[&AxesOption]) {
        for o in options {
            let values = self.w.session.get_options().clone();
            let on = o.active_when.is_none_or(|k| option_bool(&values, k));
            let mut change = None;
            match &o.kind {
                AxesOptionKind::Checkbox { .. } => {
                    let mut ticked = option_bool(&values, o.key);
                    if checkbox(ui, on, &mut ticked, secondary(o.label)).changed() {
                        change = Some(ticked.to_string());
                    }
                }
                AxesOptionKind::Choice { choices, default } => {
                    let now = values.get(o.key).map_or(*default, String::as_str);
                    // the question and its answers stay on one line
                    let words: Vec<&str> = std::iter::once(o.label).filter(|l| !l.is_empty()).chain(choices.iter().map(|c| c.1)).collect();
                    let text: f32 = words.iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), theme::font(TEXT), theme::TEXT).size().x).sum();
                    let width = text + choices.len() as f32 * (ui.spacing().icon_width + ui.spacing().icon_spacing) + (words.len() - 1) as f32 * ui.spacing().item_spacing.x;
                    if ui.available_size_before_wrap().x < width {
                        ui.end_row();
                    }
                    if !o.label.is_empty() {
                        ui.label(if on { secondary(o.label) } else { grey(o.label) });
                    }
                    for (v, text) in choices {
                        if radio(ui, on, *v == now, secondary(*text)).clicked() && *v != now {
                            change = Some(v.to_string());
                        }
                    }
                }
                AxesOptionKind::Text { placeholder, .. } => {
                    let mut text = values.get(o.key).cloned().unwrap_or_default();
                    ui.label(secondary(o.label));
                    let r = ui.add_enabled(on, TextEdit::singleline(&mut text).font(theme::font(TEXT)).desired_width(70.0).hint_text(placeholder.unwrap_or("")));
                    name(ui, &r, o.label);
                    if r.changed() {
                        change = Some(text);
                    }
                }
            }
            if let Some(v) = change {
                self.w.set_axes_option(o.key, &v);
            }
        }
    }

    /// What the whole figure has one of: a pie's total, a recorder's start time.
    fn global_fields(&mut self, ui: &mut Ui) {
        let mut fields = self.w.session.get_config().global_fields.clone();
        fields.retain(|f| f.only_when.is_none_or(|k| option_bool(self.w.session.get_options(), k)));
        ui.horizontal_wrapped(|ui| {
            for f in fields {
                let mut text = self.w.session.get_global_field_values().get(f.key).cloned().unwrap_or_default();
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(secondary(format!("{}:", f.label)));
                let r = ui.add(TextEdit::singleline(&mut text).font(theme::font(TEXT)).desired_width(if f.default_value.is_some() { 56.0 } else { 130.0 }).margin(vec2(3.0, 2.0)));
                name(ui, &r, f.label);
                if r.changed() {
                    self.w.set_global_field(f.key, &text);
                }
                if r.lost_focus() {
                    self.w.end_global_edit();
                }
                ui.add_space(4.0);
            }
        });
    }
}

/// The card's one teal button. Greyed, its hover says what it waits for.
fn ends_step(ui: &mut Ui, words: &str, ready: bool, tip: &str) -> bool {
    let text = small(words).color(if ready { Color32::WHITE } else { theme::TEXT_LEGEND });
    let mut b = crate::widgets::quiet(egui::Button::new(text));
    if ready {
        b = b.fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY));
    }
    let r = ui.add_enabled(ready, b);
    let r = if tip.is_empty() { r } else { r.on_hover_text(tip).on_disabled_hover_text(tip) };
    r.clicked()
}
