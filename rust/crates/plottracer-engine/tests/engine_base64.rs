mod common;
use common::*;
use plottracer_engine::base64::*;
use serde_json::{json, Value};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn matches_the_typescript() {
    replay("engine_base64", 0.0, |c| {
        Some(match c.fn_name.as_str() {
            "bytesToBase64" => Value::String(bytes_to_base64(&unhex(c.input["hex"].as_str().unwrap()))),
            "base64ToBytes" => match base64_to_bytes(c.input.as_str().unwrap()) {
                Ok(b) => Value::String(hex(&b)),
                Err(m) => json!({ "__throws__": m }),
            },
            _ => return None,
        })
    });
}
