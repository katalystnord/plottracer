mod common;
use common::*;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::ocr_region::*;
use serde_json::{json, Value};

fn fnv(values: &[u8]) -> u32 {
    let mut h: u32 = 2166136261;
    for &v in values {
        h ^= v as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}
fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}
fn pix(d: &[u8]) -> Value {
    if d.len() <= 4096 { json!({ "hex": d.iter().map(|b| format!("{b:02x}")).collect::<String>() }) } else { json!({ "hash": fnv(d), "len": d.len() }) }
}
fn crop_json(c: Option<OcrCrop>) -> Value {
    c.map_or(Value::Null, |c| json!({ "width": c.width, "height": c.height, "data": pix(&c.data) }))
}
fn rect(v: &Value) -> CropRect {
    CropRect { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) }
}
fn absent(v: &Value) -> bool {
    v.is_null() || v.as_str() == Some("__undefined__")
}
/// `{w, h, hex}` or `{file}` (whole) or `{file, rect}` (that crop).
fn image(v: &Value) -> (Vec<u8>, usize, usize) {
    if let Some(f) = v["file"].as_str() {
        let im = read_png(f);
        if v["rect"].is_object() {
            let c = crop_for_ocr(&im.data, im.width, im.height, &rect(&v["rect"]), 0).unwrap();
            return (c.data, c.width, c.height);
        }
        return (im.data, im.width, im.height);
    }
    (hex(v["hex"].as_str().unwrap()), v["w"].as_u64().unwrap() as usize, v["h"].as_u64().unwrap() as usize)
}

#[test]
fn matches_the_typescript() {
    replay("engine_ocr_region", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "cropForOcr" => {
                let (d, w, h) = image(&i[0]);
                crop_json(crop_for_ocr(&d, w, h, &rect(&i[1]), i[2].as_u64().unwrap() as u8))
            }
            "upscaleForOcr" => {
                let (data, width, height) = image(&i[0]);
                let min = if absent(&i[1]) { OCR_MIN_HEIGHT } else { i[1].as_u64().unwrap() as usize };
                crop_json(Some(upscale_for_ocr(&OcrCrop { data, width, height }, min)))
            }
            "upscaleBy" => {
                let (data, width, height) = image(&i[0]);
                crop_json(Some(upscale_by(&OcrCrop { data, width, height }, i[1].as_u64().unwrap() as usize)))
            }
            "normalizeOcrText" => json!(normalize_ocr_text(i[0].as_str().unwrap())),
            "axisQuarterTurn" => {
                let rows: Vec<Vec<f64>> = i[0].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(num).collect()).collect();
                json!(axis_quarter_turn(&rows))
            }
            "labelRegionsInBand" => {
                let dividers: Vec<(f64, f64)> = i[1].as_array().unwrap().iter().map(|d| (num(&d["x"]), num(&d["y"]))).collect();
                Value::Array(
                    label_regions_in_band(&rect(&i[0]), &dividers, i[2].as_str() == Some("x"))
                        .iter()
                        .map(|r| json!({ "categoryIndex": r.category_index, "rect": { "x": enc(r.rect.x), "y": enc(r.rect.y), "width": enc(r.rect.width), "height": enc(r.rect.height) } }))
                        .collect(),
                )
            }
            "axisRunsAlong" => json!(if axis_runs_along_x((num(&i[0]["x"]), num(&i[0]["y"])), (num(&i[1]["x"]), num(&i[1]["y"]))) { "x" } else { "y" }),
            _ => return None,
        })
    });
}
