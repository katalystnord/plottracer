//! The one grid every [`Sheet`] is drawn by: only the rows in view are made, a click selects, a double click opens
//! the one cell editor, and a boxed sheet keeps its heading and row numbers in view while the rest scrolls.

use super::{Cell, Head, Ink, Sheet, Target};
use crate::cell_editor::Editing;
use crate::theme;
use crate::workspace::Workspace;
use egui::text::{LayoutJob, TextFormat};
use egui::{pos2, vec2, Align, Color32, CursorIcon, FontId, Galley, Id, Pos2, Rect, Role, ScrollArea, Sense, Shape, Stroke, StrokeKind, Ui, WidgetInfo};
use plottracer_engine::category_tick_overlay::CATEGORY_TICK_COLOR;
use plottracer_engine::tool_mode::{find_lines_kind, ToolMode};
use std::collections::HashMap;
use std::sync::Arc;

/// The height a boxed table scrolls inside.
const BOX_HEIGHT: f32 = 360.0;
/// The room a delete cross takes behind its value.
const CROSS: f32 = 20.0;
const FADE: f32 = 0.55;

/// How wide each number is that was measured before. Writing thousands of them out again, only to find the widest,
/// is what made a table of 12000 rows stutter while one point was moved.
pub type Widths = HashMap<(u64, bool), f32>;

/// Where a sheet's columns stand; measured once, when the sheet is built.
pub struct Measured {
    /// Each column's left edge, and the table's right edge last.
    edges: Vec<f32>,
    /// Which columns keep room for a cross.
    cross: Vec<bool>,
    font: f32,
    row: f32,
    head: f32,
}

pub fn measure(ui: &Ui, sheet: &Sheet, known: &mut Widths) -> Measured {
    if known.len() > 2 * sheet.rows * sheet.columns.len() + 10_000 {
        known.clear();
    }
    let font = if sheet.boxed || sheet.id == "conflict" { 12.5 } else { 13.0 };
    let mut widths: HashMap<(char, bool), f32> = HashMap::new();
    let n = sheet.columns.len();
    let mut inner: Vec<f32> = sheet.columns.iter().enumerate().map(|(c, col)| if sheet.typed_in(c) { col.min } else { 0.0 }).collect();
    let mut cross = vec![false; n];
    ui.fonts_mut(|f| {
        let mut width = |s: &str, bold: bool| -> f32 {
            s.chars().map(|c| *widths.entry((c, bold)).or_insert_with(|| f.glyph_width(&if bold { theme::bold(font) } else { theme::font(font) }, c))).sum::<f32>().ceil()
        };
        for r in 0..sheet.rows {
            for c in 0..n {
                let number = sheet.number(r, c);
                if let Some(&w) = number.and_then(|k| known.get(&k)) {
                    inner[c] = inner[c].max(w);
                    continue;
                }
                let cell = sheet.cell(r, c);
                let w = width(&cell.text, false);
                if let Some(k) = number {
                    known.insert(k, w);
                }
                inner[c] = inner[c].max(w);
                cross[c] |= cell.remove.is_some();
            }
        }
        let outer = |inner: &[f32], c: usize| inner[c] + sheet.columns[c].pad.0 + sheet.columns[c].pad.1 + if cross[c] { CROSS } else { 0.0 };
        // narrow headings first: a series' name widens its last column only by what they leave over
        for h in sheet.heads.iter().rev().flatten() {
            let end = (h.col + h.span).min(n);
            if h.col >= end {
                continue;
            }
            let need = width(&h.text, h.strong) + if h.swatch.is_some() { 14.0 } else { 0.0 } + sheet.columns[h.col].pad.0 + sheet.columns[end - 1].pad.1;
            let has: f32 = (h.col..end).map(|c| outer(&inner, c)).sum();
            inner[end - 1] += (need - has).max(0.0);
        }
        let mut edges = vec![0.0];
        for c in 0..n {
            edges.push(edges[c] + outer(&inner, c));
        }
        Measured { edges, cross: cross.clone(), font, row: (font * 1.5).round() + 2.0, head: (font * 1.5).round() + 4.0 }
    })
}

/// What was pressed, done once the table is drawn.
enum Act {
    Go(Target),
    WholeSeries(usize, bool),
    Open(usize, usize),
    Remove(usize, usize),
}

