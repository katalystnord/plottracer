mod common;
use common::*;
use plottracer_engine::error_bar_glyph::*;
use plottracer_engine::histogram_glyph::{GlyphSegment, Point2D};
use serde_json::{json, Value};

fn pt(v: &Value) -> Point2D {
    Point2D { x: num(&v["x"]), y: num(&v["y"]) }
}
fn ep(p: Point2D) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}
fn seg(s: GlyphSegment) -> Value {
    json!({ "from": ep(s.from), "to": ep(s.to) })
}

#[test]
fn matches_the_typescript() {
    // exact: the same IEEE operations in the same order (sqrt is correctly rounded on both sides)
    replay("engine_error_bar_glyph", 0.0, |c| match c.fn_name.as_str() {
        "computeWhiskerGlyph" => {
            let w = compute_whisker_glyph(pt(&c.input[0]), pt(&c.input[1]));
            Some(json!({ "bar": seg(w.bar), "cap": seg(w.cap) }))
        }
        _ => None,
    });
}
