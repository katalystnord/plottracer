mod common;
use common::*;
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::geom::Pt;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::bar_detect_run::BarDetectBaseline;
use plottracer_engine::bars_from_drawing::*;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;

fn pt(v: &Value) -> Pt {
    [num(&v[0]), num(&v[1])]
}
fn bx(v: &Value) -> IBox {
    IBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn rgb(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn drawing(v: &Value) -> PlacedDrawing {
    PlacedDrawing {
        shapes: v["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| PlacedShape {
                subs: s["subs"].as_array().unwrap().iter().map(|sp| sp.as_array().unwrap().iter().map(pt).collect()).collect(),
                stroked: s["stroked"].as_bool().unwrap(),
                filled: s["filled"].as_bool().unwrap(),
                stroke: rgb(&s["stroke"]),
                fill: rgb(&s["fill"]),
                line_width: num(&s["lineWidth"]),
                dash: s["dash"].as_array().map(|d| d.iter().map(num).collect()),
                clip: if s["clip"].is_object() { Some(bx(&s["clip"])) } else { None },
                confidence: s["confidence"].as_f64(),
            })
            .collect(),
        text: v["text"].as_array().unwrap().iter().map(bx).collect(),
        px_per_pt: num(&v["pxPerPt"]),
    }
}

#[test]
fn matches_the_typescript() {
    let drawings: RefCell<HashMap<u64, PlacedDrawing>> = RefCell::new(HashMap::new());
    replay("engine_bars_from_drawing", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "drawing" => {
                let d = drawing(&i[1]);
                let n = d.shapes.len();
                drawings.borrow_mut().insert(i[0].as_u64().unwrap(), d);
                json!(n)
            }
            "barsFromDrawing" => {
                let ds = drawings.borrow();
                let d = &ds[&i[0].as_u64().unwrap()];
                let o = &i[3];
                let axis = if o["categoryAxis"].as_str() == Some("y") { CategoryAxis::Y } else { CategoryAxis::X };
                let baseline = o.get("baseline").map(|b| BarDetectBaseline { at_pixel: num(&b["atPixel"]), tolerance_px: num(&b["tolerancePx"]) });
                let masks: Vec<IBox> = o.get("masks").map_or(Vec::new(), |m| m.as_array().unwrap().iter().map(bx).collect());
                let s = bars_from_drawing(d, rgb(&i[1]), bx(&i[2]), axis, baseline, &masks);
                let mut m = Map::new();
                m.insert(
                    "boxes".into(),
                    Value::Array(
                        s.boxes
                            .iter()
                            .map(|b| json!({ "start": { "x": enc(b.start.x), "y": enc(b.start.y) }, "end": { "x": enc(b.end.x), "y": enc(b.end.y) } }))
                            .collect(),
                    ),
                );
                m.insert("matched".into(), json!(s.matched));
                m.insert("blobs".into(), json!(s.blobs));
                if let Some(sw) = s.swatch_suspects {
                    m.insert("swatchSuspects".into(), json!(sw));
                }
                Value::Object(m)
            }
            _ => return None,
        })
    });
}