/// Whether the selection stands on this, in the series worked on.
fn picked(t: &Target, w: &Workspace) -> bool {
    let active = w.session.get_active_dataset_index();
    match t {
        Target::Point { series, pixel, .. } | Target::Value { series, pixel, .. } => {
            *series == active && if w.mode == ToolMode::Select { w.selected.contains(pixel) } else { w.active_point == Some(*pixel) }
        }
        Target::Tuple { series, tuple } | Target::Slot { series, tuple: Some(tuple), .. } => *series == active && w.active_tuple() == Some(*tuple),
        Target::Tuples { series, tuples } => {
            *series == active && tuples.iter().any(|&t| w.session.pixels_of_tuple(t as i64, None).into_iter().any(|p| usize::try_from(p).is_ok_and(|p| if w.mode == ToolMode::Select { w.selected.contains(&p) } else { w.active_point == Some(p) })))
        }
        _ => false,
    }
}

fn go(t: Target, w: &mut Workspace) {
    let switch = |w: &mut Workspace, series: usize| {
        if series != w.session.get_active_dataset_index() {
            w.select_series(series);
        }
    };
    match t {
        Target::Nothing => {}
        Target::Series(series) => switch(w, series),
        // a derived sample is not a thing that can be moved: guide points are
        Target::Point { series, derived: true, .. } | Target::Value { series, derived: true, .. } => {
            switch(w, series);
            w.pick_nothing();
        }
        Target::Point { series, pixel, .. } | Target::Value { series, pixel, .. } => w.pick_point(series, pixel),
        Target::Tuple { series, tuple } => w.pick_tuples(series, &[tuple]),
        Target::Tuples { series, tuples } => w.pick_tuples(series, &tuples),
        Target::Slot { series, tuple, slot } => w.aim_slot(series, tuple, slot),
    }
}

struct Pen {
    font: f32,
    fade: bool,
}

impl Pen {
    fn color(&self, ink: Ink) -> Color32 {
        let c = match ink {
            Ink::Normal if self.fade => theme::TEXT_LEGEND,
            Ink::Normal => theme::TEXT,
            Ink::Secondary => theme::TEXT_SECONDARY,
            Ink::Legend | Ink::Derived => theme::TEXT_LEGEND,
            Ink::Primary => theme::PRIMARY,
            Ink::Faint => theme::TEXT.gamma_multiply(FADE),
        };
        if self.fade { c.gamma_multiply(FADE) } else { c }
    }

    fn galley(&self, ui: &Ui, text: &str, ink: Ink, bold: bool) -> Arc<Galley> {
        let font_id: FontId = if bold { theme::bold(self.font) } else { theme::font(self.font) };
        let format = TextFormat { font_id, color: self.color(ink), italics: ink == Ink::Derived, ..Default::default() };
        ui.painter().layout_job(LayoutJob::single_section(text.to_string(), format))
    }
}

fn at(rect: Rect, size: egui::Vec2, align: Align) -> Pos2 {
    let x = if align == Align::Max { rect.right() - size.x } else { rect.left() };
    pos2(x, rect.center().y - size.y / 2.0)
}

