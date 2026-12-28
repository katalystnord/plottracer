//! Rust port of `engine/exportAssembly.ts`: assembling one export. Every non-JSON format (the text formats and the
//! two spreadsheet binaries) is built from one list of SECTIONS: the record's table, then the measurements, each
//! curve fit and each geometry run as their own blocks (a derived thing is never mixed into the record). JSON is the
//! one format with its own shape. Pure: it reads the session and returns a payload; where the bytes go is the
//! caller's business.
//!
//! Seam: the calibration session is not ported yet. [`ExportSession`] is the part of it an export reads;
//! `calibration_session` will implement it.

use crate::common_x::{common_x_section, CommonX, OnAxes};
use crate::contour_level::ContourLevel;
use crate::csv_export::{
    measurements_json,
    all_series_section, build_heatmap_json, build_histogram_json, build_series_json, build_tuple_series_json,
    curve_fit_summary_section, fitted_curve_section, flat_data_section, geometry_summary_section, geometry_table_section,
    heatmap_band_matrices, heatmap_cells_section, heatmap_key_section, heatmap_matrix_axes_section, heatmap_matrix_section, histogram_section,
    key_value_rounder, measurements_section, stringify_pretty, tuple_data_section, CurveFitExport, ExportRow,
    HeatmapExportCell, HeatmapKeyExport, MeasurementCsvRow, SeriesErrorColumns, SeriesForCsv, TupleOptions, TupleRow,
    TupleSeriesJson,
};
use crate::curve_fit_panel::{format_curve_fit_equation, get_curve_fit_state, sample_curve_fit_line};
use crate::error_relation::ErrorRelation;
use crate::geometry_panel::{get_geometry_state, run_geometry};
use crate::spreadsheet_model::{DatasetInfo, ErrorColumn};
use crate::table_formats::{Cell, TableSection};
use plottracer_core::algorithms::geometry::GeometryResult;
use plottracer_core::algorithms::histogram::HistogramBin;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::export_precision::{make_rounder, PrecisionMode, ValueRounder};
use crate::shapes::{geojson, ring_indices, shape_of, NamedShape, ShapeKind, ShapeMeasure};
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_core::model::plot_data_format::Json;

/// Which series an export covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportScope {
    Active,
    All,
}

/// The type's export shape (`AxesTypeConfig.exportShape`, `flat` when the type declares none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportShape {
    Flat,
    Tuples,
    Bins,
    Heatmap,
    Contour,
    Shapes,
    Tiles,
}

