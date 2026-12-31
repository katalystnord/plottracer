mod common;
use common::*;
use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::data_area::*;
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels, AxisRead, LabelPair, Side};
use serde_json::{json, Value};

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
                confidence: None,
            })
            .collect(),
    }
}
fn opt_rect(v: &Value) -> Option<DataArea> {
    if v.is_null() { None } else { Some(rect(v)) }
}
fn out(r: Option<DataArea>) -> Value {
    r.map_or(Value::Null, |r| rj(&r))
}

#[test]
fn matches_the_typescript() {
    replay("engine_data_area", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "drawnFrame" => out(drawn_frame(&drawing(&i[0]), &read_of(&i[1]))),
            "searchArea" => out(search_area(opt_rect(&i[0]).as_ref(), opt_rect(&i[1]).as_ref())),
            "isDataArea" => json!(is_data_area(&i[0])),
            "withCornerMoved" => out(with_corner_moved(&rect(&i[0]), Corner::parse(i[1].as_str().unwrap()).unwrap(), num(&i[2]), num(&i[3]))),
            "mappedRect" => {
                let m: Vec<f64> = i[1].as_array().unwrap().iter().map(num).collect();
                rj(&mapped_rect(&rect(&i[0]), |px, py| (m[0] * px + m[1] * py + m[4], m[2] * px + m[3] * py + m[5])))
            }
            "boxRoundPoints" => {
                let pts: Vec<(f64, f64)> = i[0].as_array().unwrap().iter().map(|p| (num(&p["px"]), num(&p["py"]))).collect();
                out(box_round_points(&pts))
            }
            _ => return None,
        })
    });
}
