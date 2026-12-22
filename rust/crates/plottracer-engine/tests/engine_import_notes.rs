mod common;
use common::*;
use plottracer_engine::import_notes::*;
use serde_json::Value;

#[test]
fn matches_the_typescript() {
    replay("engine_import_notes", 0.0, |c| {
        Some(Value::String(
            match c.fn_name.as_str() {
                "IMAGE_UNREADABLE_NOTE" => IMAGE_UNREADABLE_NOTE,
                "IMAGE_IS_A_PDF_NOTE" => IMAGE_IS_A_PDF_NOTE,
                _ => return None,
            }
            .into(),
        ))
    });
}
