//! Rust port of `engine/csvExport.ts`: the per-chart-type SECTIONS (what the columns of an export are) and the JSON
//! documents. `table_formats` decides the syntax of the table formats; this decides their content.
//!
//! Rules that run through the whole module, each the fix for a real defect:
//! - Blank, never 0, where something was not measured: a zero is a number somebody could believe.
//! - Presence is the signal: an optional column (role, source, error, label, derived) exists only when some row
//!   has something to put in it, so a session that never used a feature exports exactly what it did before.
//! - Derived blocks (a curve fit, geometry, the heatmap matrix) are their own sections or keys, never mixed into the
//!   record (tenet 9).
//! - The table formats and the JSON use the same words, so a reader who switches format meets the same model.
//!
//! Seams: `TupleRow`, `PointRole` and `PositionFrame` are the calibration session's shapes, defined here as plain
//! data until `calibration_session` is ported (it will produce them). A heatmap cell is structural, so this module
//! stays independent of the heatmap run.

use crate::error_relation::ErrorRelation;
use crate::table_formats::{render_table, Cell, RenderOptions, TableFormat, TableSection};
use plottracer_core::algorithms::find_lines::geom::js as gjs;
use plottracer_core::algorithms::geometry::GeometryResult;
use plottracer_core::algorithms::histogram::HistogramBin;
use plottracer_core::model::export_precision::{round_to_resolution, ValueRounder, FULL_PRECISION_ROUNDER};
use plottracer_core::model::export_values::ExportValue;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_format::Json;
use std::collections::HashMap;

/// The colour key's own extent, the third axis's span. Exported because a consumer redrawing the figure needs
/// `vmin`/`vmax`, not the values' own range. The colormap is deliberately absent: we measure the ramp rather than
/// guess its name.
#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapKeyExport {
    /// The value at each end of the strip, in click order (a key may run high to low).
    pub from: f64,
    pub to: f64,
    pub log: bool,
    /// The key's own resolution (half a pixel's worth of value along the strip), when known.
    pub half_step: Option<f64>,
    /// The values at the edges of its bands, for a key drawn in bands, from the lowest, and whether each was typed.
    /// Empty for a ramp.
    pub edges: Vec<(f64, bool)>,
}

impl HeatmapKeyExport {
    /// An edge as it is written: a typed one is the number the figure prints.
    fn edge(&self, v: f64, round_value: KeyValueRounder) -> f64 {
        if self.edges.contains(&(v, true)) { v } else { round_value.round(v) }
    }
}

/// Rounds a reading taken off the colour key: the identity when the export is at full precision or the key's
/// resolution is unknown, otherwise to the key's own resolution (never the axes').
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyValueRounder {
    half_step: Option<f64>,
}

/// `KEY_AS_MEASURED`: the identity.
pub const KEY_AS_MEASURED: KeyValueRounder = KeyValueRounder { half_step: None };

impl KeyValueRounder {
    pub fn round(&self, v: f64) -> f64 {
        match self.half_step {
            None => v,
            Some(h) => round_to_resolution(v, h),
        }
    }
}

pub fn key_value_rounder(key: Option<&HeatmapKeyExport>, full: bool) -> KeyValueRounder {
    match key.and_then(|k| k.half_step) {
        Some(h) if !full => KeyValueRounder { half_step: Some(h) },
        _ => KEY_AS_MEASURED,
    }
}

/// Which instrument read a heatmap cell's value. All three are measurements that fail differently (OCR discretely,
/// the colour continuously, the eye sees what both miss), so it is a property of the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeatmapValueSource {
    Colour,
    User,
    Ocr,
}

impl HeatmapValueSource {
    pub fn as_str(self) -> &'static str {
        match self {
            HeatmapValueSource::Colour => "colour",
            HeatmapValueSource::User => "user",
            HeatmapValueSource::Ocr => "ocr",
        }
    }
}

/// One heatmap cell as the export sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapExportCell {
    /// Which cell this is, 0-based; written `C1`/`R1`. Identity is exported unconditionally: without it a value x
    /// value heatmap's file could not say which cell was which.
    pub col: f64,
    pub row: f64,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub x_centre: f64,
    pub y_centre: f64,
    /// None for a cell that could not be read: written empty, never 0.
    pub value: Option<f64>,
    /// The two values its color lies between, on a key drawn in bands: written in the place of `value`.
    pub range: Option<(f64, f64)>,
    /// What fraction of the cell's sampled pixels were the colour read: we chose where to sample, so a consumer
    /// cannot re-derive it.
    pub uniformity: f64,
    /// Absent means colour.
    pub source: Option<HeatmapValueSource>,
    /// What the figure prints on each axis for this cell, where it prints a name.
    pub x_label: Option<String>,
    pub y_label: Option<String>,
    /// Is this coordinate an ordinal (a category axis's 0, 1, 2...) rather than a measurement?
    pub x_is_category: Option<bool>,
    pub y_is_category: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

fn truthy_str(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|s| !s.is_empty())
}

fn label_of(c: &HeatmapExportCell, axis: Axis) -> &Option<String> {
    if axis == Axis::X { &c.x_label } else { &c.y_label }
}

fn centre_of(c: &HeatmapExportCell, axis: Axis) -> f64 {
    if axis == Axis::X { c.x_centre } else { c.y_centre }
}

/// Does any cell carry a name on this axis? Decides whether a label column exists at all.
fn has_labels(cells: &[HeatmapExportCell], axis: Axis) -> bool {
    cells.iter().any(|c| truthy_str(label_of(c, axis)))
}

/// An optional value through `rounder.scalar_at`, or a blank cell when missing.
fn ropt(rounder: &ValueRounder, v: Option<f64>, coords: &[f64], dim: usize) -> Cell {
    match v {
        Some(v) => Cell::Num(rounder.scalar_at(v, coords, dim)),
        None => blank(),
    }
}

fn blank() -> Cell {
    Cell::Text(String::new())
}

fn text(s: &str) -> Cell {
    Cell::Text(s.to_string())
}

fn opt_num(v: Option<f64>) -> Cell {
    v.map_or_else(blank, Cell::Num)
}

/// A field delimiter: CSV a comma, TSV a tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Delimiter {
    #[default]
    Comma,
    Tab,
}

fn delimited_format(sep: Delimiter) -> TableFormat {
    if sep == Delimiter::Tab { TableFormat::Tsv } else { TableFormat::Csv }
}

/// How a point came to be, for a point that is not plainly placed: assigned (`anchor`), spline-derived
/// (`interpolated`), or from Find lines (`bridged`, `shared`). The calibration session's `PointRole`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointRole {
    Anchor,
    Interpolated,
    Bridged,
    Shared,
}

impl PointRole {
    pub fn as_str(self) -> &'static str {
        match self {
            PointRole::Anchor => "anchor",
            PointRole::Interpolated => "interpolated",
            PointRole::Bridged => "bridged",
            PointRole::Shared => "shared",
        }
    }

    pub fn from_str(s: &str) -> Option<PointRole> {
        Some(match s {
            "anchor" => PointRole::Anchor,
            "interpolated" => PointRole::Interpolated,
            "bridged" => PointRole::Bridged,
            "shared" => PointRole::Shared,
            _ => return None,
        })
    }
}

