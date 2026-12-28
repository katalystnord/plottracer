//! Rust port of `engine/projectFile.ts`: PlotTracer's own project format (single and multi-figure).
//!
//! A project is the figure's image, the plot data (axes, datasets, category axis, heatmap layer, not-data regions,
//! data area) and the measurements, plus optional provenance (where the image came from and every edit applied to
//! it, so a reading can be traced back to the source page) and the source document itself. The format is ours
//! (Tenet 6): other tools' files are read by their own import filters.
//!
//! The session is a seam: [`ProjectSession`] asks only for what is saved, and the calibration session implements it.
//! Measurements and image edits pass through as JSON, because a valid entry keeps every key it was written with.
//!
//! Deviations, none of which a file written by any version of PlotTracer can reach: a tuple list with holes or a
//! tuple naming a point that does not exist (the TypeScript throws while checking the bars) is read as not every
//! bar floating; a non-string image data URL is read as text.

use crate::graphs::GraphPlace;
use crate::axes_type_configs::{config_by_id, BOX_PLOT_SLOTS, CANDLESTICK_SLOTS, OUTLIER_SLOTS, GRAPH_TYPE_METADATA_KEY};
use plottracer_core::model::bar_interval::{bar_seating, BarEnd};
use plottracer_core::model::category_axis::CategoryAxis;
use plottracer_core::model::dataset::{Dataset, PixelMetadata};
use plottracer_core::model::date_conversion::Clock;
use plottracer_core::model::export_precision::PixelReadableAxes;
use plottracer_core::model::measurement_values::RECORDED_MEASURE_TOOLS;
use plottracer_core::model::plot_data::{DeserializeResult, PlotData};
use plottracer_core::model::plot_data_axes::{AnyAxes, PlotAxes};
use plottracer_core::model::plot_data_format::{js_string, js_truthy, HeatmapLayer, Json, KeyBubble, NotDataRegion, Rect};
use serde_json::{Map, Value};

/// What a project saves from the calibration session.
pub trait ProjectSession {
    fn plot_axes(&self) -> Option<&PlotAxes>;
    fn category_axis(&self) -> &CategoryAxis;
    fn heatmap_layer(&self) -> Option<&HeatmapLayer>;
    fn not_data_regions(&self) -> Vec<NotDataRegion>;
    fn data_area(&self) -> Option<Rect>;
    fn size_key(&self) -> Vec<KeyBubble> {
        Vec::new()
    }
    fn axis_names(&self) -> [Vec<String>; 2] {
        Default::default()
    }
    fn datasets(&self) -> &[Dataset];
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeasureScale {
    pub unit_per_px: f64,
    pub unit: String,
}

impl MeasureScale {
    fn to_json(&self) -> Json {
        Json::Obj(vec![("unitPerPx".into(), Json::Num(self.unit_per_px)), ("unit".into(), Json::Str(self.unit.clone()))])
    }
}

/// The measurement layer as saved: each measurement is a JSON object (id, tool, points, label, labelAt, rgb...).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Measures {
    pub measurements: Vec<Json>,
    pub scale: Option<MeasureScale>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProvenanceSource {
    pub name: Option<String>,
    pub page: Option<f64>,
    pub page_transform: Option<[f64; 6]>,
}

/// Where the image came from, and the image edits applied to it in order (each a JSON edit as `imageEdit` writes it).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Provenance {
    pub source: Option<ProvenanceSource>,
    pub edits: Option<Vec<Json>>,
}

impl Provenance {
    pub fn to_json(&self) -> Json {
        let mut o = Json::obj();
        if let Some(s) = &self.source {
            let mut so = Json::obj();
            if let Some(n) = &s.name {
                so.set("name", Json::Str(n.clone()));
            }
            if let Some(p) = s.page {
                so.set("page", Json::Num(p));
            }
            if let Some(t) = &s.page_transform {
                so.set("pageTransform", Json::nums(t));
            }
            o.set("source", so);
        }
        if let Some(e) = &self.edits {
            o.set("edits", Json::Arr(e.clone()));
        }
        o
    }
}

