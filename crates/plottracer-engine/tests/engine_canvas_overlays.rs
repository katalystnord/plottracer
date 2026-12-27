//! Replays golden/data/engine_canvas_overlays.json: the canvas's marker and series-line lists for seeded
//! session states, exact (the coordinates are passed through, never computed, apart from the series runs).

mod common;

use common::{enc, num, replay, Case};
use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_engine::axes_type_configs::{pie_axes_config, spider_axes_config, BuildAxesContext, CalibStepInfo, CalibValueField, StrMap, ValueSlot};
use plottracer_engine::canvas_overlays::*;
use plottracer_engine::histogram_glyph::Point2D;
use serde_json::{json, Value};
use std::collections::HashMap;

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}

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

fn points(v: &Value) -> Vec<(f64, f64)> {
    v.as_array().unwrap().iter().map(|p| (num(&p["px"]), num(&p["py"]))).collect()
}

fn color(v: &Value) -> [u8; 3] {
    let a = v.as_array().unwrap();
    [a[0].as_u64().unwrap() as u8, a[1].as_u64().unwrap() as u8, a[2].as_u64().unwrap() as u8]
}

fn series(v: &Value) -> Vec<OverlaySeries> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| OverlaySeries {
            index: s["index"].as_u64().unwrap() as usize,
            color: color(&s["color"]),
            active: s["active"].as_bool().unwrap(),
            points: points(&s["points"]),
            roles: s.get("roles").map(|r| r.as_array().unwrap().iter().map(|x| x.as_str().filter(|s| *s != "__undefined__").map(str::to_string)).collect()),
        })
        .collect()
}

fn infos(v: &Value) -> Vec<OverlaySeriesInfo> {
    v.as_array().unwrap().iter().map(|s| OverlaySeriesInfo { active: s["active"].as_bool().unwrap(), color: color(&s["color"]) }).collect()
}

fn cap(v: &Value) -> Option<CapHandle> {
    if v.is_null() {
        return None;
    }
    let role = match v["role"].as_str().unwrap() {
        "upper" => ErrorRole::Upper,
        "lower" => ErrorRole::Lower,
        "left" => ErrorRole::Left,
        _ => ErrorRole::Right,
    };
    let line = if v["line"].is_null() { None } else { Some(DragLine { origin: pt(&v["line"]["origin"]), direction: pt(&v["line"]["direction"]) }) };
    Some(CapHandle { role, line })
}

fn caps(v: &Value) -> Option<Vec<Option<CapHandle>>> {
    v.as_array().map(|a| a.iter().map(cap).collect())
}

fn slot(s: &str) -> ValueSlot {
    match s {
        "dx" => ValueSlot::Dx,
        "dy" => ValueSlot::Dy,
        _ => ValueSlot::Dz,
    }
}

fn steps(v: &Value) -> Vec<CalibStepInfo> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| CalibStepInfo {
            key: s["key"].as_str().unwrap().into(),
            label: s["label"].as_str().unwrap().into(),
            color: s["color"].as_str().unwrap().into(),
            prompt: s["prompt"].as_str().unwrap().into(),
            value_fields: s["valueFields"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| CalibValueField {
                    key: f["key"].as_str().unwrap().into(),
                    label: f["label"].as_str().unwrap().into(),
                    field: slot(f["field"].as_str().unwrap()),
                    optional: false,
                    default_value: None,
                    blank_value: None,
                })
                .collect(),
            label_below: s.get("labelBelow").and_then(Value::as_bool).unwrap_or(false),
            reused_prompt: None,
        })
        .collect()
}

fn opt_index(v: &Value) -> Option<usize> {
    v.as_u64().map(|n| n as usize)
}