/// One export row: its pixel plus the values the export contract gives.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportRow {
    pub px: f64,
    pub py: f64,
    pub values: Vec<ExportValue>,
    /// For an interpolation-assist series only; None for an ordinary point.
    pub role: Option<PointRole>,
    /// Which columns (indices into `values`) the user supplied rather than reading off the pixel: the
    /// machine-readable half of the table's `[brackets]`.
    pub supplied: Option<Vec<usize>>,
}

/// A series' own error columns and their per-row readings. Absolutes AND deltas: ggplot takes ymin/ymax,
/// matplotlib takes yerr, and the absolutes are the record (a delta cannot tell "no bound" from "zero").
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeriesErrorColumns {
    /// One per measured role, under the user's own word ('SD upper').
    pub labels: Vec<String>,
    /// Per row, one absolute per label; None where that side was never read.
    pub values: Vec<Vec<Option<f64>>>,
    /// The same rows as signed offsets from the datum.
    pub deltas: Vec<Vec<Option<f64>>>,
}

pub(crate) fn export_cell(v: Option<&ExportValue>) -> Cell {
    match v {
        Some(ExportValue::Text(s)) => Cell::Text(s.clone()),
        Some(ExportValue::Num(n)) => Cell::Num(*n),
        Some(ExportValue::Null) | None => blank(),
    }
}

fn export_json(v: Option<&ExportValue>) -> Json {
    match v {
        Some(ExportValue::Text(s)) => Json::Str(s.clone()),
        Some(ExportValue::Num(n)) => Json::Num(*n),
        Some(ExportValue::Null) | None => Json::Null,
    }
}

fn has_roles(rows: &[ExportRow]) -> bool {
    rows.iter().any(|r| r.role.is_some())
}

/// The fields any row carries a supplied value in, ascending.
fn supplied_fields(rows: &[ExportRow]) -> Vec<usize> {
    let mut fields: Vec<usize> = Vec::new();
    for r in rows {
        for &f in r.supplied.iter().flatten() {
            if !fields.contains(&f) {
                fields.push(f);
            }
        }
    }
    fields.sort_unstable();
    fields
}

/// `fields[f] ?? f`.
fn field_name(fields: &[String], f: usize) -> String {
    fields.get(f).cloned().unwrap_or_else(|| f.to_string())
}

/// `user` where a person supplied the number, `pixel` where we read it off the image.
fn source_word(row: Option<&ExportRow>, field: usize) -> &'static str {
    if row.and_then(|r| r.supplied.as_ref()).is_some_and(|s| s.contains(&field)) { "user" } else { "pixel" }
}

fn non_empty(error: Option<&SeriesErrorColumns>) -> Option<&SeriesErrorColumns> {
    error.filter(|e| !e.labels.is_empty())
}

fn err_cells(err: &SeriesErrorColumns, i: usize, deltas: bool) -> impl Iterator<Item = Cell> + '_ {
    let rows = if deltas { &err.deltas } else { &err.values };
    (0..err.labels.len()).map(move |c| opt_num(rows.get(i).and_then(|r| r.get(c).copied().flatten())))
}

fn err_header(err: &SeriesErrorColumns) -> impl Iterator<Item = Cell> + '_ {
    err.labels.iter().map(|l| text(l)).chain(err.labels.iter().map(|l| Cell::Text(format!("{l} delta"))))
}

/// One row per point: pixel coordinates plus the axes' own columns, then the source columns beside the values
/// they qualify, the error columns, and a role column when the series carries roles.
pub fn flat_data_section(rows: &[ExportRow], fields: &[String], error: Option<&SeriesErrorColumns>) -> TableSection {
    let roles = has_roles(rows);
    let err = non_empty(error);
    let sources = supplied_fields(rows);
    let mut header: Vec<Cell> = vec![text("x_px"), text("y_px")];
    header.extend(fields.iter().map(|f| text(f)));
    header.extend(sources.iter().map(|&f| Cell::Text(format!("{} source", field_name(fields, f)))));
    if let Some(err) = err {
        header.extend(err_header(err));
    }
    if roles {
        header.push(text("role"));
    }
    let body = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let mut row = vec![Cell::Num(r.px), Cell::Num(r.py)];
            row.extend((0..fields.len()).map(|d| export_cell(r.values.get(d))));
            row.extend(sources.iter().map(|&f| text(source_word(Some(r), f))));
            if let Some(err) = err {
                row.extend(err_cells(err, i, false));
                row.extend(err_cells(err, i, true));
            }
            if roles {
                row.push(r.role.map_or_else(blank, |x| text(x.as_str())));
            }
            row
        })
        .collect();
    TableSection { title: None, header, rows: body }
}

pub fn build_flat_data_csv(rows: &[ExportRow], fields: &[String], sep: Delimiter) -> String {
    render_table(&[flat_data_section(rows, fields, None)], delimited_format(sep), RenderOptions::default())
}

/// A point of a tuple as the export reads it: its pixel and its reading.
pub use crate::axes_type_configs::DataPointView;

/// Where a tuple's category position came from: a declared axis, the bars' own geometry, a rank within one of
/// several series, or no frame at all (the name-list index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionFrame {
    Declared,
    Measured,
    InSeries,
    Index,
}

impl PositionFrame {
    pub fn as_str(self) -> &'static str {
        match self {
            PositionFrame::Declared => "declared",
            PositionFrame::Measured => "measured",
            PositionFrame::InSeries => "in-series",
            PositionFrame::Index => "index",
        }
    }

    pub fn from_str(s: &str) -> Option<PositionFrame> {
        Some(match s {
            "declared" => PositionFrame::Declared,
            "measured" => PositionFrame::Measured,
            "in-series" => PositionFrame::InSeries,
            "index" => PositionFrame::Index,
            _ => return None,
        })
    }
}

/// One tuple's row, as the calibration session gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct TupleRow {
    pub tuple_index: usize,
    /// Its value, the last of its cells, is the number the figure prints: it has the digits it is printed with.
    pub as_printed: bool,
    pub label: String,
    pub points: Vec<Option<DataPointView>>,
    /// The type's own derived value (a pie slice's proportion); None when incomplete or not declared.
    pub derived: Option<f64>,
    /// The values under the type's own names, aligned with the session's value columns.
    pub cells: Vec<Option<f64>>,
    /// The two measured ends read as an interval (min, max).
    pub interval: Option<(f64, f64)>,
    /// The category coordinate, 1-based; None when nothing can answer.
    pub position: Option<f64>,
    pub position_frame: PositionFrame,
    /// The measured extent along the category axis.
    pub position_span: Option<(f64, f64)>,
    /// Half a pixel along the category axis, in the same frame: that axis's own resolution.
    pub position_half_step: Option<f64>,
}

/// One of a row's cells as it is written.
fn cell_value(row: &TupleRow, i: usize, rounder: &ValueRounder) -> Option<f64> {
    let v = row.cells.get(i).copied().flatten()?;
    Some(if row.as_printed && i + 1 == row.cells.len() { v } else { rounder.at(&[v], 0) })
}

