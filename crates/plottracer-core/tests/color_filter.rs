mod common;
use common::*;
use plottracer_core::algorithms::color_filter::*;
use serde_json::{json, Value};

fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h
}

fn rgb(v: &Value) -> Rgb {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}

fn region(v: &Value) -> Option<FilterRegion> {
    if v.is_object() {
        Some(FilterRegion { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) })
    } else {
        None
    }
}

fn mode(v: &Value) -> ColorFilterMode {
    if v == "background" { ColorFilterMode::Background } else { ColorFilterMode::Foreground }
}

fn bytes(v: &Value) -> Vec<u8> {
    v.as_array().unwrap().iter().map(|x| num(x) as u8).collect()
}

#[test]
fn matches_the_typescript() {
    // Exact: masks, counts and bytes are integers.
    replay("color_filter", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "png" => {
                let img = read_png(i["path"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(&img.data) })
            }
            "colorFilter" => {
                let (w, h) = (num(&i["width"]) as usize, num(&i["height"]) as usize);
                let r = color_filter(&bytes(&i["src"]), w, h, rgb(&i["target"]), num(&i["tolerance"]), mode(&i["mode"]), region(&i["region"]).as_ref());
                json!({ "mask": r.mask, "count": r.count })
            }
            "colorFilterImage" => {
                let img = read_png(i["path"].as_str().unwrap());
                let r = color_filter(&img.data, img.width, img.height, rgb(&i["target"]), num(&i["tolerance"]), mode(&i["mode"]), region(&i["region"]).as_ref());
                json!({ "count": r.count, "hash": fnv(&r.mask) })
            }
            "maskToRGBA" => {
                let rgba = &i["rgba"];
                let out = mask_to_rgba(&bytes(&i["mask"]), num(&i["width"]) as usize, num(&i["height"]) as usize, [num(&rgba[0]), num(&rgba[1]), num(&rgba[2]), num(&rgba[3])]);
                json!(out)
            }
            _ => return None,
        })
    });
}
