mod common;
use common::*;
use plottracer_core::model::axes::spider::*;
use plottracer_core::model::axes::types::{Axes, PixelReadableAxes};
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::export_precision::DataMappableAxes;
use serde_json::{json, Value};

fn slot(v: &Value) -> Option<CalValue> {
    match v {
        Value::Null => None,
        Value::Object(o) => Some(CalValue::Num(num(&o["n"]))),
        Value::String(s) => Some(CalValue::Str(s.clone())),
        other => panic!("not a slot: {other}"),
    }
}

fn projection(p: Option<SpokeProjection>) -> Value {
    p.map_or(Value::Null, |p| {
        json!({ "index": p.index, "value": enc(p.value), "alongPx": enc(p.along_px), "offRayPx": enc(p.off_ray_px) })
    })
}

/// 1e-12 relative: a log spoke uses ln and exp from the platform's libm.
#[test]
fn matches_the_typescript() {
    replay("spider", 1e-12, |c| {
        if c.fn_name != "spider" {
            return None;
        }
        let i = &c.input;
        let mut cal = Calibration::new(Some(i["dim"].as_u64().unwrap() as usize));
        let points = i["points"].as_array().unwrap();
        for p in points {
            cal.add_point(num(&p[0]), num(&p[1]), slot(&p[2]), slot(&p[3]), slot(&p[4]));
        }
        let n_spokes = points.len() - 1;
        let pixels: Vec<(f64, f64)> = i["pixels"].as_array().unwrap().iter().map(|q| (num(&q[0]), num(&q[1]))).collect();
        let mut a = SpiderAxes::new();
        let required = a.num_calibration_points_required();
        let ok = a.calibrate(&cal, i["log"].as_bool().unwrap());
        let (ox, oy) = a.get_origin();
        let spokes: Vec<Value> = a
            .get_spokes()
            .iter()
            .map(|s| {
                json!({ "name": s.name, "ux": enc(s.ux), "uy": enc(s.uy), "lengthPx": enc(s.length_px),
                        "knownValue": enc(s.known_value), "centreValue": enc(s.centre_value) })
            })
            .collect();
        let labels = |a: &SpiderAxes| (0..=n_spokes).map(|k| a.get_spoke_label(k)).collect::<Vec<_>>();
        let labels_before = labels(&a);
        let out = json!({
            "required": required,
            "ok": ok,
            "isCalibrated": a.is_calibrated(),
            "isLog": a.is_log(),
            "origin": { "x": enc(ox), "y": enc(oy) },
            "spokes": spokes,
            "count": a.get_spoke_count(),
            "requiredAfter": a.num_calibration_points_required(),
            "labels": labels_before,
            "projections": pixels.iter().map(|&(x, y)| (0..=n_spokes).map(|k| projection(a.project_on_spoke(k, x, y))).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "nearest": pixels.iter().map(|&(x, y)| projection(a.nearest_spoke(x, y))).collect::<Vec<_>>(),
            "readings": pixels.iter().map(|&(x, y)| Value::Array(a.pixel_to_data(x, y).into_iter().map(enc).collect())).collect::<Vec<_>>(),
            "inverse": i["probes"].as_array().unwrap().iter().map(|p| {
                let (x, y) = DataMappableAxes::data_to_pixel(&a, num(&p[0]), num(&p[1]));
                json!({ "x": enc(x), "y": enc(y) })
            }).collect::<Vec<_>>(),
        });
        let renamed = [a.set_spoke_name(0, "Renamed"), a.set_spoke_name(n_spokes, "Out")];
        let mut out = out;
        out["renamed"] = json!(renamed);
        out["labelsAfter"] = json!(labels(&a));
        Some(out)
    });
}
