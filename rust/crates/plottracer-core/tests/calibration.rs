mod common;
use common::*;
use plottracer_core::model::calibration::*;
use serde_json::{json, Value};

/// A slot value as the generator wrote it: null and "__undefined__" are absent, a JSON number is a number (or
/// one of the encoded non-finite strings), any other string is text.
fn val(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::String(s) if s == "__undefined__" => None,
        Value::Number(_) => Some(CalValue::Num(num(v))),
        Value::String(s) if s == "NaN" || s == "Infinity" || s == "-Infinity" => Some(CalValue::Num(num(v))),
        Value::String(s) => Some(CalValue::Str(s.clone())),
        other => panic!("not a slot value: {other}"),
    }
}

fn opt_num(v: Option<&Value>) -> Option<f64> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s == "__undefined__" => None,
        Some(x) => Some(num(x)),
    }
}

fn enc_val(v: &Option<CalValue>) -> Value {
    match v {
        None => Value::Null,
        Some(CalValue::Num(x)) => enc(*x),
        Some(CalValue::Str(s)) => json!(s),
    }
}

fn enc_point(p: &Option<CalibrationPoint>) -> Value {
    match p {
        None => Value::Null,
        Some(p) => json!({ "px": enc(p.px), "py": enc(p.py), "dx": enc_val(&p.dx), "dy": enc_val(&p.dy), "dz": enc_val(&p.dz) }),
    }
}

#[test]
fn matches_the_typescript() {
    replay("calibration", 0.0, |c| {
        if c.fn_name != "sequence" {
            return None;
        }
        let dim = c.input["dim"].as_u64().map(|d| d as usize);
        let mut cal = Calibration::new(dim);
        let mut results = Vec::new();
        for op in c.input["ops"].as_array().unwrap() {
            let a = op["args"].as_array().unwrap();
            let idx = |k: usize| a[k].as_i64().unwrap();
            let f = |k: usize| num(&a[k]);
            let out = match op["op"].as_str().unwrap() {
                "addPoint" => {
                    cal.add_point(f(0), f(1), val(&a[2]), val(&a[3]), a.get(4).and_then(val));
                    Value::Null
                }
                "getPoint" => enc_point(&cal.get_point(idx(0))),
                "changePointPx" => {
                    cal.change_point_px(idx(0), f(1), f(2));
                    Value::Null
                }
                "setDataAt" => {
                    cal.set_data_at(idx(0), val(&a[1]), val(&a[2]), a.get(3).and_then(val));
                    Value::Null
                }
                "findNearestPoint" => json!(cal.find_nearest_point(f(0), f(1), opt_num(a.get(2)))),
                "selectPoint" => {
                    cal.select_point(idx(0));
                    Value::Null
                }
                "selectNearestPoint" => {
                    cal.select_nearest_point(f(0), f(1), opt_num(a.get(2)));
                    Value::Null
                }
                "unselectAll" => {
                    cal.unselect_all();
                    Value::Null
                }
                "isPointSelected" => json!(cal.is_point_selected(idx(0))),
                "state" => json!({ "count": cal.get_count(), "dims": cal.get_dimensions(), "selected": cal.get_selected_points() }),
                _ => return None,
            };
            results.push(out);
        }
        let points: Vec<Value> = (0..cal.get_count() as i64).map(|i| enc_point(&cal.get_point(i))).collect();
        Some(json!({
            "results": results,
            "points": points,
            "count": cal.get_count(),
            "dims": cal.get_dimensions(),
            "selected": cal.get_selected_points(),
        }))
    });
}
