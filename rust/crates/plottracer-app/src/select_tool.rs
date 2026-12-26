//! The Select tool and the Eraser: what their gestures take (`handleSelectRect`, `handleMarkerClick`,
//! `withSelectionKept` in `Workspace.tsx`), and the strip of the four ways to select.

use crate::app::PlotTracerApp;
use crate::canvas_ui::SelectWay;
use crate::card::{self, CardLook};
use crate::icons::Icon;
use crate::overlays::{BoxDrag, GestureKind, Px};
use crate::rail::RailTool;
use crate::widgets::{tool_button, ToolButton};
use crate::workspace::{point_index, Workspace};
use egui::Margin;
use plottracer_core::algorithms::geometry::{point_in_polygon, Point2D};
use plottracer_engine::canvas_overlays::PointRole;
use plottracer_engine::tool_mode::{find_lines_kind, ToolMode};
use std::collections::HashSet;

pub struct WayLook {
    pub way: SelectWay,
    pub icon: Icon,
    pub label: &'static str,
    pub hint: &'static str,
    /// What the rail's button says while this way is picked.
    pub rail: &'static str,
}

pub const WAYS: [WayLook; 4] = [
    WayLook { way: SelectWay::Rectangle, icon: Icon::SelectBox, label: "Rectangle", hint: "Click a point, or drag a box", rail: "Select - Rectangle: Click a point, or drag a box. Click for more modes; Del removes, arrows nudge." },
    WayLook { way: SelectWay::Lasso, icon: Icon::SelectLasso, label: "Lasso", hint: "Drag a freeform loop around points", rail: "Select - Lasso: Drag a freeform loop around points. Click for more modes; Del removes, arrows nudge." },
    WayLook { way: SelectWay::Series, icon: Icon::SelectSeries, label: "Whole series", hint: "Click any point \u{2192} select the whole series", rail: "Select - Whole series: Click any point \u{2192} select the whole series. Click for more modes; Del removes, arrows nudge." },
    WayLook { way: SelectWay::Point, icon: Icon::SelectPoint, label: "Point", hint: "Click a single point", rail: "Select - Point: Click a single point. Click for more modes; Del removes, arrows nudge." },
];

pub fn look_of(way: SelectWay) -> &'static WayLook {
    WAYS.iter().find(|l| l.way == way).unwrap_or(&WAYS[0])
}

/// What a drag on the bare figure does with the tool in hand; None is a click.
pub fn tool_gesture(w: &Workspace) -> Option<GestureKind> {
    match w.mode {
        ToolMode::Select if w.canvas.select == SelectWay::Rectangle => Some(GestureKind::Box { solid: false, done: Workspace::select_box }),
        ToolMode::Select if w.canvas.select == SelectWay::Lasso => Some(GestureKind::Lasso { done: Workspace::select_loop }),
        ToolMode::Eraser if w.eyedropper.is_none() => Some(GestureKind::Box { solid: false, done: Workspace::erase_box }),
        ToolMode::PlacePoint if w.eyedropper.is_none() && w.reads_bubbles() => Some(GestureKind::Box { solid: true, done: Workspace::bubble_dragged }),
        ToolMode::PlacePoint if w.eyedropper.is_none() && w.session.get_config().captures_as_box == Some(true) => Some(GestureKind::Box { solid: true, done: Workspace::capture_box }),
        _ => None,
    }
}

/// A place as the same number twice.
fn place_key(x: f64, y: f64) -> (u64, u64) {
    (x.to_bits(), y.to_bits())
}

impl Workspace {
    /// Is this series a plain line, so that Select and Del work on it as a line?
    fn plain_line(&self, index: i64) -> bool {
        self.session.get_line_points(index).is_some() && !self.session.is_guide_point_line(index)
    }

    fn select_inside(&mut self, inside: impl Fn(f64, f64) -> bool) {
        let active = self.session.get_active_dataset_index() as i64;
        // the active series decides: one with error bars, or captured with guide points, is no plain line
        if find_lines_kind(&self.config_id).is_some() && self.plain_line(active) {
            let mut lines = Vec::new();
            for i in self.session.get_dataset_infos() {
                let index = i.index as i64;
                if self.session.is_guide_point_line(index) {
                    continue;
                }
                for (k, p) in self.session.get_line_points(index).unwrap_or_default().iter().enumerate() {
                    if inside(p.x, p.y) {
                        lines.push((index, k as i64));
                    }
                }
            }
            self.set_line_selection(lines);
        } else {
            self.canvas.lines.clear();
            self.selected = self.session.get_data_points().iter().enumerate().filter(|(_, p)| inside(p.px, p.py)).map(|(i, _)| i).collect();
        }
        self.active_point = None;
    }

    fn set_line_selection(&mut self, lines: Vec<(i64, i64)>) {
        let active = self.session.get_active_dataset_index() as i64;
        self.selected = lines.iter().filter(|l| l.0 == active).filter_map(|l| usize::try_from(l.1).ok()).collect();
        self.canvas.lines = lines;
    }

