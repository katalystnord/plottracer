//! The heatmap on screen: the Grid stage of the calibration card (`panels/HeatmapCard.tsx`), and the Cells panel of
//! the sidebar (`panels/HeatmapCellsTable.tsx`), a matrix tinted with the figure's own colors or a plain table.

use crate::app::PlotTracerApp;
use crate::calibration::LabelTarget;
use crate::calibration_card::{editable, plain, plain_if, secondary, small, stage_row, Edited};
use crate::canvas_ui::{Menu, MenuItem};
use crate::format::{edit_seed, value_text};
use crate::heatmap::{EditingName, Place};
use crate::theme;
use crate::widgets::{automatic, name, warning_line};
use crate::workspace::Workspace;
use std::collections::HashMap;
use egui::{pos2, vec2, Align2, Color32, Id, Rect, RichText, Sense, Stroke, Ui};
use plottracer_core::algorithms::curve_fit::js_to_precision;
use plottracer_engine::guidance_tip::no_points_hint;
use plottracer_engine::heatmap_run as run;
use plottracer_engine::heatmap_run::{AxisKind, AxisMovedKind, CellSource, HeatmapRow};

/// What is picked, in the table and on the figure.
const PICKED: Color32 = Color32::from_rgb(0x7c, 0x3a, 0xed);
const LINE: f32 = 17.0;
const PAD: f32 = 8.0;
const TALLEST: f32 = 320.0;
const TINY: f32 = theme::SMALL;
const VALUE_TIP: &str = "Double-click to edit - moves this cell along the color key";

fn num(v: f64, digits: usize) -> String {
    js_to_precision(v, digits)
}

fn value_of(w: &Workspace, c: &HeatmapRow) -> String {
    let said = match (c.value, c.range) {
        (Some(v), _) => num(v, 5),
        (None, Some((a, b))) => format!("{} to {}", w.edge_text(a), w.edge_text(b)),
        (None, None) => "-".into(),
    };
    value_text(said, c.source == CellSource::User)
}

fn span(lo: f64, hi: f64) -> String {
    // what is left of a sum that should be 0 is written so
    let clean = |v: f64| if v.abs() < 1e-9 * (hi - lo).abs() { 0.0 } else { v };
    format!("{} to {}", num(clean(lo), 3), num(clean(hi), 3))
}

