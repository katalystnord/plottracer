mod common;
use common::*;
use plottracer_engine::export_capability::*;
use serde_json::{json, Value};

fn content(v: &Value) -> ExportContent {
    ExportContent {
        section_count: num(&v["sectionCount"]),
        has_text_cells: v["hasTextCells"].as_bool().unwrap(),
        has_source_document: v["hasSourceDocument"].as_bool().unwrap(),
    }
}

#[test]
fn matches_the_typescript() {
    replay("engine_export_capability", 0.0, |c| {
        let k = content(&c.input["content"]);
        let target = || ExportTarget::from_id(c.input["target"].as_str().unwrap()).unwrap();
        Some(match c.fn_name.as_str() {
            "universalOmissions" => json!(universal_omissions(&k)),
            "exportOmissionNote" => json!(export_omission_note(&k)),
            "formatLimitations" => json!(format_limitations(target(), &k)),
            "formatLimitationNote" => json!(format_limitation_note(target(), &k)),
            _ => return None,
        })
    });
}
