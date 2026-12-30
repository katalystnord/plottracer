mod common;
use common::*;
use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_core::algorithms::geometry::{GeometryPerPoint, GeometryResult};
use plottracer_core::algorithms::histogram::HistogramBin;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::export_precision::{ValueRounder, FULL_PRECISION_ROUNDER};
use plottracer_core::model::export_values::ExportValue;
use plottracer_engine::axes_type_configs::DataPointView;
use plottracer_engine::csv_export::*;
use plottracer_engine::error_relation::ErrorRelation;
use plottracer_engine::table_formats::{Cell, TableSection};
use serde_json::{json, Value};

fn undef(v: &Value) -> bool {
    v.is_null() || v == "__undefined__"
}
fn s(v: &Value) -> String {
    v.as_str().unwrap().to_string()
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(s).collect()
}
fn onum(v: &Value) -> Option<f64> {
    if undef(v) { None } else { Some(num(v)) }
}
fn ostr(v: Option<&Value>) -> Option<String> {
    v.filter(|x| !undef(x)).map(s)
}
fn obool(v: Option<&Value>) -> Option<bool> {
    v.and_then(Value::as_bool)
}

/// An XY axes for a rounder spec (None for 'full').
fn axes_of(spec: &Value) -> Option<XYAxes> {
    if spec == "full" {
        return None;
    }
    let mut cal = Calibration::new(Some(2));
    for p in spec["calib"].as_array().unwrap() {
        let st = |k: usize| Some(CalValue::Str(s(&p[k])));
        cal.add_point(num(&p[0]), num(&p[1]), st(2), st(3), None);
    }
    let mut axes = XYAxes::new();
    axes.calibrate(&cal, spec["logX"].as_bool().unwrap(), spec["logY"].as_bool().unwrap(), false, &EPOCH_UTC);
    Some(axes)
}
fn rounder(axes: &Option<XYAxes>) -> ValueRounder<'_> {
    match axes {
        None => FULL_PRECISION_ROUNDER,
        Some(a) => ValueRounder::Auto(a),
    }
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