/// Black or white, whichever reads better on this color (WCAG's contrast ratio).
fn text_on(c: [f64; 3]) -> Color32 {
    let lin = |v: f64| {
        let v = v / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let l = 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    if (l + 0.05) / 0.05 >= 1.05 / (l + 0.05) { Color32::BLACK } else { Color32::WHITE }
}

/// The color a cell wears: what the key gives its value, or the ink under the key's marker while that is dragged.
fn tint(w: &Workspace, c: &HeatmapRow) -> Option<[f64; 3]> {
    match w.heatmap.drag_tint {
        Some((col, row, rgb)) if (col, row) == (c.col, c.row) => Some(rgb.map(f64::from)),
        _ => c.key_rgb,
    }
}

fn paint_outline(ui: &Ui, r: Rect) {
    ui.painter().rect_stroke(r, 0.0, Stroke::new(2.0, PICKED), egui::StrokeKind::Inside);
}

impl PlotTracerApp {
    /// The Grid stage: where the grid came from, and everything that changes it.
    pub(crate) fn heatmap_rows(&mut self, ui: &mut Ui) {
        let calibrated = self.w.session.is_calibrated();
        let grid = self.w.shown_grid();
        let indented = |ui: &mut Ui, text: &str| {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(10.0);
                ui.label(secondary(text));
            });
        };
        if let Some((note, _)) = &self.w.heatmap.note {
            indented(ui, note);
        }
        if let Some(moved) = self.w.heatmap_axis_moved() {
            let grid = "The axes have moved since this grid was recorded, so the grid moved with them. Detect the grid again if it no longer lines up with the figure.";
            let key = "The color key has moved since these cells were read, so their values came through a key that is no longer the one on the figure. Read the cells again.";
            match moved {
                AxisMovedKind::Spatial => indented(ui, grid),
                AxisMovedKind::Key => indented(ui, key),
                AxisMovedKind::Both => indented(ui, &format!("{grid} {key}")),
            }
        }
        let size = grid.as_ref().map(|g| (g.x_dividers.len().saturating_sub(1), g.y_dividers.len().saturating_sub(1)));
        if let Some(line) = run::heatmap_grid_line(size, self.w.heatmap_counts()) {
            ui.label(secondary(line));
        }
        stage_row(ui, "Grid", |ui| {
            if automatic(ui, |ui| plain_if(ui, calibrated, "Detect grid")).clicked() {
                self.w.detect_grid();
            }
            let tip = "Lay an evenly spaced grid over the plot - for a continuous field with no drawn cells. These boundaries are chosen, not measured.";
            if plain_if(ui, calibrated, "Overlay even grid").on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                self.w.overlay_even_grid();
            }
        });
        if let Some(grid) = &grid {
            self.boundary_rows(ui, grid);
        }
        self.key_band_rows(ui);
        if let Some(t) = run::heatmap_regenerate_warning(grid.as_ref()) {
            ui.label(secondary(t));
        }
        if let Some(e) = self.w.heatmap.error.clone() {
            warning_line(ui, &mut self.icons, &e);
        }
    }

    /// The bands of a key drawn in bands: how many, and what each of their edges is worth.
    fn key_band_rows(&mut self, ui: &mut Ui) {
        let edges = self.w.key_edges().to_vec();
        if edges.is_empty() {
            return;
        }
        stage_row(ui, "Key bands", |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(secondary(format!("{}, with edges at", edges.len() - 1)));
            // from the lowest, whichever way the key runs
            let mut order: Vec<usize> = (0..edges.len()).collect();
            order.sort_by(|&a, &b| edges[a].value.total_cmp(&edges[b].value));
            for (n, i) in order.into_iter().enumerate() {
                let e = &edges[i];
                let text = self.w.edge_text(e.value);
                let shown = small(text.as_str());
                let open = self.w.heatmap.editing_edge.as_mut().filter(|(at, _)| *at == i).map(|(_, t)| (t, ""));
                let tip = "Double-click to type the number printed at this edge. Empty, it goes back to the key\u{2019}s two labeled ticks";
                match editable(ui, Id::unique(("key-edge", i)), &format!("Edge {} of the key", n + 1), tip, shown, open, 30.0) {
                    Edited::Open => self.w.heatmap.editing_edge = Some((i, text)),
                    Edited::Keep if self.w.heatmap.editing_edge.as_ref().is_some_and(|(_, t)| *t == text) => self.w.heatmap.editing_edge = None,
                    Edited::Keep => self.w.commit_key_edge(),
                    Edited::Cancel => self.w.heatmap.editing_edge = None,
                    Edited::Pressed | Edited::No => {}
                }
            }
        });
        ui.label(secondary("This key is drawn in bands, so a cell is read as the range of its band."));
        if let Some(e) = self.w.heatmap.edge_error.clone() {
            warning_line(ui, &mut self.icons, &e);
        }
    }

    fn boundary_rows(&mut self, ui: &mut Ui, grid: &run::HeatmapState) {
        stage_row(ui, "Boundaries", |ui| {
            for (words, which, column) in [("+ Column boundary", "widest", true), ("+ Row boundary", "tallest", false)] {
                let tip = format!("Adds a boundary in the {which} cell. Drag a handle beside the figure to move one; click a handle to remove it.");
                if plain(ui, words).on_hover_text(tip).clicked() {
                    self.w.add_boundary(column);
                }
            }
        });
        if let Some((b, can)) = self.w.picked_boundary() {
            ui.horizontal(|ui| {
                let (kind, axis) = if b.x_axis { ("Column", "x") } else { ("Row", "y") };
                ui.label(secondary(format!("{kind} boundary at {axis} = {}", num(b.value, 4))));
                let r = plain_if(ui, can, "Remove");
                let r = r.on_hover_text("Remove this boundary and merge the two cells it separates");
                if r.on_disabled_hover_text("An axis keeps its last two boundaries - one cell is still a grid").clicked() {
                    self.w.remove_boundary();
                }
            });
        }
        let kinds = self.w.heatmap_kinds();
        let named = (kinds.x == AxisKind::Category, kinds.y == AxisKind::Category);
        let armed = self.w.reading_labels();
        stage_row(ui, "Names", |ui| {
            for (on, target, rest, drag, why) in [
                (named.0, LabelTarget::Columns, "Read column names", "Drag a box round the column labels...", "The X axis is a value axis - its columns are identified by their coordinates"),
                (named.1, LabelTarget::Rows, "Read row names", "Drag a box round the row labels...", "The Y axis is a value axis - its rows are identified by their coordinates"),
            ] {
                if plain_if(ui, on, if armed == Some(target) { drag } else { rest }).on_disabled_hover_text(why).clicked() {
                    self.w.arm_labels(target);
                }
            }
        });
        ui.label(secondary(if named.0 || named.1 {
            "Or click a name in the Cells table to type it."
        } else {
            "Both axes are value axes, so their cells are identified by their coordinates."
        }));
        let (x, y) = self.w.name_coverage(grid);
        let said: Vec<String> = [("Columns", x), ("Rows", y)].into_iter().filter(|(_, t)| !t.is_empty()).map(|(k, t)| format!("{k}: {t}")).collect();
        if !said.is_empty() {
            ui.label(secondary(said.join(". ")));
        }
    }

    /// The Cells panel, where every other type has its table.
    pub(crate) fn cells_panel(&mut self, ui: &mut Ui) {
        if !self.w.heatmap.summary.is_empty() {
            ui.label(secondary(&self.w.heatmap.summary));
        }
        if let Some(e) = self.w.heatmap.value_error.clone() {
            warning_line(ui, &mut self.icons, &e);
        }
        if self.w.heatmap.cells.is_empty() {
            let hint = no_points_hint(self.w.mode, &self.w.session.guidance_config(), self.w.shown_grid().is_some());
            ui.label(secondary(hint));
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (table, words) in [(false, "Matrix"), (true, "Table")] {
                let on = self.w.heatmap.as_table == table;
                let ink = if on { Color32::WHITE } else { theme::TEXT };
                let b = crate::widgets::quiet(egui::Button::new(RichText::new(words).size(TINY).color(ink)));
                let b = if on { b.fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY)) } else { b };
                if ui.add(b).clicked() {
                    self.w.heatmap.as_table = table;
                }
            }
        });
        let cells = std::mem::take(&mut self.w.heatmap.cells);
        let mut acts = Vec::new();
        let wide = if self.w.heatmap.as_table { long_view(ui, &mut self.w, &cells, &mut acts) } else { matrix(ui, &mut self.w, &cells, &mut acts) };
        if wide {
            ui.label(RichText::new("More columns to the right - scroll sideways.").size(TINY).color(theme::TEXT_LEGEND));
        }
        picked_line(ui, &mut self.w, &cells, &mut acts);
        self.w.heatmap.cells = cells;
        for a in acts {
            a(&mut self.w);
        }
    }
}

