mod common;
use common::*;
use plottracer_engine::history::*;
use serde_json::{json, Value};

#[test]
fn matches_the_typescript() {
    replay("engine_history", 0.0, |c| match c.fn_name.as_str() {
        "History" => {
            let mut h = match c.input[0].as_u64() {
                None => History::new(0i64),
                Some(d) => History::with_max_depth(0i64, d as usize),
            };
            let steps: Vec<Value> = c.input[1]
                .as_array()
                .unwrap()
                .iter()
                .map(|op| {
                    let v = op.get(1).and_then(|v| v.as_i64());
                    let got = match op[0].as_str().unwrap() {
                        "commit" => {
                            h.commit(v.unwrap());
                            None
                        }
                        "undo" => h.undo(),
                        "redo" => h.redo(),
                        _ => {
                            h.reset(v.unwrap());
                            None
                        }
                    };
                    json!({ "got": got, "canUndo": h.can_undo(), "canRedo": h.can_redo(), "present": h.present() })
                })
                .collect();
            Some(Value::Array(steps))
        }
        _ => None,
    });
}
