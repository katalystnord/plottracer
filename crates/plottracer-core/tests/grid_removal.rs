mod common;
use common::*;
use plottracer_core::algorithms::grid_removal::*;
use serde_json::{json, Value};

fn fnv(values: impl IntoIterator<Item = u32>) -> u32 {
    let mut h: u32 = 2166136261;
    for v in values {
        h ^= v;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn to_hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn rgb(v: &Value) -> Rgb {
    let a = v.as_array().unwrap();
    [num(&a[0]), num(&a[1]), num(&a[2])]
}

fn summary(src: &[u8], out: &GridRemovalResult) -> Value {
    let changed = out.data.iter().zip(src).filter(|(a, b)| a != b).count();
    json!({
        "width": out.width, "height": out.height, "keepZoom": out.keep_zoom,
        "hash": fnv(out.data.iter().map(|&b| b as u32)), "changed": changed,
    })
}

#[test]
fn matches_the_typescript() {
    replay("grid_removal", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "readPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(img.data.iter().map(|&b| b as u32)) })
            }
            "removeGridLinesOp" => {
                let src = hex(i["pixels"].as_str().unwrap());
                let (w, h) = (num(&i["width"]) as usize, num(&i["height"]) as usize);
                let out = remove_grid_lines_op(&src, w, h, rgb(&i["gridRGB"]), rgb(&i["replaceRGB"]), num(&i["tol"]));
                let mut s = summary(&src, &out);
                s["data"] = json!(to_hex(&out.data));
                s
            }
            "removeGridLinesOpPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                let out = remove_grid_lines_op(&img.data, img.width, img.height, rgb(&i["gridRGB"]), rgb(&i["replaceRGB"]), num(&i["tol"]));
                summary(&img.data, &out)
            }
            "hexToRGB" => match hex_to_rgb(i[0].as_str().unwrap()) {
                Some(c) => json!(c),
                None => Value::Null,
            },
            _ => return None,
        })
    });
}
