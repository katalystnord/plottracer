mod common;
use common::*;
use plottracer_core::model::axes::log_scale::*;
use serde_json::Value;

fn opt(v: &Value) -> Option<f64> {
    match v {
        Value::Null => None,
        Value::String(s) if s == "__undefined__" => None,
        other => Some(num(other)),
    }
}

#[test]
fn matches_the_typescript() {
    replay("log_scale", 0.0, |c| {
        let (a, b) = (opt(&c.input[0]), opt(&c.input[1]));
        Some(Value::Bool(match c.fn_name.as_str() {
            "logEndpointsUsable" => log_endpoints_usable(a, b),
            "logPositiveEndpointsUsable" => log_positive_endpoints_usable(a, b),
            _ => return None,
        }))
    });
}
