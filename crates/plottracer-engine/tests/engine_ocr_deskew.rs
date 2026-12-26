mod common;
use common::*;
use plottracer_engine::image_edit::{crop_image, CropRect};
use plottracer_engine::ocr_deskew::*;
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
const PROBES: [(f64, f64); 5] = [(0.0, 0.0), (10.0, 10.0), (3.5, 7.25), (60.0, 40.0), (-5.0, 100.0)];

#[test]
fn matches_the_typescript() {
    replay("engine_ocr_deskew", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "findBandAngle" => {
                let table: Vec<f64> = i[0].as_array().unwrap().iter().map(num).collect();
                let reader = |rad: f64| {
                    let k = plottracer_core::algorithms::find_lines::geom::js::round((rad * 180.0) / std::f64::consts::PI) + 180.0;
                    table[k as usize]
                };
                match find_band_angle(reader, num(&i[1]), num(&i[2])) {
                    None => Value::Null,
                    Some(a) => json!({
                        "radians": enc(a.radians),
                        "sweep": a.sweep.iter().map(|s| json!({ "radians": enc(s.radians), "meanConfidence": enc(s.mean_confidence) })).collect::<Vec<_>>(),
                    }),
                }
            }
            "deskewBand" => {
                let (d, w, h) = if let Some(f) = i[0]["file"].as_str() {
                    let im = read_png(f);
                    let r = &i[0]["rect"];
                    let rect = CropRect { x: num(&r["x"]), y: num(&r["y"]), width: num(&r["width"]), height: num(&r["height"]) };
                    let cr = crop_image(&im.data, im.width, im.height, &rect).unwrap();
                    (cr.data, cr.width, cr.height)
                } else {
                    (hex(i[0]["hex"].as_str().unwrap()), i[0]["w"].as_u64().unwrap() as usize, i[0]["h"].as_u64().unwrap() as usize)
                };
                let b = deskew_band(&d, w, h, num(&i[1]));
                json!({
                    "width": b.width, "height": b.height, "data": pix(&b.data),
                    "toSource": PROBES.iter().map(|&(x, y)| { let p = b.to_source(x, y); json!({ "x": enc(p.0), "y": enc(p.1) }) }).collect::<Vec<_>>(),
                })
            }
            _ => return None,
        })
    });
}
