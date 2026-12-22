mod common;
use common::*;
use plottracer_core::model::axes::pie::PieAxes;
use plottracer_core::model::axes::types::{Axes, PixelReadableAxes};
use plottracer_core::model::calibration::Calibration;
use serde_json::{json, Value};

fn xy((x, y): (f64, f64)) -> Value {
    json!({ "x": enc(x), "y": enc(y) })
}

/// 1e-12 relative: the circle and ellipse fits use atan2, sin and cos from the platform's libm.
#[test]
fn matches_the_typescript() {
    replay("pie", 1e-12, |c| {
        if c.fn_name != "pie" {
            return None;
        }
        let i = &c.input;
        let mut cal = Calibration::new(Some(2));
        for p in i["points"].as_array().unwrap() {
            cal.add_point(num(&p[0]), num(&p[1]), Some("".into()), Some("".into()), None);
        }
        let mut p = PieAxes::new();
        let ok = p.calibrate(&cal, num(&i["total"]), num(&i["sweep"]), i["tilted"].as_bool().unwrap());
        let apex = Some((num(&i["apex"][0]), num(&i["apex"][1])));
        let pixels: Vec<(f64, f64)> = i["pixels"].as_array().unwrap().iter().map(|q| (num(&q[0]), num(&q[1]))).collect();
        Some(json!({
            "ok": ok,
            "isCalibrated": p.is_calibrated(),
            "sweep": enc(p.get_sweep()),
            "residual": enc(p.get_fit_residual()),
            "radius": enc(p.get_radius()),
            "defaultTotal": enc(p.get_default_total()),
            "centre": xy(p.get_centre()),
            "valuePerPixel": [enc(p.value_per_pixel(100.0)), enc(p.value_per_pixel(-2500.0)), enc(p.value_per_pixel(0.0))],
            "readings": pixels.iter().map(|&(x, y)| Value::Array(p.pixel_to_data(x, y).into_iter().map(enc).collect())).collect::<Vec<_>>(),
            "anglesAt": pixels.iter().map(|&(x, y)| json!([enc(p.angle_at(x, y, None)), enc(p.angle_at(x, y, apex))])).collect::<Vec<_>>(),
            "snapped": pixels.iter().map(|&(x, y)| json!([xy(p.snap_to_rim(x, y, None)), xy(p.snap_to_rim(x, y, apex))])).collect::<Vec<_>>(),
            "sectors": i["angles"].as_array().unwrap().iter().map(|a| enc(p.sector_value(num(&a[0]), num(&a[1]), num(&a[2])))).collect::<Vec<_>>(),
        }))
    });
}
