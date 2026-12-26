mod common;
use common::*;
use plottracer_core::algorithms::marker_shape::*;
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

fn shape_json(s: &MarkerShape) -> Value {
    json!({ "size": enc(s.size), "reach": s.reach.iter().map(|&r| enc(r)).collect::<Vec<_>>(), "fill": enc(s.fill),
            "mass": enc(s.mass), "area": s.area })
}
fn shape_from(v: &Value) -> MarkerShape {
    MarkerShape {
        size: num(&v["size"]),
        reach: v["reach"].as_array().unwrap().iter().map(num).collect(),
        fill: num(&v["fill"]),
        mass: num(&v["mass"]),
        area: v["area"].as_u64().unwrap() as usize,
    }
}

#[test]
fn matches_the_typescript() {
    // exact: the 16 directions come from cos/sin, and V8 and libm agree to the bit at these angles
    replay("marker_shape", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "SAME_MARKER" => enc(SAME_MARKER),
            "markerShape" => {
                let w = i[1].as_i64().unwrap();
                marker_shape(&pixels_of(&i[0], w), w).map_or(Value::Null, |s| shape_json(&s))
            }
            "markerDistance" => enc(marker_distance(&shape_from(&i[0]), &shape_from(&i[1]))),
            _ => return None,
        })
    });
}
