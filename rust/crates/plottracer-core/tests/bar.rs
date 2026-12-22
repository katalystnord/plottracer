mod common;
use common::*;
use plottracer_core::model::axes::bar::*;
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

fn calibration(points: &Value) -> Calibration {
    let mut cal = Calibration::new(Some(2));
    for p in points.as_array().unwrap() {
        cal.add_point(num(&p[0]), num(&p[1]), slot(&p[2]), slot(&p[3]), None);
    }
    cal
}

fn orientation(o: Orientation) -> Value {
    json!({
        "axes": match o.axes { OrientationAxes::X => "X", OrientationAxes::Y => "Y" },
        "direction": match o.direction { Direction::Increasing => "increasing", Direction::Decreasing => "decreasing" },
        "angle": enc(o.angle),
    })
}

/// 1e-12 relative: log10, pow and atan2 come from the platform's libm rather than V8's.
#[test]
fn matches_the_typescript() {
    replay("bar", 1e-12, |c| {
        if c.fn_name != "bar" {
            return None;
        }
        let i = &c.input;
        let cal = calibration(&i["points"]);
        let mut a = BarAxes::new();
        let before = a.get_baseline_value();
        a.set_baseline(i["baseline"][0].as_bool().unwrap(), num(&i["baseline"][1]));
        a.set_stacked(i["stacked"].as_bool().unwrap());
        a.set_candles_flipped(i["flipped"].as_bool().unwrap());
        let ok = a.calibrate(&cal, i["log"].as_bool().unwrap(), i["rotated"].as_bool().unwrap());
        let readings: Vec<Value> = i["pixels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Value::Array(a.pixel_to_data(num(&p[0]), num(&p[1])).into_iter().map(enc).collect()))
            .collect();
        let inverse: Vec<Value> = i["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                let (x, y) = a.data_to_pixel(num(v));
                json!({ "x": enc(x), "y": enc(y) })
            })
            .collect();
        Some(json!({
            "before": enc(before),
            "ok": ok,
            "isCalibrated": a.is_calibrated(),
            "isLog": a.is_log(), "isRotated": a.is_rotated(),
            "hasDeclaredBaseline": a.has_declared_baseline(), "isStacked": a.is_stacked(), "candlesFlipped": a.candles_flipped(),
            "baselineValue": enc(a.get_baseline_value()),
            "orientation": orientation(a.get_orientation()),
            "calculated": orientation(a.calculate_orientation()),
            "readings": readings,
            "inverse": inverse,
        }))
    });
}
