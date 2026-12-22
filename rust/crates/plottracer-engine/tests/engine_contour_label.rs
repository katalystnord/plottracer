mod common;
use common::*;
use plottracer_core::model::dataset::Dataset;
use plottracer_engine::contour_label::*;
use serde_json::{json, Value};

fn ds(meta: &Value) -> Dataset {
    let mut d = Dataset::new(None);
    d.set_metadata(meta.as_object().unwrap().clone());
    d
}
fn opt_num(v: &Value) -> Option<f64> {
    if v.is_null() { None } else { Some(num(v)) }
}
fn e_read(r: Option<LabelRead>) -> Value {
    match r {
        None => Value::Null,
        Some(r) => json!({
            "text": r.text,
            "value": r.value.map(enc).unwrap_or(Value::Null),
            "refused": r.refused,
            "at": [enc(r.at[0]), enc(r.at[1])],
        }),
    }
}

#[test]
fn matches_the_typescript() {
    replay("engine_contour_label", 0.0, |c| {
        Some(match c.fn_name.as_str() {
            "getLabelRead" => e_read(get_label_read(&ds(&c.input[0]))),
            "setLabelRead" => {
                let mut d = ds(&c.input[0]);
                let r = &c.input[1];
                let read = if r.is_null() {
                    None
                } else {
                    Some(LabelRead {
                        text: r["text"].as_str().unwrap().into(),
                        value: opt_num(&r["value"]),
                        refused: r["refused"].as_str().map(String::from),
                        at: [num(&r["at"][0]), num(&r["at"][1])],
                    })
                };
                set_label_read(&mut d, read.as_ref());
                json!({ "meta": Value::Object(d.get_metadata()), "read": e_read(get_label_read(&d)) })
            }
            _ => return None,
        })
    });
}
