mod common;
use common::*;
use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::label_calibration::*;
use serde_json::{json, Map, Value};

fn bx(v: &Value) -> IBox {
    IBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn bj(b: &IBox) -> Value {
    json!({ "x0": enc(b.x0), "y0": enc(b.y0), "x1": enc(b.x1), "y1": enc(b.y1) })
}
fn opt_num(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}

fn drawing(v: &Value) -> PlacedDrawing {
    PlacedDrawing {
        px_per_pt: num(&v["pxPerPt"]),
        text: Vec::new(),
        shapes: v["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| PlacedShape {
                subs: s["subs"].as_array().unwrap().iter().map(|sp| sp.as_array().unwrap().iter().map(|p| [num(&p[0]), num(&p[1])]).collect()).collect(),
                stroked: s["stroked"].as_bool().unwrap(),
                filled: false,
                stroke: [0.0, 0.0, 0.0],
                fill: [0.0, 0.0, 0.0],
                line_width: 1.0,
                dash: None,
                clip: None,
                confidence: opt_num(&s["confidence"]),
            })
            .collect(),
    }
}

fn texts(v: &Value) -> Vec<PlacedText> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|t| PlacedText {
            str: t["str"].as_str().unwrap().to_string(),
            r#box: bx(&t["box"]),
            size: num(&t["size"]),
            confidence: opt_num(&t["confidence"]),
            alternatives: t["alternatives"].as_array().map(|a| a.iter().map(|s| s.as_str().unwrap().to_string()).collect()),
        })
        .collect()
}

fn axis_json(a: &AxisFromLabels) -> Value {
    let mut m = Map::new();
    m.insert("axis".into(), json!(a.axis.to_string()));
    match &a.outcome {
        Ok(r) => {
            m.insert("ok".into(), json!(true));
            m.insert("log".into(), json!(r.log));
            m.insert("side".into(), json!(r.side.as_str()));
            m.insert("second".into(), r.second.map_or(Value::Null, |s| json!(s.as_str())));
        }
        Err(reason) => {
            m.insert("ok".into(), json!(false));
            m.insert("reason".into(), json!(reason));
        }
    }
    m.insert(
        "pairs".into(),
        Value::Array(
            a.pairs
                .iter()
                .map(|p| {
                    let mut o = Map::new();
                    o.insert("value".into(), enc(p.value));
                    o.insert("label".into(), json!(p.label));
                    o.insert("labelBox".into(), bj(&p.label_box));
                    o.insert("tick".into(), json!([enc(p.tick[0]), enc(p.tick[1])]));
                    if let Some((read, how)) = &p.vetted {
                        o.insert("vetted".into(), json!({ "read": read, "how": how.as_str() }));
                    }
                    Value::Object(o)
                })
                .collect(),
        ),
    );
    m.insert(
        "unused".into(),
        Value::Array(a.unused.iter().map(|u| json!({ "label": u.label, "box": bj(&u.r#box), "reason": u.reason })).collect()),
    );
    Value::Object(m)
}

#[test]
fn matches_the_typescript() {
    replay("engine_label_calibration", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "readAxesFromLabels" => {
                let r = read_axes_from_labels(&drawing(&i[0]), &texts(&i[1]), num(&i[2]["width"]), num(&i[2]["height"]));
                json!({
                    "x": axis_json(&r.x),
                    "y": axis_json(&r.y),
                    "points": r.points.map_or(Value::Null, |ps| Value::Array(ps.iter().map(|p| json!({ "px": enc(p.px), "py": enc(p.py), "x": enc(p.x), "y": enc(p.y) })).collect())),
                })
            }
            _ => return None,
        })
    });
}
