mod common;
use common::*;
use plottracer_engine::project_save_inputs::*;
use serde_json::{json, Value};

const UNDEF: &str = "__undefined__";

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().filter(|s| *s != UNDEF).map(String::from)
}
fn e_opt(v: &Option<String>) -> Value {
    v.clone().map(Value::String).unwrap_or(Value::String(UNDEF.into()))
}
/// Null and absent are both "no source" to the TypeScript's `??`.
fn opt_val(v: &Value) -> Option<Value> {
    if v.is_null() || v == UNDEF { None } else { Some(v.clone()) }
}

#[test]
fn matches_the_typescript() {
    replay("engine_project_save_inputs", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "figureSaveInput" => {
                let x = &i[0];
                let (rec, live) = (&x["record"], &x["live"]);
                let record = FigureState {
                    session: rec["session"].clone(),
                    image_data_url: rec["imageDataURL"].as_str().unwrap().into(),
                    image_file_name: opt_str(&rec["imageFileName"]),
                    measurements: rec["measurements"].clone(),
                    measure_scale: rec["measureScale"].clone(),
                    provenance: rec["provenance"].clone(),
                };
                let live = LiveFigureState {
                    session: live["session"].clone(),
                    image_data_url: opt_str(&live["imageDataURL"]),
                    image_file_name: opt_str(&live["imageFileName"]),
                    measurements: live["measurements"].clone(),
                    measure_scale: live["measureScale"].clone(),
                    provenance: live["provenance"].clone(),
                };
                let (name, f) = figure_save_input(x["name"].as_str().unwrap(), x["active"].as_bool().unwrap(), record, live);
                json!({
                    "name": name,
                    "session": f.session,
                    "imageDataURL": f.image_data_url,
                    "imageFileName": e_opt(&f.image_file_name),
                    "measurements": f.measurements,
                    "measureScale": f.measure_scale,
                    "provenance": f.provenance,
                })
            }
            "sharedProjectSource" => {
                let figs: Vec<Option<Value>> = i[0].as_array().unwrap().iter().map(opt_val).collect();
                shared_project_source(&figs, opt_val(&i[1])).unwrap_or(Value::Null)
            }
            "sourceDescriptor" => {
                let src = i[0].as_object().map(|s| SourceDocument {
                    name: s.get("name").and_then(|n| n.as_str()).map(String::from),
                    bytes: s["bytes"].as_array().unwrap().iter().map(|b| b.as_u64().unwrap() as u8).collect(),
                });
                let sniff = |b: &[u8]| -> Option<String> {
                    if b.first() == Some(&0x49) && b.get(1) == Some(&0x49) {
                        Some("tiff".into())
                    } else if b.first() == Some(&0x25) {
                        Some("pdf".into())
                    } else {
                        None
                    }
                };
                match source_descriptor(src.as_ref(), sniff) {
                    None => Value::String(UNDEF.into()),
                    Some(d) => json!({ "name": e_opt(&d.name), "mime": d.mime, "bytes": d.bytes }),
                }
            }
            "figuresForOpenedProject" => {
                let recs: Vec<Value> = i[0].as_array().unwrap().clone();
                let o = figures_for_opened_project(&recs, i[1].as_i64().unwrap());
                json!({ "figures": o.figures, "active": o.active, "restore": o.restore.unwrap_or(Value::String(UNDEF.into())) })
            }
            _ => return None,
        })
    });
}