fn has_provenance(p: &Provenance) -> bool {
    let sourced = p.source.as_ref().is_some_and(|s| s.name.is_some() || s.page.is_some());
    sourced || p.edits.as_ref().is_some_and(|e| !e.is_empty())
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProjectStamp {
    pub app_version: Option<String>,
    pub saved_at: Option<String>,
}

/// The document a figure was cut from (a PDF, a multi-page TIFF), saved so the project can go back to it.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDocument {
    pub name: Option<String>,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// A single-figure project file. [`ProjectFile::to_json`] gives it as written, without the source document, whose
/// bytes the archive stores as an entry of their own.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFile {
    pub image_data_url: String,
    pub image_file_name: Option<String>,
    pub plot_data: Json,
    pub app_version: Option<String>,
    pub saved_at: Option<String>,
    pub measurements: Option<Vec<Json>>,
    pub measure_scale: Option<MeasureScale>,
    pub provenance: Option<Provenance>,
    pub source_document: Option<SourceDocument>,
}

fn image_json(data_url: &str, file_name: Option<&str>) -> Json {
    let mut o = Json::Obj(vec![("dataURL".into(), Json::Str(data_url.into()))]);
    if let Some(f) = file_name {
        o.set("fileName", Json::Str(f.into()));
    }
    o
}

impl ProjectFile {
    pub fn to_json(&self) -> Json {
        let mut o = Json::Obj(vec![
            ("plotTracerProject".into(), Json::Num(1.0)),
            ("image".into(), image_json(&self.image_data_url, self.image_file_name.as_deref())),
            ("plotData".into(), self.plot_data.clone()),
        ]);
        if let Some(v) = &self.app_version {
            o.set("appVersion", Json::Str(v.clone()));
        }
        if let Some(v) = &self.saved_at {
            o.set("savedAt", Json::Str(v.clone()));
        }
        if let Some(m) = &self.measurements {
            o.set("measurements", Json::Arr(m.clone()));
        }
        if let Some(s) = &self.measure_scale {
            o.set("measureScale", s.to_json());
        }
        if let Some(p) = &self.provenance {
            o.set("provenance", p.to_json());
        }
        o
    }
}

fn axes_type_to_config_id(t: &str) -> Option<&'static str> {
    Some(match t {
        "XYAxes" => "xy",
        "BarAxes" => "bar",
        "PolarAxes" => "polar",
        "TernaryAxes" => "ternary",
        "MapAxes" => "map",
        "CircularChartRecorderAxes" => "ccr",
        "SpiderAxes" => "spider",
        "PieAxes" => "pie",
        _ => return None,
    })
}

fn non_empty(s: &Option<String>) -> Option<String> {
    s.as_ref().filter(|s| !s.is_empty()).cloned()
}

/// The project for a calibrated session. Refuses an uncalibrated one.
pub fn serialize_project(
    session: &dyn ProjectSession,
    image_data_url: &str,
    image_file_name: Option<&str>,
    measures: Option<&Measures>,
    provenance: Option<&Provenance>,
    source_document: Option<&SourceDocument>,
    stamp: Option<&ProjectStamp>,
) -> Result<ProjectFile, String> {
    let Some(axes) = session.plot_axes() else { return Err("Calibrate the axes before saving a project.".into()) };
    let mut pd = PlotData::new();
    let axes_id = pd.add_axes(axes.clone());
    let category_axis = session.category_axis();
    // A category axis is saved only when it has categories: an empty one is the default every figure has.
    let cat_id = (category_axis.get_category_count() > 0).then(|| pd.add_category_axis(category_axis.clone()));
    pd.set_heatmap_layer(session.heatmap_layer().cloned());
    pd.set_not_data_regions(&session.not_data_regions());
    pd.set_data_area(session.data_area());
    pd.size_key = session.size_key();
    pd.axis_names = session.axis_names();
    for ds in session.datasets() {
        let id = pd.add_dataset(ds.clone());
        pd.assign_series_axes(id, Some(axes_id));
        if let Some(c) = cat_id {
            pd.set_category_axis_for_dataset(id, Some(c));
        }
    }
    let stamp = stamp.cloned().unwrap_or_default();
    Ok(ProjectFile {
        image_data_url: image_data_url.into(),
        image_file_name: image_file_name.filter(|f| !f.is_empty()).map(str::to_string),
        plot_data: pd.serialize(None),
        app_version: non_empty(&stamp.app_version),
        saved_at: non_empty(&stamp.saved_at),
        measurements: measures.filter(|m| !m.measurements.is_empty()).map(|m| m.measurements.clone()),
        measure_scale: measures.and_then(|m| m.scale.clone()),
        provenance: provenance.filter(|p| has_provenance(p)).cloned(),
        source_document: source_document.cloned(),
    })
}

