mod common;
use common::*;
use plottracer_core::model::heatmap_labels::*;
use serde_json::{json, Value};

fn strings(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect()
}

#[test]
fn matches_the_typescript() {
    // Exact: strings, and lists of them.
    replay("heatmap_labels", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "parseLabelList" => json!(parse_label_list(i[0].as_str().unwrap())),
            "formatLabelList" => json!(format_label_list(&strings(&i[0]))),
            "reindexLabels" => json!(reindex_labels(&strings(&i[0]), num(&i[1]), i[2].as_bool().unwrap())),
            "labelCoverage" => json!(label_coverage(&strings(&i[0]), num(&i[1]))),
            "labelAt" => json!(label_at(&strings(&i[0]), num(&i[1]))),
            _ => return None,
        })
    });
}
