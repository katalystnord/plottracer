mod common;
use common::*;
use plottracer_core::algorithms::axis_ticks::*;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use serde_json::{json, Value};

fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}

fn opt(v: &Value, k: &str) -> Option<f64> {
    v.get(k).filter(|x| !x.is_null() && *x != "__undefined__").map(num)
}

fn options(v: &Value) -> DetectTicksOptions {
    DetectTicksOptions {
        band: v.get("band").filter(|b| b.is_array()).map(|b| [num(&b[0]), num(&b[1])]),
        min_contrast: opt(v, "minContrast"),
        min_depth: opt(v, "minDepth"),
        merge_within: opt(v, "mergeWithin"),
        max_width: opt(v, "maxWidth"),
    }
}

fn o(x: Option<f64>) -> Value {
    x.map(enc).unwrap_or(Value::Null)
}

fn result(r: &DetectTicksResult) -> Value {
    let c: Vec<Value> = r
        .candidates
        .iter()
        .map(|c| json!({ "position": enc(c.position), "pixel": { "x": enc(c.pixel.x), "y": enc(c.pixel.y) }, "depth": c.depth }))
        .collect();
    json!({ "candidates": c, "evenness": o(r.evenness), "pitch": o(r.pitch) })
}

fn both(src: &PixelSource, i: &Value) -> Value {
    let (from, to, outward, opts) = (pt(&i["from"]), pt(&i["to"]), pt(&i["outward"]), options(&i["options"]));
    let d = detect_axis_ticks(src, from, to, outward, &opts);
    let f = find_axis_ticks(src, from, to, outward, &opts);
    let mut fv = result(&f.result);
    fv["side"] = json!(if f.side == TickSide::Inward { "inward" } else { "outward" });
    json!({ "detect": result(&d), "find": fv })
}

#[test]
fn matches_the_typescript() {
    // Exact: positions are sums and quotients of the same doubles in the same order, and Math.hypot is V8's.
    replay("axis_ticks", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "png" => {
                let img = read_png(i["path"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(&img.data) })
            }
            "image" => {
                let img = read_png(i["path"].as_str().unwrap());
                both(&PixelSource { data: &img.data, width: img.width, height: img.height }, i)
            }
            "synthetic" => {
                let im = &i["image"];
                let data: Vec<u8> = im["data"].as_array().unwrap().iter().map(|v| num(v) as u8).collect();
                both(&PixelSource { data: &data, width: num(&im["width"]) as usize, height: num(&im["height"]) as usize }, i)
            }
            _ => return None,
        })
    });
}