/// A Bar file whose every bar floats clear of a declared baseline is a Span chart saved under the wrong type, so it
/// opens as one: both ends are measured corners either way, so nothing in the record changes. Only when the
/// baseline was declared (an undeclared one cannot be tested against) and the bars are not stacked.
pub fn relabel_all_floating_bars_as_span(config_id: &str, axes: &AnyAxes, datasets: &[Dataset]) -> Option<(String, String)> {
    let AnyAxes::Bar(bar) = axes else { return None };
    if config_id != "bar" || bar.is_stacked() {
        return None;
    }
    let baseline = bar.get_baseline_value();
    let mut bars = 0;
    for ds in datasets {
        for tuple in ds.tuples_snapshot() {
            let Some(tuple) = tuple else { return None };
            let (Some(Some(first)), Some(Some(second))) = (tuple.first(), tuple.get(1)) else { continue };
            bars += 1;
            if !bar.has_declared_baseline() {
                continue;
            }
            let (Some(a), Some(b)) = (ds.get_pixel(*first), ds.get_pixel(*second)) else { return None };
            let end = |px: f64, py: f64| BarEnd { value: bar.pixel_to_data(px, py).first().copied().unwrap_or(f64::NAN), px, py };
            match bar_seating(end(a.x, a.y), end(b.x, b.y), baseline, bar) {
                Some(s) if !s.on_baseline => {}
                _ => return None,
            }
        }
    }
    if bars == 0 {
        return None;
    }
    Some((
        "span".into(),
        "Saved as a Bar chart, and every bar in it floats clear of the baseline - so it has opened as a Span chart, where both ends are reported as Min and Max. Nothing in the record changed: a span stores the same two measured corners a bar always did. If it really is a bar chart, its bars were captured clear of the baseline and would have to be recaptured from it.".into(),
    ))
}

/// The series whose slots are not exactly `expected` (trimmed, any case): they show their marks without the
/// type's overlay.
fn wrong_slots(datasets: &[Dataset], expected: &[&str]) -> usize {
    datasets
        .iter()
        .filter(|d| {
            let names = d.get_slot_names();
            names.len() != expected.len()
                || !names.iter().zip(expected).all(|(n, e)| js_lower(js_trim(n)) == js_lower(e))
        })
        .count()
}

fn js_trim(s: &str) -> &str {
    plottracer_core::model::math_functions::js::trim(s)
}

fn js_lower(s: &str) -> String {
    s.to_lowercase()
}

fn one_or_many(wrong: usize) -> (String, &'static str, &'static str) {
    if wrong == 1 {
        ("a series in it does".into(), "That series", "it holds")
    } else {
        (format!("{wrong} of its series do"), "Those series", "they hold")
    }
}

/// A candlestick file whose series do not carry the four marks a candle is drawn from.
pub fn candlestick_slot_notice(config_id: &str, datasets: &[Dataset]) -> Option<String> {
    if config_id != "candlestick" {
        return None;
    }
    let wrong = wrong_slots(datasets, &CANDLESTICK_SLOTS);
    if wrong == 0 {
        return None;
    }
    let (which, those, hold) = one_or_many(wrong);
    Some(format!(
        "This file says it is a candlestick chart, but {which} not carry the four marks a candle is made of ({}). {those} will show the marks {hold} but no candle overlay, and no direction can be read from the figure's color. The readings themselves are untouched.",
        CANDLESTICK_SLOTS.join(", ")
    ))
}

/// A box plot file whose series do not carry the five values a box is drawn from.
pub fn box_plot_slot_notice(config_id: &str, datasets: &[Dataset]) -> Option<String> {
    if config_id != "boxplot" {
        return None;
    }
    // the points beyond the whiskers are a series of their own
    let boxes: Vec<Dataset> = datasets.iter().filter(|d| d.get_slot_names() != OUTLIER_SLOTS.map(String::from)).cloned().collect();
    let wrong = wrong_slots(&boxes, &BOX_PLOT_SLOTS);
    if wrong == 0 {
        return None;
    }
    let (which, those, hold) = one_or_many(wrong);
    Some(format!(
        "This file says it is a box plot, but {which} not carry the five values a box is drawn from ({}). {those} will show the marks {hold} but no box overlay. The readings themselves are untouched.",
        BOX_PLOT_SLOTS.join(", ")
    ))
}

