mod common;
use common::*;
use plottracer_core::model::measurement_values::{Point2D, RecordedMeasureTool};
use plottracer_engine::measure_capture::*;
use serde_json::{json, Map, Value};

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn ep(p: &Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}
fn eps(p: &[Point2D]) -> Value {
    Value::Array(p.iter().map(ep).collect())
}

#[test]
fn matches_the_typescript() {
    replay("engine_measure_capture", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "snapToNearestPoint" => {
                let pts: Vec<(f64, f64)> = i[2].as_array().unwrap().iter().map(|p| (num(&p["px"]), num(&p["py"]))).collect();
                ep(&snap_to_nearest_point(num(&i[0]), num(&i[1]), &pts, num(&i[3])))
            }
            "resolveMeasureClick" => {
                let pending: Vec<Point2D> = i[1].as_array().unwrap().iter().map(pt).collect();
                let tool = i[3].as_str().map(|t| RecordedMeasureTool::parse(t).unwrap());
                let m = &i[5];
                let f = |x: f64, y: f64| -> Vec<Option<f64>> {
                    let dx = num(&m["ax"]) * x + num(&m["bx"]);
                    let dy = num(&m["ay"]) * y + num(&m["by"]);
                    match m["shape"].as_str().unwrap() {
                        "nullY" => vec![Some(dx), None],
                        "nullX" => vec![None, Some(dy)],
                        "short" => vec![Some(dx)],
                        _ => vec![Some(dx), Some(dy)],
                    }
                };
                let to_data: Option<&dyn Fn(f64, f64) -> Vec<Option<f64>>> = if m.is_null() { None } else { Some(&f) };
                match resolve_measure_click(pt(&i[0]), &pending, i[2].as_bool().unwrap(), tool, i[4].as_bool().unwrap(), to_data) {
                    MeasureClickResult::Collect { points } => json!({ "kind": "collect", "points": eps(&points) }),
                    MeasureClickResult::ScaleDraft { points, distance_px } => {
                        json!({ "kind": "scale-draft", "points": eps(&points), "distancePx": enc(distance_px) })
                    }
                    MeasureClickResult::Refuse { message } => json!({ "kind": "refuse", "message": message }),
                    MeasureClickResult::Record { tool, points, label_at, slope } => {
                        let mut o = Map::new();
                        o.insert("kind".into(), json!("record"));
                        o.insert("tool".into(), json!(tool.as_str()));
                        o.insert("points".into(), eps(&points));
                        o.insert("labelAt".into(), ep(&label_at));
                        if let Some(s) = slope {
                            o.insert("slope".into(), enc(s));
                        }
                        Value::Object(o)
                    }
                }
            }
            "scaleFromDraft" => {
                let d = if i[0].is_null() { None } else { Some(num(&i[0])) };
                match scale_from_draft(d, i[1].as_str().unwrap(), i[2].as_str().unwrap()) {
                    Ok(s) => json!({ "scale": { "unitPerPx": enc(s.unit_per_px), "unit": s.unit } }),
                    Err(e) => json!({ "error": e }),
                }
            }
            _ => return None,
        })
    });
}
