mod common;
use common::*;
use plottracer_core::model::axes::polar::PolarAxes;
use plottracer_core::model::axes::types::{Axes, PixelReadableAxes};
use plottracer_core::model::calibration::{CalValue, Calibration};
use serde_json::{json, Value};

/// A number written as its JavaScript text ("NaN" and "Infinity" included), read with the correctly rounded
/// `str::parse`.
fn t(v: &Value) -> f64 {
    match v.as_str().unwrap() {
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        s => s.parse().unwrap(),
    }
}

fn slot(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::Object(o) => Some(CalValue::Num(t(&o["n"]))),
        Value::String(s) => Some(CalValue::Str(s.clone())),
        other => panic!("not a slot: {other}"),
    }
}

fn calibration(points: &Value) -> Calibration {
    let mut cal = Calibration::new(Some(2));
    for p in points.as_array().unwrap() {
        cal.add_point(t(&p[0]), t(&p[1]), slot(&p[2]), slot(&p[3]), None);
    }
    cal
}

/// 1e-12 relative: atan2, sin, cos, log10 and pow come from the platform's libm rather than V8's.
#[test]
fn matches_the_typescript() {
    replay("polar", 1e-12, |c| {
        if c.fn_name != "polar" {
            return None;
        }
        let i = &c.input;
        let cal = calibration(&i["points"]);
        let mut a = PolarAxes::new();
        let circular = i["circular"].as_bool().unwrap_or(true);
        let ok = a.calibrate(&cal, i["degrees"].as_bool().unwrap(), i["clockwise"].as_bool().unwrap(), i["logR"].as_bool().unwrap(), circular);
        let readings: Vec<Value> = i["pixels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Value::Array(a.pixel_to_data(t(&p[0]), t(&p[1])).into_iter().map(enc).collect()))
            .collect();
        let (x, y) = a.data_to_pixel(1.0, 2.0);
        Some(json!({
            "ok": ok,
            "isCalibrated": a.is_calibrated(),
            "circular": a.is_circular_plot(), "degrees": a.is_theta_degrees(), "clockwise": a.is_theta_clockwise(), "logR": a.is_radial_log(),
            "readings": readings,
            "inverse": { "x": enc(x), "y": enc(y) },
        }))
    });
}