/// Marks held by a slotted series but filed under no datum: they would be invisible in the table and every export,
/// so the user is told rather than left to wonder (nothing is discarded).
pub fn orphaned_marks_notice(datasets: &[Dataset]) -> Option<String> {
    let mut orphaned = 0usize;
    for ds in datasets {
        if !ds.has_slots() {
            continue;
        }
        let filed: usize = ds.tuples_snapshot().iter().flatten().map(|t| t.iter().filter(|at| at.is_some()).count()).sum();
        let held = ds.get_count();
        if held > filed {
            orphaned += held - filed;
        }
    }
    if orphaned == 0 {
        return None;
    }
    let one = orphaned == 1;
    Some(format!(
        "{orphaned} measured {} in this file {} not filed under any of this graph type's values, so {} not appear in the table or in any export. That usually means the file names fewer values per datum than it holds marks for. Nothing has been changed or discarded.",
        if one { "mark" } else { "marks" },
        if one { "is" } else { "are" },
        if one { "it does" } else { "they do" }
    ))
}

/// A project as read: the model to load into the session, and what goes beside it.
#[derive(Debug, Clone)]
pub struct DeserializedProject {
    pub config_id: String,
    pub notice: Option<String>,
    pub axes: PlotAxes,
    pub datasets: Vec<Dataset>,
    pub category_axis: CategoryAxis,
    pub heatmap_layer: Option<HeatmapLayer>,
    pub not_data_regions: Vec<NotDataRegion>,
    pub data_area: Option<Rect>,
    pub size_key: Vec<KeyBubble>,
    pub axis_names: [Vec<String>; 2],
    pub image_data_url: String,
    pub image_file_name: Option<String>,
    pub measurements: Vec<Json>,
    pub measure_scale: Option<MeasureScale>,
    pub provenance: Provenance,
    pub app_version: Option<String>,
    pub saved_at: Option<String>,
    pub source_document: Option<SourceDocument>,
}

impl ProjectSession for DeserializedProject {
    fn plot_axes(&self) -> Option<&PlotAxes> {
        Some(&self.axes)
    }
    fn category_axis(&self) -> &CategoryAxis {
        &self.category_axis
    }
    fn heatmap_layer(&self) -> Option<&HeatmapLayer> {
        self.heatmap_layer.as_ref()
    }
    fn not_data_regions(&self) -> Vec<NotDataRegion> {
        self.not_data_regions.clone()
    }
    fn data_area(&self) -> Option<Rect> {
        self.data_area
    }
    fn size_key(&self) -> Vec<KeyBubble> {
        self.size_key.clone()
    }
    fn axis_names(&self) -> [Vec<String>; 2] {
        self.axis_names.clone()
    }
    fn datasets(&self) -> &[Dataset] {
        &self.datasets
    }
}

fn get<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match v {
        Some(Value::Object(m)) => m.get(key),
        _ => None,
    }
}

fn is_object(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_) | Value::Array(_)))
}

fn finite(v: Option<&Value>) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}

fn read_stamp(raw: &Value) -> ProjectStamp {
    let s = |k: &str| match raw.get(k) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };
    ProjectStamp { app_version: s("appVersion"), saved_at: s("savedAt") }
}

/// An interpolated point is derived from its anchors; with fewer than two anchors left (a hand edit of the file)
/// nothing derives it any more, so it is read as an ordinary measured point.
fn drop_orphaned_derived_role(ds: &mut Dataset) {
    let role = |p: &PixelMetadata| match p {
        PixelMetadata::Map(m) => m.get("role").cloned(),
        _ => None,
    };
    let anchors = ds.all_points().iter().filter(|p| role(&p.metadata) == Some(Value::String("anchor".into()))).count();
    if anchors >= 2 {
        return;
    }
    let changes: Vec<(usize, PixelMetadata)> = ds
        .all_points()
        .iter()
        .enumerate()
        .filter(|(_, p)| role(&p.metadata) == Some(Value::String("interpolated".into())))
        .map(|(i, p)| {
            let PixelMetadata::Map(m) = &p.metadata else { unreachable!() };
            let mut rest = m.clone();
            rest.shift_remove("role");
            (i, if rest.is_empty() { PixelMetadata::Null } else { PixelMetadata::Map(rest) })
        })
        .collect();
    for (i, m) in changes {
        ds.set_point_metadata(i as i64, m);
    }
}

fn point_from(raw: Option<&Value>) -> Option<(f64, f64)> {
    let Some(Value::Object(m)) = raw else { return None };
    Some((finite(m.get("x"))?, finite(m.get("y"))?))
}

fn point_json((x, y): (f64, f64)) -> Json {
    Json::Obj(vec![("x".into(), Json::Num(x)), ("y".into(), Json::Num(y))])
}

