mod common;
use common::*;
use plottracer_core::algorithms::find_lines::line_key::*;
use serde_json::{json, Value};

fn p2(v: &Value) -> [f64; 2] {
    [num(&v[0]), num(&v[1])]
}
fn tick(v: &Value) -> KeyTick {
    KeyTick { t: num(&v["t"]), value: num(&v["value"]) }
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, enc)
}
fn enc_rgb(c: &[f64; 3]) -> Value {
    json!([enc(c[0]), enc(c[1]), enc(c[2])])
}

/// Exact (tolerance 0): log10 and pow are V8's.
#[test]
fn matches_the_typescript() {
    let img = read_png("algorithms/__tests__/fixtures/findLines/contour-coloured-key.png");
    let key_of = |v: &Value| read_line_key(&img.data, img.width, img.height, p2(&v[0]), p2(&v[1])).unwrap();
    replay("line_key", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "readLineKey" => match read_line_key(&img.data, img.width, img.height, p2(&i[1]), p2(&i[2])) {
                None => Value::Null,
                Some(k) => json!({
                    "samples": k.samples.iter().map(|s| json!({ "t": enc(s.t), "rgb": enc_rgb(&s.rgb) })).collect::<Vec<_>>(),
                    "from": [enc(k.from[0]), enc(k.from[1])],
                    "to": [enc(k.to[0]), enc(k.to[1])],
                }),
            },
            "keyPosition" => enc(key_position(&key_of(&i[1]), p2(&i[2]))),
            "keyPositionOfColour" => {
                let rgb = [num(&i[2][0]), num(&i[2][1]), num(&i[2][2])];
                opt(key_position_of_colour(&key_of(&i[1]), rgb, if i[3].is_null() { 30.0 } else { num(&i[3]) }))
            }
            "lineInkColour" => {
                let pts: Vec<[f64; 2]> = i[1].as_array().unwrap().iter().map(|p| [num(&p["x"]), num(&p["y"])]).collect();
                line_ink_colour(&img.data, img.width, img.height, &pts).map_or(Value::Null, |c| enc_rgb(&c))
            }
            "keyValueAt" => opt(key_value_at(num(&i[0]), tick(&i[1]), tick(&i[2]), i[3].as_bool().unwrap())),
            "keyResolution" => enc(key_resolution(num(&i[0]), tick(&i[1]), tick(&i[2]), i[3].as_bool().unwrap(), num(&i[4]))),
            _ => return None,
        })
    });
}
