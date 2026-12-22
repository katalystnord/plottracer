mod common;
use common::*;
use plottracer_engine::layered_series::*;
use serde_json::{json, Value};

fn series(v: &Value) -> Vec<SeriesShape> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| SeriesShape {
            name: s["name"].as_str().unwrap().into(),
            slots: s["slots"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect(),
        })
        .collect()
}

#[test]
fn matches_the_typescript() {
    replay("engine_layered_series", 0.0, |c| {
        let s = series(&c.input[0]);
        Some(match c.fn_name.as_str() {
            "isLayered" => json!(is_layered(&s)),
            "layeredNotice" => json!(layered_notice(&s)),
            _ => return None,
        })
    });
}
