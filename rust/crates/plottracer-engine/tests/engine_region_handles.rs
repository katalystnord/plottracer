//! Replays rust/golden/data/engine_region_handles.json: the corner grips of the legend, the masks and the data
//! area, and the ids they answer to, exact.

mod common;

use common::{enc, num, replay, Case};
use plottracer_core::model::plot_data_format::{NotDataRegion, Rect};
use plottracer_engine::canvas_overlays::CanvasMarker;
use plottracer_engine::region_handles::*;
use serde_json::{json, Value};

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
    if let Some(b) = m.click_through {
        o["clickThrough"] = json!(b);
    }
    o
}

fn rect(v: &Value) -> Rect {
    Rect { x: num(&v["x"]), y: num(&v["y"]), width: num(&v["width"]), height: num(&v["height"]) }
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "regionCornerMarkers" => {
            let regions: Vec<NotDataRegion> = i["regions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let b = rect(r);
                    NotDataRegion { x: b.x, y: b.y, width: b.width, height: b.height, legend: r["legend"].as_bool().unwrap() }
                })
                .collect();
            let colors = RegionColors { mask: i["colours"]["mask"].as_str().unwrap(), legend: i["colours"]["legend"].as_str().unwrap() };
            Value::Array(region_corner_markers(&regions, &colors).iter().map(marker_json).collect())
        }
        "dataAreaCornerMarkers" => Value::Array(
            data_area_corner_markers(&rect(&i["area"]), i["color"].as_str().unwrap(), i["clickThrough"].as_bool().unwrap()).iter().map(marker_json).collect(),
        ),
        "regionCornerFromId" => {
            region_corner_from_id(i["id"].as_str().unwrap()).map_or(Value::Null, |(n, c)| json!({"index": enc(n), "corner": c.as_str()}))
        }
        "dataAreaCornerFromId" => data_area_corner_from_id(i["id"].as_str().unwrap()).map_or(Value::Null, |c| json!(c.as_str())),
        _ => return None,
    })
}

#[test]
fn region_handles_match_the_typescript() {
    replay("engine_region_handles", 0.0, run);
}