    pub fn select_box(&mut self, b: BoxDrag) {
        match b.rect() {
            Some(r) => self.select_inside(|x, y| x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height),
            None => self.canvas_click(b.to.0, b.to.1),
        }
    }

    pub fn select_loop(&mut self, path: Vec<Px>) {
        let polygon: Vec<Point2D> = path.iter().map(|&(x, y)| Point2D { x, y }).collect();
        self.select_inside(|x, y| point_in_polygon(Point2D { x, y }, &polygon));
    }

    /// A click on the bare figure in Select: nothing is selected, or the line under it is.
    pub fn select_at(&mut self, x: f64, y: f64) {
        self.selected.clear();
        self.canvas.lines.clear();
        self.active_point = None;
        if find_lines_kind(&self.config_id).is_none() {
            return;
        }
        let Ok(hit) = usize::try_from(self.session.line_nearest(x, y, 8.0)) else { return };
        if self.canvas.select == SelectWay::Series {
            self.select_whole_series(hit, false);
        } else if hit != self.session.get_active_dataset_index() {
            self.session.set_active_dataset(hit as i64);
        }
    }

    pub fn marker_click(&mut self, id: &str, shift: bool) {
        let Some(i) = point_index(id) else {
            // while a step waits for its click, a click on a handle is that click: two steps often share a pixel
            let at = self.session.get_placed_points().get(id).map(|p| (p.px, p.py));
            if let (Some((x, y)), true, None) = (at, self.session.get_current_step().is_some(), self.session.get_pending_pixel()) {
                self.canvas_click(x, y);
                return;
            }
            self.active_handle = Some(id.to_string());
            self.active_point = None;
            return;
        };
        match self.mode {
            ToolMode::Eraser => {
                let active = self.session.get_active_dataset_index() as i64;
                let inside = if self.canvas.lines.is_empty() { self.selected.contains(&i) } else { self.canvas.lines.contains(&(active, i as i64)) };
                if inside {
                    self.delete_selection();
                } else {
                    self.keeping_selection(|w| w.remove_point(i));
                }
            }
            ToolMode::Select => {
                match (self.canvas.select, shift) {
                    (SelectWay::Series, true) => {
                        let n = self.session.get_data_points().len();
                        let missing: Vec<usize> = (0..n).filter(|k| !self.selected.contains(k)).collect();
                        self.selected.extend(missing);
                    }
                    (SelectWay::Series, false) => self.selected = (0..self.session.get_data_points().len()).collect(),
                    (_, true) => match self.selected.iter().position(|&s| s == i) {
                        Some(at) => {
                            self.selected.remove(at);
                        }
                        None => self.selected.push(i),
                    },
                    (_, false) => self.selected = vec![i],
                }
                self.follow_line_selection(shift);
                self.active_point = None;
                self.active_handle = None;
            }
            _ => {
                self.active_point = Some(i);
                self.canvas.picked = Some(i);
                self.active_handle = None;
            }
        }
    }

    /// The active line's share of a selection across lines is what `selected` holds; a click changed that share.
    fn follow_line_selection(&mut self, add: bool) {
        if self.canvas.lines.is_empty() {
            return;
        }
        let active = self.session.get_active_dataset_index() as i64;
        let mut lines: Vec<(i64, i64)> = if add { self.canvas.lines.iter().copied().filter(|l| l.0 != active).collect() } else { Vec::new() };
        lines.extend(self.selected.iter().map(|&k| (active, k as i64)));
        self.canvas.lines = lines;
    }

    /// Delete everything selected, on every line, in one undo step.
    pub fn delete_selection(&mut self) {
        if !self.canvas.lines.is_empty() {
            let lines = std::mem::take(&mut self.canvas.lines);
            if self.session.remove_line_points(&lines).is_err() {
                self.canvas.lines = lines;
                self.error = Some("A closed line's last point is its first one again: select the first point too, or delete another.".into());
                return;
            }
        } else if !self.selected.is_empty() {
            let which: Vec<i64> = self.selected.iter().map(|&i| i as i64).collect();
            self.session.remove_data_points(&which);
        } else {
            return;
        }
        self.selected.clear();
        self.active_point = None;
        self.commit();
    }

    /// Delete one point, and what cannot stand without it: its error bar, or the rest of its box or bin.
    pub fn remove_point(&mut self, index: usize) {
        if index >= self.session.get_data_points().len() {
            return;
        }
        self.session.remove_data_points(&[index as i64]);
        self.active_point = self.last_own_point();
        self.commit();
    }

    /// The last point that is a reading and not the spline's.
    fn last_own_point(&self) -> Option<usize> {
        self.session.get_data_point_roles().iter().rposition(|r| *r != Some(PointRole::Interpolated))
    }