fn export_value(v: &Value) -> ExportValue {
    if v.is_null() {
        ExportValue::Null
    } else if let Some(t) = v.get("s") {
        ExportValue::Text(s(t))
    } else {
        ExportValue::Num(num(&v["n"]))
    }
}
fn export_rows(v: &Value) -> Vec<ExportRow> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| ExportRow {
            px: num(&r["px"]),
            py: num(&r["py"]),
            values: r["values"].as_array().unwrap().iter().map(export_value).collect(),
            role: r.get("role").map(|x| PointRole::from_str(x.as_str().unwrap()).unwrap()),
            supplied: r.get("supplied").map(|x| x.as_array().unwrap().iter().map(|f| f.as_u64().unwrap() as usize).collect()),
        })
        .collect()
}
fn opt_rows(v: &Value) -> Vec<Vec<Option<f64>>> {
    v.as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(onum).collect()).collect()
}
fn error(v: &Value) -> Option<SeriesErrorColumns> {
    if undef(v) {
        return None;
    }
    Some(SeriesErrorColumns { labels: strs(&v["labels"]), values: opt_rows(&v["values"]), deltas: opt_rows(&v["deltas"]) })
}
fn tuple_rows(v: &Value) -> Vec<TupleRow> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|r| TupleRow {
            as_printed: false,
            tuple_index: r["tupleIndex"].as_u64().unwrap() as usize,
            label: s(&r["label"]),
            points: r["points"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    (!p.is_null()).then(|| DataPointView {
                        px: num(&p["px"]),
                        py: num(&p["py"]),
                        data: (!p["data"].is_null()).then(|| p["data"].as_array().unwrap().iter().map(num).collect()),
                    })
                })
                .collect(),
            derived: onum(&r["derived"]),
            cells: r["cells"].as_array().unwrap().iter().map(onum).collect(),
            interval: (!r["interval"].is_null()).then(|| (num(&r["interval"]["min"]), num(&r["interval"]["max"]))),
            position: onum(&r["position"]),
            position_frame: PositionFrame::from_str(r["positionFrame"].as_str().unwrap()).unwrap(),
            position_span: (!r["positionSpan"].is_null()).then(|| (num(&r["positionSpan"][0]), num(&r["positionSpan"][1]))),
            position_half_step: r.get("positionHalfStep").and_then(onum),
        })
        .collect()
}
fn bins(v: &Value) -> Vec<Option<HistogramBin>> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (!b.is_null()).then(|| HistogramBin {
                bin_start: num(&b["binStart"]),
                bin_end: num(&b["binEnd"]),
                value: num(&b["value"]),
                value_err: b.get("valueErr").map(num),
            })
        })
        .collect()
}
fn source(v: Option<&Value>) -> Option<HeatmapValueSource> {
    v.map(|x| match x.as_str().unwrap() {
        "colour" => HeatmapValueSource::Colour,
        "user" => HeatmapValueSource::User,
        "ocr" => HeatmapValueSource::Ocr,
        other => panic!("{other}"),
    })
}
fn cells(v: &Value) -> Vec<HeatmapExportCell> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|c| HeatmapExportCell {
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
            source: source(c.get("source")),
            x_label: ostr(c.get("xLabel")),
            y_label: ostr(c.get("yLabel")),
            x_is_category: obool(c.get("xIsCategory")),
            y_is_category: obool(c.get("yIsCategory")),
        })
        .collect()
}
fn key(v: &Value) -> Option<HeatmapKeyExport> {
    (!undef(v)).then(|| HeatmapKeyExport { from: num(&v["from"]), to: num(&v["to"]), log: v["log"].as_bool().unwrap(), half_step: v.get("halfStep").map(num), edges: vec![] })
}
fn measures(v: &Value) -> Vec<MeasurementCsvRow> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|m| MeasurementCsvRow { range: None, tool: s(&m["tool"]), value: onum(&m["value"]), unit: s(&m["unit"]), colour: ostr(m.get("colour")) })
        .collect()
}
fn geometry(v: &Value) -> GeometryResult {
    GeometryResult {
        arc_length: num(&v["arcLength"]),
        area: num(&v["area"]),
        area_label: if v["areaLabel"] == "Enclosed area" { "Enclosed area" } else { "Area under curve" },
        per_point: v["perPoint"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| GeometryPerPoint { x: num(&p["x"]), y: num(&p["y"]), cumulative_length: num(&p["cumulativeLength"]), curvature: num(&p["curvature"]) })
            .collect(),
        max_curvature: (num(&v["maxCurvature"]["value"]), v["maxCurvature"]["index"].as_u64().unwrap() as usize),
    }
}
fn fit(v: &Value) -> CurveFitExport {
    CurveFitExport {
        series: s(&v["series"]),
        model: ostr(v.get("model")),
        degree: num(&v["degree"]),
        equation: s(&v["equation"]),
        coefficients: v["coefficients"].as_array().unwrap().iter().map(num).collect(),
        r_squared: v.get("rSquared").map(num),
        rms: num(&v["rms"]),
        n: num(&v["n"]),
        samples: v["samples"].as_array().unwrap().iter().map(|p| (num(&p["x"]), num(&p["y"]))).collect(),
        converged: obool(v.get("converged")),
    }
}
fn role(v: &Value) -> ErrorRole {
    match v.as_str().unwrap() {
        "upper" => ErrorRole::Upper,
        "lower" => ErrorRole::Lower,
        "left" => ErrorRole::Left,
        _ => ErrorRole::Right,
    }
}
fn series(v: &Value) -> Vec<SeriesForCsv> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| SeriesForCsv {
            name: s(&x["name"]),
            rows: export_rows(&x["rows"]),
            relation: x.get("relation").map(|r| ErrorRelation { role: role(&r["role"]), of: s(&r["of"]) }),
            deltas: x.get("deltas").map(|d| d.as_array().unwrap().iter().map(onum).collect()),
            error: x.get("error").and_then(error),
            fit: x.get("fit").map(fit),
            geometry: x.get("geometry").map(geometry),
        })
        .collect()
}
fn delimiter(v: &Value) -> Delimiter {
    if v == "\t" { Delimiter::Tab } else { Delimiter::Comma }
}

struct TupleOpts {
    derived_label: Option<String>,
    error: Option<SeriesErrorColumns>,
    interval: Option<[String; 2]>,
    mfo: bool,
    value_columns: Option<Vec<String>>,
}
fn tuple_opts(v: &Value) -> TupleOpts {
    TupleOpts {
        derived_label: ostr(Some(&v["derivedLabel"])),
        error: error(&v["error"]),
        interval: (!v["intervalSlots"].is_null()).then(|| [s(&v["intervalSlots"][0]), s(&v["intervalSlots"][1])]),
        mfo: v["mfo"].as_bool() == Some(true),
        value_columns: (!v["valueColumns"].is_null()).then(|| strs(&v["valueColumns"])),
    }
}

