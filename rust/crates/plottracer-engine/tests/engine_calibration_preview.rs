//! Replays rust/golden/data/engine_calibration_preview.json: the lines and circles each type's calibration
//! implies. Circle fits compare at 1e-9 relative; everything else is passed through.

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
    replay("engine_calibration_preview", 1e-9, run);
}