/// A measurement is kept only if its geometry can be drawn: an id, a tool this build records, and at least one
/// finite point. A missing label anchor falls back to the first point and a missing label to empty.
fn read_measurement_geometry(raw: &Value) -> Option<Json> {
    let Value::Object(m) = raw else { return None };
    match m.get("id") {
        Some(Value::String(s)) if !s.is_empty() => {}
        _ => return None,
    }
    match m.get("tool") {
        Some(Value::String(t)) if RECORDED_MEASURE_TOOLS.contains(&t.as_str()) => {}
        _ => return None,
    }
    let Some(Value::Array(points)) = m.get("points") else { return None };
    if points.is_empty() {
        return None;
    }
    let read: Vec<(f64, f64)> = points.iter().map(|p| point_from(Some(p))).collect::<Option<_>>()?;
    let mut out = Json::from_map(m);
    out.set("points", Json::Arr(read.iter().copied().map(point_json).collect()));
    out.set("labelAt", point_json(point_from(m.get("labelAt")).unwrap_or(read[0])));
    let label = match m.get("label") {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    out.set("label", Json::Str(label));
    Some(out)
}

/// A colour outside 0..255 (or not three numbers) is dropped, and the measurement draws in the default colour.
fn read_measurement(mut m: Json, raw: &Value) -> Json {
    let usable = match raw.get("rgb") {
        Some(Value::Array(c)) => c.len() == 3 && c.iter().all(|c| finite(Some(c)).is_some_and(|c| (0.0..=255.0).contains(&c))),
        _ => false,
    };
    if !usable {
        if let Json::Obj(entries) = &mut m {
            entries.retain(|(k, _)| k != "rgb");
        }
    }
    m
}

fn read_measure_scale(raw: Option<&Value>) -> Option<MeasureScale> {
    let Some(Value::Object(m)) = raw else { return None };
    let unit_per_px = finite(m.get("unitPerPx")).filter(|&u| u > 0.0)?;
    let unit = match m.get("unit") {
        Some(Value::String(s)) => s.clone(),
        _ => "unit".into(),
    };
    Some(MeasureScale { unit_per_px, unit })
}

fn is_valid_crop(c: &Value) -> bool {
    let Value::Object(m) = c else { return false };
    if finite(m.get("fromWidth")).is_none() || finite(m.get("fromHeight")).is_none() {
        return false;
    }
    let Some(r @ (Value::Object(_) | Value::Array(_))) = m.get("rect") else { return false };
    ["x", "y", "width", "height"].iter().all(|k| finite(get(Some(r), k)).is_some())
}

fn is_valid_edit(e: &Value) -> bool {
    let Value::Object(m) = e else { return false };
    let sized = finite(m.get("fromWidth")).is_some() && finite(m.get("fromHeight")).is_some();
    match m.get("kind").and_then(Value::as_str) {
        Some("crop") => is_valid_crop(e),
        Some("rotate-cw" | "rotate-ccw" | "flip-h" | "flip-v") => sized,
        Some("rotate") => sized && finite(m.get("deg")).is_some(),
        _ => false,
    }
}

/// Provenance as read: anything unrecognized is dropped rather than failing the load. Files from before image
/// edits were recorded carry `crops`, which read as crop edits.
pub fn read_provenance(raw: Option<&Value>) -> Provenance {
    let mut out = Provenance::default();
    if !is_object(raw) {
        return out;
    }
    let src = get(raw, "source");
    if is_object(src) {
        let mut s = ProvenanceSource::default();
        if let Some(Value::String(n)) = get(src, "name") {
            s.name = Some(n.clone());
        }
        s.page = finite(get(src, "page"));
        if let Some(Value::Array(t)) = get(src, "pageTransform") {
            if t.len() == 6 && t.iter().all(|v| finite(Some(v)).is_some()) {
                let v: Vec<f64> = t.iter().map(|v| v.as_f64().unwrap()).collect();
                s.page_transform = Some([v[0], v[1], v[2], v[3], v[4], v[5]]);
            }
        }
        if s.name.is_some() || s.page.is_some() {
            out.source = Some(s);
        }
    }
    let edits: Vec<Json> = match (get(raw, "edits"), get(raw, "crops")) {
        (Some(Value::Array(e)), _) => e.iter().filter(|e| is_valid_edit(e)).map(Json::from_value).collect(),
        (_, Some(Value::Array(c))) => c
            .iter()
            .filter(|c| is_valid_crop(c))
            .map(|c| {
                Json::Obj(vec![
                    ("kind".into(), Json::Str("crop".into())),
                    ("fromWidth".into(), Json::from_value(&c["fromWidth"])),
                    ("fromHeight".into(), Json::from_value(&c["fromHeight"])),
                    ("rect".into(), Json::from_value(&c["rect"])),
                ])
            })
            .collect(),
        _ => Vec::new(),
    };
    if !edits.is_empty() {
        out.edits = Some(edits);
    }
    out
}

/// Reads a single-figure project. `clock` places a bare-time calibration value on today's date.
pub fn deserialize_project(raw: &Value, clock: &Clock) -> Result<DeserializedProject, String> {
    if !is_object(Some(raw)) {
        return Err("Not a valid project file.".into());
    }
    let data = Some(raw);
    let image = get(data, "image");
    let plot = get(data, "plotData");
    let marker_ok = finite(get(data, "plotTracerProject")) == Some(1.0);
    if !marker_ok || !js_truthy(plot) || !js_truthy(get(image, "dataURL")) {
        return Err("Not a valid PlotTracer project file.".into());
    }
    let axes_entry = match get(plot, "axesColl") {
        Some(Value::Array(a)) => a.first(),
        Some(Value::Object(m)) => m.get("0"),
        _ => None,
    };
    let axes_type = get(axes_entry, "type").filter(|t| js_truthy(Some(t)));
    let base = match axes_type {
        Some(Value::String(t)) => axes_type_to_config_id(t),
        _ => None,
    };
    let Some(base) = base else {
        return Err(match axes_type {
            Some(t) => format!("Unsupported axes type in project file: {}", js_string(Some(t))),
            None => "Project file has no calibrated axes.".into(),
        });
    };
    // The graph type the file declares stands only if it is built on the axes the file carries.
    let kind_of = |id: &str| config_by_id(id).map(|c| c.axes_kind);
    let declared = match get(get(axes_entry, "metadata"), GRAPH_TYPE_METADATA_KEY) {
        Some(Value::String(g)) if !g.is_empty() => Some(g.clone()),
        _ => None,
    };
    let declared_fits = declared.as_ref().is_some_and(|d| kind_of(d) == kind_of(base));
    let config_id = if declared_fits { declared.clone().unwrap() } else { base.to_string() };
    let type_mismatch = declared.as_ref().filter(|_| !declared_fits).map(|d| {
        format!(
            "This file says it is a {d} chart, but the calibration it carries is {}, which that type is not built on. It has been opened as {base} - the type its own calibration describes. Every reading in the file is intact.",
            js_string(axes_type)
        )
    });

    let mut pd = PlotData::new();
    if pd.deserialize(plot.expect("truthy"), clock) == DeserializeResult::Failed {
        return Err("Failed to parse project data.".into());
    }
    let axes = pd.axes_list().first().map(|(id, a)| (*id, a.clone()));
    let all = pd.all_series();
    // Only the series measured against the first axes open: reading another axes' series against these would
    // report numbers the file does not contain.
    let mut datasets: Vec<Dataset> = all
        .iter()
        .filter(|(id, _)| match pd.axes_of_series(*id) {
            None | Some(None) => true,
            Some(Some(a)) => axes.as_ref().is_some_and(|(first, _)| *first == a),
        })
        .map(|(_, d)| d.clone())
        .collect();
    let held_back = all.len() - datasets.len();
    let Some((_, axes)) = axes.filter(|_| !datasets.is_empty()) else {
        return Err("Project file has no calibrated axes or dataset.".into());
    };
    for ds in &mut datasets {
        drop_orphaned_derived_role(ds);
    }
    let relabel = relabel_all_floating_bars_as_span(&config_id, &axes.axes, &datasets);
    let final_id = relabel.as_ref().map_or(config_id.clone(), |(id, _)| id.clone());
    let slot_notice = candlestick_slot_notice(&final_id, &datasets).or_else(|| box_plot_slot_notice(&final_id, &datasets));
    let orphan_notice = orphaned_marks_notice(&datasets);
    let extra_axes = (held_back > 0).then(|| {
        let one = held_back == 1;
        format!(
            "This file holds more than one set of calibrated axes. {} measured against a different one and {} not been opened - reading {} against these axes would report numbers the file does not contain. Nothing in the file has been changed.",
            if one { "One series is".to_string() } else { format!("{held_back} series are") },
            if one { "has" } else { "have" },
            if one { "it" } else { "them" }
        )
    });
    let notices: Vec<String> =
        [type_mismatch, relabel.map(|(_, n)| n), extra_axes, slot_notice, orphan_notice].into_iter().flatten().collect();

    let measurements = match get(data, "measurements") {
        Some(Value::Array(ms)) => {
            ms.iter().filter_map(|m| read_measurement_geometry(m).map(|g| read_measurement(g, m))).collect()
        }
        _ => Vec::new(),
    };
    let stamp = read_stamp(raw);
    Ok(DeserializedProject {
        config_id: final_id,
        notice: (!notices.is_empty()).then(|| notices.join(" ")),
        axes,
        datasets,
        category_axis: pd.get_category_axis_coll().first().map(|(_, c)| c.clone()).unwrap_or_default(),
        heatmap_layer: pd.get_heatmap_layer().cloned(),
        not_data_regions: pd.get_not_data_regions(),
        data_area: pd.get_data_area(),
        size_key: pd.size_key.clone(),
        axis_names: pd.axis_names.clone(),
        image_data_url: js_string(get(image, "dataURL")),
        image_file_name: get(image, "fileName").and_then(Value::as_str).map(str::to_string),
        measurements,
        measure_scale: read_measure_scale(get(data, "measureScale")),
        provenance: read_provenance(get(data, "provenance")),
        app_version: stamp.app_version,
        saved_at: stamp.saved_at,
        source_document: None,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Multi-figure projects: one file for every figure of a source document.

/// The document a figure was captured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FigureSource {
    /// The project's own, `source_document`, where the figure says it came from one.
    #[default]
    Projects,
    /// Another, by its place among `other_sources`: two PDFs can stand in one project.
    Other(usize),
    /// It came from a document that is not in the project.
    Missing,
}

impl FigureSource {
    /// Nothing is written for the project's own, as before there were others. 0 is none, 1 the first of the others.
    fn number(self) -> Option<f64> {
        match self {
            Self::Projects => None,
            Self::Other(i) => Some(i as f64 + 1.0),
            Self::Missing => Some(0.0),
        }
    }

    fn read(v: Option<&Value>) -> Self {
        match v {
            None => Self::Projects,
            Some(v) => v.as_u64().and_then(|n| usize::try_from(n).ok()?.checked_sub(1)).map_or(Self::Missing, Self::Other),
        }
    }
}

/// One figure of a multi-figure project, as written.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureFile {
    pub name: String,
    pub image_data_url: String,
    pub image_file_name: Option<String>,
    pub plot_data: Json,
    pub measurements: Option<Vec<Json>>,
    pub measure_scale: Option<MeasureScale>,
    pub provenance: Option<Provenance>,
    pub graph: Option<GraphPlace>,
    pub source: FigureSource,
}

impl FigureFile {
    pub fn to_json(&self) -> Json {
        let mut o = Json::Obj(vec![
            ("name".into(), Json::Str(self.name.clone())),
            ("image".into(), image_json(&self.image_data_url, self.image_file_name.as_deref())),
            ("plotData".into(), self.plot_data.clone()),
        ]);
        if let Some(m) = &self.measurements {
            o.set("measurements", Json::Arr(m.clone()));
        }
        if let Some(s) = &self.measure_scale {
            o.set("measureScale", s.to_json());
        }
        if let Some(p) = &self.provenance {
            o.set("provenance", p.to_json());
        }
        if let Some(g) = &self.graph {
            o.set("graph", g.to_json());
        }
        if let Some(n) = self.source.number() {
            o.set("sourceDocument", Json::Num(n));
        }
        o
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MultiFigureProjectFile {
    pub figures: Vec<FigureFile>,
    /// A number as the TypeScript has it; a file may hold any.
    pub active_figure: f64,
    pub app_version: Option<String>,
    pub saved_at: Option<String>,
    pub source_document: Option<SourceDocument>,
    /// The documents of the figures that did not come from `source_document`.
    pub other_sources: Vec<SourceDocument>,
}

impl MultiFigureProjectFile {
    /// As written, without the source document (see [`ProjectFile::to_json`]).
    pub fn to_json(&self) -> Json {
        let mut o = Json::Obj(vec![
            ("plotTracerProject".into(), Json::Num(1.0)),
            ("figures".into(), Json::Arr(self.figures.iter().map(FigureFile::to_json).collect())),
            ("activeFigure".into(), Json::Num(self.active_figure)),
        ]);
        if let Some(v) = &self.app_version {
            o.set("appVersion", Json::Str(v.clone()));
        }
        if let Some(v) = &self.saved_at {
            o.set("savedAt", Json::Str(v.clone()));
        }
        o
    }
}

/// One figure to save.
pub struct FigureToSave<'a> {
    pub name: String,
    pub session: &'a dyn ProjectSession,
    pub image_data_url: String,
    pub image_file_name: Option<String>,
    pub measures: Option<Measures>,
    pub provenance: Option<Provenance>,
    /// Set where the figure is one graph of several on one picture.
    pub graph: Option<GraphPlace>,
    pub source: FigureSource,
}

#[derive(Debug, Clone)]
pub struct DeserializedFigure {
    pub name: String,
    pub graph: Option<GraphPlace>,
    pub source: FigureSource,
    pub project: DeserializedProject,
}

#[derive(Debug, Clone)]
pub struct DeserializedMultiFigureProject {
    pub figures: Vec<DeserializedFigure>,
    pub active_figure: f64,
    pub app_version: Option<String>,
    pub saved_at: Option<String>,
    pub source_document: Option<SourceDocument>,
    /// One for each the file names, `None` where its bytes are not in it.
    pub other_sources: Vec<Option<SourceDocument>>,
}

pub fn is_multi_figure_project(raw: &Value) -> bool {
    matches!(raw.get("figures"), Some(Value::Array(_)))
}

pub fn serialize_multi_figure_project(
    figures: &[FigureToSave],
    active_figure: f64,
    source_document: Option<&SourceDocument>,
    stamp: Option<&ProjectStamp>,
) -> Result<MultiFigureProjectFile, String> {
    if figures.is_empty() {
        return Err("No figures to save.".into());
    }
    let mut out = Vec::new();
    for f in figures {
        let single = serialize_project(
            f.session,
            &f.image_data_url,
            f.image_file_name.as_deref(),
            f.measures.as_ref(),
            f.provenance.as_ref(),
            None,
            None,
        )
        .map_err(|e| format!("Can't save \"{}\" - {e}", f.name))?;
        out.push(FigureFile {
            name: f.name.clone(),
            image_data_url: single.image_data_url,
            image_file_name: single.image_file_name,
            plot_data: single.plot_data,
            measurements: single.measurements,
            measure_scale: single.measure_scale,
            provenance: single.provenance,
            graph: f.graph.clone(),
            source: f.source,
        });
    }
    let active = if active_figure >= 0.0 && active_figure < out.len() as f64 { active_figure } else { 0.0 };
    let stamp = stamp.cloned().unwrap_or_default();
    Ok(MultiFigureProjectFile {
        figures: out,
        active_figure: active,
        app_version: non_empty(&stamp.app_version),
        saved_at: non_empty(&stamp.saved_at),
        source_document: source_document.cloned(),
        other_sources: Vec::new(),
    })
}

pub fn deserialize_multi_figure_project(raw: &Value, clock: &Clock) -> Result<DeserializedMultiFigureProject, String> {
    if !is_object(Some(raw)) {
        return Err("Not a valid project file.".into());
    }
    let figs = match raw.get("figures") {
        Some(Value::Array(f)) if finite(raw.get("plotTracerProject")) == Some(1.0) && !f.is_empty() => f,
        _ => return Err("Not a valid multi-figure PlotTracer project.".into()),
    };
    let mut figures: Vec<DeserializedFigure> = Vec::new();
    for f in figs {
        let mut single = Map::new();
        single.insert("plotTracerProject".into(), Value::from(1));
        for k in ["image", "plotData", "measurements", "measureScale", "provenance"] {
            if let Some(v) = get(Some(f), k) {
                single.insert(k.into(), v.clone());
            }
        }
        let name = match get(Some(f), "name") {
            Some(Value::String(n)) if !n.is_empty() => Some(n.clone()),
            _ => None,
        };
        let project = deserialize_project(&Value::Object(single), clock)
            .map_err(|e| format!("Figure \"{}\" - {e}", name.clone().unwrap_or_else(|| "?".into())))?;
        let name = name.unwrap_or_else(|| format!("Figure {}", figures.len() + 1));
        figures.push(DeserializedFigure { name, graph: GraphPlace::from_value(get(Some(f), "graph")), source: FigureSource::read(get(Some(f), "sourceDocument")), project });
    }
    let active = finite(raw.get("activeFigure")).filter(|&a| a >= 0.0 && a < figures.len() as f64).unwrap_or(0.0);
    let stamp = read_stamp(raw);
    Ok(DeserializedMultiFigureProject {
        figures,
        active_figure: active,
        app_version: stamp.app_version,
        saved_at: stamp.saved_at,
        source_document: None,
        other_sources: Vec::new(),
    })
}
