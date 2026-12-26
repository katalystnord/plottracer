mod common;
use common::*;
use plottracer_engine::tool_mode::*;
use serde_json::{json, Value};

fn config(v: &Value) -> ToolModeConfig {
    ToolModeConfig {
        id: v["id"].as_str().unwrap().into(),
        auto_extract_kind: v["autoExtractKind"].as_str().map(|k| AutoExtractKind::parse(k).unwrap()),
        auto_extract_refusal: v["autoExtractRefusal"].as_str().map(String::from),
        tuple_noun: v["tupleNoun"].as_str().map(String::from),
    }
}
fn modes(m: &[ToolMode]) -> Value {
    Value::Array(m.iter().map(|m| json!(m.as_str())).collect())
}
fn mode(v: &Value) -> ToolMode {
    ToolMode::parse(v.as_str().unwrap()).unwrap()
}

#[test]
fn matches_the_typescript() {
    replay("engine_tool_mode", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "dataExtractionToolsFor" => modes(&data_extraction_tools_for(&config(&i[0]), i[1].as_bool().unwrap())),
            "dataExtractionToolGreyed" => json!(data_extraction_tool_greyed(mode(&i[0]), &config(&i[1]), i[2].as_bool().unwrap())),
            "autoExtractModesFor" => modes(&auto_extract_modes_for(i[0].as_str().map(|k| AutoExtractKind::parse(k).unwrap()), i[1].as_str())),
            "findLinesKind" => json!(find_lines_kind(i[0].as_str().unwrap()).map(|k| k.as_str())),
            "toolAfterClosingCard" => json!(tool_after_closing_card(mode(&i[0])).as_str()),
            "DATA_EXTRACTION_LABELS" => json!(data_extraction_label(mode(&i[0]))),
            _ => return None,
        })
    });
}
