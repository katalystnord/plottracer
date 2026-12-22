mod common;
use common::*;
use plottracer_core::model::axes::ternary::TernaryAxes;
use plottracer_core::model::axes::types::{Axes, PixelReadableAxes};
use plottracer_core::model::calibration::{CalValue, Calibration};
use serde_json::{json, Value};

fn slot(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::Object(o) => Some(CalValue::Num(num(&o["n"]))),
        Value::String(s) => Some(CalValue::Str(s.clone())),
        other => panic!("not a slot: {other}"),
    }
}

/// Exact: barycentric coordinates are the same IEEE operations in the same order.
#[test]
fn matches_the_typescript() {
    replay("ternary", 0.0, |c| {
        if c.fn_name != "ternary" {
            return None;
        }
        let i = &c.input;
        let mut cal = Calibration::new(Some(i["dim"].as_u64().unwrap() as usize));
        for p in i["points"].as_array().unwrap() {
            cal.add_point(num(&p[0]), num(&p[1]), Some("".into()), Some("".into()), slot(&p[2]));
        }
        let mut a = TernaryAxes::new();
        let before = a.get_corner_names();
        let ok = a.calibrate(&cal, i["range100"].as_bool().unwrap());
        let readings: Vec<Value> = i["pixels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Value::Array(a.pixel_to_data(num(&p[0]), num(&p[1])).into_iter().map(enc).collect()))
            .collect();
        Some(json!({
            "before": before,
            "ok": ok,
            "isCalibrated": a.is_calibrated(),
            "range100": a.is_range100(),
            "names": a.get_corner_names(),
            "labels": a.get_axes_labels(),
            "readings": readings,
        }))
    });
}
