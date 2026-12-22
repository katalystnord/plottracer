mod common;
use common::*;
use plottracer_core::algorithms::find_lines::labels::*;
use plottracer_core::algorithms::find_lines::lines::{FoundLine, PointRole};
use serde_json::{json, Value};
use std::collections::HashMap;

type Pt = [f64; 2];

fn fnv(b: &[u8]) -> String {
    let mut h: u32 = 0x811c9dc5;
    for &x in b {
        h = (h ^ x as u32).wrapping_mul(0x01000193);
    }
    format!("{h:x}")
}
fn pt(v: &Value) -> Pt {
    [num(&v[0]), num(&v[1])]
}
fn ept(p: Pt) -> Value {
    json!([enc(p[0]), enc(p[1])])
}
fn opt(v: Option<f64>) -> Value {
    v.map_or(Value::Null, enc)
}
fn slot_in(v: &Value) -> LabelSlot {
    LabelSlot {
        line: v["line"].as_u64().unwrap() as usize,
        p0: pt(&v["p0"]),
        p1: pt(&v["p1"]),
        angle: num(&v["angle"]),
        half_h: num(&v["halfH"]),
        ink_from: num(&v["inkFrom"]),
        ink_to: num(&v["inkTo"]),
    }
}
fn slot_out(s: &LabelSlot) -> Value {
    json!({ "line": s.line, "p0": ept(s.p0), "p1": ept(s.p1), "angle": enc(s.angle), "halfH": enc(s.half_h), "inkFrom": enc(s.ink_from), "inkTo": enc(s.ink_to) })
}
fn line_in(v: &Value) -> FoundLine {
    FoundLine {
        points: v["points"].as_array().unwrap().iter().map(pt).collect(),
        roles: v["roles"].as_array().unwrap().iter().map(|_| PointRole::Measured).collect(),
        closed: v["closed"].as_bool().unwrap(),
        gaps: v["gaps"].as_array().unwrap().iter().map(|g| (pt(&g[0]), pt(&g[1]))).collect(),
    }
}
fn raw_in(v: &Value) -> Vec<RawRead> {
    v.as_array().unwrap().iter().map(|r| RawRead { text: r["text"].as_array().map(|c| c.iter().map(|u| char::from_u32(u.as_u64().unwrap() as u32).unwrap()).collect()), confidence: if r["confidence"].is_null() { None } else { Some(num(&r["confidence"])) } }).collect()
}
fn read_out(r: &SlotRead) -> Value {
    json!({ "text": r.text, "confidence": opt(r.confidence), "value": opt(r.value), "refused": r.refused })
}

/// Exact: slot geometry, crop bytes (by hash) and every read's text and reason.
#[test]
fn matches_the_typescript() {
    let imgs: HashMap<String, Image> = ["samples/contour-potential-energy.png", "algorithms/__tests__/fixtures/findLines/contour-coloured-key.png"]
        .iter()
        .map(|p| (p.to_string(), read_png(p)))
        .collect();
    replay("labels", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "labelSlots" => {
                let lines: Vec<FoundLine> = i[0].as_array().unwrap().iter().map(line_in).collect();
                let ink: Vec<Vec<Pt>> = i[1].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(pt).collect()).collect();
                json!(label_slots(&lines, &ink, num(&i[2])).iter().map(slot_out).collect::<Vec<_>>())
            }
            "slotCrop" => {
                let img = &imgs[i[0].as_str().unwrap()];
                let cut = if i[4].is_null() { None } else { Some(num(&i[4])) };
                let (data, w, h) = slot_crop(&img.data, img.width, img.height, &slot_in(&i[1]), num(&i[2]), num(&i[3]) as usize, cut);
                json!({ "width": w, "height": h, "hash": fnv(&data) })
            }
            "readSlots" => {
                let mc = if i[1].is_null() { MIN_CONFIDENCE } else { num(&i[1]) };
                json!(read_slots(&raw_in(&i[0]), mc).iter().map(read_out).collect::<Vec<_>>())
            }
            "levelsFromReads" => {
                let lines = num(&i[0]) as usize;
                let slots: Vec<LabelSlot> = i[1]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| LabelSlot { line: l.as_u64().unwrap() as usize, p0: [0.0; 2], p1: [0.0; 2], angle: 0.0, half_h: 0.0, ink_from: 0.0, ink_to: 0.0 })
                    .collect();
                let reads: Vec<SlotRead> = i[2]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| SlotRead { text: String::new(), confidence: None, value: if v.is_null() { None } else { Some(num(v)) }, refused: None })
                    .collect();
                json!(levels_from_reads(lines, &slots, &reads)
                    .iter()
                    .map(|l| json!({ "value": opt(l.value), "conflict": l.conflict.as_ref().map(|c| c.iter().map(|&x| enc(x)).collect::<Vec<_>>()) }))
                    .collect::<Vec<_>>())
            }
            _ => return None,
        })
    });
}
