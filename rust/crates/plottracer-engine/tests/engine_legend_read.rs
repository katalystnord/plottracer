mod common;
use common::*;
use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::legend_read::*;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;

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
fn to_hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}
fn bx(v: &Value) -> IBox {
    IBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn bj(b: &IBox) -> Value {
    json!({ "x0": enc(b.x0), "y0": enc(b.y0), "x1": enc(b.x1), "y1": enc(b.y1) })
}
fn rgb(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn rgb_j(c: Option<Rgb>) -> Value {
    c.map_or(Value::Null, |c| json!([enc(c[0]), enc(c[1]), enc(c[2])]))
}
type Img = (Vec<u8>, usize, usize);

/// `{file}`, `{file, k}` (scaled by k to the nearest pixel, as the generator scales it), `{w, h, pal, idx}`, `{w, h, hex}`.
fn decode(v: &Value) -> Img {
    if let Some(f) = v["file"].as_str() {
        let im = read_png(f);
        if v["k"].is_null() {
            return (im.data, im.width, im.height);
        }
        let k = num(&v["k"]);
        let (ww, hh) = (js::round(im.width as f64 * k) as usize, js::round(im.height as f64 * k) as usize);
        let mut data = vec![0u8; ww * hh * 4];
        for y in 0..hh {
            for x in 0..ww {
                let sy = ((y as f64 / k).floor() as usize).min(im.height - 1);
                let sx = ((x as f64 / k).floor() as usize).min(im.width - 1);
                let from = (sy * im.width + sx) * 4;
                data[(y * ww + x) * 4..(y * ww + x) * 4 + 4].copy_from_slice(&im.data[from..from + 4]);
            }
        }
        return (data, ww, hh);
    }
    let (w, h) = (v["w"].as_u64().unwrap() as usize, v["h"].as_u64().unwrap() as usize);
    if let Some(idx) = v["idx"].as_str() {
        let pal: Vec<Vec<u8>> = v["pal"].as_array().unwrap().iter().map(|c| c.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect()).collect();
        return (idx.chars().flat_map(|ch| pal[ch.to_digit(36).unwrap() as usize].clone()).collect(), w, h);
    }
    (hex(v["hex"].as_str().unwrap()), w, h)
}

fn entries(es: &[LegendEntry]) -> Value {
    Value::Array(
        es.iter()
            .map(|e| {
                json!({
                    "name": e.name, "colour": rgb_j(e.colour), "sample": e.sample.map(|s| s.as_str()),
                    "textBox": bj(&e.text_box), "sampleBox": e.sample_box.as_ref().map_or(Value::Null, bj),
                })
            })
            .collect(),
    )
}

#[test]
fn matches_the_typescript() {
    let cache: RefCell<HashMap<String, std::rc::Rc<Img>>> = RefCell::new(HashMap::new());
    let image = |v: &Value| -> std::rc::Rc<Img> {
        let key = if let Some(r) = v["ref"].as_u64() { format!("ref{r}") } else { v.to_string() };
        if let Some(im) = cache.borrow().get(&key) {
            return im.clone();
        }
        let im = std::rc::Rc::new(decode(v));
        cache.borrow_mut().insert(key, im.clone());
        im
    };
    replay("engine_legend_read", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "pngChecksum" => {
                let im = read_png(i[0].as_str().unwrap());
                json!({ "width": im.width, "height": im.height, "hash": fnv(&im.data) })
            }
            "image" => {
                let im = std::rc::Rc::new(decode(&i[1]));
                let n = im.1 * im.2;
                cache.borrow_mut().insert(format!("ref{}", i[0].as_u64().unwrap()), im);
                json!(n)
            }
            "readLegendFromDrawing" => {
                let d = PlacedDrawing {
                    px_per_pt: 1.0,
                    text: Vec::new(),
                    shapes: i[0]["shapes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|s| PlacedShape {
                            subs: s["subs"].as_array().unwrap().iter().map(|sp| sp.as_array().unwrap().iter().map(|p| [num(&p[0]), num(&p[1])]).collect()).collect(),
                            stroked: s["stroked"].as_bool().unwrap(),
                            filled: s["filled"].as_bool().unwrap(),
                            stroke: rgb(&s["stroke"]),
                            fill: rgb(&s["fill"]),
                            line_width: 1.0,
                            dash: None,
                            clip: None,
                            confidence: None,
                        })
                        .collect(),
                };
                let text: Vec<PlacedText> = i[1]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| PlacedText { str: t["str"].as_str().unwrap().to_string(), r#box: bx(&t["box"]), size: num(&t["size"]), confidence: None, alternatives: None })
                    .collect();
                entries(&read_legend_from_drawing(&d, &text, &bx(&i[2])))
            }
            "readLegendFromPixels" => {
                let im = image(&i[1]);
                let words: Vec<OcrWord> = i[0].as_array().unwrap().iter().map(|w| OcrWord { text: w["text"].as_str().unwrap().to_string(), bbox: bx(&w["bbox"]) }).collect();
                entries(&read_legend_from_pixels(&words, &im.0, im.1, im.2, &bx(&i[2])))
            }
            "swatchFill" => {
                let im = image(&i[0]);
                rgb_j(swatch_fill(&im.0, im.1, im.2, &bx(&i[1])))
            }
            "sampleInk" => {
                let im = image(&i[0]);
                rgb_j(sample_ink(&im.0, im.1, im.2, &bx(&i[1])))
            }
            "whitenColour" => {
                let mut d = image(&i[0]).0.clone();
                whiten_colour(&mut d);
                if i[0]["hex"].is_string() { json!({ "hex": to_hex(&d) }) } else { json!({ "hash": fnv(&d), "len": d.len() }) }
            }
            _ => return None,
        })
    });
}
