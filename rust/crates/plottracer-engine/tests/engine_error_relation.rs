mod common;
use common::*;
use plottracer_core::model::dataset::Dataset;
use plottracer_engine::error_relation::*;
use serde_json::{json, Value};

fn build(specs: &Value) -> Vec<Dataset> {
    specs
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let mut d = Dataset::new(None);
            d.name = s["name"].as_str().unwrap().into();
            d.set_metadata(s["meta"].as_object().unwrap().clone());
            d
        })
        .collect()
}
fn e_rel(r: Option<ErrorRelation>) -> Value {
    r.map(|r| json!({ "role": r.role.as_str(), "of": r.of })).unwrap_or(Value::Null)
}
fn state(ds: &[Dataset]) -> Value {
    Value::Array(
        ds.iter()
            .map(|d| json!({ "name": d.name, "meta": Value::Object(d.get_metadata()), "relation": e_rel(get_error_relation(d)) }))
            .collect(),
    )
}

#[test]
fn matches_the_typescript() {
    replay("engine_error_relation", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "getErrorRelation" => e_rel(get_error_relation(&build(&json!([i[0].clone()]))[0])),
            "hasErrorSeries" => json!(has_error_series(&build(&i[0]), i[1].as_str().unwrap())),
            "errorSeriesFor" => Value::Array(
                error_series_for(&build(&i[0]), i[1].as_str().unwrap())
                    .into_iter()
                    .map(|(k, role)| json!({ "index": k, "role": role.as_str() }))
                    .collect(),
            ),
            "retargetErrorRelations" => {
                let mut ds = build(&i[0]);
                retarget_error_relations(&mut ds, i[1].as_str().unwrap(), i[2].as_str().unwrap());
                state(&ds)
            }
            "clearErrorRelationsTo" => {
                let mut ds = build(&i[0]);
                clear_error_relations_to(&mut ds, i[1].as_str().unwrap());
                state(&ds)
            }
            "resolveErrorTarget" => {
                let infos: Vec<(i64, String)> = i[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| (x["index"].as_i64().unwrap(), x["name"].as_str().unwrap().to_string()))
                    .collect();
                json!(resolve_error_target(&infos, i[1].as_str(), i[2].as_i64().unwrap()))
            }
            _ => return None,
        })
    });
}
