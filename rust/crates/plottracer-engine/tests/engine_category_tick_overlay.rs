//! Replays rust/golden/data/engine_category_tick_overlay.json: the category axis's marks and handles, and the
//! stage's lines, exact (the geometry is one division and a multiply per point).

mod common;

use common::{enc, num, replay, Case};
use plottracer_core::model::banded_axis::CategoryAxisPoint;
use plottracer_engine::canvas_overlays::CanvasMarker;
use plottracer_engine::category_tick_overlay::*;
use plottracer_engine::histogram_glyph::Point2D;
use serde_json::{json, Value};

fn pt_json(p: &Point2D) -> Value {
    json!({"x": enc(p.x), "y": enc(p.y)})
}

pub fn marker_json(m: &CanvasMarker) -> Value {
    let mut o = json!({"id": m.id, "x": enc(m.x), "y": enc(m.y), "label": m.label, "color": m.color});
    let mut set = |k: &str, v: Value| {
        o[k] = v;
    };
    if let Some(b) = m.draggable {
        set("draggable", json!(b));
    }
    if let Some(b) = m.selected {
        set("selected", json!(b));
    }
    if let Some(k) = m.kind {
        set("kind", json!(k.as_str()));
    }
    if let Some(b) = m.click_through {
        set("clickThrough", json!(b));
    }
    if let Some(p) = &m.label_away {
        set("labelAway", pt_json(p));
    }
    if let Some(b) = m.label_below {
        set("labelBelow", json!(b));
    }
    if let Some(b) = m.label_muted {
        set("labelMuted", json!(b));
    }
    if let Some(c) = &m.label_color {
        set("labelColor", json!(c));
    }
    if let Some(r) = m.radius {
        set("radius", enc(r));
    }
    if let Some(d) = &m.drag_line {
        set("dragLine", json!({"origin": pt_json(&d.origin), "direction": pt_json(&d.direction)}));
    }
    o
}

fn edges(v: &Value) -> Option<[CategoryAxisPoint; 2]> {
    let a = v.as_array()?;
    let p = |x: &Value| CategoryAxisPoint { x: num(&x["x"]), y: num(&x["y"]) };
    Some([p(&a[0]), p(&a[1])])
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "constants" => json!({
            "CATEGORY_TICK_COLOR": CATEGORY_TICK_COLOR,
            "CATEGORY_TICK_DRAG_HINT": CATEGORY_TICK_DRAG_HINT,
            "CONVENTION_LABELS": {"centred": CONVENTION_LABELS.centred, "edge": CONVENTION_LABELS.edge},
        }),
        "outwardNormal" => outward_normal(&edges(&i["edges"])?).map_or(Value::Null, |p| pt_json(&p)),
        "categoryAidGlyphs" | "categoryTickMarkers" => {
            let ticks: Vec<CategoryAxisPoint> = i["tickPoints"].as_array().unwrap().iter().map(|p| CategoryAxisPoint { x: num(&p["x"]), y: num(&p["y"]) }).collect();
            let prefix = i["prefix"].as_str().map(str::to_string);
            let id_fn = |k: usize| format!("{}{k}", prefix.as_deref().unwrap_or(""));
            let names: Option<Vec<Option<String>>> = i["offeredNames"].as_array().map(|a| a.iter().map(|n| n.as_str().map(str::to_string)).collect());
            let input = CategoryOverlayInput {
                edges: edges(&i["edges"]),
                tick_points: &ticks,
                tick_id: if prefix.is_some() { Some(&id_fn) } else { None },
                color: i["color"].as_str(),
                offered_names: names.as_deref(),
            };
            if c.fn_name == "categoryAidGlyphs" {
                Value::Array(
                    category_aid_glyphs(&input)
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
                )
            } else {
                Value::Array(category_tick_markers(&input).iter().map(marker_json).collect())
            }
        }
        "categoryTickIndexFromId" => category_tick_index_from_id(i["id"].as_str().unwrap()).map_or(Value::Null, enc),
        "categoryStageLine" => json!(category_stage_line(num(&i["count"]), i["declared"].as_bool().unwrap())),
        "categoryStageLine.default" => json!(category_stage_line(num(&i["count"]), true)),
        "categoryRegenerateWarning" => json!(category_regenerate_warning(i["adj"].as_bool().unwrap())),
        "categoryTickDetectionMessage" => json!(category_tick_detection_message(num(&i["found"]), num(&i["expected"]), i["applied"].as_bool().unwrap())),
        _ => return None,
    })
}

#[test]
fn category_tick_overlay_matches_the_typescript() {
    replay("engine_category_tick_overlay", 0.0, run);
}