/// What an export reads from the calibration session. `index: None` asks about the active series, as the
/// TypeScript's argument-less calls do.
pub trait ExportSession {
    fn export_fields(&self) -> Vec<String>;
    fn export_rows(&self, index: usize, precision: PrecisionMode) -> Vec<ExportRow>;
    fn active_dataset_index(&self) -> usize;
    fn dataset_infos(&self) -> Vec<DatasetInfo>;
    fn datasets(&self) -> &[Dataset];
    fn error_relation(&self, index: usize) -> Option<ErrorRelation>;
    fn error_cap_deltas(&self, index: usize, precision: PrecisionMode) -> Vec<Option<f64>>;
    fn export_shape(&self) -> ExportShape;
    fn histogram_bins(&self) -> Vec<Option<HistogramBin>>;
    fn tuple_rows(&self, index: Option<usize>) -> Vec<TupleRow>;
    fn slot_names(&self, index: Option<usize>) -> Vec<String>;
    fn value_columns(&self, index: Option<usize>) -> Vec<String>;
    /// The type's `derivedTupleValue.label`.
    fn derived_tuple_label(&self) -> Option<String>;
    /// The type's `intervalSlots`.
    fn interval_slots(&self) -> Option<[String; 2]>;
    /// The type's `measuredFromFigureOrigin`.
    fn measured_from_figure_origin(&self) -> bool;
    fn error_columns(&self, index: usize) -> Vec<ErrorColumn>;
    fn error_rows(&self, index: usize, precision: PrecisionMode) -> Vec<Vec<Option<f64>>>;
    fn error_delta_rows(&self, index: usize, precision: PrecisionMode) -> Vec<Vec<Option<f64>>>;
    fn error_rows_by_tuple(&self, index: usize, precision: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>>;
    fn error_delta_rows_by_tuple(&self, index: usize, precision: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>>;
    fn contour_level(&self, index: usize) -> Option<ContourLevel>;
    /// A mosaic's tiles, in their columns.
    fn mosaic(&self) -> crate::mosaic::Mosaic {
        Default::default()
    }
    /// A line's or an area's measures.
    fn shape_measure(&self, _index: usize) -> Option<ShapeMeasure> {
        None
    }
    fn shape_units(&self) -> Option<String> {
        None
    }
}

/// One export's inputs.
pub struct ExportAssemblyInput<'a> {
    pub session: &'a dyn ExportSession,
    /// The session's axes, already checked by the caller (an uncalibrated figure is refused before this).
    pub axes: &'a AnyAxes,
    /// The axes-type id whose rules this export follows (geometry is XY-only); an argument so the gate can be
    /// varied by a test.
    pub config_id: &'a str,
    pub scope: ExportScope,
    pub precision: PrecisionMode,
    /// Raw measurement numbers and units, resolved by the caller.
    pub measures: &'a [MeasurementCsvRow],
    /// A heatmap's cells: read from the image through the grid, which the session does not hold, so the caller
    /// supplies them. Absent or empty means Read cells has not been pressed.
    pub heatmap_cells: Option<&'a [HeatmapExportCell]>,
    /// The colour key's own extent; absent when it could not be read, and then nothing is written.
    pub heatmap_key: Option<&'a HeatmapKeyExport>,
    /// The series at common X values: then that one table is the whole export.
    pub common_x: Option<&'a CommonX>,
}

/// A curve fit ready to export, or None when the series has no stored fit.
fn fit_for(session: &dyn ExportSession, index: usize, name: &str) -> Option<CurveFitExport> {
    let ds = session.datasets().get(index)?;
    let fit = get_curve_fit_state(ds)?;
    Some(CurveFitExport {
        series: name.to_string(),
        model: Some(fit.model.clone().unwrap_or_else(|| "polynomial".into())),
        degree: fit.degree,
        equation: format_curve_fit_equation(&fit),
        coefficients: fit.coefficients.clone(),
        r_squared: fit.r_squared,
        rms: fit.rms,
        n: fit.n,
        converged: fit.converged,
        samples: sample_curve_fit_line(&fit, 100).into_iter().map(|p| (p.x, p.y)).collect(),
    })
}

/// Geometry for a series, if it is on and can compute (XY only).
fn geometry_for(session: &dyn ExportSession, axes: &AnyAxes, config_id: &str, index: usize) -> Option<GeometryResult> {
    let ds = session.datasets().get(index)?;
    if config_id != "xy" {
        return None;
    }
    let gs = get_geometry_state(ds)?;
    run_geometry(ds, axes, gs.closed).ok()
}

/// Whether a file of this scope holds everything that was recorded, so that writing it counts as saving the work. One
/// series of several is not the work, nor is one figure of several: marked saved, closing would lose the rest unasked.
pub fn export_holds_all_work(session: &dyn ExportSession, scope: ExportScope, figures: usize) -> bool {
    if figures > 1 {
        return false;
    }
    let others = session.datasets().iter().enumerate().any(|(i, d)| i != session.active_dataset_index() && d.get_count() > 0);
    // a histogram's file holds the active series whatever the scope says
    !others || (scope == ExportScope::All && session.export_shape() != ExportShape::Bins)
}

/// The exported series of an XY graph with their rows as recorded, for `at_common_x`, and each one's index in the
/// session.
pub fn rows_on_axes<'a>(session: &dyn ExportSession, axes: &'a AnyAxes, config_id: &str, scope: ExportScope, precision: PrecisionMode) -> Option<(OnAxes<'a>, Vec<usize>)> {
    let AnyAxes::XY(axes) = axes else { return None };
    if config_id != "xy" {
        return None;
    }
    let active = session.active_dataset_index();
    let infos: Vec<DatasetInfo> = session.dataset_infos().into_iter().filter(|i| scope == ExportScope::All || i.index == active).collect();
    let rows = infos
        .iter()
        .map(|i| SeriesForCsv { name: i.name.clone(), rows: session.export_rows(i.index, precision), relation: session.error_relation(i.index), ..Default::default() })
        .collect();
    Some((OnAxes { axes, rows }, infos.iter().map(|i| i.index).collect()))
}

