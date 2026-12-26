mod common;
use common::*;
use plottracer_core::algorithms::detected_bars::*;
use plottracer_core::algorithms::segment_fill::Point2D;
use serde_json::{json, Value};

#[derive(Clone)]
struct Tagged {
    b: BarBox,
    tag: String,
}

fn enc_tagged(t: &Tagged) -> Value {
    json!({
        "start": { "x": enc(t.b.start.x), "y": enc(t.b.start.y) },
        "end": { "x": enc(t.b.end.x), "y": enc(t.b.end.y) },
        "tag": t.tag,
    })
}

#[test]
fn matches_the_typescript() {
    replay("detected_bars", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "constants" => json!([enc(DETECTED_BAR_SCORE), enc(SAME_BAR), enc(OWN_COLOUR), enc(OWN_INK)]),
            "withDetectedBars" => {
                let p = |v: &Value| Point2D { x: num(&v["x"]), y: num(&v["y"]) };
                let boxes: Vec<Tagged> = i["boxes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| Tagged { b: BarBox { start: p(&b["start"]), end: p(&b["end"]) }, tag: b["tag"].as_str().unwrap().into() })
                    .collect();
                let detected: Vec<DetectedBarProposal> = i["detected"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| DetectedBarProposal { x0: num(&d["x0"]), y0: num(&d["y0"]), x1: num(&d["x1"]), y1: num(&d["y1"]), score: num(&d["score"]) })
                    .collect();
                let a = &i["area"];
                let (ax0, ay0, ax1, ay1) = (num(&a["x0"]), num(&a["y0"]), num(&a["x1"]), num(&a["y1"]));
                let m = num(&i["mod"]);
                let out = with_detected_bars(
                    &boxes,
                    &detected,
                    |b| (b.start.x + b.start.y) % m != 0.0,
                    |b| {
                        let (cx, cy) = ((b.start.x + b.end.x) / 2.0, (b.start.y + b.end.y) / 2.0);
                        cx >= ax0 && cx <= ax1 && cy >= ay0 && cy <= ay1
                    },
                    |b| Tagged { b: *b, tag: "made".into() },
                );
                Value::Array(out.iter().map(enc_tagged).collect())
            }
            _ => return None,
        })
    });
}
