mod common;
use common::*;
use plottracer_core::algorithms::color_bar::Point2D;
use plottracer_core::algorithms::grid_detect::*;
use serde_json::{json, Value};

fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

fn plot_box(v: &Value) -> PlotBox {
    [0, 1, 2, 3].map(|i| Point2D { x: num(&v[i]["x"]), y: num(&v[i]["y"]) })
}

fn opt(v: &Value, k: &str) -> Option<f64> {
    v.get(k).filter(|x| !x.is_null() && *x != "__undefined__").map(num)
}

fn detect(src: &[u8], w: usize, h: usize, i: &Value) -> Value {
    let o = &i["options"];
    let opts = DetectDividersOptions { cross_samples: opt(o, "crossSamples"), merge_within: opt(o, "mergeWithin"), min_strength: opt(o, "minStrength") };
    let axis = if i["axis"] == "x" { ScanAxis::X } else { ScanAxis::Y };
    let r = detect_dividers(src, w, h, &plot_box(&i["box"]), axis, &opts);
    let c: Vec<Value> = r.candidates.iter().map(|c| json!({ "position": enc(c.position), "strength": enc(c.strength) })).collect();
    json!({ "candidates": c, "profile": r.profile.iter().map(|&p| enc(p)).collect::<Vec<_>>() })
}

fn floats(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| enc(x)).collect())
}

#[test]
fn matches_the_typescript() {
    // Exact: medians of the same distances, weighted means in the same order, bit for bit.
    replay("grid_detect", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "png" => {
                let img = read_png(i["path"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(&img.data) })
            }
            "image" => {
                let img = read_png(i["path"].as_str().unwrap());
                detect(&img.data, img.width, img.height, i)
            }
            "synthetic" => {
                let im = &i["image"];
                let data: Vec<u8> = im["data"].as_array().unwrap().iter().map(|v| num(v) as u8).collect();
                detect(&data, num(&im["width"]) as usize, num(&im["height"]) as usize, i)
            }
            "count" => {
                let cands: Vec<DividerCandidate> = i["candidates"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| DividerCandidate { position: num(&c["position"]), strength: num(&c["strength"]) })
                    .collect();
                let e = num(&i["expected"]);
                let r = reconcile_with_count(&cands, e);
                json!({
                    "reconcile": { "agrees": r.agrees, "found": r.found, "expected": r.expected, "missing": r.missing },
                    "propose": propose_dividers(&cands, e).map(|v| floats(&v)).unwrap_or(Value::Null),
                    "all": floats(&propose_all_dividers(&cands)),
                })
            }
            _ => return None,
        })
    });
}
