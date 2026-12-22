mod common;
use common::*;
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use plottracer_engine::tar_read::*;
use serde_json::{json, Value};

#[test]
fn matches_the_typescript() {
    replay("engine_tar_read", 0.0, |c| {
        if c.fn_name != "readTar" {
            return None;
        }
        let archive = base64_to_bytes(c.input["archive"].as_str().unwrap()).unwrap();
        Some(match read_tar(&archive) {
            Ok(entries) => Value::Array(
                entries
                    .iter()
                    .map(|e| json!({ "name": e.name, "type": e.kind.as_str(), "data": bytes_to_base64(&e.data), "text": entry_text(e) }))
                    .collect(),
            ),
            Err(m) => json!({ "__throws__": m }),
        })
    });
}
