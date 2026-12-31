mod common;
use common::*;
use plottracer_core::algorithms::spider_trace::*;
use serde_json::{json, Value};

fn cross(ax: f64, ay: f64, bx: f64, by: f64, px: f64, py: f64) -> f64 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

/// The generator's mask (spider_trace.gen.ts, maskOf).
fn mask_of(s: &Value) -> (Vec<u8>, usize, usize) {
    if let Some(file) = s["file"].as_str() {
        let img = read_png(file);
        let ink = &s["ink"];
        let (ir, ig, ib, tol) = (num(&ink[0]), num(&ink[1]), num(&ink[2]), num(&s["tol"]));
        let mask = img
            .data
            .chunks(4)
            .map(|p| {
                let (dr, dg, db) = (p[0] as f64 - ir, p[1] as f64 - ig, p[2] as f64 - ib);
                u8::from((dr * dr + dg * dg + db * db).sqrt() <= tol)
            })
            .collect();
        return (mask, img.width, img.height);
    }
    let (w, h) = (s["w"].as_u64().unwrap() as usize, s["h"].as_u64().unwrap() as usize);
    let mut mask = vec![0u8; w * h];
    for op in s["ops"].as_array().unwrap() {
        let f = |k: &str| num(&op[k]);
        let k = op["k"].as_str().unwrap();
        if k == "pix" {
            for i in op["idx"].as_array().unwrap() {
                mask[i.as_u64().unwrap() as usize] = 1;
            }
            continue;
        }
        for y in 0..h {
            for x in 0..w {
                let (xf, yf) = (x as f64, y as f64);
                let on = match k {
                    "ring" => (((xf - f("cx")).powi(2) + (yf - f("cy")).powi(2)).sqrt() - f("r")).abs() <= f("thick") / 2.0,
                    "disc" => ((xf - f("cx")).powi(2) + (yf - f("cy")).powi(2)).sqrt() <= f("r"),
                    _ => {
                        let d1 = cross(f("ax"), f("ay"), f("bx"), f("by"), xf, yf);
                        let d2 = cross(f("bx"), f("by"), f("cx"), f("cy"), xf, yf);
                        let d3 = cross(f("cx"), f("cy"), f("ax"), f("ay"), xf, yf);
                        (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)
                    }
                };
                if on {
                    mask[y * w + x] = 1;
                }
            }
        }
    }
    (mask, w, h)
}

#[test]
fn matches_the_typescript() {
    replay("spider_trace", 0.0, |c| {
        let i = &c.input;
        if c.fn_name != "traceSpiderAlongSpokes" {
            return None;
        }
        let (mask, w, h) = mask_of(&i[0]);
        let origin = (num(&i[1]["x"]), num(&i[1]["y"]));
        let spokes: Vec<SpokeRay> = i[2]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| SpokeRay { ux: num(&s["ux"]), uy: num(&s["uy"]), length_px: num(&s["lengthPx"]) })
            .collect();
        let mut o = SpiderTraceOptions::default();
        if let Some(opts) = i[3].as_object() {
            for (k, v) in opts {
                let v = num(v);
                match k.as_str() {
                    "overshoot" => o.overshoot = v,
                    "step" => o.step = v,
                    "minRunPx" => o.min_run_px = v,
                    "ignoreCentrePx" => o.ignore_centre_px = v,
                    "crossingMaxFraction" => o.crossing_max_fraction = v,
                    other => panic!("option {other}"),
                }
            }
        }
        let out = trace_spider_along_spokes(&mask, w, h, origin, &spokes, &o);
        Some(Value::Array(
            out.iter()
                .map(|c| {
                    json!({
                        "index": c.index,
                        "runs": c.runs.iter().map(|r| json!({ "fromPx": enc(r.from_px), "toPx": enc(r.to_px), "atPx": enc(r.at_px) })).collect::<Vec<_>>(),
                        "atPx": c.at_px.map_or(Value::Null, enc),
                        "reason": c.reason.map_or(Value::Null, |r| json!(r.as_str())),
                    })
                })
                .collect(),
        ))
    });
}

/// A square on four axes of 60 px, one pixel wide, its corners on the axes; the axes' own pixels are not its color.
fn thin_square(reach: f64) -> Vec<u8> {
    let mut mask = vec![0u8; 161 * 161];
    let corner = |k: usize| {
        let a = std::f64::consts::FRAC_PI_2 * k as f64;
        (80.0 + reach * a.sin(), 80.0 - reach * a.cos())
    };
    for k in 0..4 {
        let (a, b) = (corner(k), corner(k + 1));
        for i in 0..=400 {
            let t = i as f64 / 400.0;
            let (x, y) = ((a.0 + t * (b.0 - a.0)).round() as usize, (a.1 + t * (b.1 - a.1)).round() as usize);
            if x != 80 && y != 80 {
                mask[y * 161 + x] = 1;
            }
        }
    }
    mask
}

const FOUR: [SpokeRay; 4] =
    [SpokeRay { ux: 0.0, uy: -1.0, length_px: 60.0 }, SpokeRay { ux: 1.0, uy: 0.0, length_px: 60.0 }, SpokeRay { ux: 0.0, uy: 1.0, length_px: 60.0 }, SpokeRay { ux: -1.0, uy: 0.0, length_px: 60.0 }];

#[test]
fn a_thin_line_hidden_by_the_axis_is_followed_up_to_it() {
    let mask = thin_square(41.0);
    let read = |beside_px| trace_spider_along_spokes(&mask, 161, 161, (80.0, 80.0), &FOUR, &SpiderTraceOptions { beside_px, ..Default::default() });
    assert!(read(0.0).iter().all(|c| c.at_px.is_none()));
    for c in read(6.0) {
        let at = c.at_px.expect("a crossing on every axis");
        assert!((at - 41.0).abs() < 0.8, "{at}");
    }
}

#[test]
fn two_thin_lines_beside_an_axis_are_no_one_crossing() {
    let (a, b) = (thin_square(41.0), thin_square(25.0));
    let mask: Vec<u8> = a.iter().zip(&b).map(|(a, b)| a | b).collect();
    let read = trace_spider_along_spokes(&mask, 161, 161, (80.0, 80.0), &FOUR, &SpiderTraceOptions { beside_px: 6.0, ..Default::default() });
    assert!(read.iter().all(|c| c.at_px.is_none()));
}
