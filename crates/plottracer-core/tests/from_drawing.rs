mod common;
use common::*;
use plottracer_core::algorithms::find_lines::from_drawing::*;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::find_lines::lines::{FindLinesResult, Place};
use serde_json::{json, Value};
use std::collections::HashMap;

type Pt = [f64; 2];

fn pt(v: &Value) -> Pt {
    [num(&v[0]), num(&v[1])]
}
fn ept(p: Pt) -> Value {
    json!([enc(p[0]), enc(p[1])])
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
fn place_out(p: &Place) -> Value {
    let mut o = json!({ "kind": p.kind.as_str(), "at": ept(p.at), "lines": p.lines });
    if let Some((c, m)) = p.counts {
        o["counts"] = json!({ "corners": c, "markers": m });
    }
    if let Some(b) = p.bars {
        o["bars"] = json!(b);
    }
    o
}
fn result(r: &FindLinesResult) -> Value {
    json!({
        "lines": r.lines.iter().map(|l| json!({
            "points": l.points.iter().map(|&p| ept(p)).collect::<Vec<_>>(),
            "roles": l.roles.iter().map(|r| r.as_str()).collect::<Vec<_>>(),
            "closed": l.closed,
            "gaps": l.gaps.iter().map(|&(a, b)| json!([ept(a), ept(b)])).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "labelInk": [],
        "unresolved": [],
        "places": r.places.iter().map(place_out).collect::<Vec<_>>(),
        "lineWidth": enc(r.line_width),
    })
}

/// Exact: every point, role, gap and place, on the vector fixtures as pdf.js reads them and on seeded drawings.
#[test]
fn matches_the_typescript() {
    let mut drawings: HashMap<u64, PlacedDrawing> = HashMap::new();
    for c in load("from_drawing") {
        if c.fn_name == "drawing" {
            drawings.insert(c.input[0].as_u64().unwrap(), drawing(&c.input[1]));
        }
    }
    replay("from_drawing", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "drawing" => json!(drawings[&i[0].as_u64().unwrap()].shapes.len()),
            "fromDrawing" => {
                let d = &drawings[&i[0].as_u64().unwrap()];
                let (ink, region) = (rgb(&i[1]), bx(&i[2]));
                let masks: Vec<IBox> = i[3].as_array().unwrap().iter().map(bx).collect();
                json!({
                    "lines": result(&find_lines_from_drawing(d, ink, region, &masks)),
                    "markers": markers_from_drawing(d, ink, &region, &masks).iter().map(|&p| ept(p)).collect::<Vec<_>>(),
                    "errorBars": error_bars_in_drawing(d, ink, &region, &masks),
                })
            }
            _ => return None,
        })
    });
}