/// The JSON export: pixel-free series objects, each carrying whatever derived blocks it owns.
pub fn build_export_json(input: &ExportAssemblyInput) -> String {
    let session = input.session;
    let export_fields = session.export_fields();
    if let Some(c) = input.common_x {
        return build_series_json(&c.series, &export_fields, &[]);
    }
    let rounder = make_rounder(input.axes, input.precision);
    let active_index = session.active_dataset_index();
    let infos = session.dataset_infos();
    let all: Vec<SeriesForCsv> = infos
        .iter()
        .map(|info| {
            let rel = session.error_relation(info.index);
            let fit = fit_for(session, info.index, &info.name);
            let geometry = geometry_for(session, input.axes, input.config_id, info.index);
            SeriesForCsv {
                name: info.name.clone(),
                rows: session.export_rows(info.index, input.precision),
                deltas: rel.as_ref().map(|_| session.error_cap_deltas(info.index, input.precision)),
                relation: rel,
                error: error_columns_for(session, info.index, input.precision),
                fit,
                geometry,
            }
        })
        .collect();
    let active_name = infos.iter().find(|i| i.active).map(|i| i.name.clone()).unwrap_or_default();
    match session.export_shape() {
        ExportShape::Contour => {
            let mut doc = Json::obj();
            doc.set("type", Json::Str("contour".into()));
            doc.set("rows", rows_json(&contour_section(session, input.scope, input.precision)));
            if !input.measures.is_empty() {
                doc.set("measurements", measurements_json(input.measures));
            }
            stringify_pretty(&doc)
        }
        ExportShape::Shapes => {
            let mut doc = Json::obj();
            doc.set("type", Json::Str("shapes".into()));
            doc.set("shapes", rows_json(&shapes_section(session, input.scope)));
            doc.set("vertices", rows_json(&vertices_section(session, input.scope, input.precision)));
            if !input.measures.is_empty() {
                doc.set("measurements", measurements_json(input.measures));
            }
            stringify_pretty(&doc)
        }
        ExportShape::Tiles => {
            let mut doc = Json::obj();
            doc.set("type", Json::Str("mosaic".into()));
            doc.set("tiles", rows_json(&tiles_section(session, input.scope, &rounder)));
            if !input.measures.is_empty() {
                doc.set("measurements", measurements_json(input.measures));
            }
            stringify_pretty(&doc)
        }
        ExportShape::Heatmap => build_heatmap_json(
            input.heatmap_cells.unwrap_or(&[]),
            input.measures,
            input.heatmap_key,
            &rounder,
            key_value_rounder(input.heatmap_key, input.precision == PrecisionMode::Full),
        ),
        ExportShape::Bins => build_histogram_json(
            &active_name,
            &session.histogram_bins(),
            &rounder,
            input.measures,
            error_columns_by_tuple(session, active_index, input.precision).as_ref(),
        ),
        ExportShape::Tuples => {
            let tuple_series: Vec<TupleSeriesJson> = match input.scope {
                ExportScope::All => infos
                    .iter()
                    .map(|info| TupleSeriesJson {
                        name: info.name.clone(),
                        rows: session.tuple_rows(Some(info.index)),
                        slots: Some(session.slot_names(Some(info.index))),
                        value_columns: Some(session.value_columns(Some(info.index))),
                        error: error_columns_by_tuple(session, info.index, input.precision),
                    })
                    .collect(),
                ExportScope::Active => vec![TupleSeriesJson {
                    name: active_name.clone(),
                    rows: session.tuple_rows(None),
                    error: error_columns_by_tuple(session, active_index, input.precision),
                    slots: None,
                    value_columns: None,
                }],
            };
            let interval = session.interval_slots();
            let columns = session.value_columns(None);
            build_tuple_series_json(
                &tuple_series,
                &session.slot_names(None),
                &rounder,
                session.derived_tuple_label().as_deref(),
                input.measures,
                interval.as_ref(),
                session.measured_from_figure_origin(),
                Some(&columns),
            )
        }
        ExportShape::Flat => {
            let scoped: Vec<SeriesForCsv> = match input.scope {
                ExportScope::All => all,
                ExportScope::Active => all.into_iter().nth(active_index).into_iter().collect(),
            };
            build_series_json(&scoped, &export_fields, input.measures)
        }
    }
}

