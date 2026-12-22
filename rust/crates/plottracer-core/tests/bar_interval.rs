mod common;
use common::*;
use plottracer_core::model::axes::bar::BarAxes;
use plottracer_core::model::bar_interval::*;
use plottracer_core::model::calibration::Calibration;
use serde_json::{json, Value};

fn interval(b: Option<BarInterval>) -> Value {
    b.map_or(Value::Null, |b| {
        json!({ "min": enc(b.min), "max": enc(b.max), "near": enc(b.near), "far": enc(b.far), "onBaseline": b.on_baseline })
    })
}

fn end(v: &Value) -> BarEnd {
    BarEnd { value: num(&v["value"]), px: num(&v["px"]), py: num(&v["py"]) }
}

/// Exact, the seating cases included: the resolution read through a Bar axis lands on the same number here.
#[test]
fn matches_the_typescript() {
    replay("bar_interval", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "BASELINE_TOLERANCE_PX" => enc(BASELINE_TOLERANCE_PX),
            "nearEndIsFirst" => json!(near_end_is_first(num(&i[0]), num(&i[1]), num(&i[2]))),
            "barInterval" => interval(bar_interval(num(&i[0]), num(&i[1]), num(&i[2]), num(&i[3]))),
            "barSeating" => {
                let log = i["log"].as_bool().unwrap();
                let mut cal = Calibration::new(Some(2));
                cal.add_point(100.0, num(&i["y0"]), Some("".into()), Some(if log { "1" } else { "0" }.into()), None);
                cal.add_point(100.0, num(&i["y1"]), Some("".into()), Some(i["top"].as_str().unwrap().into()), None);
                let mut axes = BarAxes::new();
                axes.calibrate(&cal, log, false);
                interval(bar_seating(end(&i["a"]), end(&i["b"]), num(&i["baseline"]), &axes))
            }
            _ => return None,
        })
    });
}
