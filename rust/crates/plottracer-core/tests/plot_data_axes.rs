mod common;
use common::*;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::plot_data_axes::*;
use plottracer_core::model::plot_data_format::Json;
use serde_json::{json, Map, Value};

const PROBES: [(f64, f64); 4] = [(0.0, 0.0), (123.5, 456.25), (400.0, 300.0), (-20.0, 1000.0)];

/// A Json as the generator's `encode` writes the JavaScript object: undefined as "__undefined__", NaN and the
/// infinities as text.
fn enc_json(j: &Json) -> Value {
    match j {
        Json::Undefined => Value::String("__undefined__".into()),
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Num(x) => enc(*x),
        Json::Str(s) => Value::String(s.clone()),
        Json::Arr(a) => Value::Array(a.iter().map(enc_json).collect()),
        Json::Obj(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), enc_json(v))).collect()),
    }
}

fn axes_summary(ax: &PlotAxes) -> Value {
    let a = ax.axes.as_axes();
    let flags: Map<String, Value> = axes_flags(&ax.axes).iter().map(|(k, v)| (k.clone(), enc_json(v))).collect();
    json!({
        "type": axes_type_name(&ax.axes),
        "name": ax.name,
        "flags": flags,
        "cal": calibration_points_of(&ax.axes).iter().map(enc_json).collect::<Vec<_>>(),
        "metadata": Value::Object(a.get_metadata()),
        "calibrated": a.is_calibrated(),
        "labels": a.get_axes_labels(),
        "probes": PROBES.iter().map(|&(x, y)| a.pixel_to_data(x, y).into_iter().map(enc).collect::<Vec<_>>()).collect::<Vec<_>>(),
    })
}

#[test]
fn matches_the_typescript() {
    replay("plot_data_axes", 1e-9, |c| {
        if c.fn_name != "axesFromEntry" {
            return None;
        }
        let clock = Clock::new(num(&c.input["now"]), &Utc);
        let entry = c.input.get("entry").cloned().unwrap_or(Value::Null);
        Some(match axes_from_entry(&entry, &clock) {
            Err(_) if c.output.get("__throws__").is_some() => c.output.clone(),
            Err(_) => json!({ "__throws__": "(the Rust failed the read)" }),
            Ok(None) => Value::Null,
            Ok(Some(ax)) => axes_summary(&ax),
        })
    });
}
