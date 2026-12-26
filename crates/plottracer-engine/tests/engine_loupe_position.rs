mod common;
use common::*;
use plottracer_engine::loupe_position::*;
use serde_json::json;

#[test]
fn matches_the_typescript() {
    replay("engine_loupe_position", 0.0, |c| match c.fn_name.as_str() {
        "positionLoupe" => {
            let i = &c.input;
            let offset = LoupeOffset { dx: num(&i[6]["dx"]), dy: num(&i[6]["dy"]) };
            let avoid = if i[7].is_null() {
                None
            } else {
                Some(AvoidRect { left: num(&i[7]["left"]), top: num(&i[7]["top"]), width: num(&i[7]["width"]), height: num(&i[7]["height"]) })
            };
            let p = position_loupe(num(&i[0]), num(&i[1]), num(&i[2]), num(&i[3]), num(&i[4]), num(&i[5]), offset, avoid.as_ref());
            Some(json!({ "left": enc(p.left), "top": enc(p.top) }))
        }
        _ => None,
    });
}
