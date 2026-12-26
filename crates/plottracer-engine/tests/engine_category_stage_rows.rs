mod common;
use common::*;
use plottracer_engine::category_stage_rows::*;
use serde_json::json;

#[test]
fn matches_the_typescript() {
    replay("engine_category_stage_rows", 0.0, |c| match c.fn_name.as_str() {
        "namesRow" => Some(match names_row(c.input[0].as_f64(), c.input[1].as_bool().unwrap()) {
            NamesRow::Offer { text } => json!({ "kind": "offer", "text": text }),
            NamesRow::Read { label } => json!({ "kind": "read", "label": label }),
        }),
        _ => None,
    });
}