/// One end of a tuple's extent along the category axis, told to what THAT axis resolves: the value axis's resolution
/// says nothing about it, and made a bar from 1.6 to 2.4 run from 2 to 2 on a chart of values up to 1000.
fn extent_value(row: &TupleRow, v: f64, rounder: &ValueRounder) -> f64 {
    match rounder {
        ValueRounder::Full => v,
        ValueRounder::Auto(_) => round_to_resolution(v, row.position_half_step.unwrap_or(f64::NAN)),
    }
}

/// One tuple's member values. Sorted smallest first when the slots are an interval (and only for a complete pair:
/// a half-dragged bar has no interval), so `Min` and `Max` really hold the smaller and larger reading.
fn member_values(row: &TupleRow, count: usize, rounder: &ValueRounder, sorted_interval: bool) -> Vec<Option<f64>> {
    let values: Vec<Option<f64>> = row
        .points
        .iter()
        .take(count)
        .map(|p| p.as_ref().and_then(|p| p.data.as_ref()).and_then(|d| d.first().map(|&v| rounder.at(&[v], 0))))
        .collect();
    if sorted_interval && values.len() == 2 {
        if let (Some(a), Some(b)) = (values[0], values[1]) {
            return vec![Some(gjs::min(a, b)), Some(gjs::max(a, b))];
        }
    }
    values
}

/// The tuple table's optional arguments: the type's extents, interval slot names, whether it measures from a
/// figure-level origin, and the figure's own value column names.
#[derive(Debug, Clone, Copy, Default)]
pub struct TupleOptions<'a> {
    pub derived_label: Option<&'a str>,
    pub error: Option<&'a SeriesErrorColumns>,
    pub interval_slots: Option<&'a [String; 2]>,
    pub measured_from_figure_origin: bool,
    pub value_columns: Option<&'a [String]>,
}

/// One row per tuple. The columns are the type's named values, and the ORDER of the two questions is the rule: an
/// interval reports its two ends (sorted, through the rounder), otherwise a figure that names more than one value
/// (a stacked bar's `Base` and `Value`) reports those, otherwise the members and the derived value. Never two of
/// these at once (which once wrote a span's pair twice).
pub fn tuple_data_section(point_group_names: &[String], tuple_rows: &[TupleRow], rounder: &ValueRounder, o: TupleOptions) -> TableSection {
    let reports_interval = o.interval_slots.is_some();
    let derived_columns = if !reports_interval { o.value_columns.filter(|v| v.len() > 1) } else { None };
    let member_names: &[String] = match o.interval_slots {
        Some(s) => s,
        None if derived_columns.is_some() || o.measured_from_figure_origin => &[],
        None => point_group_names,
    };
    let has_derived = o.derived_label.is_some() && tuple_rows.iter().any(|r| r.derived.is_some());
    let err = non_empty(o.error);
    let has_position = tuple_rows.iter().any(|r| r.position.is_some());
    let has_span = tuple_rows.iter().any(|r| r.position_span.is_some());
    let frame = tuple_rows.iter().find(|r| r.position.is_some()).map_or(PositionFrame::Index, |r| r.position_frame);
    let position_label = match frame {
        PositionFrame::InSeries => "Position (in series)",
        PositionFrame::Index => "Category index",
        _ => "Position",
    };
    let mut header = Vec::new();
    if has_position {
        header.push(text(position_label));
    }
    header.push(text("category"));
    if has_span {
        header.extend([text("Position min"), text("Position max")]);
    }
    header.extend(member_names.iter().map(|n| text(n)));
    match derived_columns {
        Some(cols) => header.extend(cols.iter().map(|n| text(n))),
        None if has_derived => header.push(text(o.derived_label.unwrap())),
        None => {}
    }
    if let Some(err) = err {
        header.extend(err_header(err));
    }
    let rows = tuple_rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut out = Vec::new();
            if has_position {
                out.push(opt_num(row.position));
            }
            out.push(text(&row.label));
            if has_span {
                match row.position_span {
                    Some((a, b)) => out.extend([Cell::Num(extent_value(row, a, rounder)), Cell::Num(extent_value(row, b, rounder))]),
                    None => out.extend([blank(), blank()]),
                }
            }
            if !member_names.is_empty() {
                out.extend(member_values(row, point_group_names.len(), rounder, reports_interval).into_iter().map(opt_num));
            }
            if derived_columns.is_some() {
                out.extend((0..row.cells.len()).map(|i| cell_value(row, i, rounder).map_or_else(blank, Cell::Num)));
            } else if has_derived {
                // not rounded here: the type's own compute already rounded to its precision
                out.push(opt_num(row.derived));
            }
            if let Some(err) = err {
                out.extend(err_cells(err, i, false));
                out.extend(err_cells(err, i, true));
            }
            out
        })
        .collect();
    TableSection { title: None, header, rows }
}

pub fn build_tuple_data_csv(
    point_group_names: &[String],
    tuple_rows: &[TupleRow],
    rounder: &ValueRounder,
    sep: Delimiter,
    derived_label: Option<&str>,
) -> String {
    let section = tuple_data_section(point_group_names, tuple_rows, rounder, TupleOptions { derived_label, ..Default::default() });
    render_table(&[section], delimited_format(sep), RenderOptions::default())
}

/// One row per complete histogram bin: its interval and magnitude (the derived form a consumer wants, not the two
/// clicks). `value error` only when some bin carries one; the caps someone placed are row-aligned by tuple index.
pub fn histogram_section(bins: &[Option<HistogramBin>], rounder: &ValueRounder, error: Option<&SeriesErrorColumns>) -> TableSection {
    let complete: Vec<(&HistogramBin, usize)> = bins.iter().enumerate().filter_map(|(i, b)| b.as_ref().map(|b| (b, i))).collect();
    let has_err = complete.iter().any(|(b, _)| b.value_err.is_some());
    let err = non_empty(error);
    let mut header = vec![text("bin start"), text("bin end"), text("value")];
    if has_err {
        header.push(text("value error"));
    }
    if let Some(err) = err {
        header.extend(err_header(err));
    }
    let rows = complete
        .iter()
        .map(|&(b, i)| {
            let at = [b.bin_start, b.value];
            let mut row = vec![
                Cell::Num(rounder.at(&[b.bin_start, b.value], 0)),
                Cell::Num(rounder.at(&[b.bin_end, b.value], 0)),
                Cell::Num(rounder.at(&at, 1)),
            ];
            if has_err {
                row.push(ropt(rounder, b.value_err, &at, 1));
            }
            if let Some(err) = err {
                row.extend(err_cells(err, i, false));
                row.extend(err_cells(err, i, true));
            }
            row
        })
        .collect();
    TableSection { title: None, header, rows }
}

/// "x min (category index)" where the axis is counted, "x min" where it is measured.
fn axis_header(cells: &[HeatmapExportCell], axis: Axis, suffix: &str) -> Cell {
    let category = cells.iter().any(|c| (if axis == Axis::X { c.x_is_category } else { c.y_is_category }) == Some(true));
    let a = if axis == Axis::X { "x" } else { "y" };
    Cell::Text(if category { format!("{a} {suffix} (category index)") } else { format!("{a} {suffix}") })
}

