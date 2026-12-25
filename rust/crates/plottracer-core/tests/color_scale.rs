mod common;
use common::*;
use plottracer_core::algorithms::color_bar::*;
use plottracer_core::algorithms::color_scale::*;
use serde_json::{json, Value};

fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

fn rgb(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}

fn o(x: Option<f64>) -> Value {
    x.map(enc).unwrap_or(Value::Null)
}

fn ticks(v: &Value) -> [ColorScaleTick; 2] {
    [0, 1].map(|i| ColorScaleTick { point: pt(&v[i]["point"]), value: num(&v[i]["value"]) })
}

fn band(b: &ColorValueBand) -> Value {
    json!({ "value": enc(b.value), "low": enc(b.low), "high": enc(b.high), "distance": enc(b.distance) })
}

fn readings(scale: &ColorScale, i: &Value) -> Value {
    let arr = |k: &str| i[k].as_array().unwrap().clone();
    let colors: Vec<Value> = arr("queries")
        .iter()
        .map(|q| match read_color(scale, rgb(q)) {
            None => Value::Null,
            Some(r) => {
                let mut v = band(&r.band);
                v["atKeyLimit"] = json!(r.at_key_limit);
                v["rivals"] = Value::Array(r.rivals.iter().map(band).collect());
                v
            }
        })
        .collect();
    json!({
        "check": check_color_scale(scale).map(|r| json!(r.code())).unwrap_or(Value::Null),
        "values": arr("ts").iter().map(|t| o(value_at_position(scale, num(t)))).collect::<Vec<_>>(),
        "positions": arr("vs").iter().map(|v| o(position_at_value(scale, num(v)))).collect::<Vec<_>>(),
        "colors": colors,
    })
}

#[test]
fn matches_the_typescript() {
    // Exact: ln and exp are V8's fdlibm.
    replay("color_scale", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "png" => {
                let img = read_png(i["path"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(&img.data) })
            }
            "checkColorScaleValues" => check_color_scale_values(num(&i["a"]), num(&i["b"]), i["log"].as_bool().unwrap())
                .map(|r| json!(r.code()))
                .unwrap_or(Value::Null),
            "valueAtParam" => o(value_at_param(num(&i["t"]), num(&i["ta"]), num(&i["tb"]), num(&i["va"]), num(&i["vb"]), i["log"].as_bool().unwrap())),
            "scale" => {
                let s = &i["scale"];
                let st = &s["strip"];
                let samples = st["samples"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| ColorBarSample { t: num(&x["t"]), rgb: rgb(&x["rgb"]), noise: num(&x["noise"]) })
                    .collect();
                let strip = ColorBarStrip { samples, from: pt(&st["from"]), to: pt(&st["to"]), thickness: num(&st["thickness"]) };
                readings(&ColorScale { strip, ticks: ticks(&s["ticks"]), log: s["log"].as_bool().unwrap(), edges: None }, i)
            }
            "fixture" => {
                let img = read_png(i["path"].as_str().unwrap());
                let strip = sample_color_bar(&img.data, img.width, img.height, pt(&i["from"]), pt(&i["to"]), Some(num(&i["thickness"]))).expect("the key samples");
                readings(&ColorScale { strip, ticks: ticks(&i["ticks"]), log: i["log"].as_bool().unwrap(), edges: None }, i)
            }
            _ => return None,
        })
    });
}