/// `String(cell)`.
fn cell_string(c: &Cell) -> String {
    match c {
        Cell::Text(t) => t.clone(),
        Cell::Num(n) => plottracer_core::model::math_functions::js::number_to_string(*n),
    }
}

/// A series' own per-datum extents in the shape the CSV layer takes, or None when it carries no error. Both export
/// paths and the on-screen panel ask this one question, so a column cannot exist on screen and be missing from the
/// file.
pub fn error_columns_for(session: &dyn ExportSession, index: usize, precision: PrecisionMode) -> Option<SeriesErrorColumns> {
    let labels: Vec<String> = session.error_columns(index).into_iter().map(|c| c.label).collect();
    if labels.is_empty() {
        return None;
    }
    Some(SeriesErrorColumns { labels, values: session.error_rows(index, precision), deltas: session.error_delta_rows(index, precision) })
}

/// The same columns indexed BY TUPLE, for tables whose rows are tuples (bar, box plot, pie, histogram bins). A
/// separate function rather than a flag, because a caller must state which alignment its rows have.
pub fn error_columns_by_tuple(session: &dyn ExportSession, index: usize, precision: PrecisionMode) -> Option<SeriesErrorColumns> {
    let labels: Vec<String> = session.error_columns(index).into_iter().map(|c| c.label).collect();
    if labels.is_empty() {
        return None;
    }
    let blank = vec![None; labels.len()];
    let fill = |rows: Vec<Option<Vec<Option<f64>>>>| rows.into_iter().map(|r| r.unwrap_or_else(|| blank.clone())).collect();
    Some(SeriesErrorColumns {
        values: fill(session.error_rows_by_tuple(index, precision)),
        deltas: fill(session.error_delta_rows_by_tuple(index, precision)),
        labels,
    })
}

/// The contour record: one row per point (line, level, x, y), line after line, the long form R's `contourLines()`
/// returns. A line with no level exports a blank level, never 0; `Point` and `Level from` appear only when some
/// value was not plainly measured or typed.
pub fn contour_section(session: &dyn ExportSession, scope: ExportScope, precision: PrecisionMode) -> TableSection {
    let active = session.active_dataset_index();
    struct Raw {
        cells: Vec<Cell>,
        role: Option<&'static str>,
        level_from: Option<&'static str>,
    }
    let mut raw: Vec<Raw> = Vec::new();
    for info in session.dataset_infos().into_iter().filter(|i| scope == ExportScope::All || i.index == active) {
        let level = session.contour_level(info.index);
        for r in session.export_rows(info.index, precision) {
            let value = |d: usize| match r.values.get(d) {
                Some(plottracer_core::model::export_values::ExportValue::Text(t)) => Cell::Text(t.clone()),
                Some(plottracer_core::model::export_values::ExportValue::Num(n)) => Cell::Num(*n),
                _ => Cell::Text(String::new()),
            };
            raw.push(Raw {
                cells: vec![
                    Cell::Text(info.name.clone()),
                    level.as_ref().map_or(Cell::Text(String::new()), |l| Cell::Num(l.value)),
                    value(0),
                    value(1),
                ],
                role: r.role.map(|x| x.as_str()),
                level_from: level.as_ref().map(|l| l.source.as_str()),
            });
        }
    }
    let with_role = raw.iter().any(|r| r.role.is_some());
    let with_level_from = raw.iter().any(|r| r.level_from.is_some_and(|s| s != "typed"));
    let mut header: Vec<Cell> = ["Line", "Level", "X", "Y"].iter().map(|s| Cell::Text(s.to_string())).collect();
    if with_role {
        header.push(Cell::Text("Point".into()));
    }
    if with_level_from {
        header.push(Cell::Text("Level from".into()));
    }
    let rows = raw
        .into_iter()
        .map(|r| {
            let mut row = r.cells;
            if with_role {
                row.push(Cell::Text(r.role.unwrap_or("").into()));
            }
            if with_level_from {
                row.push(Cell::Text(r.level_from.unwrap_or("").into()));
            }
            row
        })
        .collect();
    TableSection { title: None, header, rows }
}

