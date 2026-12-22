mod common;
use common::*;
use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::export_precision::DataMappableAxes;
use plottracer_engine::axes_type_configs::DataPointView;
use plottracer_engine::csv_export::PointRole;
use plottracer_engine::spreadsheet_model::*;
use serde_json::{json, Value};

fn axes_of(spec: &Value) -> Option<XYAxes> {
    if spec.is_null() {
        return None;
    }
    let mut cal = Calibration::new(Some(2));
    for p in spec["calib"].as_array().unwrap() {
        let st = |k: usize| Some(CalValue::Str(p[k].as_str().unwrap().to_string()));
        cal.add_point(num(&p[0]), num(&p[1]), st(2), st(3), None);
    }
    let mut axes = XYAxes::new();
    axes.calibrate(&cal, spec["logX"].as_bool().unwrap(), spec["logY"].as_bool().unwrap(), false, &EPOCH_UTC);
    Some(axes)
}

fn role(v: &Value) -> Option<PointRole> {
    v.as_str().map(|s| PointRole::from_str(s).unwrap())
}
fn error_role(s: &str) -> ErrorRole {
    match s {
        "upper" => ErrorRole::Upper,
        "lower" => ErrorRole::Lower,
        "left" => ErrorRole::Left,
        _ => ErrorRole::Right,
    }
}
fn opt(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}
fn per<T>(v: &Value, f: impl Fn(&Value) -> T) -> Vec<T> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn usizes(v: &Value) -> Vec<usize> {
    per(v, |x| x.as_u64().unwrap() as usize)
}
fn color(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

/// The recorded session answers.
struct Canned {
    axes: Option<XYAxes>,
    a: Value,
}
impl SpreadsheetSession for Canned {
    fn axes(&self) -> Option<&dyn DataMappableAxes> {
        self.axes.as_ref().map(|a| a as &dyn DataMappableAxes)
    }
    fn datum_pixel_indices(&self, i: usize) -> Vec<usize> {
        usizes(&self.a["pixelIndices"][i])
    }
    fn error_columns(&self, i: usize) -> Vec<ErrorColumn> {
        per(&self.a["errorColumns"][i], |c| ErrorColumn {
            role: error_role(c["role"].as_str().unwrap()),
            value_index: c["valueIndex"].as_u64().unwrap() as usize,
            label: c["label"].as_str().unwrap().to_string(),
        })
    }
    fn error_rows(&self, i: usize) -> Vec<Vec<Option<f64>>> {
        per(&self.a["errorRows"][i], |r| per(r, opt))
    }
    fn data_point_roles_for(&self, i: usize) -> Vec<Option<PointRole>> {
        per(&self.a["roles"][i], role)
    }
    fn supplied_dims_for(&self, i: usize) -> Vec<Vec<usize>> {
        per(&self.a["supplied"][i], usizes)
    }
    fn point_labels(&self, i: usize) -> Vec<String> {
        per(&self.a["labels"][i], |s| s.as_str().unwrap().to_string())
    }
    fn error_cap_deltas(&self, i: usize) -> Vec<Option<f64>> {
        per(&self.a["deltas"][i], opt)
    }
}

fn nums(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| enc(x)).collect())
}
fn opts(v: &[Option<f64>]) -> Value {
    Value::Array(v.iter().map(|x| x.map_or(Value::Null, enc)).collect())
}

fn series_json(s: &SpreadsheetSeries) -> Value {
    let rows = |v: &[Option<Vec<f64>>]| Value::Array(v.iter().map(|r| r.as_ref().map_or(Value::Null, |r| nums(r))).collect());
    json!({
        "index": s.index,
        "name": s.name,
        "color": nums(&s.color),
        "active": s.active,
        "values": rows(&s.values),
        "display": rows(&s.display),
        "roles": s.roles.iter().map(|r| r.map(|r| r.as_str())).collect::<Vec<_>>(),
        "supplied": s.supplied,
        "labels": s.labels,
        "deltas": opts(&s.deltas),
        "pixelIndices": s.pixel_indices,
        "errorColumns": s.error_columns.iter().map(|c| json!({ "role": c.role.as_str(), "valueIndex": c.value_index, "label": c.label })).collect::<Vec<_>>(),
        "errorValues": s.error_values.iter().map(|r| opts(r)).collect::<Vec<_>>(),
    })
}

fn panel(v: &Value) -> Option<&str> {
    v.as_str()
}

#[test]
fn matches_the_typescript() {
    replay("engine_spreadsheet_model", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "buildSpreadsheetSeries" => {
                let data: Vec<DatasetPointsView> = per(&i[0], |d| DatasetPointsView {
                    index: d["index"].as_u64().unwrap() as usize,
                    color: color(&d["color"]),
                    active: d["active"].as_bool().unwrap(),
                    points: per(&d["points"], |p| DataPointView { px: num(&p["px"]), py: num(&p["py"]), data: (!p["data"].is_null()).then(|| per(&p["data"], num)) }),
                    roles: per(&d["roles"], role),
                });
                let infos: Vec<DatasetInfo> = per(&i[1], |d| DatasetInfo {
                    index: d["index"].as_u64().unwrap() as usize,
                    name: d["name"].as_str().unwrap().to_string(),
                    color: color(&d["color"]),
                    point_count: d["pointCount"].as_u64().unwrap() as usize,
                    active: d["active"].as_bool().unwrap(),
                });
                let session = Canned { axes: axes_of(&i[2]["axes"]), a: i[2].clone() };
                let series = build_spreadsheet_series(&data, &infos, &session);
                json!({ "series": series.iter().map(series_json).collect::<Vec<_>>(), "maxRows": spreadsheet_max_rows(&series) })
            }
            "showsCategoryColumn" => json!(shows_category_column(i[0].as_str().unwrap(), i[1].as_bool().unwrap())),
            "editsValuesInTable" => json!(edits_values_in_table(i[0].as_str().unwrap(), panel(&i[1]), i[2].as_bool().unwrap())),
            "editsValuesInTableDefault" => json!(edits_values_in_table(i[0].as_str().unwrap(), None, false)),
            "isCellEditable" => json!(is_cell_editable(
                i[0].as_str().unwrap(),
                panel(&i[1]),
                i[2].as_bool().unwrap(),
                i[3].as_bool().unwrap(),
                i[4].as_bool().unwrap()
            )),
            "isDerivedAt" => json!(is_derived_at(&per(&i[0], role), i[1].as_u64().unwrap() as usize)),
            _ => return None,
        })
    });
}
