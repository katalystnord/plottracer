mod common;
use common::*;
use plottracer_core::algorithms::nonlinear_fit::*;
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
fn model(v: &Value) -> &'static FitModel {
    find_fit_model(v.as_str().unwrap()).unwrap()
}

#[test]
fn matches_the_typescript() {
    replay("nonlinear_fit", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "FIT_MODELS" => Value::Array(
                FIT_MODELS
                    .iter()
                    .map(|m| json!({ "id": m.id.as_str(), "label": m.label, "form": m.form, "paramNames": m.param_names,
                                     "requires": m.requires, "domainRequires": m.domain_requires }))
                    .collect(),
            ),
            "findFitModel" => find_fit_model(i[0].as_str().unwrap()).map_or(Value::Null, |m| json!(m.id.as_str())),
            "initialGuess" => model(&i[0]).initial_guess(&pts(&i[1])).map_or(Value::Null, |g| arr(&g)),
            "evaluate" => enc(model(&i[0]).evaluate(&nums(&i[1]), num(&i[2]))),
            "formatEquation" => json!(model(&i[0]).format_equation(&nums(&i[1]))),
            "modelFitStats" => {
                let (r2, rms) = model_fit_stats(model(&i[0]), &nums(&i[1]), &pts(&i[2]));
                let mut m = Map::new();
                if let Some(r2) = r2 {
                    m.insert("rSquared".into(), enc(r2));
                }
                m.insert("rms".into(), enc(rms));
                Value::Object(m)
            }
            "levenbergMarquardt" => {
                let r = levenberg_marquardt(model(&i[0]), &pts(&i[1]), &nums(&i[2]), i[3].as_u64().unwrap() as usize, num(&i[4]));
                r.map_or(Value::Null, |r| {
                    json!({ "params": arr(&r.params), "converged": r.converged, "iterations": r.iterations, "sse": enc(r.sse) })
                })
            }
            "fitModel" => match fit_model(model(&i[0]), &pts(&i[1])) {
                Err(e) => json!({ "error": e }),
                Ok(o) => {
                    let mut m = Map::new();
                    m.insert("params".into(), arr(&o.params));
                    if let Some(r2) = o.r_squared {
                        m.insert("rSquared".into(), enc(r2));
                    }
                    m.insert("rms".into(), enc(o.rms));
                    m.insert("converged".into(), json!(o.converged));
                    m.insert("iterations".into(), json!(o.iterations));
                    m.insert("equation".into(), json!(o.equation));
                    Value::Object(m)
                }
            },
            _ => return None,
        })
    });
}
