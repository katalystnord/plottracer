//! The sidebar, top to bottom (`<RightSidebar>` in `Workspace.tsx`): messages, the series, and the table of what was
//! read with the lines that explain it. Another area's results go at the end of `sidebar`.

use crate::app::PlotTracerApp;
use crate::cell_editor::Editing;
use crate::panel_width;
use crate::series_panel::SeriesDrafts;
use crate::tables::{self, grid};
use crate::theme;
use crate::widgets::{name, warning_line};
use crate::workspace::Workspace;
use egui::{pos2, vec2, Color32, Id, Rect, RichText, Sense, Ui};
use plottracer_engine::axes_type_configs::{ExportShape, OutputPanel};
use plottracer_engine::guidance_tip::no_points_hint;
use plottracer_engine::heatmap_run::CellSource;
use plottracer_engine::tool_mode::ToolMode;
use std::path::PathBuf;

/// The sidebar's window state.
#[derive(Default)]
pub struct SidebarState {
    pub(crate) drafts: SeriesDrafts,
    pub(crate) graphs: crate::graphs::GraphsPanel,
    pub(crate) color_typed: bool,
    pub editing: Option<Editing>,
    built: Option<Built>,
    /// Where the width is remembered; None (a test) remembers nothing.
    pub config_dir: Option<PathBuf>,
    /// The width the user dragged to, in this session or an earlier one.
    chosen: Option<f32>,
    widths: grid::Widths,
    /// How often the table was built, for the test that holds it to once for each change.
    pub builds: u64,
}

/// The table as last built, and the session revision it was built from.
struct Built {
    revision: u64,
    sheet: Option<(tables::Sheet, grid::Measured)>,
    notes: tables::Notes,
    conflicts: Vec<(tables::Sheet, grid::Measured)>,
}

impl SidebarState {
    /// Remember the panel's width here, and take up the one remembered.
    pub fn use_config_dir(&mut self, dir: PathBuf) {
        self.chosen = panel_width::read(&dir);
        self.config_dir = Some(dir);
    }
}

