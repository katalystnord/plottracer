//! What the series panel and the data table do to the document: the handlers beside `<RightSidebar>` in
//! `Workspace.tsx`. Nothing here draws.

use crate::workspace::{Confirm, Workspace};
use plottracer_core::model::math_functions::js;
use plottracer_engine::contour_level::ContourLevelSource;
use plottracer_engine::tool_mode::{find_lines_kind, ToolMode};

/// Which name a cell holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameOf {
    Category(usize),
    Tuple(usize),
    Point(usize),
    Spoke(usize),
    /// A column of a mosaic, or a row of one lying down.
    MosaicStrip(usize),
    /// A place on an axis of names: X is 0, Y is 1.
    Axis { axis: usize, index: usize },
}

/// Which number a cell holds: a point's coordinate, or a stacked segment's height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueOf {
    Point { pixel: usize, dim: usize },
    StackedHeight { series: usize, tuple: usize },
    /// What a slice of a pie is worth.
    Slice { tuple: usize },
    /// Where an end of an error bar stands: the active series' error column.
    Error { tuple: usize, column: usize },
    /// A bubble's size, or with no size key its diameter.
    Bubble { pixel: usize },
    /// What a bubble's color is worth by the color key.
    BubbleColor { pixel: usize },
}

/// A spider click that landed nearer another axis than the one it was recorded on. Only while the tool and the
/// series are those of that click: it is about the click just made, and is no part of the record.
#[derive(Debug, Clone, PartialEq)]
pub struct OffAxis {
    mode: ToolMode,
    series: usize,
    text: String,
}

impl Workspace {
    /// Asked before the point is added: the click is then moved onto its axis, and how far off it was is gone.
    pub fn note_off_axis(&mut self, x: f64, y: f64) {
        self.off_axis = self.session.preview_spider_capture(x, y).map(|p| OffAxis {
            mode: self.mode,
            series: self.session.get_active_dataset_index(),
            text: format!(
                "That click was {} px off the {on} axis and nearer {near} - it was recorded on {on}, the axis the cursor was filling. Undo if you meant {near}.",
                (p.off_ray_px + 0.5).floor(),
                on = p.captured_on_label,
                near = p.nearest_label
            ),
        });
    }

    pub fn off_axis_text(&self) -> Option<&str> {
        self.off_axis.as_ref().filter(|o| o.mode == self.mode && o.series == self.session.get_active_dataset_index()).map(|o| o.text.as_str())
    }

    // ---------------------------------------------------------------- series

    /// Make another series the one worked on. Looking at another series is no edit, so no undo step.
    pub fn select_series(&mut self, index: usize) {
        self.session.set_active_dataset(index as i64);
        self.clear_selection();
    }

    /// Delete a series, asking first when it holds points.
    pub fn request_delete_series(&mut self, index: usize) {
        match self.session.get_dataset_infos().into_iter().find(|i| i.index == index) {
            Some(i) if i.point_count > 0 => self.confirm = Some(Confirm::DeleteSeries { index, name: i.name, points: i.point_count }),
            Some(_) => self.delete_series(index),
            None => {}
        }
    }

    pub fn delete_series(&mut self, index: usize) {
        // another series' own points keep their numbers, so its selection stands
        if index == self.session.get_active_dataset_index() {
            self.clear_selection();
        }
        self.session.remove_dataset(index as i64);
        self.commit();
    }

    /// Give a series the typed name, or say why it keeps the one it has.
    pub fn commit_series_name(&mut self, index: usize, typed: &str) -> Option<String> {
        let current = self.session.all_series().get(index)?.name.clone();
        if js::trim(typed) == current {
            return None;
        }
        if let Some(e) = self.session.dataset_name_error(index, typed) {
            return Some(format!("{e} Kept the previous name."));
        }
        self.session.rename_dataset(index, typed);
        self.commit();
        None
    }

    /// A contour line's level as typed; the refusal, when it is not one.
    pub fn commit_level(&mut self, index: usize, text: &str) -> Option<String> {
        let before = self.session.get_contour_level(index as i64);
        let refusal = self.session.set_contour_level_from_text(index as i64, text);
        if refusal.is_none() && self.session.get_contour_level(index as i64) != before {
            self.commit();
        }
        refusal
    }

