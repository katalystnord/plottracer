//! Replays axes/axesShared.ts and axes/image.ts (the latter is one identity and a few constants).
mod common;
use common::*;
use plottracer_core::model::axes::axes_shared::*;
use plottracer_core::model::axes::image::ImageAxes;
use plottracer_core::model::axes::types::{Axes, AxesMetadata, PixelReadableAxes};
use plottracer_core::model::calibration::CalValue;
use plottracer_core::model::date_conversion::{Clock, Utc};
use serde_json::{json, Value};

fn val(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::Object(o) => Some(CalValue::Num(num(&o["n"]))),
        Value::String(s) => Some(CalValue::Str(s.clone())),
        other => panic!("not a value: {other}"),
    }
}

fn parsed(p: Option<ParsedValue>) -> Value {
    p.map_or(Value::Null, |p| json!({ "value": enc(p.value), "isDate": p.is_date, "format": p.format }))
}

/// Exact: parsing and copying involve no floating-point arithmetic beyond the date algorithms, which are exact.
#[test]
fn matches_the_typescript() {
    replay("axes_shared", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "parseSingleValue" => parsed(parse_single_value(val(&i["input"]).as_ref(), &Clock::new(num(&i["now"]), &Utc))),
            "parsePlainNumber" => parse_plain_number(val(&i["input"]).as_ref()).map_or(Value::Null, enc),
            "toPixel" => enc(to_pixel(num(&i[0]))),
            "copyMetadata" => Value::Object(copy_metadata(i[0].as_object())),
            "image" => {
                let mut a = ImageAxes::new();
                let mut meta: AxesMetadata = serde_json::from_value(json!({ "label": "figure 2", "n": 3 })).unwrap();
                a.set_metadata(&meta);
                meta.insert("n".into(), json!(4));
                let pts: Vec<(f64, f64)> = i[0].as_array().unwrap().iter().map(|p| (num(&p[0]), num(&p[1]))).collect();
                json!({
                    "isCalibrated": a.is_calibrated(),
                    "calibrate": a.calibrate(),
                    "readings": pts.iter().map(|&(x, y)| Value::Array(a.pixel_to_data(x, y).into_iter().map(enc).collect())).collect::<Vec<_>>(),
                    "inverse": pts[..2].iter().map(|&(x, y)| { let (px, py) = a.data_to_pixel(x, y); json!({ "x": enc(px), "y": enc(py) }) }).collect::<Vec<_>>(),
                    "metadata": a.get_metadata(),
                    "required": a.num_calibration_points_required(),
                    "dims": a.get_dimensions(),
                    "labels": a.get_axes_labels(),
                    "name": a.name(),
                })
            }
            _ => return None,
        })
    });
}
