mod common;
use common::*;
use plottracer_core::algorithms::marker_fit::*;
use serde_json::{json, Value};

/// Marker pixels from a generator spec (the generator's pixelsOf): shapes unioned in order, first occurrence kept.
fn shape_pixels(s: &Value, w: i64) -> Vec<i64> {
    let mut p = Vec::new();
    match s["k"].as_str().unwrap() {
        "raw" => return s["pix"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect(),
        "area" => {
            let g = |k: &str| s[k].as_i64().unwrap();
            for y in g("y0")..g("y1") {
                for x in g("x0")..g("x1") {
                    p.push(y * w + x);
                }
            }
            return p;
        }
        "frame" => {
            for x in 50..1150 {
                p.push(50 * w + x);
                p.push(750 * w + x);
            }
            for y in 50..=750 {
                p.push(y * w + 50);
                p.push(y * w + 1149);
            }
            return p;
        }
        _ => {}
    }
    let k = s["k"].as_str().unwrap();
    let r = num(&s["r"]);
    let (cx, cy) = (s["cx"].as_i64().unwrap(), s["cy"].as_i64().unwrap());
    let rr = r.ceil() as i64;
    for y in -rr..=rr {
        for x in -rr..=rr {
            let d2 = (x * x + y * y) as f64;
            let inside = match k {
                "disc" => d2 <= r * r,
                "square" => (x.abs().max(y.abs()) as f64) <= r,
                "ring" => d2 <= r * r && d2 > (r - 1.5) * (r - 1.5),
                "plus" => x == 0 || y == 0,
                "cross" => x.abs() == y.abs(),
                _ => x.abs() * 2 <= y + rr,
            };
            if inside {
                p.push((y + cy) * w + x + cx);
            }
        }
    }
    p
}
fn pixels_of(specs: &Value, w: i64) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for s in specs.as_array().unwrap() {
        for i in shape_pixels(s, w) {
            if seen.insert(i) {
                out.push(i);
            }
        }
    }
    out
}

const TEMPLATES: &str = r#"[[{"k":"disc","r":3.5,"cx":100,"cy":100}],[{"k":"square","r":1,"cx":100,"cy":100}],
[{"k":"ring","r":4,"cx":100,"cy":100}],[{"k":"plus","r":3,"cx":100,"cy":100}],[{"k":"tri","r":4,"cx":100,"cy":100}],
[{"k":"square","r":2.5,"cx":100,"cy":100}],[{"k":"cross","r":3,"cx":100,"cy":100}]]"#;

fn fitted_json(f: &[FittedMarker]) -> Value {
    Value::Array(f.iter().map(|q| json!({ "x": enc(q.x), "y": enc(q.y), "template": q.template })).collect())
}
fn blob(v: &Value) -> BlobPixels {
    let b = &v["bbox"];
    BlobPixels { area: num(&v["area"]), min_x: num(&b["minX"]), min_y: num(&b["minY"]), max_x: num(&b["maxX"]), max_y: num(&b["maxY"]) }
}

#[test]
fn matches_the_typescript() {
    let all: Value = serde_json::from_str(TEMPLATES).unwrap();
    let templates: Vec<MarkerTemplate> = all.as_array().unwrap().iter().map(|s| template_of(&pixels_of(s, 1200), 1200)).collect();
    let pick = |v: &Value| -> Vec<MarkerTemplate> {
        v.as_array().unwrap().iter().map(|k| templates[k.as_u64().unwrap() as usize].clone()).collect()
    };
    replay("marker_fit", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "ONE_MARKER" => enc(ONE_MARKER),
            "templateOf" => {
                let w = i[1].as_i64().unwrap();
                let t = template_of(&pixels_of(&i[0], w), w);
                json!({ "offsets": t.offsets.iter().map(|&(x, y)| json!([x, y])).collect::<Vec<_>>() })
            }
            "fitMarkers" => {
                let w = i[1].as_i64().unwrap();
                fitted_json(&fit_markers(&pixels_of(&i[0], w), w, &pick(&i[2])))
            }
            "splitBlob" => {
                let w = i[1].as_i64().unwrap();
                let share = if i[3].is_null() { EXPLAINED } else { num(&i[3]) };
                split_blob(&pixels_of(&i[0], w), w, &pick(&i[2]), share).map_or(Value::Null, |f| fitted_json(&f))
            }
            "compactBlob" => json!(compact_blob(&blob(&i[0]), i[1].as_bool().unwrap())),
            "typicalMarker" => {
                let blobs: Vec<BlobPixels> = i[0].as_array().unwrap().iter().map(blob).collect();
                let least = i[2].as_u64().unwrap() as usize;
                let got = match i[1].as_u64().unwrap() {
                    0 => typical_marker(&blobs, |b| compact_blob(b, true), least),
                    1 => typical_marker(&blobs, |b| compact_blob(b, false), least),
                    _ => typical_marker(&blobs, |b| b.area >= 4.0, least),
                };
                got.map_or(Value::Null, |b| json!(blobs.iter().position(|x| std::ptr::eq(x, b)).unwrap()))
            }
            _ => return None,
        })
    });
}