    /// Take what the line's own label reads as its level.
    pub fn use_label_level(&mut self, index: usize) {
        let Some(v) = self.session.get_label_read(index as i64).and_then(|r| r.value) else { return };
        self.session.set_contour_level(index as i64, Some(v), ContourLevelSource::Label);
        self.commit();
    }

    /// Join the active line with another; the refusal, when they cannot be one line.
    pub fn join_with(&mut self, other: usize) -> Option<String> {
        let active = self.session.get_active_dataset_index() as i64;
        let refusal = self.session.join_lines(active, other as i64);
        if refusal.is_none() {
            self.clear_selection();
            self.commit();
        }
        refusal
    }

    /// The other lines the active one can be joined with, or its points moved to.
    pub fn other_lines(&self) -> Vec<(usize, String)> {
        let active = self.session.get_active_dataset_index();
        if find_lines_kind(&self.config_id).is_none() || self.session.get_line_points(active as i64).is_none() {
            return Vec::new();
        }
        self.session
            .get_dataset_infos()
            .into_iter()
            .filter(|i| i.index != active && self.session.get_line_points(i.index as i64).is_some())
            .map(|i| (i.index, i.name))
            .collect()
    }

    /// How many points are picked, on this line or on several.
    pub fn selected_count(&self) -> usize {
        self.selected.len().max(self.canvas.lines.len())
    }

    pub fn move_selected_to(&mut self, to: usize) {
        let from = self.session.get_active_dataset_index() as i64;
        let points: Vec<i64> = self.selected.iter().map(|&i| i as i64).collect();
        // everything ringed on the screen, each line's share of it
        let lines = self.canvas.lines.clone();
        let moved = if lines.is_empty() { Ok(self.session.move_points_to_line(from, &points, to as i64)) } else { self.session.move_selection_to_line(&lines, to as i64) };
        if moved.is_ok_and(|n| n > 0) {
            self.clear_selection();
            self.commit();
        }
    }

    /// Put the active series' points in the order of one continuous path.
    pub fn sort_nearest(&mut self) {
        self.session.sort_by_nearest_neighbour();
        self.clear_selection();
        self.commit();
    }

    // ---------------------------------------------------------------- selecting in the table

    /// One point of a series, as a click on its value picks it. In Select the pick is the selection itself.
    pub fn pick_point(&mut self, series: usize, pixel: usize) {
        self.pick_points(series, vec![pixel]);
    }

    fn pick_points(&mut self, series: usize, pixels: Vec<usize>) {
        // switch first: the selection belongs to one series, and switching clears it
        if series != self.session.get_active_dataset_index() {
            self.select_series(series);
        }
        if self.mode == ToolMode::Select {
            self.selected = pixels;
            self.canvas.lines.clear();
            self.active_point = None;
        } else {
            self.active_point = pixels.first().copied();
            self.canvas.picked = self.active_point;
        }
    }

    /// Pick every point of a series, in Select; when that is what is picked already, pick nothing. `add` puts a
    /// line beside the lines picked already, or takes it out again.
    pub fn select_whole_series(&mut self, series: usize, add: bool) {
        let n = self.session.all_series().get(series).map_or(0, |d| d.get_count());
        let index = series as i64;
        let whole = || (0..n as i64).map(move |p| (index, p));
        let is_line = find_lines_kind(&self.config_id).is_some() && self.session.get_line_points(index).is_some() && !self.session.is_guide_point_line(index);
        let selecting = self.mode == ToolMode::Select;
        if add && is_line && selecting && !self.canvas.lines.is_empty() {
            let before = self.canvas.lines.len();
            self.canvas.lines.retain(|l| l.0 != index);
            let added = self.canvas.lines.len() == before;
            if added {
                self.canvas.lines.extend(whole());
            }
            // the active line's own share is kept apart: left behind, it stayed ringed
            if self.session.get_active_dataset_index() == series {
                self.selected = if added { (0..n).collect() } else { Vec::new() };
            }
            return;
        }
        if selecting && self.session.get_active_dataset_index() == series && n > 0 && self.selected.len() == n {
            self.pick_nothing();
            return;
        }
        if self.session.get_active_dataset_index() != series {
            self.select_series(series);
        }
        self.set_mode(ToolMode::Select);
        // a line picked whole goes as a line: deleting it leaves no empty series behind
        self.canvas.lines = if is_line { whole().collect() } else { Vec::new() };
        self.selected = (0..n).collect();
        self.active_point = None;
    }

