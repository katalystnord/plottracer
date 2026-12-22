mod common;
use common::*;
use plottracer_core::model::axes::types::PixelReadableAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::base64::base64_to_bytes;
use plottracer_engine::dig_import::*;
use plottracer_engine::starry_import::ImportError;
use serde_json::{json, Map, Value};

const PROBES: [(f64, f64); 4] = [(0.0, 0.0), (100.0, 50.0), (37.5, -12.25), (640.0, 480.0)];

fn cal_value(v: &Option<CalValue>) -> Value {
    match v {
        None => Value::String("__undefined__".into()),
        Some(CalValue::Str(s)) => Value::String(s.clone()),
        Some(CalValue::Num(n)) => enc(*n),
    }
}

fn readings(a: &dyn PixelReadableAxes, x: f64, y: f64) -> Value {
    Value::Array(a.pixel_to_data(x, y).into_iter().map(enc).collect())
}

/// The summary the generator records for an imported figure (a copy of engine_starry_import.rs's).
pub fn summarize(config_id: &str, axes: &AnyAxes, datasets: &[Dataset], image: &Option<String>, notes: &[String]) -> Value {
    let (flags, calib, readable): (Value, Option<&Calibration>, &dyn PixelReadableAxes) = match axes {
        AnyAxes::XY(a) => (json!({ "isLogX": a.is_log_x(), "isLogY": a.is_log_y(), "noRotation": a.no_rotation() }), a.calibration.as_ref(), a),
        AnyAxes::Polar(a) => (
            json!({ "isThetaDegrees": a.is_theta_degrees(), "isThetaClockwise": a.is_theta_clockwise(), "isRadialLog": a.is_radial_log() }),
            a.calibration.as_ref(),
            a,
        ),
        _ => unreachable!(),
    };
    let points: Vec<Value> = calib
        .map(|c| {
            (0..c.get_count() as i64)
                .map(|i| {
                    let p = c.get_point(i).unwrap();
                    json!({ "px": enc(p.px), "py": enc(p.py), "dx": cal_value(&p.dx), "dy": cal_value(&p.dy) })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "configId": config_id,
        "flags": flags,
        "calibration": points,
        "probes": PROBES.iter().map(|&(x, y)| readings(readable, x, y)).collect::<Vec<_>>(),
        "datasets": datasets.iter().map(|d| json!({
            "name": d.name,
            "pixels": d.get_all_pixels().iter().map(|p| json!([enc(p.x), enc(p.y)])).collect::<Vec<_>>(),
            "data": d.get_all_pixels().iter().map(|p| readings(readable, p.x, p.y)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "imageDataURL": image,
        "notes": notes,
    })
}

fn err(e: ImportError) -> Value {
    match e {
        ImportError::Refused(m) => json!({ "error": m }),
        ImportError::Threw(m) => json!({ "__throws__": m }),
    }
}

fn xval(v: &XVal) -> Value {
    match v {
        XVal::Str(s) => Value::String(s.clone()),
        XVal::Arr(a) => Value::Array(a.iter().map(xval).collect()),
        XVal::Obj(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), xval(v))).collect::<Map<_, _>>()),
    }
}

fn pair(p: &XYPair) -> Value {
    json!({ "x": enc(p.x), "y": enc(p.y) })
}

fn project(p: &DigProject) -> Value {
    let mut out = json!({
        "version": p.version,
        "coordsType": p.coords_type.as_str(),
        "isLogX": p.is_log_x,
        "isLogY": p.is_log_y,
        "thetaInDegrees": p.theta_in_degrees,
        "imageDataURL": p.image_data_url,
        "imageSize": p.image_size.map(|(w, h)| json!({ "width": enc(w), "height": enc(h) })),
        "axisPoints": p.axis_points.iter().map(|a| json!({ "screen": pair(&a.screen), "graph": pair(&a.graph), "isXOnly": a.is_x_only })).collect::<Vec<_>>(),
        "curves": p.curves.iter().map(|c| json!({ "name": c.name, "points": c.points.iter().map(pair).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "extraCoordSystems": p.extra_coord_systems,
    });
    if let Some(n) = &p.theta_note {
        out["thetaNote"] = Value::String(n.clone());
    }
    out
}

/// 1e-12 relative: the axes are the core crate's (checked against the TypeScript), but the affine rebuild's log10
/// and pow come from the platform's libm. Text, flags and refusals compare exactly.
#[test]
fn matches_the_typescript() {
    replay("engine_dig_import", 1e-12, |c| {
        if c.fn_name == "parseXml" {
            return Some(match fxp::parse(c.input["xml"].as_str().unwrap()) {
                Ok(v) => xval(&v),
                Err(m) => json!({ "__throws__": m }),
            });
        }
        let bytes = base64_to_bytes(c.input["dig"].as_str().unwrap()).unwrap();
        let index = || c.input["systemIndex"].as_i64().unwrap();
        Some(match c.fn_name.as_str() {
            "isEngaugeDocument" => Value::Bool(is_engauge_document(&bytes)),
            "countEngaugeFigures" => match count_engauge_figures(&bytes) {
                Ok(n) => json!(n),
                Err(e) => err(e),
            },
            "readEngaugeProject" => match read_engauge_project(&bytes, index()) {
                Ok(p) => project(&p),
                Err(e) => err(e),
            },
            "importEngaugeFigure" => match read_engauge_project(&bytes, index()).and_then(|p| import_engauge_figure(&p, &EPOCH_UTC)) {
                Ok(f) => summarize(&f.config_id, &f.axes, &f.datasets, &f.image_data_url, &f.notes),
                Err(e) => err(e),
            },
            _ => return None,
        })
    });
}
