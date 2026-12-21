mod common;
use common::*;
use plottracer_core::model::measurement_values::*;
use serde_json::{json, Value};

fn points(v: &Value) -> Vec<Point2D> {
    v.as_array().unwrap().iter().map(|p| Point2D { x: num(&p["x"]), y: num(&p["y"]) }).collect()
}

fn axes(spec: &Value) -> Option<Box<dyn PixelToData>> {
    if spec.is_null() {
        return None;
    }
    let axes: Box<dyn PixelToData> = match spec["kind"].as_str().unwrap() {
        "linear" => {
            let (ax, bx, ay, by) = (num(&spec["ax"]), num(&spec["bx"]), num(&spec["ay"]), num(&spec["by"]));
            Box::new(move |px: f64, py: f64| vec![ax * px + bx, ay * py + by])
        }
        "log" => Box::new(|px: f64, py: f64| vec![10f64.powf(px / 100.0), py * 2.0]),
        "short" => Box::new(|px: f64, _py: f64| vec![px]),
        _ => Box::new(|_px: f64, _py: f64| Vec::<f64>::new()),
    };
    Some(axes)
}

fn enc_value(v: Option<MeasurementValue>) -> Value {
    v.map_or(Value::Null, |v| {
        json!({ "fields": v.fields, "values": v.values.iter().map(|x| enc(*x)).collect::<Vec<_>>(), "unit": v.unit })
    })
}

#[test]
fn matches_the_typescript() {
    // 1e-9: hypot, atan2 and pow may differ from V8's by an ulp or two.
    replay("measurement_values", 1e-9, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "measurementValue" => {
                let tool = MeasureTool::parse(i["tool"].as_str().unwrap()).unwrap();
                let pts = points(&i["points"]);
                let scale = (!i["scale"].is_null())
                    .then(|| MeasureScale { unit_per_px: num(&i["scale"]["unitPerPx"]), unit: i["scale"]["unit"].as_str().unwrap().into() });
                let ax = axes(&i["axes"]);
                let ctx = if i["noCtx"].as_bool().unwrap() {
                    MeasureContext::default()
                } else {
                    MeasureContext { scale: scale.as_ref(), axes: ax.as_deref() }
                };
                enc_value(measurement_value(tool, &pts, ctx))
            }
            "slopeDeltas" => {
                let ax = axes(&i["axes"]);
                slope_deltas(&points(&i["points"]), ax.as_deref()).map_or(Value::Null, |(dx, dy)| json!({ "dx": enc(dx), "dy": enc(dy) }))
            }
            "measurementPixelValue" => {
                let tool = MeasureTool::parse(i["tool"].as_str().unwrap()).unwrap();
                measurement_pixel_value(tool, &points(&i["points"])).map_or(Value::Null, enc)
            }
            "recordedTools" => json!(RECORDED_MEASURE_TOOLS),
            _ => return None,
        })
    });
}

#[test]
fn tokens_round_trip() {
    for t in RECORDED_MEASURE_TOOLS {
        assert_eq!(RecordedMeasureTool::parse(t).unwrap().as_str(), t);
    }
    assert_eq!(RecordedMeasureTool::parse("color"), None);
}