fn run(c: &Case) -> Option<Value> {
    let i = &c.input;
    Some(match c.fn_name.as_str() {
        "SELECTED_DOT_RADIUS" => enc(SELECTED_DOT_RADIUS),
        "dotRadius" => dot_radius(i["role"].as_str(), i["plainDense"].as_bool().unwrap()).map_or(json!({}), |r| json!({"radius": enc(r)})),
        "dataPointMarkerId" => json!(data_point_marker_id(i["i"].as_u64().unwrap() as usize)),
        "readingOrdinals" => {
            let cs = caps(&i["caps"]);
            let n = cs.as_ref().map_or(0, Vec::len) + 3;
            let f = reading_ordinals(cs.as_deref());
            Value::Array((0..n).map(|k| f(k).map_or(Value::Null, |o| json!(o))).collect())
        }
        "runsForPoints" => runs_json(&runs_for_points(&points(&i["pts"]))),
        "buildCanvasMarkers" => {
            let st = steps(&i["steps"]);
            let placed: HashMap<String, PlacedCalibPoint> = i["placedPoints"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, p)| {
                    let values = p["values"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                    (k.clone(), PlacedCalibPoint { px: num(&p["px"]), py: num(&p["py"]), values })
                })
                .collect();
            let roles: Vec<Option<PointRole>> = i["dataPointRoles"].as_array().unwrap().iter().map(|r| r.as_str().and_then(PointRole::parse)).collect();
            let cap_roles = caps(&i["capRoles"]);
            let data = points(&i["dataPoints"]);
            let all = series(&i["allDatasetsData"]);
            let inf = infos(&i["datasetInfos"]);
            let selected: Vec<usize> = i["selectedPointIndices"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as usize).collect();
            let input = CanvasMarkerInput {
        on_band: false,
                steps: &st,
                placed_points: &placed,
                pending_pixel: if i["pendingPixel"].is_null() { None } else { Some((num(&i["pendingPixel"]["px"]), num(&i["pendingPixel"]["py"]))) },
                pending_pixel_color: i["pendingPixelColor"].as_str().unwrap(),
                data_points: &data,
                data_point_roles: &roles,
                cap_roles: cap_roles.as_deref(),
                all_datasets_data: &all,
                dataset_infos: &inf,
                fallback_color: i["fallbackColor"].as_str().unwrap(),
                axes_kind: i["axesKind"].as_str().unwrap(),
                is_calibrated: i["isCalibrated"].as_bool().unwrap(),
                calibration_card_open: i["calibrationCardOpen"].as_bool().unwrap(),
                label_away: if i["labelAway"].is_null() { None } else { Some(pt(&i["labelAway"])) },
                ring_closing_index: opt_index(&i["ringClosingIndex"]),
                mode: i["mode"].as_str().unwrap(),
                active_handle_key: i["activeHandleKey"].as_str(),
                active_point_index: opt_index(&i["activePointIndex"]),
                selected_point_indices: &selected,
                active_dataset_index: i["activeDatasetIndex"].as_i64().unwrap(),
                error_target_index: i["errorTargetIndex"].as_i64().unwrap(),
            };
            Value::Array(build_canvas_markers(&input).iter().map(marker_json).collect())
        }
        "buildSeriesLines" => {
            let all = series(&i["allDatasetsData"]);
            let inf = infos(&i["datasetInfos"]);
            let data = points(&i["dataPoints"]);
            let lines = build_series_lines(&SeriesLineInput {
                has_slots: i["hasSlots"].as_bool().unwrap(),
                all_datasets_data: &all,
                data_points: &data,
                dataset_infos: &inf,
                fallback_color: i["fallbackColor"].as_str().unwrap(),
            });
            Value::Array(lines.iter().map(|l| json!({"color": l.color, "runs": runs_json(&l.runs)})).collect())
        }
        "radialLabelCentre" => {
            let zone = Utc;
            let clock = Clock::new(0.0, &zone);
            let none = StrMap::new();
            let pie_globals: StrMap = [("total".to_string(), "100".to_string()), ("sweep".to_string(), "360".to_string())].into_iter().collect();
            let axes = match i["which"].as_str().unwrap() {
                "pie" => {
                    let mut cal = Calibration::new(Some(2));
                    for p in i["piePts"].as_array().unwrap() {
                        cal.add_point(num(&p[0]), num(&p[1]), Some(CalValue::Str(String::new())), Some(CalValue::Str(String::new())), None);
                    }
                    let ctx = BuildAxesContext { global_values: &pie_globals, options: &none, image_height: 0.0, clock: &clock };
                    Some(pie_axes_config().build_axes(&mut cal, &ctx).ok()?)
                }
                "spider" => {
                    let mut cal = Calibration::new(Some(3));
                    let s = |v: &Value| Some(CalValue::Str(v.as_str().unwrap().to_string()));
                    for p in i["spiderPts"].as_array().unwrap() {
                        cal.add_point(num(&p[0]), num(&p[1]), s(&p[2]), s(&p[3]), s(&p[4]));
                    }
                    let ctx = BuildAxesContext { global_values: &none, options: &none, image_height: 0.0, clock: &clock };
                    Some(spider_axes_config().build_axes(&mut cal, &ctx).ok()?)
                }
                _ => None,
            };
            radial_label_centre(i["kind"].as_str().unwrap(), axes.as_ref()).map_or(json!("__undefined__"), |p| pt_json(&p))
        }
        _ => return None,
    })
}

fn runs_json(runs: &[Vec<Point2D>]) -> Value {
    Value::Array(runs.iter().map(|r| Value::Array(r.iter().map(pt_json).collect())).collect())
}

#[test]
fn canvas_overlays_match_the_typescript() {
    replay("engine_canvas_overlays", 0.0, run);
}