/// A block's rows as objects keyed by its header; an empty cell is null.
fn rows_json(block: &TableSection) -> Json {
    let keys: Vec<String> = block.header.iter().map(cell_string).collect();
    let row = |row: &Vec<Cell>| {
        let mut o = Json::obj();
        for (k, key) in keys.iter().enumerate() {
            o.set(
                key,
                match row.get(k) {
                    None => Json::Null,
                    Some(Cell::Text(t)) if t.is_empty() => Json::Null,
                    Some(Cell::Text(t)) => Json::Str(t.clone()),
                    Some(Cell::Num(n)) => Json::Num(*n),
                },
            );
        }
        o
    };
    Json::Arr(block.rows.iter().map(row).collect())
}

fn text_cells(texts: &[&str]) -> Vec<Cell> {
    texts.iter().map(|t| Cell::Text(t.to_string())).collect()
}

/// An Area figure's series that hold anything.
fn drawn_shapes(session: &dyn ExportSession, scope: ExportScope) -> Vec<(DatasetInfo, ShapeKind)> {
    let active = session.active_dataset_index();
    let kind = |i: &DatasetInfo| session.datasets().get(i.index).filter(|d| d.get_count() > 0).map(shape_of);
    session.dataset_infos().into_iter().filter(|i| scope == ExportScope::All || i.index == active).filter_map(|i| kind(&i).map(|k| (i, k))).collect()
}

/// The shapes' record: one row per vertex, ring by ring, the long form `geom_polygon(group, subgroup)` takes. The rings
/// are numbered from 1.
fn vertices_section(session: &dyn ExportSession, scope: ExportScope, precision: PrecisionMode) -> TableSection {
    let mut rows = Vec::new();
    for (info, kind) in drawn_shapes(session, scope) {
        let read = session.export_rows(info.index, precision);
        for (n, (_, at)) in ring_indices(&session.datasets()[info.index]).into_iter().enumerate() {
            for r in at.into_iter().filter_map(|i| read.get(i)) {
                let value = |d: usize| match r.values.get(d) {
                    Some(plottracer_core::model::export_values::ExportValue::Num(n)) => Cell::Num(*n),
                    _ => Cell::Text(String::new()),
                };
                rows.push(vec![Cell::Text(info.name.clone()), Cell::Text(kind.as_str().into()), Cell::Num(n as f64 + 1.0), value(0), value(1)]);
            }
        }
    }
    TableSection { title: None, header: text_cells(&["Shape", "Kind", "Ring", "X", "Y"]), rows }
}

/// What each shape measures. The length of an area is its outline's.
fn shapes_section(session: &dyn ExportSession, scope: ExportScope) -> TableSection {
    let figures = |v: f64| Cell::Num(plottracer_core::algorithms::curve_fit::js_to_precision(v, 6).parse().unwrap_or(v));
    let units = session.shape_units().unwrap_or_default();
    let rows = drawn_shapes(session, scope)
        .into_iter()
        .map(|(info, kind)| {
            let m = session.shape_measure(info.index);
            let cell = |v: Option<f64>| v.map_or(Cell::Text(String::new()), figures);
            vec![Cell::Text(info.name), Cell::Text(kind.as_str().into()), cell(m.map(|m| m.length)), cell(m.and_then(|m| m.area)), Cell::Text(units.clone())]
        })
        .collect();
    TableSection { title: Some("Shapes".into()), header: text_cells(&["Shape", "Kind", "Length", "Area", "Unit"]), rows }
}

