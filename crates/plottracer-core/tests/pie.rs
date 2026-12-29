mod common;
use common::*;
use plottracer_core::model::axes::pie::PieAxes;
use plottracer_core::model::axes::types::{Axes, PixelReadableAxes};
use plottracer_core::model::calibration::Calibration;
use serde_json::{json, Value};

fn xy((x, y): (f64, f64)) -> Value {
    json!({ "x": enc(x), "y": enc(y) })
}

/// Exact: the circle and ellipse fits use V8's atan2, sin and cos (`js`).
#[test]
fn matches_the_typescript() {
    replay("pie", 0.0, |c| {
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

/// In perspective the slices do not meet in the middle of the outline: measured about where they do, equal slices are
/// equal, and their edges lie on the outline where they are drawn.
#[test]
fn a_tilted_pie_in_perspective_is_measured_about_where_its_slices_meet() {
    use plottracer_core::model::axes::pie::{in_perspective, meeting_from_text, meeting_text};
    use plottracer_core::model::calibration::Calibration;
    use std::f64::consts::TAU;
    let tip = meeting_from_text("25").unwrap();
    assert_eq!(tip, (0.0, -0.25));
    let seen = |turn: f64, out: f64| {
        let (u, v) = in_perspective((out * turn.cos(), out * turn.sin()), tip);
        (300.0 + 200.0 * u, 250.0 + 120.0 * v)
    };
    let mut cal = Calibration::new(Some(2));
    for i in 0..8 {
        let (x, y) = seen(TAU * f64::from(i) / 8.0, 1.0);
        cal.add_point(x, y, None, None, None);
    }
    let mut pie = PieAxes::new();
    assert!(pie.calibrate(&cal, 100.0, 360.0, true));
    let tenth = |pie: &PieAxes, i: i32| {
        let (a, b) = (seen(TAU * f64::from(i) / 10.0, 0.8), seen(TAU * f64::from(i + 1) / 10.0, 0.6));
        pie.sector_value(pie.angle_at(a.0, a.1, None), pie.angle_at(b.0, b.1, None), 100.0)
    };
    assert!((0..10).any(|i| (tenth(&pie, i) - 10.0).abs() > 1.0), "about the middle they are not equal");
    pie.set_meeting(tip);
    for i in 0..10 {
        assert!((tenth(&pie, i) - 10.0).abs() < 1e-6, "{}", tenth(&pie, i));
    }
    let (inside, rim) = (seen(1.0, 0.7), seen(1.0, 1.0));
    let snapped = pie.snap_to_rim(inside.0, inside.1, None);
    assert!((snapped.0 - rim.0).hypot(snapped.1 - rim.1) < 1e-6, "{snapped:?}, not {rim:?}");
    for text in ["0", "25", "-12.5", "10 left", "8 right"] {
        assert_eq!(meeting_text(meeting_from_text(text).unwrap()), text);
    }
    assert_eq!(meeting_from_text("120"), None);
}
