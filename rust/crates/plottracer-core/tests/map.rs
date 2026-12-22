mod common;
use common::*;
use plottracer_core::model::axes::map::MapAxes;
use plottracer_core::model::axes::types::{Axes, PixelReadableAxes};
use plottracer_core::model::calibration::{CalValue, Calibration};
use serde_json::{json, Value};

fn val(v: &Value) -> CalValue {
    match v {
        Value::Object(o) => CalValue::Num(num(&o["n"])),
        Value::String(s) => CalValue::Str(s.clone()),
        other => panic!("not a value: {other}"),
    }
}

/// Exact: one division and a few multiplications, in the same order.
#[test]
fn matches_the_typescript() {
    replay("map", 0.0, |c| {
        if c.fn_name != "map" {
            return None;
        }
        let i = &c.input;
        let mut cal = Calibration::new(Some(2));
        for p in i["points"].as_array().unwrap() {
            cal.add_point(num(&p[0]), num(&p[1]), Some("".into()), Some("".into()), None);
        }
        let mut a = MapAxes::new();
        let ok = a.calibrate(&cal, &val(&i["length"]), i["units"].as_str(), i["origin"].as_str(), &val(&i["height"]));
        let pairs = |v: &Value| -> Vec<Value> {
            v.as_array().unwrap().iter().map(|p| Value::Array(a.pixel_to_data(num(&p[0]), num(&p[1])).into_iter().map(enc).collect())).collect()
        };
        let scalars: Vec<f64> = i["scalars"].as_array().unwrap().iter().map(num).collect();
        Some(json!({
            "ok": ok,
            "isCalibrated": a.is_calibrated(),
            "scaleLength": enc(a.get_scale_length()),
            "units": a.get_units(),
            "origin": a.get_origin_location().as_str(),
            "imageHeight": enc(a.get_image_height()),
            "readings": pairs(&i["pixels"]),
            "distances": scalars.iter().map(|&s| enc(a.pixel_to_data_distance(s))).collect::<Vec<_>>(),
            "areas": scalars.iter().map(|&s| enc(a.pixel_to_data_area(s))).collect::<Vec<_>>(),
        }))
    });
}