/// Done once the table is drawn: the cells are out of the workspace while it is.
type Act = Box<dyn FnOnce(&mut Workspace)>;

/// The room a table takes, and what it is laid out with.
struct Sheet {
    origin: egui::Pos2,
    seen: Rect,
}

/// A scrolling sheet of this size; `draw` gets where it starts and what of it shows. True when it is wider than its
/// panel.
fn sheet(ui: &mut Ui, id: &str, size: egui::Vec2, draw: impl FnOnce(&mut Ui, Sheet)) -> bool {
    // the bar stands below the last row, not over it: it would take that row's presses
    ui.spacing_mut().scroll.floating = false;
    ui.spacing_mut().scroll.bar_width = 8.0;
    let out = egui::ScrollArea::both().id_salt(id).max_height(TALLEST).auto_shrink([false, true]).show_viewport(ui, |ui, _| {
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        let seen = ui.clip_rect();
        draw(ui, Sheet { origin: r.min, seen });
    });
    size.x > out.inner_rect.width() + 1.0
}

fn wide(ui: &Ui, text: &str, bold: bool) -> f32 {
    let font = if bold { theme::bold(TINY) } else { theme::font(TINY) };
    ui.painter().layout_no_wrap(text.to_string(), font, theme::TEXT).size().x
}

