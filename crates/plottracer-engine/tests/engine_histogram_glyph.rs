mod common;
use common::*;
use plottracer_engine::histogram_glyph::*;
use serde_json::{json, Value};

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn ep(p: Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}
fn segs(s: &[GlyphSegment]) -> Value {
    Value::Array(s.iter().map(|s| json!({ "from": ep(s.from), "to": ep(s.to) })).collect())
}

#[test]
fn matches_the_typescript() {
    replay("engine_histogram_glyph", 0.0, |c| match c.fn_name.as_str() {
        "computeBinGlyph" => Some(segs(&compute_bin_glyph(pt(&c.input[0]), pt(&c.input[1])))),
        _ => None,
    });
}
