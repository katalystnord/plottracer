//! The heatmap's grid, names and cells, and every edit of them (`Workspace.tsx`'s heatmap handlers). The record is
//! the session's heatmap layer; the cells are read from the picture whenever the grid or the picture changes, and
//! never stored. Nothing here draws.

use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::algorithms::axis_ticks::Point2D;
use plottracer_core::algorithms::color_bands::KeyEdge;
use plottracer_core::algorithms::color_scale::ColorScale;
use plottracer_core::algorithms::heatmap_read::PixelProjector;
use plottracer_core::model::heatmap_grid::{cell_index_at, cells_of};
use plottracer_core::model::heatmap_labels::{format_label_list, label_coverage, parse_label_list};
use plottracer_core::model::plot_data_format::{HeatmapGridRecord, HeatmapLabelsRecord, HeatmapLayer};
use plottracer_engine::axes_type_configs::option_bool;
use plottracer_engine::calibration_session::{AxesProjector, CalibrationSession};
use plottracer_engine::category_tick_overlay::{category_aid_glyphs, category_tick_markers, AidGlyph};
use plottracer_engine::canvas_overlays::CanvasMarker;
use plottracer_engine::heatmap_run as run;
use plottracer_engine::heatmap_run::{AxisKind, DataProjector, HeatmapAxisKinds, HeatmapCellReadings, HeatmapGridParams, HeatmapLabels, HeatmapRow, HeatmapState, SourceImage};
use plottracer_engine::tool_mode::ToolMode;
use std::collections::HashMap;

/// A cell's value open for editing. `seed` is what it opened with: leaving it unchanged records nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct EditingCell {
    pub col: usize,
    pub row: usize,
    pub place: Place,
    pub text: String,
    pub seed: String,
}

/// Where a cell or a name is being edited: the same one stands in several places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Matrix,
    /// The line of the table for this cell.
    Line(usize, usize),
    /// The line under the table, for the picked cell.
    Picked,
}

impl Place {
    /// What tells it apart in a control's name.
    pub fn said(self) -> String {
        match self {
            Place::Matrix => String::new(),
            Place::Line(c, r) => format!(", line C{} R{}", c + 1, r + 1),
            Place::Picked => ", picked cell".into(),
        }
    }
}

/// A column's or row's name open for editing.
#[derive(Debug, Clone, PartialEq)]
pub struct EditingName {
    pub columns: bool,
    pub index: usize,
    pub place: Place,
    pub text: String,
}

/// The heatmap as the window holds it.
#[derive(Default)]
pub struct Heatmap {
    pub params: Option<HeatmapGridParams>,
    /// The names in READING order (left to right, top to bottom), as typed.
    pub(crate) labels: HeatmapLabels,
    pub(crate) readings: HeatmapCellReadings,
    pub cells: Vec<HeatmapRow>,
    pub summary: String,
    /// Where the grid came from, beside the grid.
    pub note: Option<(String, run::GridNoteKind)>,
    pub error: Option<String>,
    pub value_error: Option<String>,
    /// The boundary whose handle was clicked.
    pub boundary: Option<String>,
    /// The picked cells, as `cell_key`s.
    pub picked: Vec<String>,
    pub editing: Option<EditingCell>,
    pub editing_name: Option<EditingName>,
    /// The value of a band's edge open for editing: which, and the text.
    pub editing_edge: Option<(usize, String)>,
    pub edge_error: Option<String>,
    /// The Cells panel shows a table, not the matrix.
    pub as_table: bool,
    /// How the matrix and the table were last laid out, and how many times one was.
    pub(crate) matrix_plan: crate::heatmap_panel::Planned<crate::heatmap_panel::MatrixPlan>,
    pub(crate) table_plan: crate::heatmap_panel::Planned<[f32; 6]>,
    pub plans_made: u64,
    /// While the key's marker is dragged: the picked cell shown in the ink under it.
    pub drag_tint: Option<(usize, usize, [u8; 3])>,
}

/// The key's marker for the one picked cell: the strip it rides, in image pixels, and where on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyCursor {
    pub from: Point2D,
    pub to: Point2D,
    pub thickness: f64,
    pub t: f64,
}

