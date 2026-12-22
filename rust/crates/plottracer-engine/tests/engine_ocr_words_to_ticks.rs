mod common;
use common::*;
use plottracer_engine::ocr_deskew::deskew_band;
use plottracer_engine::ocr_words_to_ticks::*;
use serde_json::{json, Value};

/// The data writes the en and em dashes as {U+2013} and {U+2014} (the repository refuses the characters themselves).
fn decode(s: &str) -> String {
    s.replace("{U+2013}", &char::from_u32(0x2013).unwrap().to_string()).replace("{U+2014}", &char::from_u32(0x2014).unwrap().to_string())
}
fn encode(s: &str) -> String {
    s.replace(char::from_u32(0x2013).unwrap(), "{U+2013}").replace(char::from_u32(0x2014).unwrap(), "{U+2014}")
}

#[test]
fn matches_the_typescript() {
    replay("engine_ocr_words_to_ticks", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "wordsToTicks" => {
                let words: Vec<OcrWord> = i[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|w| OcrWord {
                        text: decode(w["text"].as_str().unwrap()),
                        confidence: num(&w["confidence"]),
                        bbox: WordBox { x0: num(&w["bbox"]["x0"]), y0: num(&w["bbox"]["y0"]), x1: num(&w["bbox"]["x1"]), y1: num(&w["bbox"]["y1"]) },
                    })
                    .collect();
                let f = &i[1];
                // the frame: identity, or deskew_band's own map of a blank band, shifted by its origin
                let band = if f.is_null() {
                    None
                } else {
                    let (w, h) = (num(&f["w"]) as usize, num(&f["h"]) as usize);
                    Some((deskew_band(&vec![0u8; w * h * 4], w, h, num(&f["radians"])), num(&f["ox"]), num(&f["oy"])))
                };
                let to_source = |x: f64, y: f64| match &band {
                    None => (x, y),
                    Some((b, ox, oy)) => {
                        let p = b.to_source(x, y);
                        (p.0 + ox, p.1 + oy)
                    }
                };
                let dividers: Vec<(f64, f64)> = i[2].as_array().unwrap().iter().map(|d| (num(&d["x"]), num(&d["y"]))).collect();
                let along = if i[3].as_str() == Some("y") { Along::Y } else { Along::X };
                Value::Array(
                    words_to_ticks(&words, to_source, &dividers, along, num(&i[4]))
                        .iter()
                        .map(|t| json!({ "categoryIndex": t.category_index, "text": encode(&t.text), "confidence": enc(t.confidence) }))
                        .collect(),
                )
            }
            _ => return None,
        })
    });
}
