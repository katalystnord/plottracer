mod common;
use common::*;
use plottracer_core::algorithms::color_bar::*;
use plottracer_core::algorithms::color_scale::*;
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::heatmap_read::*;
use serde_json::{json, Value};

fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

/// The generator's plain-data projector: pixel = origin + X * ex + Y * ey, X = log10(x) on a log axis (V8's
/// log10, so the bisected centers agree to the bit).
struct Proj {
    ox: f64,
    oy: f64,
    ex: [f64; 2],
    ey: [f64; 2],
    log_x: bool,
    log_y: bool,
}

impl PixelProjector for Proj {
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D {
        let xx = if self.log_x { js::log10(x) } else { x };
        let yy = if self.log_y { js::log10(y) } else { y };
        Point2D { x: self.ox + xx * self.ex[0] + yy * self.ey[0], y: self.oy + xx * self.ex[1] + yy * self.ey[1] }
    }
}

fn proj(v: &Value) -> Proj {
    Proj {
        ox: num(&v["ox"]),
        oy: num(&v["oy"]),
        ex: [num(&v["ex"][0]), num(&v["ex"][1])],
        ey: [num(&v["ey"][0]), num(&v["ey"][1])],
        log_x: v["logX"].as_bool().unwrap(),
        log_y: v["logY"].as_bool().unwrap(),
    }
}

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

fn opt(v: &Value, k: &str) -> Option<f64> {
    v.get(k).filter(|x| !x.is_null() && *x != "__undefined__").map(num)
}

fn cells(r: Option<Vec<HeatmapCellReading>>) -> Value {
    match r {
        None => Value::Null,
        Some(cs) => Value::Array(
            cs.iter()
                .map(|c| {
                    json!({
                        "col": c.col, "row": c.row,
                        "xMin": enc(c.x_min), "xMax": enc(c.x_max), "yMin": enc(c.y_min), "yMax": enc(c.y_max),
                        "xCentre": enc(c.x_centre), "yCentre": enc(c.y_centre),
                        "samples": c.samples,
                        "rgb": [enc(c.rgb[0]), enc(c.rgb[1]), enc(c.rgb[2])],
                        "value": c.value.map(enc).unwrap_or(Value::Null),
                        "uniformity": enc(c.uniformity),
                    })
                })
                .collect(),
        ),
    }
}

fn run(data: &[u8], w: usize, h: usize, i: &Value) -> Value {
    let s = &i["strip"];
    let strip = match sample_color_bar(data, w, h, pt(&s["from"]), pt(&s["to"]), Some(num(&s["thickness"]))) {
        Err(e) => return json!({ "strip": e.code(), "cells": null }),
        Ok(s) => s,
    };
    let t = &i["ticks"];
    let ticks = [0, 1].map(|k| ColorScaleTick { point: pt(&t[k]["point"]), value: num(&t[k]["value"]) });
    let scale = ColorScale { strip, ticks, log: i["log"].as_bool().unwrap(), edges: None };
    let o = &i["options"];
    let opts = ReadHeatmapOptions { inset: opt(o, "inset"), max_samples_per_axis: opt(o, "maxSamplesPerAxis"), tolerance: opt(o, "tolerance") };
    let r = read_heatmap(data, w, h, &proj(&i["proj"]), &floats(&i["xDividers"]), &floats(&i["yDividers"]), &scale, &opts);
    json!({ "strip": null, "cells": cells(r) })
}

#[test]
fn matches_the_typescript() {
    // Exact: the color scale and this projector use V8's fdlibm.
    replay("heatmap_read", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "png" => {
                let img = read_png(i["path"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(&img.data) })
            }
            "image" => {
                let img = read_png(i["path"].as_str().unwrap());
                run(&img.data, img.width, img.height, i)
            }
            "synthetic" => {
                let im = &i["image"];
                let data: Vec<u8> = im["data"].as_array().unwrap().iter().map(|v| num(v) as u8).collect();
                run(&data, num(&im["width"]) as usize, num(&im["height"]) as usize, i)
            }
            "direct" => {
                let im = &i["image"];
                let data: Vec<u8> = im["data"].as_array().unwrap().iter().map(|v| num(v) as u8).collect();
                let samples: Vec<ColorBarSample> = i["samples"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| ColorBarSample { t: num(&s["t"]), rgb: [num(&s["rgb"][0]), num(&s["rgb"][1]), num(&s["rgb"][2])], noise: num(&s["noise"]) })
                    .collect();
                let strip = ColorBarStrip { samples, from: Point2D { x: 0.0, y: 0.0 }, to: Point2D { x: 49.0, y: 0.0 }, thickness: 1.0 };
                let ticks = [
                    ColorScaleTick { point: Point2D { x: 0.0, y: 0.0 }, value: 0.0 },
                    ColorScaleTick { point: Point2D { x: 49.0, y: 0.0 }, value: 1.0 },
                ];
                let scale = ColorScale { strip, ticks, log: false, edges: None };
                cells(read_heatmap(&data, 10, 10, &proj(&i["proj"]), &floats(&i["xDividers"]), &floats(&i["yDividers"]), &scale, &ReadHeatmapOptions::default()))
            }
            _ => return None,
        })
    });
}
