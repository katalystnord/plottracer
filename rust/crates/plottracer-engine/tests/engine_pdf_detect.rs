mod common;
use common::*;
use plottracer_engine::pdf_detect::*;
use serde_json::json;

#[test]
fn matches_the_typescript() {
    replay("engine_pdf_detect", 0.0, |c| {
        let b: Vec<u8> = c.input[0].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u8).collect();
        Some(match c.fn_name.as_str() {
            "detect" => json!({ "pdf": is_pdf_bytes(&b), "tiff": is_tiff_bytes(&b), "format": paged_document_format(&b).map(|f| f.as_str()) }),
            _ => return None,
        })
    });
}
