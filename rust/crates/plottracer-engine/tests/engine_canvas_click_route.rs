mod common;
use common::*;
use plottracer_engine::canvas_click_route::*;
use plottracer_engine::tool_mode::ToolMode;
use serde_json::{json, Value};

fn target(s: &str) -> EyedropperTarget {
    match s {
        "grid" => EyedropperTarget::Grid,
        "series" => EyedropperTarget::Series,
        "trace" => EyedropperTarget::Trace,
        _ => EyedropperTarget::FindOne,
    }
}

#[test]
fn matches_the_typescript() {
    replay("engine_canvas_click_route", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "routeCanvasClick" => {
                let x = &i[0];
                let input = CanvasClickInput {
                    eyedropper: x["eyedropper"].as_str().map(target),
                    mode: ToolMode::parse(x["mode"].as_str().unwrap()).unwrap(),
                    figure_captured: x["figureCaptured"].as_bool().unwrap(),
                    has_image: x["hasImage"].as_bool(),
                    reads_cells_from_a_grid: x["readsCellsFromAGrid"].as_bool(),
                };
                let r = route_canvas_click(&input);
                match &r {
                    CanvasClickRoute::SampleColour(t) => json!({ "kind": r.kind(), "target": t.as_str() }),
                    CanvasClickRoute::CaptureFirst { message } => json!({ "kind": r.kind(), "message": message }),
                    _ => json!({ "kind": r.kind() }),
                }
            }
            "indexOfPlacedPoint" => {
                let pts: Vec<(f64, f64)> = i[0].as_array().unwrap().iter().map(|p| (num(&p["px"]), num(&p["py"]))).collect();
                let r: Value = json!(index_of_placed_point(&pts, num(&i[1]), num(&i[2]), i[3].as_bool().unwrap()));
                r
            }
            _ => return None,
        })
    });
}
