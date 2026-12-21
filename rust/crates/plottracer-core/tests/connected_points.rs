mod common;
use common::*;
use plottracer_core::model::connected_points::*;
use serde_json::{json, Value};

fn undef() -> Value {
    Value::String("__undefined__".into())
}

#[test]
fn matches_the_typescript() {
    // Exact: a distance is only subtraction, squares and sqrt, all correctly rounded on both sides.
    replay("connected_points", 0.0, |c| {
        if c.fn_name != "container" {
            return None;
        }
        let kind = c.input["kind"].as_str().unwrap();
        let mut cp = match kind {
            "distance" => ConnectedPoints::distance(),
            "angle" => ConnectedPoints::angle(),
            _ => ConnectedPoints::area(),
        };
        for p in c.input["connections"].as_array().unwrap() {
            cp.add_connection(p.as_array().unwrap().iter().map(num).collect());
        }
        let queries: Vec<i64> = c.input["queries"].as_array().unwrap().iter().map(|q| q.as_i64().unwrap()).collect();
        Some(json!({
            "count": cp.connection_count(),
            "at": queries.iter().map(|&i| cp.get_connection_at(i).map_or(undef(), |c| c.iter().map(|x| enc(*x)).collect())).collect::<Vec<_>>(),
            "distance": queries.iter().map(|&i| if kind == "distance" { cp.get_distance(i).map_or(undef(), enc) } else { Value::Null }).collect::<Vec<_>>(),
        }))
    });
}
