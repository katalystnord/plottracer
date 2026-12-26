mod common;
use common::*;
use plottracer_core::model::dataset::Dataset;
use plottracer_engine::contour_level::*;
use serde_json::{json, Value};

fn ds(meta: &Value) -> Dataset {
    let mut d = Dataset::new(None);
    d.set_metadata(meta.as_object().unwrap().clone());
    d
}
fn e_level(l: Option<ContourLevel>) -> Value {
    l.map(|l| json!({ "value": enc(l.value), "source": l.source.as_str() })).unwrap_or(Value::Null)
}

#[test]
fn matches_the_typescript() {
    replay("engine_contour_level", 0.0, |c| {
        Some(match c.fn_name.as_str() {
            "getContourLevel" => e_level(get_contour_level(&ds(&c.input[0]))),
            "setContourLevel" => {
                let mut d = ds(&c.input[0]);
                let l = &c.input[1];
                let level = if l.is_null() {
                    None
                } else {
                    Some(ContourLevel { value: num(&l["value"]), source: ContourLevelSource::parse(l["source"].as_str().unwrap()).unwrap() })
                };
                let refusal = set_contour_level(&mut d, level);
                json!({ "refusal": refusal, "meta": Value::Object(d.get_metadata()), "level": e_level(get_contour_level(&d)) })
            }
            "parseContourLevel" => match parse_contour_level(c.input[0].as_str().unwrap()) {
                TypedLevel::Clear => Value::Null,
                TypedLevel::Value(v) => json!({ "value": enc(v) }),
                TypedLevel::Error(e) => json!({ "error": e }),
            },
            _ => return None,
        })
    });
}
