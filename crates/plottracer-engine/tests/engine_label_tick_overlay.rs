//! Replays golden/data/engine_label_tick_overlay.json: the read tick marks drawn with the category ticks'
//! glyphs and handles, and dragged by their rules, exact (a projection and a clamp per drop).

mod common;

use common::{enc, num, replay, Case};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::model::banded_axis::CategoryAxisPoint;
use plottracer_engine::canvas_overlays::CanvasMarker;
use plottracer_engine::histogram_glyph::Point2D;
use plottracer_engine::label_calibration::{AxesFromLabels, AxisFromLabels, AxisRead, CalPoint, LabelPair, Side};
use plottracer_engine::label_tick_overlay::*;
use serde_json::{json, Value};

fn pt_json(p: &Point2D) -> Value {
    json!({"x": enc(p.x), "y": enc(p.y)})
}

fn marker_json(m: &CanvasMarker) -> Value {
    let mut o = json!({"id": m.id, "x": enc(m.x), "y": enc(m.y), "label": m.label, "color": m.color});
    if let Some(b) = m.draggable {
        o["draggable"] = json!(b);
    }
    if let Some(k) = m.kind {
        o["kind"] = json!(k.as_str());
    }
    if let Some(r) = m.radius {
        o["radius"] = enc(r);
    }
    if let Some(b) = m.label_muted {
        o["labelMuted"] = json!(b);
    }
    if let Some(c) = &m.label_color {
        o["labelColor"] = json!(c);
    }
    if let Some(d) = &m.drag_line {
        o["dragLine"] = json!({"origin": pt_json(&d.origin), "direction": pt_json(&d.direction)});
    }
    o
}

fn side(s: &str) -> Side {
    match s {
        "bottom" => Side::Bottom,
        "top" => Side::Top,
        "left" => Side::Left,
        _ => Side::Right,
    }
}

fn axis(v: &Value) -> AxisFromLabels {
    let pairs = v["pairs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| LabelPair {
            value: num(&p["value"]),
            label: p["label"].as_str().unwrap().to_string(),
            label_box: IBox { x0: num(&p["labelBox"]["x0"]), y0: num(&p["labelBox"]["y0"]), x1: num(&p["labelBox"]["x1"]), y1: num(&p["labelBox"]["y1"]) },
            tick: [num(&p["tick"][0]), num(&p["tick"][1])],
            vetted: None,
        })
        .collect();
    let outcome = if v["ok"].as_bool().unwrap() {
        Ok(AxisRead { log: v["log"].as_bool().unwrap(), side: side(v["side"].as_str().unwrap()), second: v["second"].as_str().map(side) })
    } else {
        Err(v["reason"].as_str().unwrap().to_string())
    };
    AxisFromLabels { axis: v["axis"].as_str().unwrap().chars().next().unwrap(), outcome, pairs, unused: Vec::new(), past: None }
}

fn read(v: &Value) -> AxesFromLabels {
    let points = v["points"].as_array().map(|a| a.iter().map(|p| CalPoint { px: num(&p["px"]), py: num(&p["py"]), x: num(&p["x"]), y: num(&p["y"]) }).collect());
    AxesFromLabels { x: axis(&v["x"]), y: axis(&v["y"]), points, data_area: None, tick_labels: None, bars: vec![], key: None, right: None, by_bars: false }
}

fn axis_json(a: &AxisFromLabels) -> Value {
    let pairs: Vec<Value> = a
        .pairs
        .iter()
        .map(|p| {
            json!({"value": enc(p.value), "label": p.label, "tick": [enc(p.tick[0]), enc(p.tick[1])],
                "labelBox": {"x0": enc(p.label_box.x0), "y0": enc(p.label_box.y0), "x1": enc(p.label_box.x1), "y1": enc(p.label_box.y1)}})
        })
        .collect();
    let mut o = json!({"axis": a.axis.to_string(), "pairs": pairs, "unused": []});
    match &a.outcome {
        Ok(r) => {
            o["ok"] = json!(true);
            o["log"] = json!(r.log);
            o["side"] = json!(r.side.as_str());
            o["second"] = r.second.map_or(Value::Null, |s| json!(s.as_str()));
        }
        Err(reason) => {
            o["ok"] = json!(false);
            o["reason"] = json!(reason);
        }
    }
    o
}

fn read_json(r: &AxesFromLabels) -> Value {
    let points = r.points.as_ref().map_or(Value::Null, |ps| {
        Value::Array(ps.iter().map(|p| json!({"px": enc(p.px), "py": enc(p.py), "x": enc(p.x), "y": enc(p.y)})).collect())
    });
    json!({"x": axis_json(&r.x), "y": axis_json(&r.y), "points": points})
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "labelTickGlyphs" => Value::Array(
            label_tick_glyphs(&read(&i["read"]))
                .iter()
                .map(|gl| {
                    json!({
                        "markerId": gl.marker_id,
                        "grip": gl.grip.as_ref().map_or(Value::Null, pt_json),
                        "color": gl.color,
                        "segments": gl.segments.iter().map(|s| json!({"from": pt_json(&s.from), "to": pt_json(&s.to)})).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        ),
        "labelTickMarkers" => Value::Array(label_tick_markers(&read(&i["read"])).iter().map(marker_json).collect()),
        "moveLabelTick" => {
            let drop = CategoryAxisPoint { x: num(&i["drop"]["x"]), y: num(&i["drop"]["y"]) };
            move_label_tick(&read(&i["read"]), i["id"].as_str().unwrap(), drop).map_or(Value::Null, |r| read_json(&r))
        }
        "labelTickFromId" => label_tick_from_id(i["id"].as_str().unwrap()).map_or(Value::Null, |(a, n)| json!({"axis": a.to_string(), "index": enc(n)})),
        _ => return None,
    })
}

#[test]
fn label_tick_overlay_matches_the_typescript() {
    replay("engine_label_tick_overlay", 0.0, run);
}
