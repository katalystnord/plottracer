mod common;
use common::*;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::axis_detection::*;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels, AxisRead, LabelPair, Side};
use serde_json::{json, Map, Value};

fn bx(v: &Value) -> IBox {
    IBox { x0: num(&v["x0"]), y0: num(&v["y0"]), x1: num(&v["x1"]), y1: num(&v["y1"]) }
}
fn side(v: &Value) -> Option<Side> {
    Some(match v.as_str()? {
        "bottom" => Side::Bottom,
        "top" => Side::Top,
        "left" => Side::Left,
        "right" => Side::Right,
        _ => return None,
    })
}
/// An AxisFromLabels as the TypeScript writes it.
fn axis_of(v: &Value) -> AxisFromLabels {
    let outcome = if v["ok"].as_bool().unwrap() {
        Ok(AxisRead { log: v["log"].as_bool().unwrap(), side: side(&v["side"]).unwrap(), second: side(&v["second"]) })
    } else {
        Err(v["reason"].as_str().unwrap().to_string())
    };
    AxisFromLabels {
        axis: v["axis"].as_str().unwrap().chars().next().unwrap(),
        outcome,
        pairs: v["pairs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| LabelPair {
                value: num(&p["value"]),
                label: p["label"].as_str().unwrap().to_string(),
                label_box: bx(&p["labelBox"]),
                tick: [num(&p["tick"][0]), num(&p["tick"][1])],
                vetted: None,
            })
            .collect(),
        unused: Vec::new(),
        past: None,
    }
}
fn read_of(v: &Value) -> AxesFromLabels {
    AxesFromLabels { x: axis_of(&v["x"]), y: axis_of(&v["y"]), points: None, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false }
}
fn rect(v: &Value) -> DataArea {
    DataArea { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) }
}
fn rj(r: &DataArea) -> Value {
    json!({ "x": enc(r.x), "y": enc(r.y), "width": enc(r.width), "height": enc(r.height) })
}
fn boxes(v: &Value) -> Vec<IBox> {
    v.as_array().unwrap().iter().map(bx).collect()
}
fn side_of(v: &Value) -> CategorySide {
    if v.as_str() == Some("left") { CategorySide::Left } else { CategorySide::Bottom }
}
fn pxy(p: (f64, f64)) -> Value {
    json!({ "px": enc(p.0), "py": enc(p.1) })
}

#[test]
fn matches_the_typescript() {
    replay("engine_axis_detection", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "calibrationFromLabels" => match calibration_from_labels(&read_of(&i[0])) {
                None => Value::Null,
                Some(d) => json!({
                    "points": d.points.iter().map(|p| json!({ "key": p.key.as_str(), "px": enc(p.px), "py": enc(p.py), "value": enc(p.value) })).collect::<Vec<_>>(),
                    "sharedOrigin": d.shared_origin,
                    "log": { "x": d.log_x, "y": d.log_y },
                }),
            },
            "categoryCentresFromLabels" => json!(category_centres_from_labels(&boxes(&i[0]), &rect(&i[1]), side_of(&i[2])).into_iter().map(enc).collect::<Vec<_>>()),
            "categoryLabelRow" => category_label_row(&boxes(&i[0]), &rect(&i[1]), side_of(&i[2])).map_or(Value::Null, |r| rj(&r)),
            "barCalibrationFromLabels" => {
                let frame = if i[2].is_null() { None } else { Some(rect(&i[2])) };
                match bar_calibration_from_labels(&read_of(&i[0]), &boxes(&i[1]), frame.as_ref(), i[3].as_bool().unwrap()) {
                    None => Value::Null,
                    Some(b) => {
                        let mut m = Map::new();
                        m.insert("value".into(), Value::Array(b.value.iter().map(|v| json!({ "px": enc(v.0), "py": enc(v.1), "value": enc(v.2) })).collect()));
                        m.insert(
                            "categories".into(),
                            b.categories.map_or(Value::Null, |c| json!({ "first": pxy(c.first), "last": pxy(c.last), "count": c.count, "labelRow": c.names.as_ref().map(rj) })),
                        );
                        m.insert("log".into(), json!(b.log));
                        if b.other_way_round {
                            m.insert("otherWayRound".into(), json!(true));
                        }
                        Value::Object(m)
                    }
                }
            }
            _ => return None,
        })
    });
}
