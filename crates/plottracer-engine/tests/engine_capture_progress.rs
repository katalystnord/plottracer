mod common;
use common::*;
use plottracer_core::model::dataset::Tuple;
use plottracer_engine::capture_progress::*;
use serde_json::json;

#[test]
fn matches_the_typescript() {
    replay("engine_capture_progress", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "describeCaptureProgress" => {
                let names: Vec<String> = i[1].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
                let tuples: Vec<Option<Tuple>> = i[2]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| Some(t.as_array().unwrap().iter().map(|v| v.as_i64()).collect()))
                    .collect();
                let p = describe_capture_progress(
                    i[0]["slotLabel"].as_str().unwrap(),
                    i[0]["tupleIndex"].as_i64(),
                    i[0]["tupleNoun"].as_str().unwrap(),
                    &names,
                    &tuples,
                );
                json!({ "text": p.text, "filled": p.filled, "slots": p.slots, "incompleteElsewhere": p.incomplete_elsewhere })
            }
            "plural" => json!(plural(num(&i[0]), i[1].as_str().unwrap())),
            _ => return None,
        })
    });
}
