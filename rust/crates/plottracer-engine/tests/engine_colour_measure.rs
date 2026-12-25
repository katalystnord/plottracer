mod common;
use common::*;
use plottracer_core::algorithms::color_bar::{ColorBarSample, ColorBarStrip, Point2D};
use plottracer_core::algorithms::color_scale::{ColorScale, ColorScaleTick};
use plottracer_engine::colour_measure::*;
use serde_json::{json, Value};

fn rgb(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn p2(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn strip(v: &Value) -> ColorBarStrip {
    ColorBarStrip {
        samples: v["samples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| ColorBarSample { t: num(&s["t"]), rgb: rgb(&s["rgb"]), noise: num(&s["noise"]) })
            .collect(),
        from: p2(&v["from"]),
        to: p2(&v["to"]),
        thickness: num(&v["thickness"]),
    }
}

#[test]
fn matches_the_typescript() {
    let cases = load("engine_colour_measure");
    let strips: Vec<ColorBarStrip> = cases.iter().filter(|c| c.fn_name == "strip").map(|c| strip(&c.output)).collect();
    replay("engine_colour_measure", 0.0, |c| {
        Some(match c.fn_name.as_str() {
            // the strips are inputs; their case checks the reconstruction reads every field
            "strip" => {
                let s = &strips[c.input[0].as_u64().unwrap() as usize];
                json!({
                    "samples": s.samples.iter().map(|x| json!({ "t": enc(x.t), "rgb": [enc(x.rgb[0]), enc(x.rgb[1]), enc(x.rgb[2])], "noise": enc(x.noise) })).collect::<Vec<_>>(),
                    "from": { "x": enc(s.from.x), "y": enc(s.from.y) },
                    "to": { "x": enc(s.to.x), "y": enc(s.to.y) },
                    "thickness": enc(s.thickness),
                })
            }
            "colourMeasureReading" => {
                let spec = &c.input[1];
                let scale = if spec.is_null() {
                    None
                } else {
                    let t = |v: &Value| ColorScaleTick { point: p2(&v["point"]), value: num(&v["value"]) };
                    Some(ColorScale { edges: None,
                        strip: strips[spec["strip"].as_u64().unwrap() as usize].clone(),
                        ticks: [t(&spec["ticks"][0]), t(&spec["ticks"][1])],
                        log: spec["log"].as_bool().unwrap(),
                    })
                };
                let r = colour_measure_reading(rgb(&c.input[0]), scale.as_ref());
                json!({
                    "rgb": [enc(r.rgb[0]), enc(r.rgb[1]), enc(r.rgb[2])],
                    "value": r.value.map(enc).unwrap_or(Value::Null),
                    "calibrated": r.calibrated,
                })
            }
            _ => return None,
        })
    });
}
