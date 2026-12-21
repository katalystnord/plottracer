mod common;
use common::*;
use plottracer_core::algorithms::error_bar::*;
use plottracer_core::algorithms::error_extent::*;
use serde_json::{json, Map, Value};

fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}
fn role(v: &Value) -> ErrorRole {
    ErrorRole::parse(v.as_str().unwrap()).unwrap()
}
fn opt(v: &Value) -> Option<f64> {
    match v {
        Value::Null => None,
        Value::String(s) if s == "__undefined__" => None,
        other => Some(num(other)),
    }
}
fn bar_json(b: &ErrorBarPoint) -> Value {
    let mut m = Map::new();
    m.insert("x".into(), enc(b.x));
    for (k, v) in [("y", b.y), ("yUpper", b.y_upper), ("yLower", b.y_lower), ("xLeft", b.x_left), ("xRight", b.x_right)] {
        if let Some(v) = v {
            m.insert(k.into(), enc(v));
        }
    }
    if let Some(t) = b.tuple_index {
        m.insert("tupleIndex".into(), json!(t));
    }
    if let Some(t) = b.value_index {
        m.insert("valueIndex".into(), json!(t));
    }
    Value::Object(m)
}

#[test]
fn matches_the_typescript() {
    replay("error_extent", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "ERROR_EXTENT_SLOTS" => json!(error_extent_slots()),
            "errorSlotNames" => json!(error_slot_names(i[0].as_str().unwrap(), &strs(&i[1]), &strs(&i[2]))),
            "ownSlotCount" => json!(own_slot_count(&strs(&i[0]))),
            "errorGroupCount" => json!(error_group_count(&strs(&i[0]))),
            "hasErrorSlots" => json!(has_error_slots(&strs(&i[0]))),
            "ownSlotNames" => json!(own_slot_names(&strs(&i[0]))),
            "errorTailNames" => json!(error_tail_names(&strs(&i[0]))),
            "slotForRole" => {
                json!(slot_for_role(role(&i[0]), &strs(&i[1]), i[2].as_u64().unwrap() as usize))
            }
            "roleForSlot" => match role_for_slot(i[0].as_i64().unwrap(), &strs(&i[1])) {
                None => Value::Null,
                Some((r, v)) => json!({ "role": r.as_str(), "valueIndex": v }),
            },
            "errorBarsFromTuples" => {
                let tuples: Vec<Vec<Option<usize>>> = i[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| t.as_array().unwrap().iter().map(|m| m.as_u64().map(|k| k as usize)).collect())
                    .collect();
                let pixels: Vec<Option<(f64, f64)>> =
                    i[1].as_array().unwrap().iter().map(|p| if p.is_null() { None } else { Some((num(&p["x"]), num(&p["y"]))) }).collect();
                let bars = error_bars_from_tuples(&tuples, |k| pixels.get(k).copied().flatten(), &strs(&i[2]));
                Value::Array(bars.iter().map(bar_json).collect())
            }
            "deltasFromBar" => {
                let b = &i[0];
                let bar = ErrorBarPoint {
                    x: num(&b["x"]),
                    y: b.get("y").and_then(opt),
                    y_upper: b.get("yUpper").and_then(opt),
                    y_lower: b.get("yLower").and_then(opt),
                    x_left: b.get("xLeft").and_then(opt),
                    x_right: b.get("xRight").and_then(opt),
                    ..Default::default()
                };
                let d = deltas_from_bar(&bar);
                let mut m = Map::new();
                for (k, v) in [("yUpper", d.y_upper), ("yLower", d.y_lower), ("xLeft", d.x_left), ("xRight", d.x_right)] {
                    if let Some(v) = v {
                        m.insert(k.into(), enc(v));
                    }
                }
                Value::Object(m)
            }
            _ => return None,
        })
    });
}