/// Draw the sheet and do what is pressed in it. Returns true where columns are hidden to the side.
pub fn show(ui: &mut Ui, sheet: &Sheet, m: &Measured, editing: &mut Option<Editing>, w: &mut Workspace, fade: bool) -> bool {
    let size = vec2(*m.edges.last().unwrap_or(&0.0), m.head * sheet.heads.len() as f32 + m.row * sheet.rows as f32);
    let mut acts = Vec::new();
    let empty = sheet.empty.then(|| crate::sidebar::no_points(w));
    let mut keep = editing.take().filter(|e| sheet.rows > e.row && e.still_on(sheet.cell(e.row, e.col).edit.as_ref()));
    let body = |ui: &mut Ui| {
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        draw(ui, sheet, m, all.min, &mut keep, w, fade, &mut acts);
    };
    // the bars are always there where a table goes on, as in the web app; and the heading stands inside the scrolled
    // area, so it must not fade with what passes under it
    let mut bars = egui::style::ScrollStyle { bar_width: 8.0, bar_inner_margin: 2.0, ..egui::style::ScrollStyle::solid() };
    bars.fade.strength = 0.0;
    let usual = ui.style().clone();
    ui.spacing_mut().scroll = bars;
    // a handle is filled like a button at rest, which is white here and could not be seen
    let states = &mut ui.visuals_mut().widgets;
    states.inactive.bg_fill = theme::TEXT_LEGEND.gamma_multiply(0.7);
    states.hovered.bg_fill = theme::TEXT_LEGEND;
    states.active.bg_fill = theme::TEXT_SECONDARY;
    let clipped = if sheet.boxed {
        let frame = egui::Frame::new().fill(theme::BG_PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(theme::RADIUS);
        frame.show(ui, |ui| {
            ScrollArea::both().id_salt(sheet.id).max_height(BOX_HEIGHT).auto_shrink([false, true]).show(ui, body);
            if let Some(says) = empty {
                egui::Frame::new().inner_margin(8).show(ui, |ui| ui.label(says));
            }
        });
        false
    } else {
        let out = ScrollArea::horizontal().id_salt(sheet.id).auto_shrink([false, true]).show(ui, body);
        out.content_size.x > out.inner_rect.width() + 1.0
    };
    ui.set_style(usual);
    *editing = keep;
    for a in acts {
        match a {
            Act::Go(t) => go(t, w),
            Act::WholeSeries(i, add) => w.select_whole_series(i, add),
            Act::Remove(series, tuple) => w.remove_tuple_of(series, tuple),
            Act::Open(row, col) => *editing = sheet.cell(row, col).edit.clone().map(|e| Editing::open(row, col, e)),
        }
    }
    clipped
}

#[allow(clippy::too_many_arguments)]
fn draw(ui: &mut Ui, sheet: &Sheet, m: &Measured, origin: Pos2, editing: &mut Option<Editing>, w: &mut Workspace, fade: bool, acts: &mut Vec<Act>) {
    let clip = ui.clip_rect();
    let id = ui.scope_id().with(sheet.id);
    let pen = Pen { font: m.font, fade };
    let n = sheet.columns.len();
    let tall = m.head * sheet.heads.len() as f32;
    let numbers = m.edges.get(1).copied().unwrap_or(0.0);
    // the heading and the numbers stand still in a boxed table
    let head_top = if sheet.boxed { origin.y.max(clip.top()) } else { origin.y };
    let left = if sheet.boxed { origin.x.max(clip.left()) } else { origin.x };
    let top = head_top + tall;
    let pinned = sheet.boxed as usize;
    let cells_clip = Rect::from_min_max(pos2(if sheet.boxed { left + numbers } else { clip.left() }, top.max(clip.top())), clip.max);
    let numbers_clip = Rect::from_min_max(pos2(clip.left(), cells_clip.top()), pos2(left + numbers, clip.bottom()));

    let rows_at = origin.y + tall;
    let first = ((top.max(clip.top()) - rows_at) / m.row).floor().max(0.0) as usize;
    let last = (((clip.bottom() - rows_at) / m.row).ceil().max(0.0) as usize).min(sheet.rows);
    let cols: Vec<usize> = (pinned..n).filter(|&c| origin.x + m.edges[c] < cells_clip.right() && origin.x + m.edges[c + 1] > cells_clip.left()).collect();
    let whole_row = matches!(sheet.id, "points" | "tuples" | "bins");
    let cursor = (sheet.id == "spider").then(|| (w.session.get_current_tuple_index(), w.session.get_current_slot_index()));
    let active = w.session.get_active_dataset_index();
    let outline = Stroke::new(2.0, theme::hex(CATEGORY_TICK_COLOR));
    let faded = |c: Color32| if fade { c.gamma_multiply(FADE) } else { c };

    for r in first..last {
        let y = rows_at + m.row * r as f32;
        let row_target = sheet.row_target(r);
        let row_on = whole_row && picked(&row_target, w);
        let line = Rect::from_min_max(pos2(left, y), pos2(origin.x + m.edges[n], y + m.row));
        // a press between the values is about the row
        if whole_row {
            let rect = line.intersect(Rect::from_min_max(pos2(clip.left(), cells_clip.top()), clip.max));
            if rect.is_positive() && ui.interact(rect, id.with(("row", r)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                acts.push(Act::Go(row_target));
            }
            if row_on {
                ui.painter().with_clip_rect(rect).rect_filled(line, 0.0, faded(theme::SELECTED_ROW));
            }
        }
        for c in cols.iter().copied().chain(0..pinned) {
            let col = &sheet.columns[c];
            let cell = sheet.cell(r, c);
            let (x, area) = if c < pinned { (left, numbers_clip) } else { (origin.x + m.edges[c], cells_clip) };
            let rect = Rect::from_min_size(pos2(x, y), vec2(m.edges[c + 1] - m.edges[c], m.row));
            let p = ui.painter().with_clip_rect(area.intersect(clip));
            if c < pinned {
                p.rect_filled(rect, 0.0, faded(if row_on { theme::SELECTED_ROW } else { theme::BG_PRIMARY }));
            } else if !whole_row {
                let next = matches!((&cell.target, cursor), (Target::Slot { series, tuple, slot }, Some((t, s))) if *series == active && tuple.map(|t| t as i64) == t && *slot as i64 == s);
                if next {
                    p.rect_filled(rect, 0.0, faded(theme::BG_CANVAS));
                } else if cell.edit.as_ref().is_none_or(|_| cell.target != Target::Nothing) && picked(&cell.target, w) {
                    p.rect_filled(rect, 0.0, faded(theme::SELECTED_ROW));
                }
            }
            if col.rule {
                p.vline(rect.left(), rect.y_range(), Stroke::new(1.0, faded(theme::BORDER)));
            }
            if matches!(&cell.target, Target::Value { series, .. } if *series == active) && row_on {
                p.rect_stroke(rect, 0.0, outline, StrokeKind::Inside);
            }
            let text = Rect::from_min_max(rect.min + vec2(col.pad.0, 0.0), rect.max - vec2(col.pad.1 + if m.cross[c] { CROSS } else { 0.0 }, 0.0));
            if editing.as_ref().is_none_or(|e| (e.row, e.col) != (r, c)) {
                draw_cell(ui, &p, &cell, text, col.align, col.min, &pen);
            }
            let hit = rect.intersect(area).intersect(clip);
            if hit.is_positive() && (cell.target != Target::Nothing || cell.edit.is_some() || cell.tip.is_some()) {
                let resp = ui.interact(hit, id.with((r, c)), Sense::click());
                resp.widget_info(|| {
                    let mut i = WidgetInfo::labeled(Role::Cell, true, format!("{} {}", col.title, r + 1));
                    i.current_text_value = Some(cell.text.clone());
                    i
                });
                // a third press shortly after others elsewhere counts as a triple click
                if (resp.double_clicked() || resp.triple_clicked()) && cell.edit.is_some() {
                    acts.push(Act::Open(r, c));
                } else if resp.clicked() {
                    // a name is not a value: a press on one does not select
                    acts.push(Act::Go(if cell.target == Target::Nothing && cell.edit.is_none() && whole_row { sheet.row_target(r) } else { cell.target.clone() }));
                }
                let shape = if cell.edit.is_some() { CursorIcon::Text } else { CursorIcon::PointingHand };
                let resp = resp.on_hover_cursor(shape);
                if let Some(tip) = &cell.tip {
                    resp.on_hover_text(tip.as_ref());
                }
            }
            if let Some((series, tuple)) = cell.remove {
                let spot = Rect::from_min_size(pos2(text.right() + 2.0, rect.top()), vec2(CROSS - 4.0, m.row));
                let hit = spot.intersect(area).intersect(clip);
                if hit.is_positive() {
                    let resp = ui.interact(hit, id.with(("remove", r, c)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    let label = format!("Delete {} {}", w.session.tuple_noun(), tuple + 1);
                    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
                    let ink = if resp.hovered() { theme::TEXT } else { theme::TEXT_LEGEND };
                    p.text(spot.center(), egui::Align2::CENTER_CENTER, "\u{2715}", theme::font(theme::SMALL), faded(ink));
                    if resp.on_hover_text(&label).clicked() {
                        acts.push(Act::Remove(series, tuple));
                    }
                }
            }
        }
    }

    // drawn whether or not its row is in view: scrolling away is not leaving the cell
    if let Some(e) = editing.take() {
        let (r, c) = (e.row, e.col);
        let col = &sheet.columns[c];
        let full = Rect::from_min_max(
            pos2(origin.x + m.edges[c] + col.pad.0, rows_at + m.row * r as f32),
            pos2(origin.x + m.edges[c + 1] - col.pad.1 - if m.cross[c] { CROSS } else { 0.0 }, rows_at + m.row * (r + 1) as f32),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("editor").max_rect(full));
        child.set_clip_rect(cells_clip.intersect(clip).expand(1.0));
        *editing = e.show(&mut child, full, theme::font(m.font), col.align, w);
    }

    let lines = find_lines_kind(&w.config_id).is_some();
    draw_heads(ui, sheet, m, pos2(origin.x, head_top), left, &pen, id, lines, acts);
}

fn draw_cell(ui: &Ui, p: &egui::Painter, cell: &Cell, text: Rect, align: Align, min: f32, pen: &Pen) {
    let galley = pen.galley(ui, &cell.text, cell.ink, false);
    let wide = vec2(galley.size().x.max(min), galley.size().y);
    let color = pen.color(cell.ink);
    if cell.edit.is_some() {
        // the dashed rule says a double click opens it, over the box the editor will take
        let from = at(text, wide, align).x;
        let y = text.bottom() - 1.5;
        let stroke = Stroke::new(1.0, if pen.fade { theme::BORDER.gamma_multiply(FADE) } else { theme::BORDER });
        p.extend(Shape::dashed_line(&[pos2(from, y), pos2(from + wide.x, y)], stroke, 3.0, 2.0));
    }
    p.galley(at(text, galley.size(), align), galley, color);
}

#[allow(clippy::too_many_arguments)]
fn draw_heads(ui: &Ui, sheet: &Sheet, m: &Measured, origin: Pos2, left: f32, pen: &Pen, id: Id, lines: bool, acts: &mut Vec<Act>) {
    let clip = ui.clip_rect();
    let numbers = m.edges.get(1).copied().unwrap_or(0.0);
    let height = m.head * sheet.heads.len() as f32;
    if sheet.boxed && height > 0.0 {
        ui.painter().rect_filled(Rect::from_min_max(pos2(left, origin.y), pos2(clip.right(), origin.y + height)), 0.0, theme::BG_PANEL);
    }
    let head = |h: &Head, level: usize, x: f32, area: Rect, acts: &mut Vec<Act>| {
        let end = (h.col + h.span).min(sheet.columns.len());
        let rect = Rect::from_min_size(pos2(x, origin.y + m.head * level as f32), vec2(m.edges[end] - m.edges[h.col], m.head * h.tall as f32));
        let p = ui.painter().with_clip_rect(area.intersect(clip));
        if sheet.columns[h.col].rule {
            p.vline(rect.left(), rect.y_range(), Stroke::new(1.0, theme::BORDER));
        }
        let mut text = Rect::from_min_max(rect.min + vec2(sheet.columns[h.col].pad.0, 0.0), rect.max - vec2(sheet.columns[end - 1].pad.1, 0.0));
        if let Some(c) = h.swatch {
            p.rect_filled(Rect::from_center_size(pos2(text.left() + 4.5, text.center().y), vec2(9.0, 9.0)), 2.0, theme::rgb(c));
            text.min.x += 14.0;
        }
        let galley = pen.galley(ui, &h.text, h.ink, h.strong);
        p.galley(at(text, galley.size(), h.align), galley, theme::TEXT);
        let hit = rect.intersect(area).intersect(clip);
        if let (Some(series), true) = (h.series, hit.is_positive()) {
            let r = ui.interact(hit, id.with(("head", h.col)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            r.widget_info(|| WidgetInfo::labeled(Role::ColumnHeader, true, &h.text));
            let tip = format!("Click to select all of {}; click again to clear it.{}", h.text, if lines { " Shift-click adds it to what is selected." } else { "" });
            if r.on_hover_text(tip).clicked() {
                acts.push(Act::WholeSeries(series, ui.input(|i| i.modifiers.shift)));
            }
        }
    };
    let rest = if sheet.boxed { Rect::from_min_max(pos2(left + numbers, clip.top()), clip.max) } else { clip };
    for (level, heads) in sheet.heads.iter().enumerate() {
        for h in heads.iter().filter(|h| !(sheet.boxed && h.col == 0)) {
            head(h, level, origin.x + m.edges[h.col], rest, acts);
        }
    }
    if sheet.boxed {
        for (level, heads) in sheet.heads.iter().enumerate() {
            for h in heads.iter().filter(|h| h.col == 0) {
                head(h, level, left, clip, acts);
            }
        }
    }
}
