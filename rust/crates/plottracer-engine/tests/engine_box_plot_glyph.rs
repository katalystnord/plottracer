mod common;
use common::*;
use plottracer_engine::box_plot_glyph::*;
use serde_json::{json, Value};

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn ep(p: Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}
fn segs(s: &[BoxPlotGlyphSegment]) -> Value {
    Value::Array(s.iter().map(|s| json!({ "from": ep(s.from), "to": ep(s.to) })).collect())
}

#[test]
fn matches_the_typescript() {
    replay("engine_box_plot_glyph", 0.0, |c| match c.fn_name.as_str() {
        "computeBoxPlotGlyph" => {
            let p = &c.input[0];
            let points = BoxPlotPoints { min: pt(&p["min"]), q1: pt(&p["q1"]), median: pt(&p["median"]), q3: pt(&p["q3"]), max: pt(&p["max"]) };
            let o = if c.input[1] == "vertical" { BoxPlotOrientation::Vertical } else { BoxPlotOrientation::Horizontal };
            Some(segs(&compute_box_plot_glyph(&points, o)))
        }
        _ => None,
    });
}