/// A mosaic's tiles, one row each: the column it stands in, its series, its four edges, and how wide and high it is.
fn tiles_section(session: &dyn ExportSession, scope: ExportScope, rounder: &ValueRounder) -> TableSection {
    let (m, infos, active) = (session.mosaic(), session.dataset_infos(), session.active_dataset_index());
    let mut rows = Vec::new();
    for (i, strip) in m.strips.iter().enumerate() {
        for t in strip.tiles.iter().filter(|t| scope == ExportScope::All || t.series == active) {
            let at = [t.x.0, t.y.0];
            let (x, y) = (|v: f64| rounder.at(&[v, at[1]], 0), |v: f64| rounder.at(&[at[0], v], 1));
            let mut row = vec![
                strip.name.clone().map_or(Cell::Num((i + 1) as f64), Cell::Text),
                Cell::Text(infos.iter().find(|d| d.index == t.series).map(|d| d.name.clone()).unwrap_or_default()),
            ];
            row.extend([x(t.x.0), x(t.x.1), y(t.y.0), y(t.y.1), rounder.scalar_at(t.x.1 - t.x.0, &at, 0), rounder.scalar_at(t.y.1 - t.y.0, &at, 1)].map(Cell::Num));
            rows.push(row);
        }
    }
    TableSection { title: None, header: text_cells(&[m.noun(), "Series", "X start", "X end", "Y start", "Y end", "Width", "Height"]), rows }
}

/// The figure as GeoJSON; for the Area type alone.
pub fn build_geojson(input: &ExportAssemblyInput) -> String {
    let session = input.session;
    let number = |v: Option<&plottracer_core::model::export_values::ExportValue>| match v {
        Some(plottracer_core::model::export_values::ExportValue::Num(n)) => *n,
        _ => f64::NAN,
    };
    let shapes: Vec<NamedShape> = drawn_shapes(session, input.scope)
        .into_iter()
        .map(|(info, kind)| {
            let read = session.export_rows(info.index, input.precision);
            let ring = |at: Vec<usize>| at.into_iter().filter_map(|i| read.get(i)).map(|r| (number(r.values.first()), number(r.values.get(1)))).filter(|p| p.0.is_finite() && p.1.is_finite()).collect();
            NamedShape { rings: ring_indices(&session.datasets()[info.index]).into_iter().map(|(_, at)| ring(at)).collect(), name: info.name, kind }
        })
        .collect();
    stringify_pretty(&geojson(&shapes, session.shape_units().as_deref()))
}

