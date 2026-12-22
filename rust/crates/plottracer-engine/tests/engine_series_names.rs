mod common;
use common::*;
use plottracer_engine::series_names::*;
use serde_json::{json, Value};

fn strs(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

#[test]
fn matches_the_typescript() {
    replay("engine_series_names", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "datasetNameError" => json!(dataset_name_error(i[0].as_str().unwrap(), &strs(&i[1]))),
            "uniqueDatasetName" => json!(unique_dataset_name(i[0].as_str().unwrap(), &strs(&i[1]))),
            "dedupeDatasetNames" => json!(dedupe_dataset_names(&strs(&i[0]))),
            _ => return None,
        })
    });
}
