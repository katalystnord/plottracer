mod common;
use common::*;
use plottracer_core::algorithms::curve_fit::*;
use serde_json::{json, Map, Value};

fn pts(v: &Value) -> Vec<Point2D> {
    v.as_array().unwrap().iter().map(|p| Point2D { x: num(&p["x"]), y: num(&p["y"]) }).collect()
}
fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}
fn arr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| enc(x)).collect())
}
fn result(r: Result<Vec<f64>, String>) -> Value {
    match r {
        Ok(v) => arr(&v),
        Err(e) => json!({ "__throws__": e }),
    }
}

/// The generator's getFitPoints inputs: pixels, tuples (or null: no slots) and the test axes.
pub fn fit_points_case(i: &Value) -> Vec<Point2D> {
    let pixels: Vec<(f64, f64)> = i[0].as_array().unwrap().iter().map(|p| (num(&p[0]), num(&p[1]))).collect();
    let tuples: Option<Vec<Vec<Option<usize>>>> = i[1].as_array().map(|ts| {
        ts.iter().map(|t| t.as_array().unwrap().iter().map(|m| m.as_u64().map(|k| k as usize)).collect()).collect()
    });
    let ax = &i[2];
    let (a, b, c, d, e, f) = (num(&ax["a"]), num(&ax["b"]), num(&ax["c"]), num(&ax["d"]), num(&ax["e"]), num(&ax["f"]));
    let one_d = ax["oneD"].as_bool().unwrap();
    let to_data = move |x: f64, y: f64| if one_d { vec![a * x + e] } else { vec![a * x + b * y + e, c * x + d * y + f] };
    get_fit_points(&pixels, tuples.as_deref(), &to_data)
}

#[test]
fn matches_the_typescript() {
    replay("curve_fit", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "CURVE_FIT_MAX_DEGREE" => json!(CURVE_FIT_MAX_DEGREE),
            "fitPolynomial" => result(fit_polynomial(&pts(&i[0]), i[1].as_u64().unwrap() as usize)),
            "computeFitStats" => {
                let s = compute_fit_stats(&pts(&i[0]), &nums(&i[1]));
                let mut m = Map::new();
                if let Some(r2) = s.r_squared {
                    m.insert("rSquared".into(), enc(r2));
                }
                m.insert("rms".into(), enc(s.rms));
                Value::Object(m)
            }
            "solveLinearSystem" => {
                let a: Vec<Vec<f64>> = i[0].as_array().unwrap().iter().map(nums).collect();
                result(solve_linear_system(&a, &nums(&i[1])))
            }
            "evaluatePolynomial" => enc(evaluate_polynomial(&nums(&i[0]), num(&i[1]))),
            "hasVariation" => json!(has_variation(num(&i[0]), i[1].as_u64().unwrap() as usize, num(&i[2]))),
            "formatPolynomial" => json!(format_polynomial(&nums(&i[0]))),
            "getFitPoints" => {
                // a one-value axes leaves y undefined in the TypeScript; the Rust says NaN
                Value::Array(
                    fit_points_case(i)
                        .iter()
                        .map(|p| json!({ "x": enc(p.x), "y": if p.y.is_nan() { json!("__undefined__") } else { enc(p.y) } }))
                        .collect(),
                )
            }
            _ => return None,
        })
    });
}
