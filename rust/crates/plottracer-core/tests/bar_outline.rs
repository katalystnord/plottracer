mod common;
use common::*;
use plottracer_core::algorithms::bar_outline::*;
use plottracer_core::algorithms::blob_detect::*;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use serde_json::{json, Value};

fn fnv(values: impl IntoIterator<Item = u32>) -> u32 {
    let mut h: u32 = 2166136261;
    for v in values {
        h ^= v;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn color_mask(img: &Image, rgb: &Value, tol: f64) -> Vec<u8> {
    let c: Vec<f64> = rgb.as_array().unwrap().iter().map(num).collect();
    img.data
        .chunks(4)
        .map(|p| {
            let (dr, dg, db) = (p[0] as f64 - c[0], p[1] as f64 - c[1], p[2] as f64 - c[2]);
            (dr * dr + dg * dg + db * db <= tol * tol) as u8
        })
        .collect()
}

/// The generator's `figure` recipe, drawn the same way.
fn figure(o: &Value) -> (Vec<u8>, usize, usize) {
    let g = |k: &str| num(&o[k]) as i64;
    let (w, h) = (g("width"), g("height"));
    let (paper, fill) = (g("paper") as u8, g("fill") as u8);
    let mut data = vec![0u8; (w * h * 4) as usize];
    let mut put = |x: i64, y: i64, v: u8| {
        let i = ((y * w + x) * 4) as usize;
        data[i..i + 4].copy_from_slice(&[v, v, v, 255]);
    };
    for y in 0..h {
        for x in 0..w {
            put(x, y, paper);
        }
    }
    let outline = if o["outline"].is_null() { None } else { Some(g("outline") as u8) };
    let ow = if outline.is_some() { g("outlineWidth") } else { 0 };
    let (top, bottom) = (g("top"), g("bottom"));
    for y in top - ow..bottom + ow {
        for x in g("left")..g("right") {
            if y < 0 || y >= h {
                continue;
            }
            put(x, y, if y < top || y >= bottom { outline.unwrap() } else { fill });
        }
    }
    (data, w as usize, h as usize)
}

fn enc_box(b: &Box) -> Value {
    json!({ "minX": enc(b.min_x), "minY": enc(b.min_y), "maxX": enc(b.max_x), "maxY": enc(b.max_y) })
}

#[test]
fn matches_the_typescript() {
    replay("bar_outline", 0.0, |c| {
        let i = &c.input;
        let axis = || CategoryAxis::parse(i["axis"].as_str().unwrap()).unwrap();
        Some(match c.fn_name.as_str() {
            "MAX_OUTLINE_PX" => json!(MAX_OUTLINE_PX),
            "readPng" => {
                let img = read_png(i["png"].as_str().unwrap());
                json!({ "width": img.width, "height": img.height, "hash": fnv(img.data.iter().map(|&b| b as u32)) })
            }
            "extendAcrossOutline" => {
                let (data, w, h) = figure(&i["recipe"]);
                let b = &i["box"];
                let bx = Box { min_x: num(&b["minX"]), min_y: num(&b["minY"]), max_x: num(&b["maxX"]), max_y: num(&b["maxY"]) };
                enc_box(&extend_across_outline(&data, w, h, bx, axis(), num(&i["fillLuma"])))
            }
            "extendAcrossOutlinePng" => {
                let img = read_png(i["png"].as_str().unwrap());
                let mask = color_mask(&img, &i["rgb"], num(&i["tol"]));
                let opts = BlobDetectOptions { min_diameter: Some(2.0), ..Default::default() };
                let fill_luma = num(&i["fillLuma"]);
                Value::Array(
                    detect_blobs(&mask, img.width, img.height, opts)
                        .iter()
                        .map(|b| {
                            let bx = Box { min_x: b.bbox.min_x, min_y: b.bbox.min_y, max_x: b.bbox.max_x, max_y: b.bbox.max_y };
                            enc_box(&extend_across_outline(&img.data, img.width, img.height, bx, axis(), fill_luma))
                        })
                        .collect(),
                )
            }
            _ => return None,
        })
    });
}
