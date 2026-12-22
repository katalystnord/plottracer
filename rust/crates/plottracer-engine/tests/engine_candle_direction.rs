mod common;
use common::*;
use plottracer_engine::candle_direction::*;
use plottracer_engine::histogram_glyph::Point2D;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;

type Rgb = [f64; 3];

fn rgb(v: &Value) -> Rgb {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn rgbs(v: &Value) -> Vec<Rgb> {
    v.as_array().unwrap().iter().map(rgb).collect()
}
fn e_rgb(c: Rgb) -> Value {
    json!([enc(c[0]), enc(c[1]), enc(c[2])])
}
fn e_opt(c: Option<Rgb>) -> Value {
    c.map(e_rgb).unwrap_or(Value::Null)
}
fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn bytes(v: &Value) -> Vec<u8> {
    v.as_array().unwrap().iter().map(|b| b.as_u64().unwrap() as u8).collect()
}
fn checksum(d: &[u8]) -> u64 {
    d.iter().fold(0u64, |h, &b| (h * 31 + b as u64) % 1_000_000_007)
}

#[test]
fn matches_the_typescript() {
    let images: Mutex<HashMap<String, Image>> = Mutex::new(HashMap::new());
    let with_image = |path: &Value, f: &dyn Fn(&Image) -> Value| -> Value {
        let path = path.as_str().unwrap().to_string();
        let mut m = images.lock().unwrap();
        let img = m.entry(path.clone()).or_insert_with(|| read_png(&path));
        f(img)
    };
    replay("engine_candle_direction", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "clusterCandleBodies" => {
                let r = cluster_candle_bodies(&rgbs(&i[0]));
                json!({ "group": r.group, "centres": r.centres.map(|[a, b]| json!([e_rgb(a), e_rgb(b)])).unwrap_or(Value::Null) })
            }
            "candleDirections" => json!(candle_directions(&rgbs(&i[0]), rgb(&i[1]), i[2].as_bool().unwrap())),
            "risingAppearance" => json!(rising_appearance([rgb(&i[0][0]), rgb(&i[0][1])], rgb(&i[1]))),
            "checksum" => with_image(&i[0], &|img| json!({ "width": img.width, "height": img.height, "sum": checksum(&img.data) })),
            "sampleBackground" => with_image(&i[0], &|img| e_rgb(sample_background(&img.data, img.width, img.height))),
            "sampleCandleBody" => with_image(&i[0], &|img| {
                e_opt(sample_candle_body(&img.data, img.width, img.height, pt(&i[1]), pt(&i[2]), num(&i[3])))
            }),
            "sampleBackgroundRaw" => {
                let d = bytes(&i[0]);
                e_rgb(sample_background(&d, i[1].as_u64().unwrap() as usize, i[2].as_u64().unwrap() as usize))
            }
            "sampleCandleBodyRaw" => {
                let d = bytes(&i[0]);
                let (w, h) = (i[1].as_u64().unwrap() as usize, i[2].as_u64().unwrap() as usize);
                e_opt(sample_candle_body(&d, w, h, pt(&i[3]), pt(&i[4]), num(&i[5])))
            }
            _ => return None,
        })
    });
}
