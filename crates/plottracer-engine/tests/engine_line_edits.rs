mod common;
use common::*;
use plottracer_engine::line_edits::*;
use serde_json::{json, Map, Value};

fn role(v: &Value) -> Option<LinePointRole> {
    match v.as_str() {
        Some("bridged") => Some(LinePointRole::Bridged),
        Some("shared") => Some(LinePointRole::Shared),
        _ => None,
    }
}
fn line(v: &Value) -> Vec<LinePoint> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| LinePoint { x: num(&p["x"]), y: num(&p["y"]), role: role(&p["role"]), meta: p.get("meta").and_then(|m| m.as_object().cloned()) })
        .collect()
}
fn e_line(p: &[LinePoint]) -> Value {
    Value::Array(
        p.iter()
            .map(|q| {
                let mut o = Map::new();
                o.insert("x".into(), enc(q.x));
                o.insert("y".into(), enc(q.y));
                o.insert("role".into(), q.role.map(|r| json!(r.as_str())).unwrap_or(Value::Null));
                if let Some(m) = &q.meta {
                    o.insert("meta".into(), Value::Object(m.clone()));
                }
                Value::Object(o)
            })
            .collect(),
    )
}

#[test]
fn matches_the_typescript() {
    // exact: V8's hypot and the Hermite come from find_lines::geom, bit for bit
    replay("engine_line_edits", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "isClosedLine" => json!(is_closed_line(&line(&i[0]))),
            "cutLine" => Value::Array(cut_line(&line(&i[0]), i[1].as_i64().unwrap()).iter().map(|l| e_line(l)).collect()),
            "joinLines" => e_line(&join_lines(&line(&i[0]), &line(&i[1]))),
            "insertionIndex" => json!(insertion_index(&line(&i[0]), num(&i[1]["x"]), num(&i[1]["y"]))),
            "thinFoundLine" => {
                let pts: Vec<[f64; 2]> = i[0].as_array().unwrap().iter().map(|p| [num(&p[0]), num(&p[1])]).collect();
                let roles: Vec<FoundRole> = i[1]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| match r.as_str().unwrap() {
                        "measured" => FoundRole::Measured,
                        "bridged" => FoundRole::Bridged,
                        _ => FoundRole::Shared,
                    })
                    .collect();
                e_line(&thin_found_line(&pts, &roles, num(&i[2])))
            }
            _ => return None,
        })
    });
}
