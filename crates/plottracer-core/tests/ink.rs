mod common;
use common::*;
use plottracer_core::algorithms::find_lines::ink::*;
use serde_json::{json, Value};
use std::collections::HashMap;

fn fnv_ints(v: impl IntoIterator<Item = i64>) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for x in v {
        let x = x as i32 as u32;
        for k in 0..4 {
            h = (h ^ ((x >> (8 * k)) & 255)).wrapping_mul(0x01000193);
        }
    }
    h
}
fn plane(v: &[f64], every: usize) -> Value {
    let s = v.iter().fold(0.0, |s, x| s + x);
    json!({ "n": v.len(), "sum": enc(s), "every": v.iter().step_by(every).map(|&x| enc(x)).collect::<Vec<_>>() })
}
fn rgb(v: &Value) -> Rgb {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn bx(v: &Value) -> Box {
    Box { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn boxes(v: &Value) -> Vec<Box> {
    v.as_array().unwrap().iter().map(bx).collect()
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

/// Bit for bit (tolerance 0).
#[test]
fn matches_the_typescript() {
    let mut figs: HashMap<String, (Image, Paper)> = HashMap::new();
    let cases = load("ink");
    for c in &cases {
        if let Some(p) = c.input[0].as_str() {
            figs.entry(p.to_string()).or_insert_with(|| {
                let m = read_png(p);
                let paper = paper_of(&m.data, m.width, m.height);
                (m, paper)
            });
        }
    }
    let figs = std::cell::RefCell::new(figs);
    replay("ink", 0.0, |c| {
        let i = &c.input;
        let mut figs = figs.borrow_mut();
        let fig = i[0].as_str().and_then(|p| figs.get_mut(p));
        Some(match c.fn_name.as_str() {
            "paperOf" => {
                let (_, p) = fig.unwrap();
                json!({ "lum": enc(p.lum), "ch0": plane(&p.ch[0].iter().map(|&v| f64::from(v)).collect::<Vec<_>>(), 97) })
            }
            "inkCoverage" => {
                let (m, p) = fig.unwrap();
                let cov = ink_coverage(rgb(&i[1]), num(&i[2]) as usize, p, m.width, m.height);
                json!({ "alpha": plane(&cov.alpha, 97), "residual": plane(&cov.residual, 97), "contrast": plane(&cov.contrast, 97) })
            }
            "lineMask" => {
                let (m, p) = fig.unwrap();
                let cov = ink_coverage(rgb(&i[1]), 9, p, m.width, m.height);
                let mk = line_mask(&cov, m.width, m.height, &bx(&i[2]), &boxes(&i[3]), num(&i[4]), num(&i[5]), num(&i[6]));
                json!({ "fnv": fnv_ints(mk.iter().map(|&b| b as i64)), "n": mk.iter().map(|&b| b as usize).sum::<usize>() })
            }
            "ridgePoints" | "neighbourPairs" | "ridgeChains" => {
                let (m, p) = fig.unwrap();
                let cov = ink_coverage(rgb(&i[1]), 9, p, m.width, m.height);
                let rp = ridge_points_default(&cov, m.width, m.height, &bx(&i[2]));
                match c.fn_name.as_str() {
                    "ridgePoints" => json!({ "count": rp.count, "px": plane(&rp.px, 7), "py": plane(&rp.py, 7), "dx": plane(&rp.dx, 7), "dy": plane(&rp.dy, 7) }),
                    "neighbourPairs" => {
                        let pairs = neighbour_pairs(&rp.px, &rp.py, num(&i[3]));
                        json!({ "n": pairs.len(), "fnv": fnv_ints(pairs.iter().flat_map(|&(a, b)| [a as i64, b as i64])) })
                    }
                    _ => {
                        let ch = ridge_chains(&rp, num(&i[3]), num(&i[4]), num(&i[5]));
                        json!({ "n": ch.len(), "lengths": fnv_ints(ch.iter().map(|c| c.len() as i64)), "fnv": fnv_ints(ch.iter().flatten().map(|&k| k as i64)) })
                    }
                }
            }
            "insideBox" => json!(inside_box(num(&i[0]), num(&i[1]), &bx(&i[2]), num(&i[3]))),
            "masked" => json!(masked(num(&i[0]), num(&i[1]), &boxes(&i[2]))),
            "neighbourPairs.raw" => {
                let pairs = neighbour_pairs(&nums(&i[0]), &nums(&i[1]), num(&i[2]));
                Value::Array(pairs.into_iter().map(|(a, b)| json!([a, b])).collect())
            }
            "ridgeChains.raw" => {
                let px = nums(&i[0]);
                let n = px.len();
                let rp = RidgePoints { px, py: nums(&i[1]), dx: nums(&i[2]), dy: nums(&i[3]), count: n };
                json!(ridge_chains(&rp, num(&i[4]), num(&i[5]), num(&i[6])))
            }
            _ => return None,
        })
    });
}