#[test]
fn matches_the_typescript() {
    // Exact: these are texts and the same arithmetic.
    replay("engine_csv_export", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "flatDataSection" => tag_section(&flat_data_section(&export_rows(&i[0]), &strs(&i[1]), error(&i[2]).as_ref())),
            "buildFlatDataCSV" => json!(build_flat_data_csv(&export_rows(&i[0]), &strs(&i[1]), delimiter(&i[2]))),
            "tupleDataSection" => {
                let axes = axes_of(&i[2]);
                let o = tuple_opts(&i[3]);
                let opts = TupleOptions {
                    derived_label: o.derived_label.as_deref(),
                    error: o.error.as_ref(),
                    interval_slots: o.interval.as_ref(),
                    measured_from_figure_origin: o.mfo,
                    value_columns: o.value_columns.as_deref(),
                };
                tag_section(&tuple_data_section(&strs(&i[0]), &tuple_rows(&i[1]), &rounder(&axes), opts))
            }
            "buildTupleDataCSV" => {
                let axes = axes_of(&i[2]);
                json!(build_tuple_data_csv(&strs(&i[0]), &tuple_rows(&i[1]), &rounder(&axes), delimiter(&i[3]), ostr(Some(&i[4])).as_deref()))
            }
            "buildTupleSeriesJSON" => {
                let axes = axes_of(&i[2]);
                let o = tuple_opts(&i[3]);
                let ss: Vec<TupleSeriesJson> = i[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| TupleSeriesJson {
                        name: s(&x["name"]),
                        rows: tuple_rows(&x["rows"]),
                        error: x.get("error").and_then(error),
                        slots: x.get("slots").map(strs),
                        value_columns: x.get("valueColumns").map(strs),
                    })
                    .collect();
                json!(build_tuple_series_json(
                    &ss,
                    &strs(&i[1]),
                    &rounder(&axes),
                    o.derived_label.as_deref(),
                    &measures(&i[4]),
                    o.interval.as_ref(),
                    o.mfo,
                    o.value_columns.as_deref()
                ))
            }
            "histogramSection" => {
                let axes = axes_of(&i[1]);
                tag_section(&histogram_section(&bins(&i[0]), &rounder(&axes), error(&i[2]).as_ref()))
            }
            "buildHistogramJSON" => {
                let axes = axes_of(&i[2]);
                json!(build_histogram_json(&s(&i[0]), &bins(&i[1]), &rounder(&axes), &measures(&i[3]), error(&i[4]).as_ref()))
            }
            "heatmapCellsSection" | "heatmapMatrixSection" | "heatmapMatrixAxesSection" | "heatmapKeySection" | "buildHeatmapJSON" => {
                let cs = cells(&i[0]);
                let axes = axes_of(&i[1]);
                let r = rounder(&axes);
                let k = key(&i[2]);
                let kr = key_value_rounder(k.as_ref(), i[3].as_bool().unwrap());
                match c.fn_name.as_str() {
                    "heatmapCellsSection" => tag_section(&heatmap_cells_section(&cs, &r, kr, None)),
                    "heatmapMatrixSection" => tag_section(&heatmap_matrix_section(&cs, &r, kr)),
                    "heatmapMatrixAxesSection" => tag_section(&heatmap_matrix_axes_section(&cs, &r)),
                    "heatmapKeySection" => tag_section(&heatmap_key_section(k.as_ref().unwrap(), kr)),
                    _ => json!(build_heatmap_json(&cs, &measures(&i[4]), k.as_ref(), &r, kr)),
                }
            }
            "heatmapDefaults" => {
                let cs = cells(&i[0]);
                json!([
                    tag_section(&heatmap_cells_section(&cs, &FULL, KEY_AS_MEASURED, None)),
                    tag_section(&heatmap_matrix_section(&cs, &FULL, KEY_AS_MEASURED)),
                    tag_section(&heatmap_matrix_axes_section(&cs, &FULL)),
                    build_heatmap_json(&cs, &[], None, &FULL, KEY_AS_MEASURED),
                ])
            }
            "measurementsSection" => tag_section(&measurements_section(&measures(&i[0]))),
            "measurementsJson" => json!(measurements_json(&measures(&i[0])).stringify()),
            "allSeriesSection" => tag_section(&all_series_section(&series(&i[0]), &strs(&i[1]))),
            "buildSeriesJSON" => json!(build_series_json(&series(&i[0]), &strs(&i[1]), &measures(&i[2]))),
            "curveFitSummarySection" => tag_section(&curve_fit_summary_section(&i[0].as_array().unwrap().iter().map(fit).collect::<Vec<_>>())),
            "fittedCurveSection" => tag_section(&fitted_curve_section(&fit(&i[0]), &strs(&i[1]))),
            "fittedCurveSectionDefault" => tag_section(&fitted_curve_section(&fit(&i[0]), &default_value_labels())),
            "geometrySummarySection" => {
                let geos: Vec<(String, GeometryResult)> = i[0].as_array().unwrap().iter().map(|g| (s(&g["series"]), geometry(&g["result"]))).collect();
                tag_section(&geometry_summary_section(&geos))
            }
            "geometryTableSection" => tag_section(&geometry_table_section(&s(&i[0]), &geometry(&i[1]), &strs(&i[2]))),
            "geometryTableSectionDefault" => tag_section(&geometry_table_section(&s(&i[0]), &geometry(&i[1]), &default_value_labels())),
            _ => return None,
        })
    });
}
