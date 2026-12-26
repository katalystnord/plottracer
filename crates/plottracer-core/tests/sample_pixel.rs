mod common;
use common::*;
use plottracer_core::algorithms::sample_pixel::*;
use serde_json::{json, Value};

fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

fn enc_rgb(c: Option<[f64; 3]>) -> Value {
    match c {
        Some(c) => json!([c[0], c[1], c[2]]),
        None => json!(["__undefined__", "__undefined__", "__undefined__"]),
    }
}

fn both(src: &PixelSource, i: &Value) -> Value {
    let (x, y) = (num(&i["x"]), num(&i["y"]));
    json!({ "pixel": enc_rgb(sample_pixel_rgb(src, x, y)), "ink": enc_rgb(sample_ink_rgb(src, x, y, num(&i["radius"]) as i64)) })
}

#[test]
fn matches_the_typescript() {
    replay("sample_pixel", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "png" => {
                let img = read_png(i["path"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(&img.data) })
            }
            "both" => {
                let im = &i["image"];
                let data: Vec<u8> = im["data"].as_array().unwrap().iter().map(|v| num(v) as u8).collect();
                let src = PixelSource { data: &data, width: num(&im["width"]) as usize, height: num(&im["height"]) as usize };
                both(&src, i)
            }
            "bothImage" => {
                let img = read_png(i["path"].as_str().unwrap());
                both(&PixelSource { data: &img.data, width: img.width, height: img.height }, i)
            }
            _ => return None,
        })
    });
}
