mod common;
use common::*;
use plottracer_core::algorithms::error_bar::*;
use serde_json::{json, Map, Value};

fn corner(v: &Value) -> ErrorBarCorner {
    ErrorBarCorner { x: num(&v["x"]), y: num(&v["y"]) }
}
fn corners(v: &Value) -> Vec<ErrorBarCorner> {
    v.as_array().unwrap().iter().map(corner).collect()
}
fn role(v: &Value) -> ErrorRole {
    ErrorRole::parse(v.as_str().unwrap()).unwrap()
}

/// An ErrorBarPoint as the TypeScript object: absent fields absent.
pub fn bar_json(b: &ErrorBarPoint) -> Value {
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
    replay("error_bar", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "matchCapToDatum" => {
                json!(match_cap_to_datum(&corners(&i[0]), &corner(&i[1]), role(&i[2])).map_or(-1, |k| k as i64))
            }
            "resolveErrorBars" => {
                let series: Vec<ErrorCapSeries> = i[1]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|s| ErrorCapSeries { role: role(&s["role"]), caps: corners(&s["caps"]) })
                    .collect();
                Value::Array(resolve_error_bars(&corners(&i[0]), &series).iter().map(bar_json).collect())
            }
            _ => return None,
        })
    });
}
