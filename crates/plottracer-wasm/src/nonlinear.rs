//! Bindings for nonlinearFit. A model crosses as its id string; the bridge builds the TypeScript's model objects
//! from these functions.

use crate::marshal::points_of;
use plottracer_core::algorithms::error_capture::Point2D;
use plottracer_core::algorithms::nonlinear_fit::{self as nf, FitModel};
use wasm_bindgen::prelude::*;

fn model(id: &str) -> Result<&'static FitModel, JsError> {
    nf::find_fit_model(id).ok_or_else(|| JsError::new(&format!("no fit model {id}")))
}

#[wasm_bindgen(js_name = fitModelIds)]
pub fn fit_model_ids() -> Vec<String> {
    nf::FIT_MODELS.iter().map(|m| m.id.as_str().to_string()).collect()
}

/// A model's text fields: `[label, form, requires]`, then `domainRequires` when it has one.
#[wasm_bindgen(js_name = fitModelText)]
pub fn fit_model_text(id: &str) -> Result<Vec<String>, JsError> {
    let m = model(id)?;
    let mut out = vec![m.label.to_string(), m.form.to_string(), m.requires.to_string()];
    out.extend(m.domain_requires.map(str::to_string));
    Ok(out)
}

#[wasm_bindgen(js_name = fitModelParamNames)]
pub fn fit_model_param_names(id: &str) -> Result<Vec<String>, JsError> {
    Ok(model(id)?.param_names.iter().map(|s| s.to_string()).collect())
}

/// Whether the model has a domain gate. The core's own test is private; every gate it has refuses x <= 0, so a
/// model that refuses x = -1 has one.
#[wasm_bindgen(js_name = fitModelHasDomain)]
pub fn fit_model_has_domain(id: &str) -> Result<bool, JsError> {
    Ok(!model(id)?.domain(&Point2D { x: -1.0, y: 1.0 }))
}

#[wasm_bindgen(js_name = fitModelEvaluate)]
pub fn fit_model_evaluate(id: &str, params: &[f64], x: f64) -> Result<f64, JsError> {
    Ok(model(id)?.evaluate(params, x))
}

#[wasm_bindgen(js_name = fitModelInitialGuess)]
pub fn fit_model_initial_guess(id: &str, xy: &[f64]) -> Result<Option<Vec<f64>>, JsError> {
    Ok(model(id)?.initial_guess(&points_of!(Point2D, xy)))
}

#[wasm_bindgen(js_name = fitModelDomain)]
pub fn fit_model_domain(id: &str, x: f64, y: f64) -> Result<bool, JsError> {
    Ok(model(id)?.domain(&Point2D { x, y }))
}

#[wasm_bindgen(js_name = fitModelFormatEquation)]
pub fn fit_model_format_equation(id: &str, params: &[f64]) -> Result<String, JsError> {
    Ok(model(id)?.format_equation(params))
}

/// `levenbergMarquardt`: `[converged, iterations, sse, ...params]`, or undefined for null.
#[wasm_bindgen(js_name = levenbergMarquardt)]
pub fn levenberg_marquardt(id: &str, xy: &[f64], start: &[f64], max_iterations: f64, tolerance: f64) -> Result<Option<Vec<f64>>, JsError> {
    let max = if max_iterations > 0.0 { max_iterations.ceil().min(usize::MAX as f64) as usize } else { 0 };
    Ok(nf::levenberg_marquardt(model(id)?, &points_of!(Point2D, xy), start, max, tolerance).map(|r| {
        let mut out = vec![if r.converged { 1.0 } else { 0.0 }, r.iterations as f64, r.sse];
        out.extend(r.params);
        out
    }))
}

/// `modelFitStats`: `[hasRSquared, rSquared, rms]`.
#[wasm_bindgen(js_name = modelFitStats)]
pub fn model_fit_stats(id: &str, params: &[f64], xy: &[f64]) -> Result<Vec<f64>, JsError> {
    let (r2, rms) = nf::model_fit_stats(model(id)?, params, &points_of!(Point2D, xy));
    Ok(vec![if r2.is_some() { 1.0 } else { 0.0 }, r2.unwrap_or(f64::NAN), rms])
}

/// `fitModel`'s outcome: an error, or the fit.
#[wasm_bindgen]
pub struct FitOutcome {
    error: Option<String>,
    numbers: Vec<f64>,
    equation: String,
}

#[wasm_bindgen]
impl FitOutcome {
    #[wasm_bindgen(getter)]
    pub fn error(&self) -> Option<String> {
        self.error.clone()
    }
    /// `[hasRSquared, rSquared, rms, converged, iterations, ...params]`.
    #[wasm_bindgen(getter)]
    pub fn numbers(&self) -> Vec<f64> {
        self.numbers.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn equation(&self) -> String {
        self.equation.clone()
    }
}

#[wasm_bindgen(js_name = fitModel)]
pub fn fit_model(id: &str, xy: &[f64]) -> Result<FitOutcome, JsError> {
    Ok(match nf::fit_model(model(id)?, &points_of!(Point2D, xy)) {
        Err(e) => FitOutcome { error: Some(e), numbers: vec![], equation: String::new() },
        Ok(o) => {
            let mut numbers = vec![
                if o.r_squared.is_some() { 1.0 } else { 0.0 },
                o.r_squared.unwrap_or(f64::NAN),
                o.rms,
                if o.converged { 1.0 } else { 0.0 },
                o.iterations as f64,
            ];
            numbers.extend(o.params);
            FitOutcome { error: None, numbers, equation: o.equation }
        }
    })
}
