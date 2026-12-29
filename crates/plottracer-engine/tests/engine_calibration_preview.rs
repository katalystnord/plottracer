//! Replays golden/data/engine_calibration_preview.json: the lines and circles each type's calibration
//! implies. Everything compares exactly, circle fits included.

mod common;

use common::{enc, num, replay, Case};
use plottracer_engine::axes_type_configs::AxesKind;
use plottracer_engine::calibration_preview::*;
use serde_json::{json, Value};

fn kind(s: &str) -> AxesKind {
    match s {
        "xy" => AxesKind::Xy,
        "bar" => AxesKind::Bar,
        "polar" => AxesKind::Polar,
        "ternary" => AxesKind::Ternary,
        "map" => AxesKind::Map,
        "ccr" => AxesKind::Ccr,
        "spider" => AxesKind::Spider,
        _ => AxesKind::Pie,
    }
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "LIVE_STEP_COLOR" => json!(LIVE_STEP_COLOR),
        "calibrationPreview" => {
            let steps: Vec<(String, String)> =
                i["steps"].as_array().unwrap().iter().map(|s| (s["key"].as_str().unwrap().into(), s["color"].as_str().unwrap().into())).collect();
            let placed = i["placed"].as_object().unwrap().clone();
            let at = |k: &str| placed.get(k).map(|p| (num(&p["px"]), num(&p["py"])));
            let p = calibration_preview(kind(i["kind"].as_str().unwrap()), &steps, &at, i["emphasis"].as_str());
            let pt = |q: &PreviewPoint| json!({"x": enc(q.x), "y": enc(q.y)});
            json!({
                "segments": p.segments.iter().map(|s| {
                    let mut o = json!({"from": pt(&s.from), "to": pt(&s.to), "color": s.color});
                    if let Some(e) = s.emphasis { o["emphasis"] = json!(e); }
                    o
                }).collect::<Vec<_>>(),
                "circles": p.circles.iter().map(|c| {
                    let mut o = json!({"cx": enc(c.cx), "cy": enc(c.cy), "r": enc(c.r), "color": c.color});
                    if let Some(m) = c.marker { o["marker"] = json!(m); }
                    o
                }).collect::<Vec<_>>(),
            })
        }
        _ => return None,
    })
}

#[test]
fn calibration_preview_matches_the_typescript() {
    replay("engine_calibration_preview", 0.0, run);
}

/// 3.8: the outline drawn over a tilted pie is the ellipse through its points, and the cross is where its slices meet.
#[test]
fn a_tilted_pies_outline_is_an_ellipse() {
    let on = |k: i32| {
        let t = f64::from(k) / 8.0 * std::f64::consts::TAU;
        [300.0 + 200.0 * t.cos(), 250.0 + 120.0 * t.sin()]
    };
    let points: Vec<[f64; 2]> = (0..8).map(on).collect();
    let got = tilted_outline(&points, (0.0, -0.25));
    let [a, b] = got[0].half_axes.expect("an ellipse");
    assert!((a.0.hypot(a.1) - 200.0).abs() < 1e-6 && (b.0.hypot(b.1) - 120.0).abs() < 1e-6, "{a:?} {b:?}");
    assert!((got[1].cx - 300.0).abs() < 1e-6 && (got[1].cy - 220.0).abs() < 1e-6, "{:?}", got[1]);
    assert!(tilted_outline(&points[..4], (0.0, 0.0)).is_empty(), "four points fix none");
}