/// The axes both ways, for detection, reading and drawing.
struct Projector<'a>(AxesProjector<'a>);

impl PixelProjector for Projector<'_> {
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D {
        DataProjector::data_to_pixel(&self.0, x, y).unwrap_or(Point2D { x: f64::NAN, y: f64::NAN })
    }
    fn pixel_to_data(&self, x: f64, y: f64) -> Option<Vec<f64>> {
        Some(DataProjector::pixel_to_data(&self.0, x, y))
    }
}

fn projector(s: &CalibrationSession) -> Option<Projector<'_>> {
    s.data_projector().map(Projector)
}

fn placed(s: &CalibrationSession) -> run::Placed {
    s.get_placed_points().0.iter().cloned().collect()
}

fn options(s: &CalibrationSession) -> HashMap<String, String> {
    s.get_options().iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn source(img: &Raster) -> SourceImage<'_> {
    SourceImage { data: &img.rgba, width: img.width, height: img.height }
}

fn whole(v: f64) -> Option<f64> {
    (v.is_finite() && v.fract() == 0.0).then_some(v)
}

/// The column and row a `cell_key` names.
pub fn cell_of(key: &str) -> Option<(usize, usize)> {
    let (c, r) = key.split_once(',')?;
    Some((c.parse().ok()?, r.parse().ok()?))
}

impl Workspace {
    pub fn is_heatmap(&self) -> bool {
        self.config_id == "heatmap"
    }

    // ---------------------------------------------------------------- what is shown

    /// The grid in data coordinates, worked out from the axes each time: it moves with them.
    pub fn shown_grid(&self) -> Option<HeatmapState> {
        if !self.is_heatmap() {
            return None;
        }
        let params = self.heatmap.params.as_ref()?;
        let p = self.session.data_projector()?;
        run::resolve_heatmap_grid(params, &run::heatmap_axis_spans(&placed(&self.session), Some(&p))?)
    }

    pub fn heatmap_kinds(&self) -> HeatmapAxisKinds {
        let value = HeatmapAxisKinds { x: AxisKind::Value, y: AxisKind::Value };
        let Some(meta) = self.session.heatmap_meta() else { return value };
        self.session.heatmap_frame_carrier(&meta).map_or(value, |c| run::heatmap_axis_kinds(&c))
    }

    /// The columns and rows the calibration declares; NaN where it does not.
    pub fn heatmap_counts(&self) -> (f64, f64) {
        let none = (f64::NAN, f64::NAN);
        let Some(meta) = self.session.heatmap_meta() else { return none };
        self.session.heatmap_frame_carrier(&meta).map_or(none, |c| run::heatmap_band_counts(&c))
    }

