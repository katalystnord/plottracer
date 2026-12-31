mod common;
use common::*;
use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_core::algorithms::histogram::HistogramBin;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::dataset::{Dataset, PixelMetadata};
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::export_precision::PrecisionMode;
use plottracer_core::model::export_values::ExportValue;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::axes_type_configs::DataPointView;
use plottracer_engine::contour_level::{ContourLevel, ContourLevelSource};
use plottracer_engine::csv_export::*;
use plottracer_engine::error_relation::ErrorRelation;
use plottracer_engine::export_assembly::*;
use plottracer_engine::spreadsheet_model::{DatasetInfo, ErrorColumn};
use plottracer_engine::table_formats::{Cell, TableSection};
use serde_json::{json, Value};

fn s(v: &Value) -> String {
    v.as_str().unwrap().to_string()
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(s).collect()
}
fn onum(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}
fn per<T>(v: &Value, f: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn opt_rows(v: &Value) -> Vec<Vec<Option<f64>>> {
    per(v, |r| per(r, onum))
}
fn error_role(v: &Value) -> ErrorRole {
    match v.as_str().unwrap() {
        "upper" => ErrorRole::Upper,
        "lower" => ErrorRole::Lower,
        "left" => ErrorRole::Left,
        _ => ErrorRole::Right,
    }
}

fn axes_of(spec: &Value) -> XYAxes {
    let mut cal = Calibration::new(Some(2));
    for p in spec["calib"].as_array().unwrap() {
        let st = |k: usize| Some(CalValue::Str(s(&p[k])));
        cal.add_point(num(&p[0]), num(&p[1]), st(2), st(3), None);
    }
    let mut axes = XYAxes::new();
    axes.calibrate(&cal, spec["logX"].as_bool().unwrap(), spec["logY"].as_bool().unwrap(), false, &EPOCH_UTC);
    axes
}

fn tag(c: &Cell) -> Value {
    match c {
        Cell::Num(n) => json!({ "n": enc(*n) }),
        Cell::Text(t) => json!({ "s": t }),
    }
}
fn tag_section(sec: &TableSection) -> Value {
    let mut m = serde_json::Map::new();
    if let Some(t) = &sec.title {
        m.insert("title".into(), json!(t));
    }
    m.insert("header".into(), Value::Array(sec.header.iter().map(tag).collect()));
    m.insert("rows".into(), Value::Array(sec.rows.iter().map(|r| Value::Array(r.iter().map(tag).collect())).collect()));
    Value::Object(m)
}

fn export_rows(v: &Value) -> Vec<ExportRow> {
    per(v, |r| ExportRow {
        px: num(&r["px"]),
        py: num(&r["py"]),
        values: per(&r["values"], |x| match x {
            Value::Null => ExportValue::Null,
            Value::String(t) if !["NaN", "Infinity", "-Infinity"].contains(&t.as_str()) => ExportValue::Text(t.clone()),
            _ => ExportValue::Num(num(x)),
        }),
        role: r.get("role").map(|x| PointRole::from_str(x.as_str().unwrap()).unwrap()),
        supplied: r.get("supplied").map(|x| per(x, |f| f.as_u64().unwrap() as usize)),
    })
}
fn tuple_rows(v: &Value) -> Vec<TupleRow> {
    per(v, |r| TupleRow {
            as_printed: false,
        tuple_index: r["tupleIndex"].as_u64().unwrap() as usize,
        label: s(&r["label"]),
        points: per(&r["points"], |p| (!p.is_null()).then(|| DataPointView { px: num(&p["px"]), py: num(&p["py"]), data: Some(per(&p["data"], num)) })),
        derived: onum(&r["derived"]),
        cells: per(&r["cells"], onum),
        interval: None,
        position: onum(&r["position"]),
        position_frame: PositionFrame::from_str(r["positionFrame"].as_str().unwrap()).unwrap(),
        position_span: (!r["positionSpan"].is_null()).then(|| (num(&r["positionSpan"][0]), num(&r["positionSpan"][1]))),
        position_half_step: r.get("positionHalfStep").and_then(onum),
    })
}

/// The recorded session.
struct Canned {
    s: Value,
    datasets: Vec<Dataset>,
}
fn p(m: PrecisionMode) -> &'static str {
    if m == PrecisionMode::Full { "full" } else { "auto" }
}
impl ExportSession for Canned {
    fn export_fields(&self) -> Vec<String> {
        strs(&self.s["fields"])
    }
    fn export_rows(&self, i: usize, m: PrecisionMode) -> Vec<ExportRow> {
        export_rows(&self.s["exportRows"][p(m)][i])
    }
    fn active_dataset_index(&self) -> usize {
        self.s["activeIndex"].as_u64().unwrap() as usize
    }
    fn dataset_infos(&self) -> Vec<DatasetInfo> {
        per(&self.s["infos"], |d| DatasetInfo {
            index: d["index"].as_u64().unwrap() as usize,
            name: s(&d["name"]),
            color: [1.0, 2.0, 3.0],
            point_count: 0,
            active: d["active"].as_bool().unwrap(),
        })
    }
    fn datasets(&self) -> &[Dataset] {
        &self.datasets
    }
    fn error_relation(&self, i: usize) -> Option<ErrorRelation> {
        let r = &self.s["relations"][i];
        (!r.is_null()).then(|| ErrorRelation { role: error_role(&r["role"]), of: s(&r["of"]) })
    }
    fn error_cap_deltas(&self, i: usize, m: PrecisionMode) -> Vec<Option<f64>> {
        per(&self.s["capDeltas"][p(m)][i], onum)
    }
    fn export_shape(&self) -> ExportShape {
        match self.s["shape"].as_str().unwrap() {
            "tuples" => ExportShape::Tuples,
            "bins" => ExportShape::Bins,
            "heatmap" => ExportShape::Heatmap,
            "contour" => ExportShape::Contour,
            _ => ExportShape::Flat,
        }
    }
    fn histogram_bins(&self) -> Vec<Option<HistogramBin>> {
        per(&self.s["bins"], |b| {
            (!b.is_null()).then(|| HistogramBin { bin_start: num(&b["binStart"]), bin_end: num(&b["binEnd"]), value: num(&b["value"]), value_err: b.get("valueErr").map(num) })
        })
    }
    fn tuple_rows(&self, i: Option<usize>) -> Vec<TupleRow> {
        tuple_rows(i.map_or(&self.s["activeTupleRows"], |i| &self.s["tupleRows"][i]))
    }
    fn slot_names(&self, i: Option<usize>) -> Vec<String> {
        strs(i.map_or(&self.s["activeSlots"], |i| &self.s["slots"][i]))
    }
    fn value_columns(&self, i: Option<usize>) -> Vec<String> {
        strs(i.map_or(&self.s["activeValueColumns"], |i| &self.s["valueColumns"][i]))
    }
    fn derived_tuple_label(&self) -> Option<String> {
        self.s["derivedLabel"].as_str().map(str::to_string)
    }
    fn interval_slots(&self) -> Option<[String; 2]> {
        let v = &self.s["intervalSlots"];
        (!v.is_null()).then(|| [s(&v[0]), s(&v[1])])
    }
    fn measured_from_figure_origin(&self) -> bool {
        self.s["mfo"].as_bool().unwrap()
    }
    fn error_columns(&self, i: usize) -> Vec<ErrorColumn> {
        per(&self.s["errorColumns"][i], |c| ErrorColumn { role: error_role(&c["role"]), value_index: 1, label: s(&c["label"]) })
    }
    fn error_rows(&self, i: usize, m: PrecisionMode) -> Vec<Vec<Option<f64>>> {
        opt_rows(&self.s["errorRows"][p(m)][i])
    }
    fn error_delta_rows(&self, i: usize, m: PrecisionMode) -> Vec<Vec<Option<f64>>> {
        opt_rows(&self.s["errorDeltaRows"][p(m)][i])
    }
    fn error_rows_by_tuple(&self, i: usize, m: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>> {
        per(&self.s["errorRowsByTuple"][p(m)][i], |r| (!r.is_null()).then(|| per(r, onum)))
    }
    fn error_delta_rows_by_tuple(&self, i: usize, m: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>> {
        per(&self.s["errorDeltaRowsByTuple"][p(m)][i], |r| (!r.is_null()).then(|| per(r, onum)))
    }
    fn contour_level(&self, i: usize) -> Option<ContourLevel> {
        let l = &self.s["contourLevels"][i];
        (!l.is_null()).then(|| ContourLevel {
            value: num(&l["value"]),
            source: match l["source"].as_str().unwrap() {
                "typed" => ContourLevelSource::Typed,
                "label" => ContourLevelSource::Label,
                "key" => ContourLevelSource::Key,
                _ => ContourLevelSource::Interpolated,
            },
        })
    }
}

fn canned(spec: &Value) -> Canned {
    let datasets = per(&spec["datasets"], |d| {
        let mut ds = Dataset::new(None);
        for px in d["pixels"].as_array().unwrap() {
            ds.add_pixel(num(&px[0]), num(&px[1]), PixelMetadata::Absent);
        }
        ds.set_metadata(d["meta"].as_object().unwrap().clone());
        ds
    });
    Canned { s: spec.clone(), datasets }
}
fn precision(v: &Value) -> PrecisionMode {
    if v == "full" { PrecisionMode::Full } else { PrecisionMode::Auto }
}
fn scope(v: &Value) -> ExportScope {
    if v == "all" { ExportScope::All } else { ExportScope::Active }
}
fn error_json(e: Option<SeriesErrorColumns>) -> Value {
    let rows = |r: &[Vec<Option<f64>>]| Value::Array(r.iter().map(|x| Value::Array(x.iter().map(|y| y.map_or(Value::Null, enc)).collect())).collect());
    e.map_or(Value::Null, |e| json!({ "labels": e.labels, "values": rows(&e.values), "deltas": rows(&e.deltas) }))
}

#[test]
fn matches_the_typescript() {
    replay("engine_export_assembly", 0.0, |c| {
        let i = &c.input;
        let session = canned(&i[0]);
        Some(match c.fn_name.as_str() {
            "buildExport" => {
                let o = &i[1];
                let axes = AnyAxes::XY(axes_of(&i[0]["axes"]));
                let measures: Vec<MeasurementCsvRow> = per(&o["measures"], |m| MeasurementCsvRow {
                    range: None,
                    tool: s(&m["tool"]),
                    value: onum(&m["value"]),
                    unit: s(&m["unit"]),
                    colour: m.get("colour").map(s),
                });
                let cells: Option<Vec<HeatmapExportCell>> = (!o["heatmapCells"].is_null()).then(|| {
                    per(&o["heatmapCells"], |c| HeatmapExportCell {
                        range: None,
                        col: num(&c["col"]),
                        row: num(&c["row"]),
                        x_min: num(&c["xMin"]),
                        x_max: num(&c["xMax"]),
                        y_min: num(&c["yMin"]),
                        y_max: num(&c["yMax"]),
                        x_centre: num(&c["xCentre"]),
                        y_centre: num(&c["yCentre"]),
                        value: onum(&c["value"]),
                        uniformity: num(&c["uniformity"]),
                        source: None,
                        x_label: c.get("xLabel").map(s),
                        y_label: None,
                        x_is_category: None,
                        y_is_category: None,
                    })
                });
                let key = (!o["heatmapKey"].is_null()).then(|| {
                    let k = &o["heatmapKey"];
                    HeatmapKeyExport { from: num(&k["from"]), to: num(&k["to"]), log: k["log"].as_bool().unwrap(), half_step: k.get("halfStep").map(num), edges: vec![] }
                });
                let input = ExportAssemblyInput {
                    session: &session,
                    axes: &axes,
                    config_id: o["configId"].as_str().unwrap(),
                    scope: scope(&o["scope"]),
                    precision: precision(&o["precision"]),
                    measures: &measures,
                    heatmap_cells: cells.as_deref(),
                    heatmap_key: key.as_ref(),
                    common_x: None,
                };
                json!({
                    "sections": build_export_sections(&input).iter().map(tag_section).collect::<Vec<_>>(),
                    "json": build_export_json(&input),
                })
            }
            "exportHoldsAllWork" => json!(export_holds_all_work(&session, scope(&i[1]), i[2].as_u64().unwrap() as usize)),
            "errorColumnsFor" => error_json(error_columns_for(&session, i[1].as_u64().unwrap() as usize, precision(&i[2]))),
            "errorColumnsByTuple" => error_json(error_columns_by_tuple(&session, i[1].as_u64().unwrap() as usize, precision(&i[2]))),
            "contourSection" => tag_section(&contour_section(&session, scope(&i[1]), precision(&i[2]))),
            _ => return None,
        })
    });
}