    /// Del while placing: the point in hand, else the last one. The one before becomes the point in hand.
    pub fn delete_active_point(&mut self) {
        let count = self.session.get_data_points().len();
        if count == 0 {
            return;
        }
        let target = self.active_point.filter(|&p| p < count).unwrap_or(count - 1);
        let last = target == count - 1;
        let linked = self.session.get_error_relation(self.session.get_active_dataset_index() as i64).is_some() || self.session.active_has_error_series();
        // a plain series with error bars: the point takes its own along (today's app leaves them behind, unseen)
        let error_bars = self.session.get_dataset().has_slots() && !self.session.has_slots();
        if linked || error_bars || (self.session.has_slots() && !last) {
            self.session.remove_data_points(&[target as i64]);
        } else if last {
            self.session.remove_last_point();
        } else {
            self.session.remove_data_point_at(target as i64);
        }
        self.active_point = self.last_own_point();
        self.commit();
    }

    /// Erase something else and keep the selection. Erasing renumbers points and can split a line, so it is carried
    /// by place: what still stands where a selected point stood is selected.
    pub(crate) fn keeping_selection(&mut self, erase: impl FnOnce(&mut Self)) {
        let across = !self.canvas.lines.is_empty();
        let mut keys = HashSet::new();
        if across {
            let mut series: Vec<i64> = self.canvas.lines.iter().map(|l| l.0).collect();
            series.dedup();
            for s in series {
                let pts = self.session.get_line_points(s).unwrap_or_default();
                for l in self.canvas.lines.iter().filter(|l| l.0 == s) {
                    if let Some(p) = usize::try_from(l.1).ok().and_then(|k| pts.get(k)) {
                        keys.insert(place_key(p.x, p.y));
                    }
                }
            }
        } else {
            let pts = self.session.get_data_points();
            keys.extend(self.selected.iter().filter_map(|&i| pts.get(i)).map(|p| place_key(p.px, p.py)));
        }
        erase(self);
        if keys.is_empty() {
            return;
        }
        if across {
            let mut lines = Vec::new();
            for i in self.session.get_dataset_infos() {
                for (k, p) in self.session.get_line_points(i.index as i64).unwrap_or_default().iter().enumerate() {
                    if keys.contains(&place_key(p.x, p.y)) {
                        lines.push((i.index as i64, k as i64));
                    }
                }
            }
            self.set_line_selection(lines);
        } else {
            self.selected = self.session.get_data_points().iter().enumerate().filter(|(_, p)| keys.contains(&place_key(p.px, p.py))).map(|(i, _)| i).collect();
        }
    }

    /// The Eraser's box: every point inside it goes, on every series, in one undo step.
    pub fn erase_box(&mut self, b: BoxDrag) {
        let Some(r) = b.rect() else {
            self.canvas_click(b.to.0, b.to.1);
            return;
        };
        let mut erased = 0;
        self.keeping_selection(|w| erased = w.session.erase_in_rect(r));
        if erased > 0 {
            self.active_point = None;
            self.commit();
        }
    }

    /// A bar dragged from one corner to the other: both ends at once. A mere click places one end.
    pub fn capture_box(&mut self, b: BoxDrag) {
        let click = (b.to.0 - b.from.0).abs() < 3.0 && (b.to.1 - b.from.1).abs() < 3.0;
        if !click {
            // a drag is a whole bar, so it starts one of its own and never fills an end left open elsewhere
            self.session.set_slot_cursor(None, 0);
        }
        let ends = if click { vec![b.from] } else { vec![b.from, b.to] };
        for (x, y) in ends {
            if let Err(e) = self.session.add_data_point(x, y) {
                self.error = Some(e.to_string());
            }
        }
        self.active_point = self.session.get_data_points().len().checked_sub(1);
        self.canvas.picked = None;
        self.commit();
    }

    /// Once a frame: what belongs to a tool goes when the tool does.
    pub(crate) fn follow_mode(&mut self) {
        if !matches!(self.mode, ToolMode::Select | ToolMode::Eraser) && (!self.selected.is_empty() || !self.canvas.lines.is_empty()) {
            self.selected.clear();
            self.canvas.lines.clear();
        }
        if self.mode != ToolMode::Calibrate {
            self.active_handle = None;
        }
        if self.mode != ToolMode::Measure {
            self.ruler.active = None;
        }
        if self.mode != ToolMode::Select {
            self.canvas.select_open = false;
        }
    }
}

impl PlotTracerApp {
    /// The four ways to select, folded out beside the Select button.
    pub(crate) fn select_strip(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::Select) else { return };
        let mut pick = None;
        let look = CardLook { width: 0.0, margin: Margin::same(5), gap: 0.0, click_through: false };
        card::show(ctx, "select", at, look, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for l in &WAYS {
                    let label = format!("{} - {}", l.label, l.hint);
                    let b = ToolButton { icon: l.icon, label: &label, shortcut: "", pressed: self.w.canvas.select == l.way, refused: None, foldout: false };
                    if tool_button(ui, &mut self.icons, b).clicked() {
                        pick = Some(l.way);
                    }
                }
            });
        });
        if let Some(way) = pick {
            self.w.canvas.select = way;
            self.w.canvas.select_open = false;
        }
    }
}