/// A heatmap's cells, long form. Bounds AND centre (matplotlib's `shading='flat'` needs edges, `'nearest'` takes
/// centres, and centres cannot recover unequal edges), identity unconditionally, names beside the measured bounds
/// rather than instead of them, and the evidence (source, uniformity) in the same row as the value.
pub fn heatmap_cells_section(cells: &[HeatmapExportCell], rounder: &ValueRounder, round_value: KeyValueRounder, key: Option<&HeatmapKeyExport>) -> TableSection {
    let bands = key.filter(|k| !k.edges.is_empty());
    let at = |v: f64, c: &HeatmapExportCell, dim: usize| -> Cell {
        Cell::Num(if dim == 0 { rounder.at(&[v, c.y_centre], 0) } else { rounder.at(&[c.x_centre, v], 1) })
    };
    let x_named = has_labels(cells, Axis::X);
    let y_named = has_labels(cells, Axis::Y);
    let mut header = vec![text("column"), text("row")];
    if x_named {
        header.push(text("x label"));
    }
    if y_named {
        header.push(text("y label"));
    }
    for (axis, suffix) in [
        (Axis::X, "min"),
        (Axis::X, "max"),
        (Axis::Y, "min"),
        (Axis::Y, "max"),
        (Axis::X, "centre"),
        (Axis::Y, "centre"),
        (Axis::X, "width"),
        (Axis::Y, "height"),
    ] {
        header.push(axis_header(cells, axis, suffix));
    }
    header.extend(if bands.is_some() { vec![text("value from"), text("value to")] } else { vec![text("value")] });
    header.extend([text("value source"), text("uniformity")]);
    let rows = cells
        .iter()
        .map(|c| {
            // 1-based, matching every place a cell is named on screen
            let mut row = vec![
                Cell::Text(format!("C{}", js::number_to_string(c.col + 1.0))),
                Cell::Text(format!("R{}", js::number_to_string(c.row + 1.0))),
            ];
            if x_named {
                row.push(text(c.x_label.as_deref().unwrap_or("")));
            }
            if y_named {
                row.push(text(c.y_label.as_deref().unwrap_or("")));
            }
            row.extend([
                at(c.x_min, c, 0),
                at(c.x_max, c, 0),
                at(c.y_min, c, 1),
                at(c.y_max, c, 1),
                at(c.x_centre, c, 0),
                at(c.y_centre, c, 1),
                // a width is rounded through the axis's own resolution at the pair it belongs to
                at(c.x_max - c.x_min, c, 0),
                at(c.y_max - c.y_min, c, 1),
            ]);
            // the value is read off the key, so it is rounded by the key's resolution
            match bands {
                Some(k) => row.extend([opt_num(c.range.map(|r| k.edge(r.0, round_value))), opt_num(c.range.map(|r| k.edge(r.1, round_value)))]),
                None => row.push(opt_num(c.value.map(|v| round_value.round(v)))),
            }
            row.extend([
                text(c.source.unwrap_or(HeatmapValueSource::Colour).as_str()),
                Cell::Num(c.uniformity),
            ]);
            row
        })
        .collect();
    TableSection { title: Some("Cells".into()), header, rows }
}

/// The colour key's extent as its own small section: a fact about the figure, not about any one cell.
pub fn heatmap_key_section(key: &HeatmapKeyExport, round_value: KeyValueRounder) -> TableSection {
    if !key.edges.is_empty() {
        return TableSection {
            title: Some("Color key (edges of its bands)".into()),
            header: (1..=key.edges.len()).map(|i| Cell::Text(format!("edge {i}"))).collect(),
            rows: vec![key.edges.iter().map(|e| Cell::Num(key.edge(e.0, round_value))).collect()],
        };
    }
    TableSection {
        title: Some("Color key".into()),
        header: vec![text("key from"), text("key to"), text("log")],
        rows: vec![vec![Cell::Num(round_value.round(key.from)), Cell::Num(round_value.round(key.to)), text(if key.log { "yes" } else { "" })]],
    }
}

/// A matrix coordinate rounded by its own axis, at a cell it belongs to. The pivot keys stay raw.
fn round_coord(cells: &[HeatmapExportCell], rounder: &ValueRounder, axis: Axis, v: f64) -> f64 {
    match cells.first() {
        None => v,
        Some(c) if axis == Axis::X => rounder.at(&[v, c.y_centre], 0),
        Some(c) => rounder.at(&[c.x_centre, v], 1),
    }
}

/// `===` on numbers.
fn strict_eq(a: f64, b: f64) -> bool {
    a == b
}

/// `[...new Set(values)].sort((a, b) => a - b)`: SameValueZero uniqueness (NaN once, 0 and -0 one value, the first
/// kept), then JavaScript's sort.
fn unique_sorted(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for v in values {
        if !out.iter().any(|&u| u == v || (u.is_nan() && v.is_nan())) {
            out.push(v);
        }
    }
    gjs::sort_numbers(&mut out);
    out
}

fn pivot_key(x: f64, y: f64) -> String {
    format!("{},{}", js::number_to_string(x), js::number_to_string(y))
}

/// `new Map(cells.map(c => [key, c]))`: a later cell with the same key replaces the earlier one.
fn by_key(cells: &[HeatmapExportCell]) -> HashMap<String, &HeatmapExportCell> {
    let mut m = HashMap::new();
    for c in cells {
        m.insert(pivot_key(c.x_centre, c.y_centre), c);
    }
    m
}

/// The same cells as a matrix: derived, the long form pivoted, for the array-style consumers. Headers take the
/// name where there is one, the rounded centre otherwise.
pub fn heatmap_matrix_section(cells: &[HeatmapExportCell], rounder: &ValueRounder, round_value: KeyValueRounder) -> TableSection {
    matrix_of(cells, rounder, "Matrix (value per cell)", &|c| c.value.map(|v| round_value.round(v)))
}

/// The two matrices of a figure whose key is drawn in bands: where each cell's band starts, and where it ends.
pub fn heatmap_band_matrices(cells: &[HeatmapExportCell], rounder: &ValueRounder, round_value: KeyValueRounder, key: &HeatmapKeyExport) -> [TableSection; 2] {
    [
        matrix_of(cells, rounder, "Matrix (value from, per cell)", &|c| c.range.map(|r| key.edge(r.0, round_value))),
        matrix_of(cells, rounder, "Matrix (value to, per cell)", &|c| c.range.map(|r| key.edge(r.1, round_value))),
    ]
}

fn matrix_of(cells: &[HeatmapExportCell], rounder: &ValueRounder, title: &str, value: &dyn Fn(&HeatmapExportCell) -> Option<f64>) -> TableSection {
    let xs = unique_sorted(cells.iter().map(|c| c.x_centre));
    let ys = unique_sorted(cells.iter().map(|c| c.y_centre));
    let map = by_key(cells);
    let head = |coord: f64, axis: Axis| -> Cell {
        let label = cells.iter().find(|c| strict_eq(centre_of(c, axis), coord)).and_then(|c| label_of(c, axis).as_deref());
        match label {
            Some(l) if !l.is_empty() => text(l),
            _ => Cell::Num(round_coord(cells, rounder, axis, coord)),
        }
    };
    let mut header = vec![text("y \\ x")];
    header.extend(xs.iter().map(|&x| head(x, Axis::X)));
    let rows = ys
        .iter()
        .map(|&y| {
            let mut row = vec![head(y, Axis::Y)];
            row.extend(xs.iter().map(|&x| opt_num(map.get(&pivot_key(x, y)).and_then(|c| value(c)))));
            row
        })
        .collect();
    TableSection { title: Some(title.into()), header, rows }
}

