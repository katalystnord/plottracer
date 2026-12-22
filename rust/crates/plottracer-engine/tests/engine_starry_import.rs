mod common;
use common::*;
use plottracer_core::model::axes::types::PixelReadableAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::base64::base64_to_bytes;
use plottracer_engine::starry_import::*;
use serde_json::{json, Value};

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

/// The summary the generator records for an imported figure (shared with the .dig test, which keeps a copy).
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

fn opened(r: Result<ImportedStarryFigure, ImportError>) -> Value {
    match r {
        Ok(f) => summarize(&f.config_id, &f.axes, &f.datasets, &f.image_data_url, &f.notes),
        Err(e) => err(e),
    }
}

fn figures(p: &StarryProject) -> Value {
    json!({ "figures": p.figures.iter().map(|f| json!({
        "index": f.index, "name": f.name, "configId": f.config_id, "unsupportedReason": f.unsupported_reason,
        "datasetNames": f.dataset_names,
    })).collect::<Vec<_>>() })
}

/// 1e-12 relative: the XY map is the core crate's (already checked bit-exact against the TypeScript), but log10 and
/// pow come from the platform's libm.
#[test]
fn matches_the_typescript() {
    replay("engine_starry_import", 1e-12, |c| {
        let bytes = base64_to_bytes(c.input["archive"].as_str().unwrap()).unwrap();
        Some(match c.fn_name.as_str() {
            "isStarryProject" => Value::Bool(is_starry_project(&bytes)),
            "listStarryFigures" => match list_starry_figures(&bytes) {
                Ok(p) => figures(&p),
                Err(e) => err(e),
            },
            "importStarryProject" => opened(import_starry_project(&bytes, &EPOCH_UTC)),
            "importStarryFigureAt" => match list_starry_figures(&bytes) {
                Ok(p) => opened(import_starry_figure_at(&p, c.input["index"].as_i64().unwrap(), &EPOCH_UTC)),
                Err(e) => err(e),
            },
            _ => return None,
        })
    });
}