    pub fn pick_nothing(&mut self) {
        self.selected.clear();
        self.canvas.lines.clear();
        self.active_point = None;
    }

    /// Whole bars, boxes, slices or bins: every point each one holds.
    pub fn pick_tuples(&mut self, series: usize, tuples: &[usize]) {
        let pixels = tuples.iter().flat_map(|&t| self.session.pixels_of_tuple(t as i64, Some(series as i64))).filter_map(|p| usize::try_from(p).ok()).collect();
        self.pick_points(series, pixels);
    }

    /// Which tuple of the active series the selection stands on.
    pub fn active_tuple(&self) -> Option<usize> {
        let pixel = if self.mode == ToolMode::Select { self.selected.first().copied() } else { self.active_point };
        let t = self.session.tuple_index_of_pixel(Some(pixel? as i64), None)?;
        usize::try_from(t).ok()
    }

    /// Aim the next click at one empty slot.
    pub fn aim_slot(&mut self, series: usize, tuple: Option<usize>, slot: usize) {
        if series != self.session.get_active_dataset_index() {
            self.select_series(series);
        }
        self.session.set_slot_cursor(tuple.map(|t| t as i64), slot as i64);
        self.active_point = None;
    }

    pub fn remove_tuple_of(&mut self, series: usize, tuple: usize) {
        self.session.set_active_dataset(series as i64);
        self.session.drop_tuple(tuple as i64);
        self.clear_selection();
        self.commit();
    }

    // ---------------------------------------------------------------- typing in the table

    /// A typed number moves the datum. What is not a number leaves the reading as it was.
    pub fn commit_value(&mut self, at: ValueOf, text: &str) {
        let v = plottracer_core::model::angle_text::parse_degrees(text).unwrap_or_else(|| js::string_to_number(text));
        if js::trim(text).is_empty() || !v.is_finite() {
            return;
        }
        let moved = match at {
            ValueOf::Point { pixel, dim } => self.session.set_data_point_value(pixel as i64, dim as i64, v),
            ValueOf::Bubble { pixel } if self.session.size_scale().is_some() => self.session.set_bubble_size(pixel as i64, v),
            ValueOf::Bubble { pixel } => self.session.set_bubble_diameter(pixel as i64, v),
            ValueOf::BubbleColor { pixel } => self.session.set_bubble_value(pixel as i64, v),
            ValueOf::Error { tuple, column } => {
                let refused = self.session.set_error_value(tuple, column, v);
                let moved = refused.is_none();
                if !moved {
                    self.notice = refused;
                }
                moved
            }
            ValueOf::Slice { tuple } => self.session.set_slice_value(tuple as i64, v),
            ValueOf::StackedHeight { series, tuple } => self.session.set_stacked_height(series, tuple as i64, v),
        };
        if moved {
            self.commit();
        }
    }

    /// A name as it is being typed: written through at each key, one undo step when the editor closes.
    pub fn write_name(&mut self, of: NameOf, name: &str) {
        match of {
            NameOf::Category(i) => {
                self.session.rename_category(i as f64, name);
            }
            NameOf::Tuple(i) => {
                self.session.set_tuple_label(i as i64, name);
            }
            NameOf::Point(i) => self.session.set_point_label(i as i64, name),
            NameOf::Axis { axis, index } => {
                self.session.set_axis_name(axis, index, name);
            }
            NameOf::MosaicStrip(i) => self.session.name_mosaic_strip(i, name),
            NameOf::Spoke(i) => {
                self.session.set_spoke_name(i, name);
            }
        }
    }

    // ---------------------------------------------------------------- the controls on the figure

    /// Arm a pulled-out slice, or give it up with the edges it already has.
    pub fn toggle_exploded_slice(&mut self) {
        use plottracer_engine::calibration_session::ExplodedStage;
        if self.session.get_exploded_stage() == ExplodedStage::Off {
            self.session.set_next_sector_exploded(true);
        } else {
            self.session.cancel_exploded_sector();
            self.commit();
        }
    }