/// One axis's cell boundaries, ascending, deduplicated: one derivation for the table and the JSON, and the dedupe
/// is what makes a shared boundary one edge.
fn edges_of(cells: &[HeatmapExportCell], axis: Axis) -> Vec<f64> {
    unique_sorted(cells.iter().flat_map(|c| if axis == Axis::X { [c.x_min, c.x_max] } else { [c.y_min, c.y_max] }))
}

/// The matrix's coordinate vectors, the cell boundaries (n+1 per axis, which `pcolormesh` with `shading='flat'`
/// requires). A section rather than a header row because n+1 edges do not fit n columns; padded to one length so a
/// non-square grid does not render ragged. A grid with a gap has more boundaries, and says so.
pub fn heatmap_matrix_axes_section(cells: &[HeatmapExportCell], rounder: &ValueRounder) -> TableSection {
    let xs: Vec<f64> = edges_of(cells, Axis::X).into_iter().map(|v| round_coord(cells, rounder, Axis::X, v)).collect();
    let ys: Vec<f64> = edges_of(cells, Axis::Y).into_iter().map(|v| round_coord(cells, rounder, Axis::Y, v)).collect();
    let width = xs.len().max(ys.len());
    let row = |name: &str, e: &[f64]| -> Vec<Cell> {
        let mut r = vec![text(name)];
        r.extend(e.iter().map(|&v| Cell::Num(v)));
        r.extend((e.len()..width).map(|_| blank()));
        r
    };
    let mut header = vec![text("axis")];
    header.extend((0..width).map(|i| Cell::Text(format!("edge {}", i + 1))));
    TableSection {
        title: Some("Matrix axes (cell boundaries)".into()),
        header,
        rows: if cells.is_empty() { vec![] } else { vec![row("x", &xs), row("y", &ys)] },
    }
}

/// One Measure tool result: a NUMBER with its unit in its own column (never the card's formatted text).
#[derive(Debug, Clone, PartialEq)]
pub struct MeasurementCsvRow {
    pub tool: String,
    /// None where the instrument's reading is not a number (a colour with no calibrated key): blank, never 0.
    pub value: Option<f64>,
    /// A colour read on a key drawn in bands: the two values of its band.
    pub range: Option<(f64, f64)>,
    pub unit: String,
    /// The colour a Colour measurement read, `#rrggbb`.
    pub colour: Option<String>,
}

/// The measurements as JSON: one reader for every builder, so a Colour measurement's colour reaches every format.
pub fn measurements_json(rows: &[MeasurementCsvRow]) -> Json {
    Json::Arr(
        rows.iter()
            .map(|m| {
                let mut o = Json::obj();
                o.set("tool", Json::Str(m.tool.clone()));
                o.set("value", m.value.map_or(Json::Null, Json::Num));
                if let Some((from, to)) = m.range {
                    o.set("valueFrom", Json::Num(from));
                    o.set("valueTo", Json::Num(to));
                }
                o.set("unit", Json::Str(m.unit.clone()));
                if let Some(c) = &m.colour {
                    o.set("colour", Json::Str(c.clone()));
                }
                o
            })
            .collect(),
    )
}

/// The measurements as their own titled section, a separate block from the series data in every format.
pub fn measurements_section(rows: &[MeasurementCsvRow]) -> TableSection {
    let colours = rows.iter().any(|r| r.colour.is_some());
    let ranges = rows.iter().any(|r| r.range.is_some());
    let mut header = vec![text("tool"), text("value"), text("unit")];
    if ranges {
        header.extend([text("value from"), text("value to")]);
    }
    if colours {
        header.push(text("colour"));
    }
    let rows = rows
        .iter()
        .map(|r| {
            let mut row = vec![text(&r.tool), opt_num(r.value), text(&r.unit)];
            if ranges {
                row.extend([opt_num(r.range.map(|b| b.0)), opt_num(r.range.map(|b| b.1))]);
            }
            if colours {
                row.push(text(r.colour.as_deref().unwrap_or("")));
            }
            row
        })
        .collect();
    TableSection { title: Some("Measurements".into()), header, rows }
}

/// A curve fit as it leaves the app: the model, its goodness of fit, and the sampled curve in data space.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveFitExport {
    pub series: String,
    /// The shape (polynomial, exponential, ...); absent on a fit stored before nonlinear models, meaning polynomial.
    pub model: Option<String>,
    pub degree: f64,
    pub equation: String,
    pub coefficients: Vec<f64>,
    /// Absent for a flat series: a blank says R² is undefined where a 1 would claim a perfect fit.
    pub r_squared: Option<f64>,
    pub rms: f64,
    pub n: f64,
    pub samples: Vec<(f64, f64)>,
    /// Did the solver settle? Absent for a polynomial. Carried into the file because an abandoned fit and a settled
    /// one look alike once they are numbers.
    pub converged: Option<bool>,
}

impl CurveFitExport {
    /// `model && model !== 'polynomial'`: degree belongs to the polynomial alone.
    fn is_nonpolynomial(&self) -> bool {
        self.model.as_deref().is_some_and(|m| !m.is_empty() && m != "polynomial")
    }
}

/// All series side by side, as the on-screen spreadsheet: a `#` column then, per series, one column per value
/// dimension (pixel columns dropped). Rows are ragged.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeriesForCsv {
    pub name: String,
    pub rows: Vec<ExportRow>,
    /// Set when this series records error for another.
    pub relation: Option<ErrorRelation>,
    /// For an error-cap series: each row's signed offset from its datum, exported beside the absolute position.
    pub deltas: Option<Vec<Option<f64>>>,
    /// This series' own per-datum extents.
    pub error: Option<SeriesErrorColumns>,
    /// A curve fit over this series: a separate block, never mixed into the record.
    pub fit: Option<CurveFitExport>,
    /// Geometry statistics: likewise separate.
    pub geometry: Option<GeometryResult>,
}

/// A series' column prefix: its name, plus its role when it carries error. CSV is flat, so the relationship lives
/// in the column names. The role is not restated when the name already ends with it ("SD upper upper Y").
pub(crate) fn series_column_prefix(s: &SeriesForCsv) -> String {
    let Some(rel) = &s.relation else { return s.name.clone() };
    let name = js::trim(&s.name);
    let role = rel.role.as_str();
    let lower = name.to_lowercase();
    if lower.ends_with(&format!(" {role}")) || lower == role { name.to_string() } else { format!("{name} {role}") }
}