/// The section list every non-JSON format renders from.
pub fn build_export_sections(input: &ExportAssemblyInput) -> Vec<TableSection> {
    let session = input.session;
    if let Some(c) = input.common_x {
        return vec![common_x_section(c, &session.export_fields())];
    }
    let rounder = make_rounder(input.axes, input.precision);
    let export_fields = session.export_fields();
    let active_index = session.active_dataset_index();
    let mut sections: Vec<TableSection> = Vec::new();
    let mut fits: Vec<CurveFitExport> = Vec::new();
    let mut geometries: Vec<(String, GeometryResult)> = Vec::new();
    match session.export_shape() {
        ExportShape::Contour => sections.push(contour_section(session, input.scope, input.precision)),
        ExportShape::Tiles => sections.push(tiles_section(session, input.scope, &rounder)),
        ExportShape::Shapes => {
            sections.push(vertices_section(session, input.scope, input.precision));
            sections.push(shapes_section(session, input.scope));
        }
        ExportShape::Heatmap => {
            let cells = input.heatmap_cells.unwrap_or(&[]);
            let round_value = key_value_rounder(input.heatmap_key, input.precision == PrecisionMode::Full);
            sections.push(heatmap_cells_section(cells, &rounder, round_value, input.heatmap_key));
            sections.push(heatmap_matrix_axes_section(cells, &rounder));
            match input.heatmap_key.filter(|k| !k.edges.is_empty()) {
                Some(key) => sections.extend(heatmap_band_matrices(cells, &rounder, round_value, key)),
                None => sections.push(heatmap_matrix_section(cells, &rounder, round_value)),
            }
            if let Some(key) = input.heatmap_key {
                sections.push(heatmap_key_section(key, round_value));
            }
        }
        ExportShape::Bins => sections.push(histogram_section(
            &session.histogram_bins(),
            &rounder,
            error_columns_by_tuple(session, active_index, input.precision).as_ref(),
        )),
        ExportShape::Tuples => {
            let derived_label = session.derived_tuple_label();
            let interval = session.interval_slots();
            let mfo = session.measured_from_figure_origin();
            let infos_for_scope = if input.scope == ExportScope::All { session.dataset_infos() } else { vec![] };
            if infos_for_scope.len() > 1 {
                for info in &infos_for_scope {
                    let error = error_columns_by_tuple(session, info.index, input.precision);
                    let columns = session.value_columns(Some(info.index));
                    let mut block = tuple_data_section(
                        &session.slot_names(Some(info.index)),
                        &session.tuple_rows(Some(info.index)),
                        &rounder,
                        TupleOptions {
                            derived_label: derived_label.as_deref(),
                            error: error.as_ref(),
                            interval_slots: interval.as_ref(),
                            measured_from_figure_origin: mfo,
                            value_columns: Some(&columns),
                        },
                    );
                    block.title = Some(info.name.clone());
                    sections.push(block);
                }
            } else {
                let error = error_columns_by_tuple(session, active_index, input.precision);
                let columns = session.value_columns(None);
                sections.push(tuple_data_section(
                    &session.slot_names(None),
                    &session.tuple_rows(None),
                    &rounder,
                    TupleOptions {
                        derived_label: derived_label.as_deref(),
                        error: error.as_ref(),
                        interval_slots: interval.as_ref(),
                        measured_from_figure_origin: mfo,
                        value_columns: Some(&columns),
                    },
                ));
            }
        }
        ExportShape::Flat if input.scope == ExportScope::All => {
            let infos = session.dataset_infos();
            let series_list: Vec<SeriesForCsv> = infos
                .iter()
                .map(|info| {
                    let rel = session.error_relation(info.index);
                    SeriesForCsv {
                        name: info.name.clone(),
                        rows: session.export_rows(info.index, input.precision),
                        deltas: rel.as_ref().map(|_| session.error_cap_deltas(info.index, input.precision)),
                        relation: rel,
                        error: error_columns_for(session, info.index, input.precision),
                        fit: None,
                        geometry: None,
                    }
                })
                .collect();
            sections.push(all_series_section(&series_list, &export_fields));
            for info in &infos {
                if let Some(f) = fit_for(session, info.index, &info.name) {
                    fits.push(f);
                }
                if let Some(g) = geometry_for(session, input.axes, input.config_id, info.index) {
                    geometries.push((info.name.clone(), g));
                }
            }
        }
        ExportShape::Flat => {
            let name = session.dataset_infos().into_iter().find(|i| i.index == active_index).map(|i| i.name).unwrap_or_default();
            sections.push(flat_data_section(
                &session.export_rows(active_index, input.precision),
                &export_fields,
                error_columns_for(session, active_index, input.precision).as_ref(),
            ));
            if let Some(f) = fit_for(session, active_index, &name) {
                fits.push(f);
            }
            if let Some(g) = geometry_for(session, input.axes, input.config_id, active_index) {
                geometries.push((name, g));
            }
        }
    }
    if !input.measures.is_empty() {
        sections.push(measurements_section(input.measures));
    }
    if !fits.is_empty() {
        sections.push(curve_fit_summary_section(&fits));
        for f in &fits {
            sections.push(fitted_curve_section(f, &export_fields));
        }
    }
    if !geometries.is_empty() {
        sections.push(geometry_summary_section(&geometries));
        for (series, g) in &geometries {
            sections.push(geometry_table_section(series, g, &export_fields));
        }
    }
    sections
}
