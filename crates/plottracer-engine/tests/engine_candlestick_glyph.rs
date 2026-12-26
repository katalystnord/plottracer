mod common;
use common::*;
use plottracer_engine::box_plot_glyph::{BoxPlotGlyphSegment, BoxPlotOrientation, Point2D};
use plottracer_engine::candlestick_glyph::*;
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
    replay("engine_candlestick_glyph", 0.0, |c| match c.fn_name.as_str() {
        "computeCandlestickGlyph" => {
            let p = &c.input[0];
            let points = CandlestickPoints { open: pt(&p["open"]), high: pt(&p["high"]), low: pt(&p["low"]), close: pt(&p["close"]) };
            let o = if c.input[1] == "vertical" { BoxPlotOrientation::Vertical } else { BoxPlotOrientation::Horizontal };
            let g = compute_candlestick_glyph(&points, o);
            Some(json!({
                "segments": segs(&g.segments),
                "body": g.body.iter().map(|&p| ep(p)).collect::<Vec<_>>(),
                "rising": g.rising,
                "coherent": g.coherent,
            }))
        }
        _ => None,
    });
}