pub fn all_series_section(series: &[SeriesForCsv], fields: &[String]) -> TableSection {
    let role_cols: Vec<bool> = series.iter().map(|s| has_roles(&s.rows)).collect();
    let delta_cols: Vec<bool> = series.iter().map(|s| s.deltas.as_ref().is_some_and(|d| !d.is_empty())).collect();
    let err_cols: Vec<Option<&SeriesErrorColumns>> = series.iter().map(|s| non_empty(s.error.as_ref())).collect();
    let source_cols: Vec<Vec<usize>> = series.iter().map(|s| supplied_fields(&s.rows)).collect();
    let mut header = vec![text("#")];
    for (si, s) in series.iter().enumerate() {
        let p = series_column_prefix(s);
        for label in fields {
            header.push(Cell::Text(format!("{p} {label}")));
        }
        for &f in &source_cols[si] {
            header.push(Cell::Text(format!("{p} {} source", field_name(fields, f))));
        }
        if let Some(err) = err_cols[si] {
            for label in &err.labels {
                header.push(Cell::Text(format!("{p} {label}")));
            }
            for label in &err.labels {
                header.push(Cell::Text(format!("{p} {label} delta")));
            }
        }
        if role_cols[si] {
            header.push(Cell::Text(format!("{p} role")));
        }
        if delta_cols[si] {
            header.push(Cell::Text(format!("{p} delta")));
        }
    }
    let max_rows = series.iter().map(|s| s.rows.len()).max().unwrap_or(0);
    let mut rows = Vec::with_capacity(max_rows);
    for i in 0..max_rows {
        let mut row = vec![Cell::Num((i + 1) as f64)];
        for (si, s) in series.iter().enumerate() {
            let r = s.rows.get(i);
            for d in 0..fields.len() {
                row.push(export_cell(r.and_then(|r| r.values.get(d))));
            }
            for &f in &source_cols[si] {
                row.push(if r.is_some() { text(source_word(r, f)) } else { blank() });
            }
            if let Some(err) = err_cols[si] {
                row.extend(err_cells(err, i, false));
                row.extend(err_cells(err, i, true));
            }
            if role_cols[si] {
                row.push(r.and_then(|r| r.role).map_or_else(blank, |x| text(x.as_str())));
            }
            if delta_cols[si] {
                row.push(opt_num(s.deltas.as_ref().and_then(|d| d.get(i).copied().flatten())));
            }
        }
        rows.push(row);
    }
    TableSection { title: None, header, rows }
}

/// The datum's own extents as JSON keys: a side never read carries no key (absent means not measured).
fn set_error_keys(entry: &mut Json, error: Option<&SeriesErrorColumns>, i: usize) {
    let Some(error) = error else { return };
    for (c, label) in error.labels.iter().enumerate() {
        let Some(value) = error.values.get(i).and_then(|r| r.get(c).copied().flatten()) else { continue };
        entry.set(label, Json::Num(value));
        let delta = error.deltas.get(i).and_then(|r| r.get(c).copied().flatten());
        entry.set(&format!("{label} delta"), delta.map_or(Json::Null, Json::Num));
    }
}

/// Structured JSON: every series as { name, points }, each point keyed by the value labels; relation, deltas, fit
/// and geometry as their own keys; measurements alongside when present.
pub fn build_series_json(series: &[SeriesForCsv], fields: &[String], measurements: &[MeasurementCsvRow]) -> String {
    let mut doc = Json::obj();
    let entries = series
        .iter()
        .map(|s| {
            let mut entry = Json::obj();
            entry.set("name", Json::Str(s.name.clone()));
            let points = s
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let mut p = Json::obj();
                    for (d, label) in fields.iter().enumerate() {
                        p.set(label, export_json(r.values.get(d)));
                    }
                    set_error_keys(&mut p, s.error.as_ref(), i);
                    if let Some(role) = r.role {
                        p.set("role", Json::Str(role.as_str().into()));
                    }
                    for &f in r.supplied.iter().flatten() {
                        p.set(&format!("{} source", field_name(fields, f)), Json::Str("user".into()));
                    }
                    p
                })
                .collect();
            entry.set("points", Json::Arr(points));
            if let Some(rel) = &s.relation {
                let mut o = Json::obj();
                o.set("role", Json::Str(rel.role.as_str().into()));
                o.set("of", Json::Str(rel.of.clone()));
                entry.set("relation", o);
            }
            if let Some(d) = &s.deltas {
                entry.set("deltas", Json::Arr(d.iter().map(|x| x.map_or(Json::Null, Json::Num)).collect()));
            }
            if let Some(fit) = &s.fit {
                let mut f = Json::obj();
                f.set("model", Json::Str(fit.model.clone().unwrap_or_else(|| "polynomial".into())));
                if !fit.is_nonpolynomial() {
                    f.set("degree", Json::Num(fit.degree));
                }
                f.set("equation", Json::Str(fit.equation.clone()));
                f.set("coefficients", Json::nums(&fit.coefficients));
                if let Some(r2) = fit.r_squared {
                    f.set("rSquared", Json::Num(r2));
                }
                f.set("rms", Json::Num(fit.rms));
                f.set("n", Json::Num(fit.n));
                if let Some(c) = fit.converged {
                    f.set("converged", Json::Bool(c));
                }
                f.set("samples", Json::Arr(fit.samples.iter().map(|&(x, y)| xy_json(x, y)).collect()));
                entry.set("fit", f);
            }
            if let Some(g) = &s.geometry {
                let mut o = Json::obj();
                o.set("arcLength", Json::Num(g.arc_length));
                o.set("area", Json::Num(g.area));
                o.set("areaLabel", Json::Str(g.area_label.into()));
                let mut mc = Json::obj();
                mc.set("value", Json::Num(g.max_curvature.0));
                mc.set("point", Json::Num((g.max_curvature.1 + 1) as f64));
                o.set("maxCurvature", mc);
                let per = g
                    .per_point
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let mut q = Json::obj();
                        q.set("point", Json::Num((i + 1) as f64));
                        q.set("x", Json::Num(p.x));
                        q.set("y", Json::Num(p.y));
                        q.set("cumulativeLength", Json::Num(p.cumulative_length));
                        q.set("curvature", Json::Num(p.curvature));
                        q
                    })
                    .collect();
                o.set("perPoint", Json::Arr(per));
                entry.set("geometry", o);
            }
            entry
        })
        .collect();
    doc.set("series", Json::Arr(entries));
    if !measurements.is_empty() {
        doc.set("measurements", measurements_json(measurements));
    }
    stringify_pretty(&doc)
}

fn xy_json(x: f64, y: f64) -> Json {
    let mut o = Json::obj();
    o.set("x", Json::Num(x));
    o.set("y", Json::Num(y));
    o
}

/// One "Curve fit" block summarizing every fitted series. `model` and `settled` are appended after the seven
/// columns every curve-fit export has carried, so an index-based reader finds the old ones where it left them.
pub fn curve_fit_summary_section(fits: &[CurveFitExport]) -> TableSection {
    let header = ["series", "equation", "coefficients", "R2", "RMS", "n", "degree", "model", "settled"].map(text).to_vec();
    let rows = fits
        .iter()
        .map(|f| {
            vec![
                text(&f.series),
                text(&f.equation),
                Cell::Text(f.coefficients.iter().map(|&c| js::number_to_string(c)).collect::<Vec<_>>().join(" ")),
                opt_num(f.r_squared),
                Cell::Num(f.rms),
                Cell::Num(f.n),
                // the UI only unmounts the Degree control for other models, so a stored degree there is stale
                if f.is_nonpolynomial() { blank() } else { Cell::Num(f.degree) },
                text(f.model.as_deref().unwrap_or("polynomial")),
                text(match f.converged {
                    None => "n/a",
                    Some(true) => "yes",
                    Some(false) => "no",
                }),
            ]
        })
        .collect();
    TableSection { title: Some("Curve fit".into()), header, rows }
}

