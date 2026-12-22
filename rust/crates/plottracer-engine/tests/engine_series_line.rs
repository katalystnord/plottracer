mod common;
use common::*;
use plottracer_engine::series_line::*;
use serde_json::{json, Value};

fn pts(v: &Value) -> Vec<(f64, f64)> {
    v.as_array().unwrap().iter().map(|p| (num(&p["x"]), num(&p["y"]))).collect()
}

#[test]
fn matches_the_typescript() {
    replay("engine_series_line", 0.0, |c| {
        let p = pts(&c.input[0]);
        Some(match c.fn_name.as_str() {
            "polylineRunIndices" => json!(polyline_run_indices(&p)),
            "polylineRuns" => Value::Array(
                polyline_runs(&p)
                    .into_iter()
                    .map(|run| Value::Array(run.into_iter().map(|(x, y)| json!({ "x": enc(x), "y": enc(y) })).collect()))
                    .collect(),
            ),
            "runCoverage" => {
                let (dense, strays) = run_coverage(&p);
                json!({ "dense": dense, "strays": strays })
            }
            _ => return None,
        })
    });
}
