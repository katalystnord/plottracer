mod common;
use common::*;
use plottracer_core::model::axes::types::PixelReadableAxes;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::{Clock, Utc};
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

fn pairs(v: &Value) -> Vec<(f64, f64)> {
    v.as_array().unwrap().iter().map(|p| (num(&p[0]), num(&p[1]))).collect()
}

/// 1e-12 relative: the affine map is the same IEEE arithmetic in the same order, but log10 and pow come from the
/// platform's libm rather than V8's.
#[test]
fn matches_the_typescript() {
    replay("xy", 1e-12, |c| {
        if c.fn_name != "xy" {
            return None;
        }
        let i = &c.input;
        let cal = calibration(&i["points"]);
        let clock = Clock::new(num(&i["now"]), &Utc);
        let mut a = XYAxes::new();
        use plottracer_core::model::axes::types::Axes;
        let ok = a.calibrate(&cal, i["logX"].as_bool().unwrap(), i["logY"].as_bool().unwrap(), i["noRot"].as_bool().unwrap(), &clock);
        let b = a.get_bounds();
        let readings: Vec<Value> =
            pairs(&i["pixels"]).into_iter().map(|(x, y)| Value::Array(a.pixel_to_data(x, y).into_iter().map(enc).collect())).collect();
        let inverse: Vec<Value> = pairs(&i["data"])
            .into_iter()
            .map(|(x, y)| {
                let (px, py) = a.data_to_pixel(x, y);
                json!({ "x": enc(px), "y": enc(py) })
            })
            .collect();
        Some(json!({
            "ok": ok,
            "isCalibrated": a.is_calibrated(),
            "bounds": { "x1": enc(b.x1), "x2": enc(b.x2), "y3": enc(b.y3), "y4": enc(b.y4) },
            "isDate": [a.is_date(0), a.is_date(1)],
            "format": [a.get_initial_date_format(0), a.get_initial_date_format(1)],
            "isLogX": a.is_log_x(), "isLogXNegative": a.is_log_x_negative(),
            "isLogY": a.is_log_y(), "isLogYNegative": a.is_log_y_negative(),
            "noRotation": a.no_rotation(),
            "readings": readings,
            "inverse": inverse,
        }))
    });
}