fn value_label(labels: &[String], i: usize, fallback: &str) -> String {
    labels.get(i).cloned().unwrap_or_else(|| fallback.to_string())
}

/// The sampled fitted curve for one series as its own block. The caveat rides in the title because the block is
/// designed to be taken on its own.
pub fn fitted_curve_section(fit: &CurveFitExport, value_labels: &[String]) -> TableSection {
    TableSection {
        title: Some(format!("Fitted curve - {}{}", fit.series, if fit.converged == Some(false) { " (did not settle)" } else { "" })),
        header: vec![Cell::Text(value_label(value_labels, 0, "x")), Cell::Text(value_label(value_labels, 1, "y"))],
        rows: fit.samples.iter().map(|&(x, y)| vec![Cell::Num(x), Cell::Num(y)]).collect(),
    }
}

/// The default value labels of `fitted_curve_section` and `geometry_table_section`.
pub fn default_value_labels() -> Vec<String> {
    vec!["x".into(), "y".into()]
}

/// One "Geometry" block summarizing every series with geometry (the max-curvature point 1-based).
pub fn geometry_summary_section(geometries: &[(String, GeometryResult)]) -> TableSection {
    TableSection {
        title: Some("Geometry".into()),
        header: ["series", "arc_length", "area", "area_kind", "max_curvature", "max_curvature_point"].map(text).to_vec(),
        rows: geometries
            .iter()
            .map(|(series, g)| {
                vec![
                    text(series),
                    Cell::Num(g.arc_length),
                    Cell::Num(g.area),
                    text(g.area_label),
                    Cell::Num(g.max_curvature.0),
                    Cell::Num((g.max_curvature.1 + 1) as f64),
                ]
            })
            .collect(),
    }
}

/// The per-point geometry series for one series, 1-based to match the on-canvas labels.
pub fn geometry_table_section(series: &str, result: &GeometryResult, value_labels: &[String]) -> TableSection {
    TableSection {
        title: Some(format!("Geometry per-point - {series}")),
        header: vec![
            text("point"),
            Cell::Text(value_label(value_labels, 0, "x")),
            Cell::Text(value_label(value_labels, 1, "y")),
            text("cumulative_length"),
            text("curvature"),
        ],
        rows: result
            .per_point
            .iter()
            .enumerate()
            .map(|(i, p)| vec![Cell::Num((i + 1) as f64), Cell::Num(p.x), Cell::Num(p.y), Cell::Num(p.cumulative_length), Cell::Num(p.curvature)])
            .collect(),
    }
}

/// The heatmap's JSON: the colour key's span, the record (one object per cell, rounded, with its evidence), the
/// axes' kinds once for the figure, and the derived matrix with centres AND edges (both conventions are real).
/// `null`, not 0, for a cell that could not be read.
pub fn build_heatmap_json(
    cells: &[HeatmapExportCell],
    measurements: &[MeasurementCsvRow],
    key: Option<&HeatmapKeyExport>,
    rounder: &ValueRounder,
    round_value: KeyValueRounder,
) -> String {
    let rx = |v: f64| Json::Num(round_coord(cells, rounder, Axis::X, v));
    let ry = |v: f64| Json::Num(round_coord(cells, rounder, Axis::Y, v));
    let rv = |v: Option<f64>| v.map_or(Json::Null, |v| Json::Num(round_value.round(v)));
    let xs = unique_sorted(cells.iter().map(|c| c.x_centre));
    let ys = unique_sorted(cells.iter().map(|c| c.y_centre));
    let map = by_key(cells);
    let bands = key.filter(|k| !k.edges.is_empty());
    let mut doc = Json::obj();
    if let Some(key) = key {
        let mut k = Json::obj();
        k.set("from", Json::Num(round_value.round(key.from)));
        k.set("to", Json::Num(round_value.round(key.to)));
        k.set("log", Json::Bool(key.log));
        if !key.edges.is_empty() {
            k.set("bandEdges", Json::Arr(key.edges.iter().map(|e| Json::Num(key.edge(e.0, round_value))).collect()));
        }
        doc.set("colourKey", k);
    }
    let cell_objs = cells
        .iter()
        .map(|c| {
            let mut o = Json::obj();
            o.set("xMin", Json::Num(rounder.at(&[c.x_min, c.y_centre], 0)));
            o.set("xMax", Json::Num(rounder.at(&[c.x_max, c.y_centre], 0)));
            o.set("yMin", Json::Num(rounder.at(&[c.x_centre, c.y_min], 1)));
            o.set("yMax", Json::Num(rounder.at(&[c.x_centre, c.y_max], 1)));
            o.set("xCentre", Json::Num(rounder.at(&[c.x_centre, c.y_centre], 0)));
            o.set("yCentre", Json::Num(rounder.at(&[c.x_centre, c.y_centre], 1)));
            o.set("value", rv(c.value));
            if let Some(k) = bands {
                let edge = |v: Option<f64>| v.map_or(Json::Null, |v| Json::Num(k.edge(v, round_value)));
                o.set("valueFrom", edge(c.range.map(|r| r.0)));
                o.set("valueTo", edge(c.range.map(|r| r.1)));
            }
            o.set("valueSource", Json::Str(c.source.unwrap_or(HeatmapValueSource::Colour).as_str().into()));
            o.set("uniformity", Json::Num(c.uniformity));
            if truthy_str(&c.x_label) {
                o.set("xLabel", Json::Str(c.x_label.clone().unwrap()));
            }
            if truthy_str(&c.y_label) {
                o.set("yLabel", Json::Str(c.y_label.clone().unwrap()));
            }
            o
        })
        .collect();
    doc.set("cells", Json::Arr(cell_objs));
    let mut axes = Json::obj();
    let kind = |cat: bool| Json::Str(if cat { "category" } else { "value" }.into());
    axes.set("x", kind(cells.iter().any(|c| c.x_is_category == Some(true))));
    axes.set("y", kind(cells.iter().any(|c| c.y_is_category == Some(true))));
    doc.set("axes", axes);
    let mut matrix = Json::obj();
    matrix.set("x", Json::Arr(xs.iter().map(|&x| rx(x)).collect()));
    matrix.set("xEdges", Json::Arr(edges_of(cells, Axis::X).into_iter().map(rx).collect()));
    matrix.set("y", Json::Arr(ys.iter().map(|&y| ry(y)).collect()));
    matrix.set("yEdges", Json::Arr(edges_of(cells, Axis::Y).into_iter().map(ry).collect()));
    let labels_along = |coords: &[f64], axis: Axis| -> Json {
        Json::Arr(
            coords
                .iter()
                .map(|&v| {
                    let l = cells.iter().find(|c| strict_eq(centre_of(c, axis), v)).and_then(|c| label_of(c, axis).clone());
                    Json::Str(l.unwrap_or_default())
                })
                .collect(),
        )
    };
    if has_labels(cells, Axis::X) {
        matrix.set("xLabels", labels_along(&xs, Axis::X));
    }
    if has_labels(cells, Axis::Y) {
        matrix.set("yLabels", labels_along(&ys, Axis::Y));
    }
    matrix.set(
        "values",
        Json::Arr(ys.iter().map(|&y| Json::Arr(xs.iter().map(|&x| rv(map.get(&pivot_key(x, y)).and_then(|c| c.value))).collect())).collect()),
    );
    if let Some(key) = bands {
        let ends: [(&str, fn((f64, f64)) -> f64); 2] = [("valuesFrom", |r| r.0), ("valuesTo", |r| r.1)];
        for (name, end) in ends {
            let at = |x: f64, y: f64| map.get(&pivot_key(x, y)).and_then(|c| c.range).map_or(Json::Null, |r| Json::Num(key.edge(end(r), round_value)));
            matrix.set(name, Json::Arr(ys.iter().map(|&y| Json::Arr(xs.iter().map(|&x| at(x, y)).collect())).collect()));
        }
    }
    doc.set("matrix", matrix);
    if !measurements.is_empty() {
        doc.set("measurements", measurements_json(measurements));
    }
    stringify_pretty(&doc)
}