impl PlotTracerApp {
    /// The panel at the window's right, with its grip.
    pub(crate) fn right_panel(&mut self, ui: &mut Ui) -> Rect {
        let wish = self.sidebar_state.chosen.unwrap_or_else(|| panel_width::default_for(self.w.session.get_config().output_panel));
        // a small window keeps some canvas
        let width = wish.min(ui.available_width() - 120.0).max(120.0);
        let frame = egui::Frame::new().fill(theme::BG_PANEL).inner_margin(egui::Margin::symmetric(12, 10));
        let panel = egui::Panel::right("right").show_separator_line(false).frame(frame).exact_size(width).resizable(false).show(ui, |ui| {
            // what is too wide is cut off inside the panel: the panel itself never grows with it
            let room = ui.max_rect();
            let mut inside = ui.new_child(egui::UiBuilder::new().id_salt("sidebar").max_rect(room));
            inside.set_clip_rect(room.expand2(vec2(12.0, 0.0)).intersect(ui.clip_rect()));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut inside, |ui| self.sidebar(ui));
            ui.allocate_rect(room, Sense::hover());
        });
        self.grip(ui.ctx(), panel.response.rect);
        panel.response.rect
    }

    /// The bar on the panel's edge that resizes it. Always there to be seen.
    fn grip(&mut self, ctx: &egui::Context, panel: Rect) {
        let strip = Rect::from_min_max(pos2(panel.left() - 3.5, panel.top()), pos2(panel.left() + 3.5, panel.bottom()));
        egui::Area::new(Id::unique("sidebar-grip")).order(egui::Order::Middle).fixed_pos(strip.min).constrain(false).show(ctx, |ui| {
            let (_, r) = ui.allocate_exact_size(strip.size(), Sense::drag());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, "Drag to resize the panel"));
            let hot = r.hovered() || r.dragged();
            if hot {
                ui.painter().rect_filled(strip, 0.0, theme::PRIMARY.gamma_multiply(0.4));
            }
            let bar = Rect::from_center_size(strip.center(), vec2(3.0, 34.0));
            ui.painter().rect_filled(bar, 2.0, if hot { theme::PRIMARY } else { theme::BORDER });
            if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
                self.sidebar_state.chosen = Some(panel_width::clamp(panel.right() - p.x));
            }
            if r.drag_stopped() {
                if let (Some(dir), Some(w)) = (&self.sidebar_state.config_dir, self.sidebar_state.chosen) {
                    panel_width::write(dir, w);
                }
            }
            r.on_hover_cursor(egui::CursorIcon::ResizeHorizontal).on_hover_text("Drag to resize the panel");
        });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        ui.spacing_mut().item_spacing.y = 10.0;
        if let Some(e) = self.w.error.clone() {
            warning_line(ui, &mut self.icons, &e);
        }
        if let Some(n) = &self.w.notice {
            ui.label(RichText::new(n).color(theme::TEXT_SECONDARY));
        }
        ui.scope(|ui| self.graphs_panel(ui));
        ui.scope(|ui| self.series_panel(ui));
        self.reuse_buttons(ui);
        if let Some(e) = self.w.session.get_calibration_error().map(str::to_string) {
            warning_line(ui, &mut self.icons, &e);
        }
        if self.w.session.is_calibrated() || self.w.session.shows_last_calibration() {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                self.data_heading(ui);
                self.table(ui);
            });
        }
        self.places_to_check(ui);
        // a table wider than the panel must not push these out of sight
        ui.scope(|ui| {
            ui.set_max_width(width);
            self.measurements_section(ui);
            self.analysis_sections(ui);
        });
    }

    /// Two steps often share one pixel: the origin is where both axes start.
    fn reuse_buttons(&mut self, ui: &mut Ui) {
        if self.w.mode != ToolMode::Calibrate || !self.w.figure_captured {
            return;
        }
        let steps = self.w.session.get_reusable_steps();
        if steps.is_empty() {
            return;
        }
        let mut take = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Reuse a placed pixel:").size(theme::SMALL).color(theme::TEXT_LEGEND));
            for s in &steps {
                if ui.button(RichText::new(&s.label).size(theme::SMALL)).clicked() {
                    take = Some(s.key.clone());
                }
            }
        });
        if let Some(k) = take {
            self.w.reuse_pixel(&k);
        }
    }

    fn data_heading(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            heading(ui, match self.w.session.get_config().output_panel {
                Some(OutputPanel::Bins) => "Bins",
                Some(OutputPanel::Tiles) => "Tiles",
                Some(OutputPanel::Heatmap) => "Cells",
                _ => "Data points",
            });
            let small = |t: &str| RichText::new(t).size(theme::SMALL);
            if self.w.session.can_sort_by_nearest_neighbour() {
                let b = ui.small_button(small("Sort \u{219d} nearest"));
                if b.on_hover_text("Reorder points into a continuous path (nearest-neighbor) - for scattered or out-of-order points").clicked() {
                    self.w.sort_nearest();
                }
            }
            let picked = self.w.selected_count();
            if picked > 0 {
                let others = self.w.other_lines();
                if !others.is_empty() {
                    let mut to = None;
                    let c = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| egui::ComboBox::from_id_salt("move-points").selected_text(small(&format!("Move {} selected to\u{2026}", picked))).icon(crate::widgets::chevron).show_ui(ui, |ui| {
                        for (i, n) in &others {
                            if ui.selectable_label(false, n).clicked() {
                                to = Some(*i);
                            }
                        }
                    }));
                    name(ui, &c.response, "Move selected points to");
                    c.response.on_hover_text("Move the selected points to another line - each is slotted in where it sits along that line");
                    if let Some(to) = to {
                        self.w.move_selected_to(to);
                    }
                }
            }
            if !self.w.graphs.several() && !matches!(self.w.session.get_export_shape(), ExportShape::Flat | ExportShape::Tuples) {
                return;
            }
            // at the right edge, or below where the panel is narrow
            let words: f32 = ["Export:", "Active", "All series"].iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), theme::font(theme::SMALL), theme::TEXT).size().x).sum();
            let room = ui.available_size_before_wrap().x - words - 4.0 * ui.spacing().button_padding.x - 8.0;
            if room > 0.0 {
                ui.add_space(room.floor());
            } else {
                ui.end_row();
            }
            self.export_scope(ui);
        });
    }

    /// Which series an export takes. Shown where that means something: other tables are one series, or always all.
    fn export_scope(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("Export:").size(theme::SMALL).color(theme::TEXT_LEGEND));
            for (label, all) in [("Active", false), (if self.w.graphs.several() { "All graphs" } else { "All series" }, true)] {
                let on = self.w.export_all == all;
                let (fill, edge, ink) = if on { (theme::PRIMARY, theme::PRIMARY, Color32::WHITE) } else { (theme::BG_PRIMARY, theme::BORDER, theme::TEXT) };
                let b = egui::Button::new(RichText::new(label).size(theme::SMALL).color(ink)).fill(fill).stroke(theme::line(edge)).corner_radius(theme::RADIUS);
                let r = ui.add(b.small());
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
                if r.clicked() {
                    self.w.export_all = all;
                }
            }
        });
    }

    /// Build the table when the document changed, and only then.
    fn rebuild(&mut self, ui: &Ui) {
        let revision = self.w.session.revision();
        if self.sidebar_state.built.as_ref().is_some_and(|b| b.revision == revision) {
            return;
        }
        let mut widths = std::mem::take(&mut self.sidebar_state.widths);
        let mut measured = |s: tables::Sheet| {
            let m = grid::measure(ui, &s, &mut widths);
            (s, m)
        };
        let sheet = tables::build(&mut self.w).map(&mut measured);
        let mut notes = tables::notes(&mut self.w);
        let conflicts = std::mem::take(&mut notes.conflicts).into_iter().map(&mut measured).collect();
        self.sidebar_state.widths = widths;
        self.sidebar_state.built = Some(Built { revision, sheet, notes, conflicts });
        self.sidebar_state.builds += 1;
    }

    fn table(&mut self, ui: &mut Ui) {
        if self.w.is_heatmap() {
            self.cells_panel(ui);
            if self.w.heatmap.cells.iter().any(|c| c.source == CellSource::User) {
                legend(ui, &SUPPLIED);
            }
            return;
        }
        self.rebuild(ui);
        let greyed = self.w.session.shows_last_calibration();
        let Some(built) = self.sidebar_state.built.take() else { return };
        if let Some((sheet, m)) = &built.sheet {
            // "Edit value" on the figure opens the point's first number here
            if let Some(pixel) = self.w.canvas.edit_value.take() {
                self.sidebar_state.editing = Editing::of_point(sheet, pixel);
            }
            let clipped = grid::show(ui, sheet, m, &mut self.sidebar_state.editing, &mut self.w, greyed);
            if clipped && matches!(sheet.id, "bar" | "mosaic") {
                ui.label(RichText::new("More columns to the right - scroll sideways.").size(theme::SMALL).color(theme::TEXT_LEGEND));
            }
            if sheet.empty && !sheet.boxed {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)).show(ui, |ui| ui.label(no_points(&self.w)));
            }
        }
        if let Some(t) = &built.notes.off_baseline {
            warning_line(ui, &mut self.icons, t);
        }
        if let Some(t) = &built.notes.crowded {
            warning_line(ui, &mut self.icons, t);
        }
        for (i, (s, m)) in built.conflicts.iter().enumerate() {
            ui.push_id(("conflict", i), |ui| grid::show(ui, s, m, &mut None, &mut self.w, greyed));
        }
        if let Some((sheet, _)) = &built.sheet {
            if sheet.has_derived() {
                legend(ui, &[
                    ("Italic", 1),
                    (" = derived by the spline between your guide points, not read off the figure. Move an anchor to change it; exports mark these ", 0),
                    ("interpolated", 2),
                    (".", 0),
                ]);
            }
            if sheet.has_supplied() {
                legend(ui, &SUPPLIED);
            }
        }
        if let Some(t) = self.w.off_axis_text().map(str::to_string) {
            warning_line(ui, &mut self.icons, &t);
        }
        // a change made in the table is drawn from the next frame, from a table built anew
        if built.revision == self.w.session.revision() {
            self.sidebar_state.built = Some(built);
        } else {
            ui.ctx().request_repaint();
        }
    }
}

/// The key to the `[brackets]`.
const SUPPLIED: [(&str, u8); 2] = [("[ ]", 2), (" = user edited value", 0)];

/// A line that says what a mark in the table means: plain text (0), italic (1) or code (2).
fn legend(ui: &mut Ui, parts: &[(&str, u8)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (t, style) in parts {
            let t = RichText::new(*t).size(12.0).color(theme::TEXT_LEGEND);
            ui.label(match style {
                1 => t.italics(),
                2 => t.monospace(),
                _ => t,
            });
        }
    });
}

/// How to start, where the table holds nothing yet.
pub(crate) fn no_points(w: &Workspace) -> RichText {
    RichText::new(no_points_hint(w.mode, &w.session.guidance_config(), false)).size(12.5).color(theme::TEXT_LEGEND)
}

pub(crate) fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::bold(theme::SMALL)).color(theme::TEXT_LEGEND));
}