    fn heatmap_bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let meta = self.session.heatmap_meta()?;
        run::heatmap_bounds(&self.session.heatmap_frame_carrier(&meta)?)
    }

    /// Which axes have moved since the grid was made.
    pub fn heatmap_axis_moved(&self) -> Option<run::AxisMovedKind> {
        let params = self.heatmap.params.as_ref().filter(|_| self.is_heatmap())?;
        run::heatmap_axis_moved_kind(params.axis_at.as_ref(), &placed(&self.session), Some(&options(&self.session)))
    }

    /// Do the cells' numbers run against the way the figure is read, (across, up)?
    pub fn matrix_order_reversed(&self) -> (bool, bool) {
        match (self.shown_grid(), projector(&self.session)) {
            (Some(g), Some(p)) => run::label_order_reversed(&g, &p),
            _ => (false, true),
        }
    }

    pub fn name_coverage(&self, grid: &HeatmapState) -> (String, String) {
        let n = |d: &[f64]| d.len().saturating_sub(1) as f64;
        (label_coverage(&self.heatmap.labels.x, n(&grid.x_dividers)), label_coverage(&self.heatmap.labels.y, n(&grid.y_dividers)))
    }

    /// The picked cell, when exactly one is.
    pub fn picked_cell(&self) -> Option<(usize, usize)> {
        match self.heatmap.picked.as_slice() {
            [k] => cell_of(k),
            _ => None,
        }
    }

    pub fn cell(&self, col: usize, row: usize) -> Option<&HeatmapRow> {
        self.heatmap.cells.iter().find(|c| (c.col, c.row) == (col, row))
    }

    /// The grid's lines, in image pixels.
    pub fn grid_lines(&self) -> Vec<[Point2D; 2]> {
        let (Some(g), Some(p)) = (self.shown_grid(), projector(&self.session)) else { return Vec::new() };
        let (xs, ys) = (&g.x_dividers, &g.y_dividers);
        if xs.len() < 2 || ys.len() < 2 {
            return Vec::new();
        }
        let (x0, x1, y0, y1) = (xs[0], xs[xs.len() - 1], ys[0], ys[ys.len() - 1]);
        let down = xs.iter().map(|&x| [p.data_to_pixel(x, y0), p.data_to_pixel(x, y1)]);
        down.chain(ys.iter().map(|&y| [p.data_to_pixel(x0, y), p.data_to_pixel(x1, y)])).collect()
    }

    /// The picked cell's four corners, in image pixels.
    pub fn picked_outline(&self) -> Option<[Point2D; 4]> {
        let (g, p) = (self.shown_grid()?, projector(&self.session)?);
        let at = self.picked_cell()?;
        let c = cells_of(&g.x_dividers, &g.y_dividers)?.into_iter().find(|c| (c.col, c.row) == at)?;
        Some([p.data_to_pixel(c.x_min, c.y_min), p.data_to_pixel(c.x_max, c.y_min), p.data_to_pixel(c.x_max, c.y_max), p.data_to_pixel(c.x_min, c.y_max)])
    }

    /// The boundaries' handles as the category axis draws its ticks: the marks, and the grips that move them.
    pub fn grid_handles(&self) -> (Vec<AidGlyph>, Vec<CanvasMarker>) {
        let (Some(g), Some(p)) = (self.shown_grid(), projector(&self.session)) else { return (Vec::new(), Vec::new()) };
        let (x, y) = run::heatmap_axis_overlays(&g, &p);
        let picked = self.heatmap.boundary.as_deref();
        let mut glyphs = Vec::new();
        let mut markers = Vec::new();
        for axis in [&x, &y] {
            glyphs.extend(axis.with_input(category_aid_glyphs));
            markers.extend(axis.with_input(category_tick_markers));
        }
        for g in glyphs.iter_mut().filter(|g| g.marker_id.is_some() && g.marker_id.as_deref() == picked) {
            g.selected = Some(true);
            g.grip_radius = Some(7.0);
        }
        (glyphs, markers)
    }

    /// Where the names of the columns (or rows) stand on the figure: the boundaries that split them, along the edge
    /// of the grid the labels are printed beside, and whether they run across.
    pub fn band_frame(&self, columns: bool) -> Option<(Vec<(f64, f64)>, bool)> {
        let (g, p) = (self.shown_grid()?, projector(&self.session)?);
        let (xs, ys) = (&g.x_dividers, &g.y_dividers);
        if xs.len() < 2 || ys.len() < 2 {
            return None;
        }
        let points: Vec<Point2D> = if columns {
            let below = |a: f64, b: f64| if p.data_to_pixel(xs[0], b).y > p.data_to_pixel(xs[0], a).y { b } else { a };
            let bottom = ys.iter().copied().reduce(below)?;
            xs.iter().map(|&x| p.data_to_pixel(x, bottom)).collect()
        } else {
            let before = |a: f64, b: f64| if p.data_to_pixel(b, ys[0]).x < p.data_to_pixel(a, ys[0]).x { b } else { a };
            let left = xs.iter().copied().reduce(before)?;
            ys.iter().map(|&y| p.data_to_pixel(left, y)).collect()
        };
        points.iter().all(|q| q.x.is_finite() && q.y.is_finite()).then(|| (points.iter().map(|q| (q.x, q.y)).collect(), columns))
    }

    pub fn key_cursor(&self) -> Option<KeyCursor> {
        let (col, row) = self.picked_cell().filter(|_| self.is_heatmap())?;
        let t = self.cell(col, row)?.key_position?;
        let at = |k| self.session.get_placed_points().get(k).map(|p| (p.px, p.py));
        let (from, to, thickness) = run::key_cursor_strip(at("k1")?, at("k2")?)?;
        Some(KeyCursor { from, to, thickness, t })
    }

    /// What the color key reads at its two ends.
    pub fn key_span(&self) -> Option<run::KeySpan> {
        let p = self.session.get_placed_points();
        let (k1, k2, a, b) = (p.get("k1")?, p.get("k2")?, p.get("kv1")?, p.get("kv2")?);
        if !self.is_heatmap() {
            return None;
        }
        run::key_span_from_clicks(k1, k2, a, b, option_bool(self.session.get_options(), "isLogValue"))
    }

    /// Is the walk asking for the color key's first corner? Then a drag across the key gives both.
    pub fn dragging_key_corners(&self) -> bool {
        self.is_heatmap() && self.mode == ToolMode::Calibrate && self.figure_captured && self.session.get_current_step().is_some_and(|s| s.key == "k1")
    }

    // ---------------------------------------------------------------- the record

    fn patch_layer(&mut self, patch: impl FnOnce(&mut HeatmapLayer)) {
        let mut layer = self.session.get_heatmap_layer().cloned().unwrap_or_default();
        patch(&mut layer);
        self.session.set_heatmap_layer((layer != HeatmapLayer::default()).then_some(layer));
    }

    fn store_grid(&mut self, grid: &HeatmapState) {
        let points = placed(&self.session);
        let params = self.session.data_projector().and_then(|p| run::heatmap_grid_to_params(grid, &run::heatmap_axis_spans(&points, Some(&p))?));
        let stamp = run::heatmap_axis_stamp(&points, Some(&options(&self.session)));
        self.store_params(params.map(|p| HeatmapGridParams { axis_at: stamp, ..p }));
    }

    /// The grid belongs to the axes where they are now.
    pub(crate) fn stamp_grid(&mut self) {
        let Some(p) = self.heatmap.params.take() else { return };
        let stamp = run::heatmap_axis_stamp(&placed(&self.session), Some(&options(&self.session)));
        self.store_params(Some(HeatmapGridParams { axis_at: stamp, ..p }));
    }

    fn store_params(&mut self, params: Option<HeatmapGridParams>) {
        self.heatmap.params = params;
        let record = self.heatmap.params.as_ref().map(|p| HeatmapGridRecord { x: p.x.clone(), y: p.y.clone(), axis_at: p.axis_at.clone() });
        self.patch_layer(|l| l.grid = record);
    }

    fn store_readings(&mut self, readings: HeatmapCellReadings) {
        self.patch_layer(|l| l.readings = Some(readings.clone()));
        self.heatmap.readings = readings;
    }

    fn color_scale(&self, img: &Raster) -> Result<ColorScale, String> {
        run::build_color_key(&placed(&self.session), &source(img), option_bool(self.session.get_options(), "isLogValue"), &self.typed_key_edges())
    }

    /// The values typed for the edges of the key's bands.
    pub fn typed_key_edges(&self) -> run::KeyEdges {
        self.session.get_heatmap_layer().and_then(|l| l.key_edges.clone()).unwrap_or_default()
    }

    /// The edges of the bands of a key drawn in bands; none for a ramp.
    pub fn key_edges(&self) -> &[KeyEdge] {
        self.color_key().filter(|_| self.is_heatmap()).and_then(|k| k.edges.as_deref()).unwrap_or(&[])
    }

    /// An edge's value as it is shown: as it was typed, or as finely as the key can be read.
    pub fn edge_text(&self, value: f64) -> String {
        let typed = self.key_edges().iter().any(|e| e.typed && e.value == value);
        let step = self.key_span().map(|s| s.half_step).filter(|_| !typed);
        crate::format::edit_seed(step.map_or(value, |h| plottracer_core::model::export_precision::round_to_resolution(value, h)))
    }

    /// Take the value typed for an edge of the key's bands, and read the cells through it.
    pub fn commit_key_edge(&mut self) {
        let Some((index, text)) = self.heatmap.editing_edge.take() else { return };
        self.heatmap.edge_error = None;
        let Some(key) = self.color_key().filter(|k| k.edges.is_some()) else { return };
        let was = self.typed_key_edges();
        match run::type_key_edge(key, &was, index, &text) {
            Ok(typed) if typed == was => {}
            Ok(typed) => {
                self.patch_layer(|l| l.key_edges = (!typed.is_empty()).then_some(typed));
                self.refresh_color_key();
                self.reread_cells_shown();
                self.commit();
            }
            Err(why) => self.heatmap.edge_error = Some(why),
        }
    }

    pub(crate) fn set_key_edges(&mut self, edges: run::KeyEdges) {
        self.patch_layer(|l| l.key_edges = (!edges.is_empty()).then_some(edges));
    }

    fn reread_cells_shown(&mut self) {
        if !self.heatmap.cells.is_empty() {
            self.reread_cells();
        }
    }

    /// Read every cell of this grid through this key.
    fn read_cells_with(&self, img: &Raster, scale: &ColorScale, grid: &HeatmapState, readings: &HeatmapCellReadings) -> Option<run::ReadHeatmapCellsResult> {
        let p = projector(&self.session)?;
        let labels = run::labels_for_cells(&self.heatmap.labels, grid, &p)?;
        Some(run::read_heatmap_cells(&source(img), &p, grid, scale, &labels, self.heatmap_kinds(), readings))
    }

    fn read_cells_of(&self, grid: &HeatmapState, readings: &HeatmapCellReadings) -> Option<run::ReadHeatmapCellsResult> {
        let img = self.reading_image()?;
        let scale = self.color_scale(&img).ok()?;
        self.read_cells_with(&img, &scale, grid, readings)
    }

    /// Read the cells again where there is a grid to read them on: the picture changed.
    pub fn reread_cells(&mut self) {
        let Some(grid) = self.shown_grid() else { return };
        let (cells, summary) = self.read_cells_of(&grid, &self.heatmap.readings).map_or((Vec::new(), String::new()), |r| (r.rows, r.summary));
        self.heatmap.cells = cells;
        self.heatmap.summary = summary;
    }

    /// Take the grid, the names and the user's readings from the session's own record: after an undo, or when
    /// another figure comes in.
    pub fn restore_heatmap(&mut self) {
        let layer = self.session.get_heatmap_layer().cloned().unwrap_or_default();
        let was = std::mem::take(&mut self.heatmap);
        self.heatmap.picked = was.picked;
        self.heatmap.as_table = was.as_table;
        self.heatmap.boundary = was.boundary;
        self.heatmap.params = layer.grid.map(|g| HeatmapGridParams { x: g.x, y: g.y, axis_at: g.axis_at });
        self.heatmap.readings = layer.readings.unwrap_or_default();
        // a value axis has no names, whatever was stored for it
        let kinds = self.heatmap_kinds();
        let stored = layer.labels.unwrap_or(HeatmapLabelsRecord { x: Vec::new(), y: Vec::new() });
        let named = |kind, names| if kind == AxisKind::Category { names } else { Vec::new() };
        let stored = HeatmapLabels { x: named(kinds.x, stored.x), y: named(kinds.y, stored.y) };
        let shown = match (self.shown_grid(), projector(&self.session)) {
            (Some(g), Some(p)) => run::labels_for_cells(&stored, &g, &p).unwrap_or(stored),
            _ => stored,
        };
        self.heatmap.labels = as_typed(shown);
        self.reread_cells();
        let grid = self.shown_grid();
        let there = |k: &String| cell_of(k).zip(grid.as_ref()).is_some_and(|((c, r), g)| c + 1 < g.x_dividers.len() && r + 1 < g.y_dividers.len());
        self.heatmap.picked.retain(there);
        if !self.heatmap.boundary.as_ref().zip(grid.as_ref()).is_some_and(|(b, g)| run::describe_divider(g, b).is_some()) {
            self.heatmap.boundary = None;
        }
    }

    // ---------------------------------------------------------------- the grid

    /// Every change of the grid goes through here: a reading the user made stays with its patch of the figure, or is
    /// dropped and said so where the patch itself is gone.
    fn put_grid(&mut self, next: HeatmapState) {
        let before = self.shown_grid();
        // a cell and a boundary are known by number: with another number of them, "C2" is another patch of the figure
        if before.as_ref().is_some_and(|b| (b.x_dividers.len(), b.y_dividers.len()) != (next.x_dividers.len(), next.y_dividers.len())) {
            self.heatmap.picked.clear();
            self.heatmap.boundary = None;
        }
        let (readings, dropped) = match before {
            Some(before) => run::reindex_cell_readings(&self.heatmap.readings, &before, &next),
            None => (self.heatmap.readings.clone(), 0),
        };
        self.store_grid(&next);
        if readings != self.heatmap.readings {
            self.store_readings(readings);
        }
        if !self.heatmap.cells.is_empty() {
            if let Some(r) = self.read_cells_of(&next, &self.heatmap.readings) {
                self.heatmap.cells = r.rows;
                self.heatmap.summary = if dropped == 0 {
                    r.summary
                } else {
                    let one = dropped == 1;
                    let say = |a: &'static str, b: &'static str| if one { a } else { b };
                    format!(
                        "{} {dropped} cell {} read {} taken from {} this change splits or merges, so {} been dropped rather than moved to a cell nobody read.",
                        r.summary,
                        say("value you", "values you"),
                        say("was", "were"),
                        say("a cell", "cells"),
                        say("it has", "they have"),
                    )
                };
            }
        }
    }

    fn edit_grid(&mut self, next: HeatmapState) {
        if self.session.is_calibrated() {
            self.put_grid(next);
            self.commit();
        }
    }

    /// Measure the grid off the figure's own ink.
    pub fn detect_grid(&mut self) {
        if self.find_grid() {
            self.commit();
        }
    }

    /// `detect_grid` without its undo step: whether a grid was found.
    pub(crate) fn find_grid(&mut self) -> bool {
        self.heatmap.error = None;
        let (Some(img), Some(bounds)) = (self.reading_image(), self.heatmap_bounds()) else {
            self.heatmap.error = Some("Finish the calibration first - the grid is measured against it.".into());
            return false;
        };
        let counts = self.heatmap_counts();
        let start = self.shown_grid().unwrap_or_else(|| run::initial_grid_for(bounds, counts));
        let Some(p) = projector(&self.session) else { return false };
        let found = run::detect_grid(&source(&img), &p, &start, &run::DetectGridOptions { columns: whole(counts.0), rows: whole(counts.1) });
        let there = found.grid.is_some() && self.session.is_calibrated();
        if let Some(g) = found.grid.filter(|_| there) {
            self.put_grid(g);
        }
        self.heatmap.note = Some((found.message, run::GridNoteKind::Detection));
        there
    }

    pub fn overlay_even_grid(&mut self) {
        let counts = self.heatmap_counts();
        let (Some(bounds), Some(columns), Some(rows)) = (self.heatmap_bounds(), whole(counts.0), whole(counts.1)) else {
            self.heatmap.error = Some("Finish the calibration first - an even grid is spaced across it.".into());
            return;
        };
        self.heatmap.error = None;
        self.edit_grid(run::initial_grid_for(bounds, counts));
        self.heatmap.note = Some((
            format!("Even {columns} \u{d7} {rows} grid laid over the plot - these boundaries are CHOSEN, not measured from the figure. Drag them onto the cells, or press Detect grid to read the ones the figure draws."),
            run::GridNoteKind::Provenance,
        ));
    }

    pub fn add_boundary(&mut self, column: bool) {
        let Some(grid) = self.shown_grid() else { return };
        match run::add_divider(&grid, column) {
            None => self.heatmap.error = Some("There is no room for another boundary - the widest cell is already as thin as a boundary.".into()),
            Some((next, handle)) => {
                self.heatmap.error = None;
                self.edit_grid(next);
                self.heatmap.boundary = Some(handle);
            }
        }
    }

    pub fn remove_boundary(&mut self) {
        let (Some(grid), Some(id)) = (self.shown_grid(), self.heatmap.boundary.clone()) else { return };
        if let Some(next) = run::remove_divider_handle(&grid, &id) {
            self.heatmap.boundary = None;
            self.edit_grid(next);
        }
    }

    /// The picked boundary, and whether taking it away leaves its axis a cell.
    pub fn picked_boundary(&self) -> Option<(run::DividerInfo, bool)> {
        let grid = self.shown_grid()?;
        let info = run::describe_divider(&grid, self.heatmap.boundary.as_deref()?)?;
        let n = if info.x_axis { grid.x_dividers.len() } else { grid.y_dividers.len() };
        Some((info, n > 2))
    }

    /// A boundary's handle was dropped at this pixel; one past its neighbor goes back where it was.
    pub fn move_boundary(&mut self, id: &str, px: f64, py: f64) {
        let Some(grid) = self.shown_grid() else { return };
        let Some(at) = projector(&self.session).and_then(|p| p.pixel_to_data(px, py)) else { return };
        let (Some(&x), Some(&y)) = (at.first(), at.get(1)) else { return };
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if let Some(next) = run::drag_divider(&grid, id, (x, y)) {
            self.edit_grid(next);
        }
    }

    // ---------------------------------------------------------------- names

    /// Name some columns or rows, by CELL index.
    pub fn name_bands(&mut self, columns: bool, names: &[(usize, String)]) {
        let (Some(grid), false) = (self.shown_grid(), names.is_empty()) else { return };
        let Some(p) = projector(&self.session) else { return };
        let Some(mut by_cell) = run::labels_for_cells(&self.heatmap.labels, &grid, &p) else { return };
        let list = if columns { &mut by_cell.x } else { &mut by_cell.y };
        for (i, name) in names {
            // a name for a band the grid does not have names nothing
            if let Some(slot) = list.get_mut(*i) {
                *slot = name.clone();
            }
        }
        // turning cells into reading order and back is the same turn
        let Some(typed) = run::labels_for_cells(&by_cell, &grid, &p) else { return };
        let typed = as_typed(typed);
        let Some(stored) = run::labels_for_cells(&typed, &grid, &p) else { return };
        self.heatmap.labels = typed;
        for c in &mut self.heatmap.cells {
            c.x_label = stored.x.get(c.col).cloned().unwrap_or_default();
            c.y_label = stored.y.get(c.row).cloned().unwrap_or_default();
        }
        self.patch_layer(|l| l.labels = Some(HeatmapLabelsRecord { x: stored.x, y: stored.y }));
    }

    pub fn rename_band(&mut self, columns: bool, index: usize, name: &str) {
        self.name_bands(columns, &[(index, name.to_string())]);
        self.commit();
    }

    // ---------------------------------------------------------------- the cells

    /// Read every cell. True when there is something to show for it.
    pub(crate) fn read_cells(&mut self) -> bool {
        self.heatmap.error = None;
        let (Some(img), Some(_)) = (self.reading_image(), self.heatmap_bounds()) else {
            self.heatmap.error = Some("Finish the calibration first - the cells are read through it.".into());
            return false;
        };
        let scale = match self.color_scale(&img) {
            Ok(s) => s,
            Err(e) => {
                self.heatmap.error = Some(e);
                self.heatmap.cells.clear();
                self.heatmap.summary.clear();
                return false;
            }
        };
        let Some(grid) = self.shown_grid() else {
            self.heatmap.error = Some("No grid yet - detect the boundaries the figure draws, or overlay an even grid from the Grid fold-out, then read the cells.".into());
            return false;
        };
        let Some(r) = self.read_cells_with(&img, &scale, &grid, &self.heatmap.readings) else { return false };
        // read against the axes as they are now
        self.store_grid(&grid);
        let done = r.error.is_none() && !r.rows.is_empty();
        self.heatmap.cells = r.rows;
        self.heatmap.summary = r.summary;
        self.heatmap.error = r.error;
        if self.heatmap.note.as_ref().is_some_and(|(_, k)| run::note_retires_on_read(*k)) {
            self.heatmap.note = None;
        }
        done
    }

    /// The card's "Read cells": the record is made, so the card folds and the cells are in the sidebar.
    pub fn finish_heatmap(&mut self) {
        if self.read_cells() {
            self.calib_expanded = false;
            self.mode = ToolMode::Pan;
            self.commit();
        }
    }

    fn use_readings(&mut self, readings: HeatmapCellReadings) {
        self.store_readings(readings);
        self.read_cells();
        self.commit();
    }

    /// Pick cells: a plain press replaces, or puts down the one cell already picked; Shift adds them, or takes them
    /// away when all of them are picked.
    pub fn pick_cells(&mut self, keys: Vec<String>, add: bool) {
        let picked = &mut self.heatmap.picked;
        if !add {
            let again = keys.len() == 1 && *picked == keys;
            *picked = if again { Vec::new() } else { keys };
        } else if keys.iter().all(|k| picked.contains(k)) {
            picked.retain(|k| !keys.contains(k));
        } else {
            for k in keys {
                if !picked.contains(&k) {
                    picked.push(k);
                }
            }
        }
    }

    /// Select's click on the figure: the cell under it, or none.
    pub fn pick_cell_at(&mut self, px: f64, py: f64) {
        let Some(grid) = self.shown_grid() else { return };
        let Some(at) = projector(&self.session).and_then(|p| p.pixel_to_data(px, py)) else { return };
        let (Some(&x), Some(&y)) = (at.first(), at.get(1)) else { return };
        match cell_index_at(&grid.x_dividers, &grid.y_dividers, x, y) {
            Some((c, r)) => self.pick_cells(vec![run::cell_key(c, r)], false),
            None => self.heatmap.picked.clear(),
        }
    }

    /// Select's box: every cell whose center is in it.
    pub fn pick_cells_in(&mut self, x: f64, y: f64, width: f64, height: f64) {
        let Some(p) = projector(&self.session) else { return };
        self.heatmap.picked = run::cell_keys_in_rect(&self.heatmap.cells, (x, y, width, height), &|a, b| Some(p.data_to_pixel(a, b)));
    }

    pub fn begin_cell_edit(&mut self, col: usize, row: usize, place: Place) {
        let seed = self.cell(col, row).and_then(|c| c.value).map_or(String::new(), crate::format::edit_seed);
        self.heatmap.editing = Some(EditingCell { col, row, place, text: seed.clone(), seed });
    }

    /// Write what the user read in a cell: it takes its place on the key, so it moves with the key like the others.
    pub fn commit_cell_edit(&mut self) {
        let Some(e) = self.heatmap.editing.take() else { return };
        self.heatmap.value_error = None;
        if e.text == e.seed {
            return;
        }
        let scale = self.reading_image().and_then(|img| self.color_scale(&img).ok());
        let Some(scale) = scale else {
            self.heatmap.value_error = Some("The color key cannot be read, so there is no scale to place that value on - recalibrate the key first.".into());
            return;
        };
        match run::set_cell_reading(&self.heatmap.readings, &scale, e.col, e.row, &e.text) {
            Ok(r) => self.use_readings(r),
            Err(why) => self.heatmap.value_error = Some(why),
        }
    }

    pub fn reset_cell(&mut self, col: usize, row: usize) {
        self.heatmap.value_error = None;
        self.use_readings(run::clear_cell_reading(&self.heatmap.readings, col, row));
    }

    /// While the key's marker is dragged, the picked cell wears the ink under it.
    pub fn preview_key_cursor(&mut self, t: f64) {
        self.heatmap.drag_tint = None;
        let (Some((col, row)), Some(c), Some(img)) = (self.picked_cell(), self.key_cursor(), self.image.clone()) else { return };
        let (x, y) = ((c.from.x + (c.to.x - c.from.x) * t).round(), (c.from.y + (c.to.y - c.from.y) * t).round());
        if x < 0.0 || y < 0.0 || x >= img.width as f64 || y >= img.height as f64 {
            return;
        }
        let i = (y as usize * img.width + x as usize) * 4;
        if let Some(p) = img.rgba.get(i..i + 3) {
            self.heatmap.drag_tint = Some((col, row, [p[0], p[1], p[2]]));
        }
    }

    pub fn commit_key_cursor(&mut self, t: f64) {
        self.heatmap.drag_tint = None;
        self.heatmap.value_error = None;
        let Some((col, row)) = self.picked_cell() else { return };
        match run::set_cell_reading_at(&self.heatmap.readings, col, row, t) {
            Ok(r) => self.use_readings(r),
            Err(why) => self.heatmap.value_error = Some(why),
        }
    }
}

/// The names as a typed list gives them back, which is how the web app keeps them.
fn as_typed(l: HeatmapLabels) -> HeatmapLabels {
    let again = |v: &[String]| parse_label_list(&format_label_list(v));
    HeatmapLabels { x: again(&l.x), y: again(&l.y) }
}