/// Structured JSON for a histogram: bins rather than the two raw corner points that produced them.
pub fn build_histogram_json(
    name: &str,
    bins: &[Option<HistogramBin>],
    rounder: &ValueRounder,
    measurements: &[MeasurementCsvRow],
    error: Option<&SeriesErrorColumns>,
) -> String {
    let bin_objs = bins
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let b = b.as_ref()?;
            let mut o = Json::obj();
            o.set("binStart", Json::Num(rounder.at(&[b.bin_start, b.value], 0)));
            o.set("binEnd", Json::Num(rounder.at(&[b.bin_end, b.value], 0)));
            o.set("value", Json::Num(rounder.at(&[b.bin_start, b.value], 1)));
            if let Some(e) = b.value_err {
                o.set("valueErr", Json::Num(rounder.scalar_at(e, &[b.bin_start, b.value], 1)));
            }
            set_error_keys(&mut o, error, i);
            Some(o)
        })
        .collect();
    let mut s = Json::obj();
    s.set("name", Json::Str(name.into()));
    s.set("bins", Json::Arr(bin_objs));
    let mut doc = Json::obj();
    doc.set("series", Json::Arr(vec![s]));
    if !measurements.is_empty() {
        doc.set("measurements", measurements_json(measurements));
    }
    stringify_pretty(&doc)
}

/// One series of a tuple-shaped JSON document. `slots` and `value_columns` override the document's own pair: a
/// document's series need not all have the same shape (asked once from the active series, a five-slot reading lost
/// four of its values).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TupleSeriesJson {
    pub name: String,
    pub rows: Vec<TupleRow>,
    pub error: Option<SeriesErrorColumns>,
    pub slots: Option<Vec<String>>,
    pub value_columns: Option<Vec<String>>,
}

/// Structured JSON for a tuple-shaped type: one object per tuple, keyed by the same names the table uses, under
/// the same ordering rule as `tuple_data_section` (an interval first, then the figure's own value columns, then the
/// members and the derived value).
pub fn build_tuple_series_json(
    series: &[TupleSeriesJson],
    point_group_names: &[String],
    rounder: &ValueRounder,
    derived_label: Option<&str>,
    measurements: &[MeasurementCsvRow],
    interval_slots: Option<&[String; 2]>,
    measured_from_figure_origin: bool,
    value_columns: Option<&[String]>,
) -> String {
    let entries = series
        .iter()
        .map(|s| {
            let names: &[String] = s.slots.as_deref().unwrap_or(point_group_names);
            let columns: Option<&[String]> = s.value_columns.as_deref().or(value_columns);
            let uses_columns = interval_slots.is_none() && columns.is_some_and(|c| c.len() > 1);
            let tuples = s
                .rows
                .iter()
                .enumerate()
                .map(|(i, row)| {
                    let mut entry = Json::obj();
                    if let Some(p) = row.position {
                        entry.set(if row.position_frame == PositionFrame::Index { "categoryIndex" } else { "position" }, Json::Num(p));
                    }
                    entry.set("category", Json::Str(row.label.clone()));
                    if let Some((a, b)) = row.position_span {
                        entry.set("positionMin", Json::Num(extent_value(row, a, rounder)));
                        entry.set("positionMax", Json::Num(extent_value(row, b, rounder)));
                    }
                    if uses_columns {
                        for (ci, label) in columns.unwrap().iter().enumerate() {
                            entry.set(label, cell_value(row, ci, rounder).map_or(Json::Null, Json::Num));
                        }
                    }
                    let member_labels: &[String] = if uses_columns {
                        &[]
                    } else {
                        match interval_slots {
                            Some(s) => s,
                            None if measured_from_figure_origin => &[],
                            None => names,
                        }
                    };
                    if !member_labels.is_empty() {
                        let values = member_values(row, names.len(), rounder, interval_slots.is_some());
                        for (slot, label) in member_labels.iter().enumerate() {
                            entry.set(label, values.get(slot).copied().flatten().map_or(Json::Null, Json::Num));
                        }
                    }
                    if !uses_columns {
                        if let (Some(label), Some(d)) = (derived_label, row.derived) {
                            entry.set(label, Json::Num(d));
                        }
                    }
                    set_error_keys(&mut entry, s.error.as_ref(), i);
                    entry
                })
                .collect();
            let mut o = Json::obj();
            o.set("name", Json::Str(s.name.clone()));
            o.set("tuples", Json::Arr(tuples));
            o
        })
        .collect();
    let mut doc = Json::obj();
    doc.set("series", Json::Arr(entries));
    if !measurements.is_empty() {
        doc.set("measurements", measurements_json(measurements));
    }
    stringify_pretty(&doc)
}

/// `JSON.stringify(value, null, 2)`: JavaScript's number text, `null` for NaN and the infinities, an absent value
/// dropped from an object and `null` in an array, `[]` and `{}` for empty containers.
pub fn stringify_pretty(value: &Json) -> String {
    let mut out = String::new();
    write_pretty(value, 0, &mut out);
    out
}

fn write_pretty(v: &Json, depth: usize, out: &mut String) {
    match v {
        Json::Arr(items) if !items.is_empty() => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(depth + 1, out);
                match item {
                    Json::Undefined => out.push_str("null"),
                    _ => write_pretty(item, depth + 1, out),
                }
            }
            newline(depth, out);
            out.push(']');
        }
        Json::Obj(entries) if entries.iter().any(|(_, x)| !matches!(x, Json::Undefined)) => {
            out.push('{');
            let mut first = true;
            for (k, x) in entries {
                if matches!(x, Json::Undefined) {
                    continue;
                }
                if !first {
                    out.push(',');
                }
                first = false;
                newline(depth + 1, out);
                out.push_str(&Json::Str(k.clone()).stringify());
                out.push_str(": ");
                write_pretty(x, depth + 1, out);
            }
            newline(depth, out);
            out.push('}');
        }
        Json::Obj(_) => out.push_str("{}"),
        other => out.push_str(&other.stringify()),
    }
}

fn newline(depth: usize, out: &mut String) {
    out.push('\n');
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// The full-precision rounder, re-exported for callers of the builders' defaults.
pub const FULL: ValueRounder<'static> = FULL_PRECISION_ROUNDER;
