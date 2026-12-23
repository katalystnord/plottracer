mod common;
use common::*;
use plottracer_core::algorithms::curve_fit::Point2D;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::dataset::{Dataset, PixelMetadata};
use plottracer_core::model::date_conversion::EPOCH_UTC;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_core::model::plot_data_format::Json;
use plottracer_engine::curve_fit_panel::*;
use serde_json::{json, Map, Value};

/// Rebuilds the generator's figure (`build` in engine_curve_fit_panel.gen.ts) through the same model APIs.
pub fn build(spec: &Value) -> (Dataset, AnyAxes) {
    let mut cal = Calibration::new(Some(2));
    for p in spec["calib"].as_array().unwrap() {
        let s = |k: usize| Some(CalValue::Str(p[k].as_str().unwrap().to_string()));
        cal.add_point(num(&p[0]), num(&p[1]), s(2), s(3), None);
    }
    let mut axes = XYAxes::new();
    axes.calibrate(&cal, spec["logX"].as_bool().unwrap(), spec["logY"].as_bool().unwrap(), false, &EPOCH_UTC);
    let mut ds = Dataset::new(None);
    for p in spec["pixels"].as_array().unwrap() {
        ds.add_pixel(num(&p[0]), num(&p[1]), PixelMetadata::Absent);
    }
    ds.set_slot_names(spec["slots"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect());
    for t in 0..spec["ntuples"].as_i64().unwrap() {
        ds.add_empty_tuple_at(t);
    }
    for e in spec["tuples"].as_array().unwrap() {
        ds.add_to_tuple_at(e[0].as_i64().unwrap(), e[1].as_i64().unwrap(), e[2].as_i64().unwrap()).unwrap();
    }
    ds.set_metadata(spec["meta"].as_object().unwrap().clone());
    (ds, AnyAxes::XY(axes))
}

fn opt_num(v: &Value) -> Option<f64> {
    match v {
        Value::Null => None,
        Value::String(s) if s == "__undefined__" => None,
        _ => Some(num(v)),
    }
}

/// A CurveFitState as the generator encoded it.
fn state(v: &Value) -> CurveFitState {
    let present = |k: &str| v.get(k).is_some_and(|x| x != "__undefined__");
    CurveFitState {
        model: v.get("model").and_then(Value::as_str).map(str::to_string),
        degree: num(&v["degree"]),
        restrict: v["restrict"].as_bool().unwrap(),
        x_min: opt_num(&v["xMin"]),
        x_max: opt_num(&v["xMax"]),
        coefficients: v["coefficients"].as_array().unwrap().iter().map(num).collect(),
        r_squared: present("rSquared").then(|| num(&v["rSquared"])),
        rms: num(&v["rms"]),
        n: num(&v["n"]),
        fit_x_min: num(&v["fitXMin"]),
        fit_x_max: num(&v["fitXMax"]),
        converged: v.get("converged").and_then(Value::as_bool),
    }
}

/// The state encoded as the generator encodes the TypeScript object (NaN as a string, absent keys left out).
fn state_enc(s: &CurveFitState) -> Value {
    let opt = |x: Option<f64>| x.map_or(Value::Null, enc);
    let mut m = Map::new();
    m.insert("restrict".into(), json!(s.restrict));
    m.insert("xMin".into(), opt(s.x_min));
    m.insert("xMax".into(), opt(s.x_max));
    m.insert("n".into(), enc(s.n));
    m.insert("fitXMin".into(), enc(s.fit_x_min));
    m.insert("fitXMax".into(), enc(s.fit_x_max));
    if let Some(model) = &s.model {
        m.insert("model".into(), json!(model));
    }
    m.insert("degree".into(), enc(s.degree));
    m.insert("coefficients".into(), Value::Array(s.coefficients.iter().map(|&c| enc(c)).collect()));
    if let Some(r2) = s.r_squared {
        m.insert("rSquared".into(), enc(r2));
    }
    m.insert("rms".into(), enc(s.rms));
    if let Some(c) = s.converged {
        m.insert("converged".into(), json!(c));
    }
    Value::Object(m)
}

fn points_enc(pts: &[Point2D]) -> Value {
    Value::Array(pts.iter().map(|p| json!({ "x": enc(p.x), "y": enc(p.y) })).collect())
}

fn options(v: &Value) -> RunCurveFitOptions {
    let o = |k: &str| v.get(k).filter(|x| *x != "__undefined__").map(num);
    RunCurveFitOptions {
        model: v.get("model").and_then(Value::as_str).map(str::to_string),
        degree: v["degree"].as_u64().unwrap() as usize,
        restrict: v["restrict"].as_bool().unwrap(),
        x_min: o("xMin"),
        x_max: o("xMax"),
    }
}

fn js_json(meta: Map<String, Value>) -> String {
    Json::from_map(&meta).stringify()
}

/// The order `run_curve_fit` (and so `CurveFitState::to_json`) writes a fit's keys in.
const RUN_ORDER: [&str; 12] =
    ["restrict", "xMin", "xMax", "n", "fitXMin", "fitXMax", "model", "degree", "coefficients", "rSquared", "rms", "converged"];

#[test]
fn matches_the_typescript() {
    // Exact: strings character for character, numbers bit for bit (the fits run through core's JS-exact math).
    replay("engine_curve_fit_panel", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "CURVE_FIT_NO_R2" => json!(CURVE_FIT_NO_R2),
            "CURVE_FIT_NOT_CONVERGED" => json!(CURVE_FIT_NOT_CONVERGED),
            "runCurveFit" => {
                let (ds, axes) = build(&i[0]);
                match run_curve_fit(&ds, &axes, &options(&i[1])) {
                    Ok(s) => json!({ "curveFit": state_enc(&s) }),
                    Err(e) => json!({ "error": e }),
                }
            }
            "refreshCurveFit" => {
                let (mut ds, axes) = build(&i[0]);
                if let Ok(first) = run_curve_fit(&ds, &axes, &options(&i[1])) {
                    set_curve_fit_state(&mut ds, Some(&first));
                }
                let e = &i[2];
                if let Some(m) = e["move"].as_array() {
                    ds.set_pixel_at(num(&m[0]) as i64, num(&m[1]), num(&m[2]));
                }
                if let Some(a) = e["add"].as_array() {
                    ds.add_pixel(num(&a[0]), num(&a[1]), Default::default());
                }
                if let Some(keep) = e["keep"].as_u64().filter(|_| !ds.has_slots()) {
                    while ds.get_count() as u64 > keep {
                        ds.remove_pixel_at_index(ds.get_count() as i64 - 1);
                    }
                }
                let why = refresh_curve_fit(&mut ds, &axes);
                json!({ "why": why, "meta": js_json(ds.get_metadata()) })
            }
            "formatCurveFitEquation" => json!(format_curve_fit_equation(&state(&i[0]))),
            "curveFitStats" => json!(curve_fit_stats(&state(&i[0]))),
            "curveFitReport" => json!(curve_fit_report(&state(&i[0]))),
            "sampleCurveFitLine" => {
                points_enc(&sample_curve_fit_line(&state(&i[0]), i[1].as_u64().unwrap() as usize))
            }
            "evaluateCurveFit" => {
                let s = state(&i[0]);
                Value::Array(i[1].as_array().unwrap().iter().map(|x| enc(evaluate_curve_fit(&s, num(x)))).collect())
            }
            "setCurveFitState" => {
                let fit = state(&i[1]);
                let mut ds = Dataset::new(None);
                ds.set_metadata(i[0].as_object().unwrap().clone());
                set_curve_fit_state(&mut ds, Some(&fit));
                let mut stored = js_json(ds.get_metadata());
                let back = get_curve_fit_state(&ds).map(|b| curve_fit_report(&b));
                set_curve_fit_state(&mut ds, None);
                // A fit built by hand in the generator has its own key order; the Rust state is a struct and
                // writes run_curve_fit's order. Equal values are accepted there, never for a fit from a run.
                let expected = c.output["stored"].as_str().unwrap();
                let ts_keys: Vec<&str> = i[1].as_object().unwrap().keys().map(String::as_str).collect();
                let run_order: Vec<&str> = RUN_ORDER.iter().copied().filter(|k| ts_keys.contains(k)).collect();
                if stored != expected && ts_keys != run_order {
                    let a: Value = serde_json::from_str(expected).unwrap();
                    let b: Value = serde_json::from_str(&stored).unwrap();
                    if diff(&a, &b, 0.0, "").is_none() {
                        stored = expected.to_string();
                    }
                }
                json!({ "stored": stored, "back": back, "cleared": js_json(ds.get_metadata()) })
            }
            "getCurveFitState.present" => {
                let mut ds = Dataset::new(None);
                if i[0] != "__absent__" {
                    let mut m = Map::new();
                    m.insert("curveFit".into(), i[0].clone());
                    ds.set_metadata(m);
                }
                json!(get_curve_fit_state(&ds).is_some())
            }
            "getCurveFitState" => {
                let mut ds = Dataset::new(None);
                let mut m = Map::new();
                m.insert("curveFit".into(), i[0].clone());
                ds.set_metadata(m);
                match get_curve_fit_state(&ds) {
                    None => Value::Null,
                    Some(b) => json!({ "report": curve_fit_report(&b), "samples": points_enc(&sample_curve_fit_line(&b, 4)) }),
                }
            }
            _ => return None,
        })
    });
}
