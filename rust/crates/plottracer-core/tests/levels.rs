mod common;
use common::*;
use plottracer_core::algorithms::find_lines::levels::*;
use serde_json::{json, Value};

fn lines(v: &Value) -> Vec<LevelInput> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|l| LevelInput {
            points: l["points"].as_array().unwrap().iter().map(|p| [num(&p[0]), num(&p[1])]).collect(),
            read: if l["read"].is_null() { None } else { Some(num(&l["read"])) },
        })
        .collect()
}
fn enc_field(f: &LevelField) -> Value {
    json!({
        "levels": f.levels.iter().map(|o| json!({
            "value": o.value.map_or(Value::Null, enc),
            "source": o.source.map(|s| s.as_str()),
            "refused": o.refused.as_ref().map(|r| json!({ "read": enc(r.read), "why": r.why })),
        })).collect::<Vec<_>>(),
        "step": f.step.map_or(Value::Null, enc),
        "uneven": f.uneven,
    })
}

/// Exact (tolerance 0): levels are r9-rounded or toPrecision(12)-rounded values, and messages are strings.
#[test]
fn matches_the_typescript() {
    replay("levels", 0.0, |c| {
        let i = &c.input;
        let (w, h) = (num(&i[1]) as usize, num(&i[2]) as usize);
        Some(match c.fn_name.as_str() {
            "inferLevels" => enc_field(&infer_levels(&lines(&i[0]), w, h, num(&i[3]) as usize)),
            "inferLevelsInScale" => match infer_levels_in_scale(&lines(&i[0]), w, h, i[3].as_bool().unwrap(), num(&i[4]) as usize) {
                Ok(f) => enc_field(&f),
                Err(e) => json!({ "error": e }),
            },
            _ => return None,
        })
    });
}