fn put(ui: &Ui, r: Rect, align: Align2, text: &str, bold: bool, color: Color32) {
    let font = if bold { theme::bold(TINY) } else { theme::font(TINY) };
    let at = align.pos_in_rect(&r);
    ui.painter().with_clip_rect(r.expand(1.0).intersect(ui.clip_rect())).text(at, align, text, font, color);
}

/// A column's or row's name in its box, typed there after a double click.
#[allow(clippy::too_many_arguments)]
fn band_name(ui: &mut Ui, w: &mut Workspace, r: Rect, columns: bool, index: usize, stored: &str, place: Place, acts: &mut Vec<Act>, keys: &dyn Fn() -> Vec<String>) {
    let what = if columns { "Column" } else { "Row" };
    let label = format!("{what} {} name{}", index + 1, place.said());
    let hint = format!("{what} {}", index + 1);
    let tip = format!("Double-click to name this {}, as the figure prints it", what.to_lowercase());
    let shown = RichText::new(if stored.is_empty() { "-" } else { stored }).size(TINY);
    let open = w.heatmap.editing_name.as_mut().filter(|e| e.columns == columns && e.index == index && e.place == place).map(|e| (&mut e.text, hint.as_str()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let id = Id::unique(("band-name", columns, index, place));
    match editable(&mut child, id, &label, &tip, shown, open, r.width()) {
        Edited::Open => w.heatmap.editing_name = Some(EditingName { columns, index, place, text: stored.into() }),
        Edited::Keep => {
            if let Some(e) = w.heatmap.editing_name.take().filter(|e| e.text != stored) {
                acts.push(Box::new(move |w| w.rename_band(columns, index, &e.text)));
            }
        }
        Edited::Cancel => w.heatmap.editing_name = None,
        Edited::Pressed => {
            picks(ui, keys(), acts);
        }
        Edited::No => {}
    }
}

/// Right click on a cell: whose number it is, and the other one.
fn cell_menu(ui: &Ui, c: &HeatmapRow, acts: &mut Vec<Act>) {
    let at = ui.input(|i| i.pointer.interact_pos()).unwrap_or_default();
    let (col, row, mine) = (c.col, c.row, c.source == CellSource::User);
    let items = vec![
        MenuItem::new("Reset to key", move |w: &mut Workspace| w.reset_cell(col, row)).enabled(mine),
        MenuItem::new(if mine { "Edit my value\u{2026}" } else { "Use my value\u{2026}" }, move |w: &mut Workspace| {
            w.heatmap.picked = vec![run::cell_key(col, row)];
            w.begin_cell_edit(col, row, Place::Picked);
        }),
    ];
    acts.push(Box::new(move |w| w.canvas.menu = Some(Menu::new(at, items))));
}

fn picks(ui: &Ui, keys: Vec<String>, acts: &mut Vec<Act>) {
    let add = ui.input(|i| i.modifiers.shift);
    acts.push(Box::new(move |w| w.pick_cells(keys, add)));
}

/// What a table was laid out from: these cells, on a screen of this scale.
type Stamp = (*const HeatmapRow, usize, u64, u64, u32);
pub(crate) type Planned<T> = Option<std::rc::Rc<(Stamp, T)>>;

fn stamp(ui: &Ui, w: &Workspace, cells: &[HeatmapRow]) -> Stamp {
    (cells.as_ptr(), cells.len(), w.session.revision(), w.image_revision, ui.pixels_per_point().to_bits())
}

/// The layout made before, where nothing it was made from has changed: every cell is looked at for it.
fn plan_of<T>(ui: &Ui, w: &Workspace, cells: &[HeatmapRow], made: &Planned<T>) -> Planned<T> {
    made.clone().filter(|p| p.0 == stamp(ui, w, cells))
}

/// How the matrix is laid out. Cells are known by their place in the list.
pub(crate) struct MatrixPlan {
    columns: Vec<usize>,
    rows: Vec<usize>,
    at: HashMap<(usize, usize), usize>,
    /// The first cell of each column and of each row.
    col_cell: HashMap<usize, usize>,
    row_cell: HashMap<usize, usize>,
    widths: Vec<f32>,
    code: f32,
    left: f32,
}

impl MatrixPlan {
    fn new(ui: &Ui, w: &Workspace, cells: &[HeatmapRow]) -> MatrixPlan {
        let (back_x, back_y) = w.matrix_order_reversed();
        let (mut at, mut col_cell, mut row_cell) = (HashMap::new(), HashMap::new(), HashMap::new());
        // digits are one width, so the longest text of a column is the widest
        let mut longest: HashMap<usize, String> = HashMap::new();
        for (i, c) in cells.iter().enumerate() {
            at.insert((c.col, c.row), i);
            col_cell.entry(c.col).or_insert(i);
            row_cell.entry(c.row).or_insert(i);
            let (text, most) = (shown(w, c), longest.entry(c.col).or_default());
            if text.chars().count() > most.chars().count() {
                *most = text;
            }
        }
        let order = |of: &HashMap<usize, usize>, back: bool| {
            let mut v: Vec<usize> = of.keys().copied().collect();
            v.sort_unstable();
            if back {
                v.reverse();
            }
            v
        };
        let (columns, rows) = (order(&col_cell, back_x), order(&row_cell, back_y));
        let widths = columns
            .iter()
            .map(|col| {
                let c = &cells[col_cell[col]];
                let head = if c.x_is_category { wide(ui, &c.x_label, false).max(90.0) } else { wide(ui, &span(c.x_min, c.x_max), false) };
                wide(ui, &longest[col], false).max(head) + 2.0 * PAD
            })
            .collect();
        let code = rows.iter().map(|r| wide(ui, &format!("R{}", r + 1), true)).fold(0.0, f32::max) + 5.0;
        let side = rows.iter().map(|r| &cells[row_cell[r]]).map(|c| if c.y_is_category { wide(ui, &c.y_label, false).max(90.0) } else { wide(ui, &span(c.y_min, c.y_max), false) });
        let left = code + side.fold(0.0, f32::max) + PAD;
        MatrixPlan { columns, rows, at, col_cell, row_cell, widths, code, left }
    }
}

fn shown(w: &Workspace, c: &HeatmapRow) -> String {
    format!("{}{}", value_of(w, c), if c.warning.is_empty() { "" } else { "\u{2020}" })
}

fn matrix(ui: &mut Ui, w: &mut Workspace, cells: &[HeatmapRow], acts: &mut Vec<Act>) -> bool {
    let plan = match plan_of(ui, w, cells, &w.heatmap.matrix_plan) {
        Some(p) => p,
        None => {
            let p = std::rc::Rc::new((stamp(ui, w, cells), MatrixPlan::new(ui, w, cells)));
            w.heatmap.matrix_plan = Some(p.clone());
            w.heatmap.plans_made += 1;
            p
        }
    };
    let MatrixPlan { columns, rows, at, col_cell, row_cell, widths, code, left } = &plan.1;
    let (code, left) = (*code, *left);
    let of_col = |c: usize| col_cell.get(&c).map(|&i| &cells[i]);
    let of_row = |r: usize| row_cell.get(&r).map(|&i| &cells[i]);
    let top = 2.0 * LINE + 4.0;
    let picked: std::collections::HashSet<String> = w.heatmap.picked.iter().cloned().collect();
    let has = |c: usize, r: usize| picked.contains(&run::cell_key(c, r));
    let size = vec2(left + widths.iter().sum::<f32>(), top + rows.len() as f32 * (LINE + 1.0));
    sheet(ui, "heatmap-matrix", size, |ui, s| {
        let legend = theme::TEXT_LEGEND;
        let mut x = s.origin.x + left;
        for (&col, &wd) in columns.iter().zip(widths) {
            let r = Rect::from_min_size(pos2(x, s.origin.y), vec2(wd, top - 2.0));
            x += wd;
            if !r.intersects(s.seen) {
                continue;
            }
            let hit = ui.interact(r, Id::unique(("heatmap-column", col)), Sense::click());
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Column C{}", col + 1)));
            let keys = || rows.iter().map(|&r| run::cell_key(col, r)).collect::<Vec<String>>();
            if hit.on_hover_text("Click to select this whole column - Shift to add it to the picked cells").clicked() {
                picks(ui, keys(), acts);
            }
            let (one, two) = (Rect::from_min_size(r.min, vec2(wd, LINE)), Rect::from_min_size(r.min + vec2(PAD, LINE), vec2(wd - 2.0 * PAD, LINE)));
            put(ui, one.shrink2(vec2(PAD, 0.0)), Align2::LEFT_CENTER, &format!("C{}", col + 1), true, legend);
            if let Some(c) = of_col(col) {
                if c.x_is_category {
                    band_name(ui, w, two, true, col, &c.x_label, Place::Matrix, acts, &keys);
                } else {
                    put(ui, two, Align2::LEFT_CENTER, &span(c.x_min, c.x_max), false, legend);
                }
            }
            if picked.len() >= rows.len() && rows.iter().all(|&r| has(col, r)) {
                paint_outline(ui, r);
            }
        }
        for (i, &row) in rows.iter().enumerate() {
            let y = s.origin.y + top + i as f32 * (LINE + 1.0);
            if y > s.seen.bottom() || y + LINE < s.seen.top() {
                continue;
            }
            let head = Rect::from_min_size(pos2(s.origin.x, y), vec2(left - 4.0, LINE));
            let hit = ui.interact(head, Id::unique(("heatmap-row", row)), Sense::click());
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Row R{}", row + 1)));
            let keys = || columns.iter().map(|&c| run::cell_key(c, row)).collect::<Vec<String>>();
            if hit.on_hover_text("Click to select this whole row - Shift to add it to the picked cells").clicked() {
                picks(ui, keys(), acts);
            }
            put(ui, head, Align2::LEFT_CENTER, &format!("R{}", row + 1), true, theme::TEXT);
            if let Some(c) = of_row(row) {
                let r = Rect::from_min_max(head.min + vec2(code, 0.0), head.max - vec2(4.0, 0.0));
                if c.y_is_category {
                    band_name(ui, w, r, false, row, &c.y_label, Place::Matrix, acts, &keys);
                } else {
                    put(ui, r, Align2::LEFT_CENTER, &span(c.y_min, c.y_max), false, legend);
                }
            }
            if picked.len() >= columns.len() && columns.iter().all(|&c| has(c, row)) {
                paint_outline(ui, head);
            }
            let mut x = s.origin.x + left;
            for (&col, &wd) in columns.iter().zip(widths) {
                let r = Rect::from_min_size(pos2(x, y), vec2(wd, LINE + 1.0));
                x += wd;
                if !r.intersects(s.seen) {
                    continue;
                }
                let Some(c) = at.get(&(col, row)).map(|&i| &cells[i]) else { continue };
                let fill = tint(w, c);
                if let Some(f) = fill {
                    ui.painter().rect_filled(r, 0.0, theme::rgb(f));
                }
                let ink = fill.map_or(if c.warning.is_empty() { theme::TEXT } else { theme::ERROR }, text_on);
                let text = shown(w, c);
                put(ui, r.shrink2(vec2(PAD, 0.0)), Align2::RIGHT_CENTER, &text, false, ink);
                if has(col, row) {
                    paint_outline(ui, r);
                }
                let hit = ui.interact(r, Id::unique(("heatmap-cell", col, row)), Sense::click());
                hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Cell C{} R{}: {text}", col + 1, row + 1)));
                if hit.clicked() {
                    picks(ui, vec![run::cell_key(col, row)], acts);
                }
                if hit.secondary_clicked() {
                    cell_menu(ui, c, acts);
                }
                if !c.warning.is_empty() {
                    hit.on_hover_text(&c.warning);
                }
            }
        }
    })
}

/// A cell's value, typed in its box after a double click.
fn cell_value(ui: &mut Ui, w: &mut Workspace, c: &HeatmapRow, place: Place, ink: Color32, acts: &mut Vec<Act>) -> bool {
    let (col, row) = (c.col, c.row);
    let label = format!("Value of C{} R{}{}", col + 1, row + 1, place.said());
    let shown = RichText::new(value_of(w, c)).size(TINY).color(ink);
    let open = w.heatmap.editing.as_mut().filter(|e| (e.col, e.row, e.place) == (col, row, place)).map(|e| (&mut e.text, ""));
    match editable(ui, Id::unique(("cell-value", col, row, place)), &label, VALUE_TIP, shown, open, 64.0) {
        Edited::Open => {
            let seed = c.value.map_or(String::new(), edit_seed);
            w.heatmap.editing = Some(crate::heatmap::EditingCell { col, row, place, text: seed.clone(), seed });
        }
        Edited::Keep => acts.push(Box::new(|w| w.commit_cell_edit())),
        Edited::Cancel => w.heatmap.editing = None,
        Edited::Pressed => return true,
        Edited::No => {}
    }
    false
}

/// A value axis' own coordinate, or the name typed over it.
fn band_text(category: bool, name: &str, centre: f64) -> String {
    if category { String::new() } else if name.is_empty() { num(centre, 4) } else { name.to_string() }
}

fn table_widths(ui: &Ui, w: &Workspace, cells: &[HeatmapRow]) -> [f32; 6] {
    let widest = |f: &dyn Fn(&HeatmapRow) -> String, least: f32, ui: &Ui| wide(ui, &cells.iter().map(f).max_by_key(|t| t.chars().count()).unwrap_or_default(), false).max(least) + PAD;
    let named = |yes: bool| if yes { 90.0 } else { 0.0 };
    [
        wide(ui, "column", true) + PAD,
        wide(ui, "row", true).max(24.0) + PAD,
        widest(&|c| if c.x_is_category { c.x_label.clone() } else { band_text(false, &c.x_label, c.x_centre) }, named(cells.iter().any(|c| c.x_is_category)), ui),
        widest(&|c| if c.y_is_category { c.y_label.clone() } else { band_text(false, &c.y_label, c.y_centre) }, named(cells.iter().any(|c| c.y_is_category)), ui),
        widest(&|c| value_of(w, c), 64.0, ui),
        widest(&|c| c.warning.clone(), 30.0, ui),
    ]
}

fn long_view(ui: &mut Ui, w: &mut Workspace, cells: &[HeatmapRow], acts: &mut Vec<Act>) -> bool {
    let widths = match plan_of(ui, w, cells, &w.heatmap.table_plan) {
        Some(p) => p.1,
        None => {
            let widths = table_widths(ui, w, cells);
            w.heatmap.table_plan = Some(std::rc::Rc::new((stamp(ui, w, cells), widths)));
            w.heatmap.plans_made += 1;
            widths
        }
    };
    let picked: std::collections::HashSet<String> = w.heatmap.picked.iter().cloned().collect();
    let size = vec2(widths.iter().sum::<f32>().max(ui.available_width() - 14.0), (cells.len() + 1) as f32 * (LINE + 1.0));
    sheet(ui, "heatmap-table", size, |ui, s| {
        let boxes = |y: f32| {
            let mut x = s.origin.x;
            widths.map(|wd| {
                let r = Rect::from_min_size(pos2(x, y), vec2(wd - PAD, LINE + 1.0));
                x += wd;
                r
            })
        };
        for (r, t) in boxes(s.origin.y).into_iter().zip(["column", "row", "x", "y", "value", "note"]) {
            put(ui, r, Align2::LEFT_CENTER, t, true, theme::TEXT_LEGEND);
        }
        let above = ((s.seen.top() - s.origin.y) / (LINE + 1.0) - 2.0).max(0.0) as usize;
        for (i, c) in cells.iter().enumerate().skip(above) {
            let y = s.origin.y + (i + 1) as f32 * (LINE + 1.0);
            if y > s.seen.bottom() {
                break;
            }
            if y + LINE < s.seen.top() {
                continue;
            }
            let line = Rect::from_min_size(pos2(s.origin.x, y), vec2(size.x, LINE + 1.0));
            let key = run::cell_key(c.col, c.row);
            if picked.contains(&key) {
                ui.painter().rect_filled(line, 0.0, PICKED.gamma_multiply(0.18));
            }
            let hit = ui.interact(line, Id::unique(("heatmap-line", c.col, c.row)), Sense::click());
            hit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Line C{} R{}", c.col + 1, c.row + 1)));
            if hit.clicked() {
                picks(ui, vec![key.clone()], acts);
            }
            let b = boxes(y);
            if hit.secondary_clicked() || ui.input(|i| i.pointer.secondary_clicked() && i.pointer.interact_pos().is_some_and(|p| b[4].contains(p) && s.seen.contains(p))) {
                cell_menu(ui, c, acts);
            }
            put(ui, b[0], Align2::LEFT_CENTER, &format!("C{}", c.col + 1), true, theme::TEXT);
            put(ui, b[1], Align2::LEFT_CENTER, &format!("R{}", c.row + 1), true, theme::TEXT);
            let place = Place::Line(c.col, c.row);
            for (r, columns, category, index, stored, centre) in [(b[2], true, c.x_is_category, c.col, &c.x_label, c.x_centre), (b[3], false, c.y_is_category, c.row, &c.y_label, c.y_centre)] {
                if category {
                    band_name(ui, w, r, columns, index, stored, place, acts, &|| vec![key.clone()]);
                } else {
                    put(ui, r, Align2::LEFT_CENTER, &band_text(false, stored, centre), false, theme::TEXT);
                }
            }
            let fill = tint(w, c);
            if let Some(f) = fill {
                ui.painter().rect_filled(b[4], 0.0, theme::rgb(f));
            }
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(b[4]).layout(egui::Layout::left_to_right(egui::Align::Center)));
            if cell_value(&mut child, w, c, place, fill.map_or(theme::TEXT, text_on), acts) {
                picks(ui, vec![key], acts);
            }
            put(ui, b[5], Align2::LEFT_CENTER, &c.warning, false, theme::ERROR);
        }
    })
}

/// The one picked cell in full: which column and row, and its value on the key.
fn picked_line(ui: &mut Ui, w: &mut Workspace, cells: &[HeatmapRow], acts: &mut Vec<Act>) {
    let Some((col, row)) = w.picked_cell() else { return };
    let Some(c) = cells.iter().find(|c| (c.col, c.row) == (col, row)) else { return };
    let band = |k: String, name: &str, lo, hi| {
        let name = if name.is_empty() { String::new() } else { format!(" \u{201c}{name}\u{201d}") };
        format!("{k}{name} ({})", span(lo, hi))
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(secondary(format!("{} \u{d7} {}", band(format!("C{}", col + 1), &c.x_label, c.x_min, c.x_max), band(format!("R{}", row + 1), &c.y_label, c.y_min, c.y_max))));
        ui.label(small("value"));
        cell_value(ui, w, c, Place::Picked, theme::TEXT, acts);
        if c.source == CellSource::User {
            let r = ui.button(RichText::new("Reset to key").size(TINY)).on_hover_text("Discard this reading and take the number the color key gives");
            name(ui, &r, "Reset to key");
            if r.clicked() {
                acts.push(Box::new(move |w| w.reset_cell(col, row)));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_s_number_is_black_on_light_ink_and_white_on_dark() {
        assert_eq!(text_on([255.0, 230.0, 60.0]), Color32::BLACK);
        assert_eq!(text_on([68.0, 1.0, 84.0]), Color32::WHITE);
    }
}