    /// Give the step in hand a pixel that is already placed, offering that pixel's value too.
    pub fn reuse_pixel(&mut self, from: &str) {
        if !self.session.reuse_step_pixel(from, false) {
            return;
        }
        let n = self.session.get_current_step().map_or(0, |s| s.value_fields.len());
        let source = self.session.get_placed_points().get(from).map(|p| p.values.clone()).unwrap_or_default();
        self.value_inputs = (0..n).map(|i| source.get(i).cloned().unwrap_or_default()).collect();
        self.commit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::tests::calibrated;
    use plottracer_engine::contour_label::LabelRead;

    /// A contour figure with this many lines of three points.
    fn lines(n: usize) -> Workspace {
        let mut w = calibrated();
        w.change_type("contour");
        w.set_mode(ToolMode::PlacePoint);
        for s in 0..n {
            if s > 0 {
                w.session.add_dataset(None);
            }
            for i in 0..3 {
                w.canvas_click(100.0 + 50.0 * i as f64, 100.0 + 40.0 * s as f64);
            }
        }
        w
    }

    #[test]
    fn shift_adds_a_whole_line_to_the_picked_ones_and_takes_it_out_again() {
        let mut w = lines(3);
        w.select_whole_series(0, false);
        assert_eq!((w.mode, w.selected_count()), (ToolMode::Select, 3));
        w.select_whole_series(2, true);
        assert_eq!(w.selected_count(), 6);
        w.select_whole_series(2, true);
        assert_eq!(w.selected_count(), 3);
        w.select_whole_series(0, false);
        assert_eq!(w.selected_count(), 0, "pressed again, it picks nothing");
    }

    #[test]
    fn points_picked_on_two_lines_move_together_to_a_third() {
        let mut w = lines(3);
        w.select_whole_series(0, false);
        w.select_whole_series(1, true);
        w.move_selected_to(2);
        let counts: Vec<usize> = w.session.get_dataset_infos().iter().map(|i| i.point_count).collect();
        assert_eq!(counts.iter().sum::<usize>(), 9);
        assert_eq!(counts.last(), Some(&9));
        w.undo();
        assert_eq!(w.session.get_dataset_infos().iter().map(|i| i.point_count).collect::<Vec<_>>(), [3, 3, 3]);
    }

    #[test]
    fn a_label_s_reading_becomes_the_level_only_when_it_is_taken() {
        let mut w = lines(1);
        w.session.set_label_read(0, Some(&LabelRead { text: "12.5".into(), value: Some(12.5), refused: None, at: [0.0, 0.0] }));
        assert!(w.session.get_contour_level(0).is_none());
        w.use_label_level(0);
        let l = w.session.get_contour_level(0).unwrap();
        assert_eq!((l.value, l.source), (12.5, ContourLevelSource::Label));
        assert!(w.commit_level(0, "twelve").is_some());
        assert_eq!(w.session.get_contour_level(0).unwrap().value, 12.5);
        assert_eq!(w.commit_level(0, ""), None);
        assert!(w.session.get_contour_level(0).is_none());
    }

    #[test]
    fn a_point_picked_in_the_table_is_picked_on_the_figure_too() {
        let mut w = lines(2);
        w.set_mode(ToolMode::PlacePoint);
        w.pick_point(0, 2);
        assert_eq!((w.active_point, w.canvas.picked), (Some(2), Some(2)));
        w.pick_point(1, 0);
        assert_eq!((w.session.get_active_dataset_index(), w.canvas.picked), (1, Some(0)));
    }

    #[test]
    fn deleting_another_series_leaves_the_selection() {
        let mut w = lines(2);
        w.select_series(0);
        w.set_mode(ToolMode::PlacePoint);
        w.pick_point(0, 1);
        w.request_delete_series(1);
        assert_eq!(w.session.get_dataset_infos().len(), 2, "it holds points, so it asks");
        w.answer(true);
        assert_eq!((w.session.get_dataset_infos().len(), w.active_point), (1, Some(1)));
        w.undo();
        assert_eq!(w.session.get_dataset_infos().len(), 2);
    }
}
