mod common;
use common::*;
use plottracer_core::algorithms::interpolate::*;
use plottracer_core::algorithms::segment_fill::Point2D;
use serde_json::{json, Value};

fn points(v: &Value) -> Vec<Point2D> {
    v.as_array().unwrap().iter().map(|p| Point2D { x: num(&p["x"]), y: num(&p["y"]) }).collect()
}

fn enc_samples(s: &[OrderedSample]) -> Value {
    Value::Array(s.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y), "anchor": p.anchor })).collect())
}

#[test]
fn matches_the_typescript() {
    // Exact: the samples go through Math.pow (V8) and libm's pow (Rust), which agree on every case here. If a
    // future case differs in the last bit, that is the place to allow 1e-12 relative, not a port defect.
    replay("interpolate", 0.0, |c| {
        let anchors = points(&c.input["anchors"]);
        let sp = &c.input["spacing"];
        let spacing = if sp.as_str() == Some("__undefined__") { DEFAULT_SPACING } else { num(sp) };
        let out = interpolate_curve_ordered(&anchors, spacing);
        Some(match c.fn_name.as_str() {
            "interpolateCurveOrdered" => enc_samples(&out),
            "interpolateCap" => json!({
                "n": out.len(),
                "head": enc_samples(&out[..3]),
                "tail": enc_samples(&out[out.len() - 3..]),
            }),
            _ => return None,
        })
    });
}
