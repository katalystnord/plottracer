mod common;
use common::*;
use plottracer_core::algorithms::segment_fill::*;
use serde_json::{json, Value};

/// FNV-1a over 32-bit words, as the generator computes it.
fn fnv(values: impl IntoIterator<Item = u32>) -> u32 {
    let mut h: u32 = 2166136261;
    for v in values {
        h ^= v;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn mask_summary(mask: &[u8]) -> Value {
    let set: Vec<u32> = mask.iter().enumerate().filter(|(_, &m)| m != 0).map(|(i, _)| i as u32).collect();
    json!({ "count": set.len(), "hash": fnv(set) })
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn bits(s: &str) -> Vec<u8> {
    s.bytes().map(|b| b - b'0').collect()
}

fn point(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}

fn points(v: &Value) -> Vec<Point2D> {
    v.as_array().unwrap().iter().map(point).collect()
}

fn enc_points(ps: &[Point2D]) -> Value {
    Value::Array(ps.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y) })).collect())
}

fn opt_bounds(v: &Value) -> Option<FillBounds> {
    match v {
        Value::Object(_) => Some(FillBounds { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }),
        _ => None,
    }
}

fn gap(v: &Value) -> f64 {
    if v.as_str() == Some("__undefined__") { DEFAULT_RUN_GAP } else { num(v) }
}

#[test]
fn matches_the_typescript() {
    replay("segment_fill", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "readPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(img.data.iter().map(|&b| b as u32)) })
            }
            "floodFill" => {
                let seed = (num(&i["seedX"]) as usize, num(&i["seedY"]) as usize);
                let threshold = num(&i["threshold"]);
                let bounds = opt_bounds(&i["bounds"]);
                let g = gap(&i["gap"]);
                if let Some(png) = i["png"].as_str() {
                    let img = read_png(png);
                    let res = flood_fill(&img.data, img.width, img.height, seed.0, seed.1, threshold, bounds);
                    let pts = points_from_column_runs(&res.mask, img.width, img.height, g);
                    let order = if pts.len() <= 4000 {
                        let o = nearest_neighbour_order(&pts);
                        json!({ "n": o.len(), "hash": fnv(o.iter().map(|&k| k as u32)) })
                    } else {
                        Value::Null
                    };
                    json!({
                        "filled": res.filled,
                        "mask": mask_summary(&res.mask),
                        "points": { "n": pts.len(), "hash": fnv(pts.iter().flat_map(|p| [p.x as u32, p.y as u32])) },
                        "order": order,
                    })
                } else {
                    let (w, h) = (num(&i["width"]) as usize, num(&i["height"]) as usize);
                    let data = hex(i["pixels"].as_str().unwrap());
                    let res = flood_fill(&data, w, h, seed.0, seed.1, threshold, bounds);
                    let pts = points_from_column_runs(&res.mask, w, h, g);
                    json!({
                        "filled": res.filled,
                        "mask": mask_summary(&res.mask),
                        "points": enc_points(&pts),
                        "order": nearest_neighbour_order(&pts),
                    })
                }
            }
            "pointsFromColumnRuns" => {
                let (w, h) = (num(&i["width"]) as usize, num(&i["height"]) as usize);
                enc_points(&points_from_column_runs(&bits(i["mask"].as_str().unwrap()), w, h, gap(&i["gap"])))
            }
            "nearestNeighbourOrder" => json!(nearest_neighbour_order(&points(&i[0]))),
            "orderByNearestNeighbour" => enc_points(&order_by_nearest_neighbour(&points(&i[0]))),
            "bestInsertionIndex" => json!(best_insertion_index(&points(&i[0]), point(&i[1]))),
            "subsample" => enc_points(&subsample(&points(&i[0]), num(&i[1]) as usize)),
            _ => return None,
        })
    });
}
