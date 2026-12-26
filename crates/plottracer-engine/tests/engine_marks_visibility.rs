mod common;
use common::*;
use plottracer_engine::marks_visibility::*;
use serde_json::json;

#[test]
fn matches_the_typescript() {
    replay("engine_marks_visibility", 0.0, |c| {
        Some(match c.fn_name.as_str() {
            "inertWhileMarksHidden" => json!(inert_while_marks_hidden(c.input[0].as_str().unwrap(), c.input[1].as_bool().unwrap())),
            "marksToggleLabel" => json!(marks_toggle_label(c.input[0].as_bool().unwrap())),
            "MARKS_HIDDEN_REASON" => json!(MARKS_HIDDEN_REASON),
            _ => return None,
        })
    });
}
