mod common;
use common::*;
use plottracer_engine::figure_type::*;
use serde_json::{json, Value};

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}

#[test]
fn matches_the_typescript() {
    // exact: V8's exp (find_lines::geom::js) and the same summation order
    replay("engine_figure_type", 0.0, |c| match c.fn_name.as_str() {
        "suggestGraphType" => {
            let s = suggest_graph_type(&nums(&c.input[0]), &nums(&c.input[1]));
            Some(json!({ "type": s.type_id, "confidence": enc(s.confidence) }))
        }
        _ => None,
    });
}
