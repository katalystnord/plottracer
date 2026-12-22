//! Rust port of `engine/spreadsheetModel.ts`: the multi-series data spreadsheet's MODEL, the rules rather than the
//! drawing. Which series, rows and values the table shows (it is ragged), whether the Category column exists, which
//! cells may be typed into, and which are spline-derived. Each rule has produced a real defect once: an edit to a
//! derived sample was silently wiped by the next rebuild, and Box Plot and Histogram are bar-kind but render the
//! tuple table, so bar-kind alone does not earn a Category column.
//!
//! Seam: the calibration session is not ported yet. [`SpreadsheetSession`] is the part of it this module reads,
//! and [`DatasetInfo`], [`DatasetPointsView`] and [`ErrorColumn`] are its shapes as plain data; `calibration_session`
//! will implement the trait.

use crate::axes_type_configs::DataPointView;
use crate::csv_export::PointRole;
use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_core::model::display_precision::make_display_rounder;
use plottracer_core::model::export_precision::DataMappableAxes;

/// One series' identity, as the session lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetInfo {
    pub index: usize,
    pub name: String,
    pub color: [f64; 3],
    pub point_count: usize,
    pub active: bool,
}

/// One series' full point data plus its color, as the session gives the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetPointsView {
    pub index: usize,
    pub color: [f64; 3],
    pub active: bool,
    pub points: Vec<DataPointView>,
    pub roles: Vec<Option<PointRole>>,
}

/// One error column a series records: its role, the value index it reads, and the user's own word ('SD upper').
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorColumn {
    pub role: ErrorRole,
    pub value_index: usize,
    pub label: String,
}

/// What the spreadsheet asks of the calibration session (each at display precision, the session's default).
pub trait SpreadsheetSession {
    fn axes(&self) -> Option<&dyn DataMappableAxes>;
    /// Which pixel each row is (row index stopped being pixel index when caps became pixels of their own).
    fn datum_pixel_indices(&self, index: usize) -> Vec<usize>;
    fn error_columns(&self, index: usize) -> Vec<ErrorColumn>;
    fn error_rows(&self, index: usize) -> Vec<Vec<Option<f64>>>;
    fn data_point_roles_for(&self, index: usize) -> Vec<Option<PointRole>>;
    fn supplied_dims_for(&self, index: usize) -> Vec<Vec<usize>>;
    fn point_labels(&self, index: usize) -> Vec<String>;
    fn error_cap_deltas(&self, index: usize) -> Vec<Option<f64>>;
}

/// One series as the spreadsheet shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct SpreadsheetSeries {
    pub index: usize,
    pub name: String,
    pub color: [f64; 3],
    pub active: bool,
    /// Per row, the point's data values, or None where the series is shorter. RAW, and it must stay raw: a value
    /// editor is seeded from it, and a rounded seed committed `0.00042` as `0` on a log axis.
    pub values: Vec<Option<Vec<f64>>>,
    /// The same rows rounded to the figure's own resolution at each point's own pixel: what the table prints, so
    /// the panel and the file agree.
    pub display: Vec<Option<Vec<f64>>>,
    pub roles: Vec<Option<PointRole>>,
    /// Per row, which values the user supplied (printed in `[brackets]`).
    pub supplied: Vec<Vec<usize>>,
    pub labels: Vec<String>,
    /// For an error-cap series, each row's signed offset from its datum; empty otherwise.
    pub deltas: Vec<Option<f64>>,
    /// Which pixel each row is, so a click addresses a real point.
    pub pixel_indices: Vec<usize>,
    /// One per role that was measured; empty for a series with no error.
    pub error_columns: Vec<ErrorColumn>,
    /// Per row, one absolute cap position per error column; None where that side was never captured.
    pub error_values: Vec<Vec<Option<f64>>>,
}

/// Build every series' spreadsheet rows. The views are passed in rather than re-read, so the two cannot disagree
/// mid-render. A series the infos do not name gets a blank name, never an invented one.
pub fn build_spreadsheet_series(
    all_datasets_data: &[DatasetPointsView],
    dataset_infos: &[DatasetInfo],
    session: &dyn SpreadsheetSession,
) -> Vec<SpreadsheetSeries> {
    let rounder = make_display_rounder(session.axes());
    all_datasets_data
        .iter()
        .map(|d| {
            let pixel_indices = session.datum_pixel_indices(d.index);
            let error_columns = session.error_columns(d.index);
            let error_rows = session.error_rows(d.index);
            let roles = session.data_point_roles_for(d.index);
            let supplied = session.supplied_dims_for(d.index);
            let labels = session.point_labels(d.index);
            let point = |p: usize| d.points.get(p);
            SpreadsheetSeries {
                index: d.index,
                name: dataset_infos.iter().find(|i| i.index == d.index).map(|i| i.name.clone()).unwrap_or_default(),
                color: d.color,
                active: d.active,
                values: pixel_indices.iter().map(|&p| point(p).and_then(|pt| pt.data.clone())).collect(),
                display: pixel_indices
                    .iter()
                    .map(|&p| {
                        let pt = point(p)?;
                        let data = pt.data.as_ref()?;
                        Some((0..data.len()).map(|dim| rounder.at_pixel(pt.px, pt.py, data, dim)).collect())
                    })
                    .collect(),
                roles: pixel_indices.iter().map(|&p| roles.get(p).copied().flatten()).collect(),
                supplied: pixel_indices.iter().map(|&p| supplied.get(p).cloned().unwrap_or_default()).collect(),
                labels: pixel_indices.iter().map(|&p| labels.get(p).cloned().unwrap_or_default()).collect(),
                deltas: session.error_cap_deltas(d.index),
                error_values: (0..pixel_indices.len())
                    .map(|row| error_rows.get(row).cloned().unwrap_or_else(|| vec![None; error_columns.len()]))
                    .collect(),
                pixel_indices,
                error_columns,
            }
        })
        .collect()
}

/// The table is ragged: as many rows as the longest series.
pub fn spreadsheet_max_rows(series: &[SpreadsheetSeries]) -> usize {
    series.iter().map(|s| s.values.len()).max().unwrap_or(0)
}

/// Does this chart get a Category column? Bar without slots only: Box Plot and Histogram are bar-kind but render
/// the tuple table, which has its own name field.
pub fn shows_category_column(axes_kind: &str, has_slots: bool) -> bool {
    axes_kind == "bar" && !has_slots
}

/// A spline-derived sample has no independent existence: the next anchor move rebuilds it.
pub fn is_derived_at(roles: &[Option<PointRole>], row: usize) -> bool {
    roles.get(row).copied().flatten() == Some(PointRole::Interpolated)
}

/// Does this type edit a datum's value in a table at all? A type with an output panel of its own has replaced the
/// value table (histogram shows bins, heatmap cells), so a menu offering "Edit value" there would do nothing. Of
/// the bar kinds only Line (no slots) renders the value table.
pub fn edits_values_in_table(axes_kind: &str, output_panel: Option<&str>, has_slots: bool) -> bool {
    if output_panel.is_some() {
        return false;
    }
    axes_kind == "xy" || (axes_kind == "bar" && !has_slots)
}

/// May the user type into this cell? The type edits values in a table, the series is the active one, and the row
/// is not spline-derived (an edit there would be silently wiped).
pub fn is_cell_editable(axes_kind: &str, output_panel: Option<&str>, series_active: bool, derived: bool, has_slots: bool) -> bool {
    edits_values_in_table(axes_kind, output_panel, has_slots) && series_active && !derived
}
