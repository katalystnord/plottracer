//! Rust port of `engine/curveFitPanel.ts`: the Curve Fit card's run policy on top of `algorithms::curve_fit` and
//! `algorithms::nonlinear_fit`. Gather the fit points (slot aware: only each tuple's slot 0), optionally restrict
//! to a valid x-range, require enough points, fit, and report the refusals word for word. XY axes only; the UI
//! enforces that by offering the card only for XY, so this takes whatever axes it is given.
//!
//! The active fit persists in the dataset's series metadata under `curveFit`, so a saved project carries it
//! without the project file knowing about fits.

use plottracer_core::algorithms::curve_fit::{
    compute_fit_stats, evaluate_polynomial, fit_polynomial, format_polynomial, get_fit_points, js_to_precision,
    Point2D,
};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::nonlinear_fit::{find_fit_model, fit_model};
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::plot_data_axes::AnyAxes;
use serde_json::{Map, Value};

/// The model id of a polynomial fit, and what an absent `model` means: every project saved before nonlinear
/// fitting existed stores no model, and those files exist.
pub const POLYNOMIAL: &str = "polynomial";

/// A fitted curve, as the dataset stores it.
///
/// `model` is a string rather than an enum because a stored fit may name a model this build does not know; it
/// then evaluates to NaN and formats as an empty equation, as the TypeScript does.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveFitState {
    /// `None` on fits saved before nonlinear models existed: a polynomial.
    pub model: Option<String>,
    /// Only meaningful for a polynomial; kept for every fit so the stored shape does not depend on the model.
    pub degree: f64,
    pub restrict: bool,
    pub x_min: Option<f64>,
    pub x_max: Option<f64>,
    /// Polynomial coefficients, or the model's own parameters in the order it names them.
    pub coefficients: Vec<f64>,
    /// `None` for a flat series: R² is undefined when every y is the same (RMS is the number to read there).
    /// Absent is a different claim from any value, which is why this is never written as a placeholder.
    pub r_squared: Option<f64>,
    pub rms: f64,
    pub n: f64,
    pub fit_x_min: f64,
    pub fit_x_max: f64,
    /// Did the solver settle? `None` for a polynomial, which is solved directly. Recorded because a nonlinear fit
    /// that ran out of iterations must never be presented as a result.
    pub converged: Option<bool>,
}

/// A JSON number as `JSON.parse(JSON.stringify(x))` leaves it: non-finite becomes null, -0 becomes 0.
fn json_num(x: f64) -> Value {
    serde_json::Number::from_f64(if x == 0.0 { 0.0 } else { x }).map_or(Value::Null, Value::Number)
}

/// A stored field read as a number, the way the TypeScript reads a field it declares numeric: a number is itself,
/// anything else (absent, null, text) has no numeric value, which is NaN here.
fn stored_num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// JavaScript truthiness of a JSON value (absent is falsy).
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

impl CurveFitState {
    /// The model id, defaulting to a polynomial.
    pub fn model_id(&self) -> &str {
        self.model.as_deref().unwrap_or(POLYNOMIAL)
    }

    /// The object `setMetadata` stores, after its JSON round trip (non-finite numbers become null), with the keys
    /// in the order `runCurveFit` builds them, so a saved project reads the same as one the TypeScript saved.
    pub fn to_json(&self) -> Value {
        let opt = |x: Option<f64>| x.map_or(Value::Null, json_num);
        let mut m = Map::new();
        m.insert("restrict".into(), Value::Bool(self.restrict));
        m.insert("xMin".into(), opt(self.x_min));
        m.insert("xMax".into(), opt(self.x_max));
        m.insert("n".into(), json_num(self.n));
        m.insert("fitXMin".into(), json_num(self.fit_x_min));
        m.insert("fitXMax".into(), json_num(self.fit_x_max));
        if let Some(model) = &self.model {
            m.insert("model".into(), Value::String(model.clone()));
        }
        m.insert("degree".into(), json_num(self.degree));
        m.insert("coefficients".into(), Value::Array(self.coefficients.iter().map(|&c| json_num(c)).collect()));
        if let Some(r2) = self.r_squared {
            m.insert("rSquared".into(), json_num(r2));
        }
        m.insert("rms".into(), json_num(self.rms));
        if let Some(c) = self.converged {
            m.insert("converged".into(), Value::Bool(c));
        }
        Value::Object(m)
    }

    /// A stored fit object, read leniently: a numeric field that is not a number reads as NaN (where the
    /// TypeScript would hold `undefined` or `null`), `rSquared` and `converged` are `None` when absent. The
    /// coefficients are taken as they are; `get_curve_fit_state` is the door that refuses bad ones.
    pub fn from_json(v: &Value) -> CurveFitState {
        let opt = |k: &str| match v.get(k) {
            None | Some(Value::Null) => None,
            Some(x) => Some(x.as_f64().unwrap_or(f64::NAN)),
        };
        CurveFitState {
            model: v.get("model").and_then(Value::as_str).map(str::to_string),
            degree: stored_num(v.get("degree")),
            restrict: truthy(v.get("restrict")),
            x_min: opt("xMin"),
            x_max: opt("xMax"),
            coefficients: v
                .get("coefficients")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(|c| c.as_f64().unwrap_or(f64::NAN)).collect())
                .unwrap_or_default(),
            r_squared: v.get("rSquared").map(|x| x.as_f64().unwrap_or(f64::NAN)),
            rms: stored_num(v.get("rms")),
            n: stored_num(v.get("n")),
            fit_x_min: stored_num(v.get("fitXMin")),
            fit_x_max: stored_num(v.get("fitXMax")),
            converged: v.get("converged").and_then(Value::as_bool),
        }
    }
}

/// What the card asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct RunCurveFitOptions {
    /// `None` means a polynomial, which is what every existing caller means.
    pub model: Option<String>,
    pub degree: usize,
    pub restrict: bool,
    pub x_min: Option<f64>,
    pub x_max: Option<f64>,
}

/// The fit points of a dataset through its axes (`getFitPoints(dataset, axes)`): the `Dataset` side of the plain
/// data seam `algorithms::curve_fit::get_fit_points` takes. Tuples are passed exactly when the dataset has slots.
pub fn fit_points_of(dataset: &Dataset, axes: &AnyAxes) -> Vec<Point2D> {
    let pixels: Vec<(f64, f64)> = dataset.get_all_pixels().iter().map(|p| (p.x, p.y)).collect();
    let tuples: Option<Vec<Vec<Option<usize>>>> = dataset.has_slots().then(|| {
        dataset
            .get_all_tuples()
            .iter()
            .map(|t| {
                t.as_ref()
                    .map(|t| t.iter().map(|m| m.and_then(|k| usize::try_from(k).ok())).collect())
                    .unwrap_or_default()
            })
            .collect()
    });
    get_fit_points(&pixels, tuples.as_deref(), &|x, y| axes.pixel_to_data(x, y))
}

/// Run a fit. `Err` carries the sentence the card shows.
pub fn run_curve_fit(dataset: &Dataset, axes: &AnyAxes, options: &RunCurveFitOptions) -> Result<CurveFitState, String> {
    let mut points = fit_points_of(dataset, axes);

    if options.restrict {
        let (Some(x_min), Some(x_max)) = (options.x_min, options.x_max) else {
            return Err("Enter a valid x-range (min less than max).".into());
        };
        if x_min.is_nan() || x_max.is_nan() || x_min >= x_max {
            return Err("Enter a valid x-range (min less than max).".into());
        }
        points.retain(|p| p.x >= x_min && p.x <= x_max);
    }

    let model_id = options.model.as_deref().unwrap_or(POLYNOMIAL);

    if model_id == POLYNOMIAL && points.len() < options.degree + 1 {
        return Err(format!(
            "Not enough points for a degree {} fit - need at least {}, have {}.",
            options.degree,
            options.degree + 1,
            points.len()
        ));
    }

    let fit_x_min = js::min_of(points.iter().map(|p| p.x));
    let fit_x_max = js::max_of(points.iter().map(|p| p.x));
    let (x_min, x_max) = if options.restrict { (options.x_min, options.x_max) } else { (None, None) };
    let common = |model: &str, coefficients: Vec<f64>, r_squared: Option<f64>, rms: f64, converged: Option<bool>| {
        CurveFitState {
            model: Some(model.to_string()),
            degree: options.degree as f64,
            restrict: options.restrict,
            x_min,
            x_max,
            coefficients,
            r_squared,
            rms,
            n: points.len() as f64,
            fit_x_min,
            fit_x_max,
            converged,
        }
    };

    // A named shape solved by Levenberg-Marquardt. Its refusals already name what the model needs, so they pass
    // through unreworded.
    if model_id != POLYNOMIAL {
        let Some(model) = find_fit_model(model_id) else {
            return Err(format!("Unknown curve fit model: {model_id}."));
        };
        let outcome = fit_model(model, &points)?;
        return Ok(common(model_id, outcome.params, outcome.r_squared, outcome.rms, Some(outcome.converged)));
    }

    let coefficients = fit_polynomial(&points, options.degree)?;
    let stats = compute_fit_stats(&points, &coefficients);
    Ok(common(POLYNOMIAL, coefficients, stats.r_squared, stats.rms, None))
}

/// Evaluate whatever shape this fit is, at one x: the one place that knows a fit might not be a polynomial.
pub fn evaluate_curve_fit(curve_fit: &CurveFitState, x: f64) -> f64 {
    let id = curve_fit.model_id();
    if id == POLYNOMIAL {
        return evaluate_polynomial(&curve_fit.coefficients, x);
    }
    find_fit_model(id).map_or(f64::NAN, |m| m.evaluate(&curve_fit.coefficients, x))
}

/// The fitted equation, written out.
pub fn format_curve_fit_equation(curve_fit: &CurveFitState) -> String {
    let id = curve_fit.model_id();
    if id == POLYNOMIAL {
        return format_polynomial(&curve_fit.coefficients);
    }
    find_fit_model(id).map_or_else(String::new, |m| m.format_equation(&curve_fit.coefficients))
}

/// The card's sentence when R² has no meaning (a flat series).
pub const CURVE_FIT_NO_R2: &str = "R² needs variation to measure against, and every value in this series is the same - so it has none here. Read the RMS instead: it is in the data's own units.";
/// The card's warning when a nonlinear fit did not settle.
pub const CURVE_FIT_NOT_CONVERGED: &str =
    "This fit did not settle - the curve is where the solver stopped, not a result. Try another model or a restricted x-range.";

/// The card's statistics line.
pub fn curve_fit_stats(curve_fit: &CurveFitState) -> String {
    let r2 = curve_fit.r_squared.map_or_else(|| "-".to_string(), |r| js::to_fixed(r, 5));
    format!("R² = {r2} · RMS = {} · n = {}", js_to_precision(curve_fit.rms, 5), js::num_to_string(curve_fit.n))
}

/// Everything the card shows, line by line, so an agent is told what the person reads.
pub fn curve_fit_report(curve_fit: &CurveFitState) -> String {
    let mut lines = vec![format_curve_fit_equation(curve_fit), curve_fit_stats(curve_fit)];
    if curve_fit.r_squared.is_none() {
        lines.push(CURVE_FIT_NO_R2.into());
    }
    if curve_fit.converged == Some(false) {
        lines.push(CURVE_FIT_NOT_CONVERGED.into());
    }
    lines.join("\n")
}

const CURVE_FIT_METADATA_KEY: &str = "curveFit";

/// The stored fit, or `None` when what is stored is not one.
///
/// Every coefficient must be a finite number. The producer refuses a non-finite fit, but projects saved by
/// affected builds still carry one, and it arrives as `null` (the metadata's JSON round trip turns NaN into null),
/// which evaluates as 0: a flat line at y = 0 drawn as the answer. The whole fit retires rather than the bad term
/// being repaired; a polynomial missing a term is a different curve, and the series stays intact to fit again.
pub fn get_curve_fit_state(dataset: &Dataset) -> Option<CurveFitState> {
    let meta = dataset.get_metadata();
    let stored = meta.get(CURVE_FIT_METADATA_KEY)?;
    if !truthy(Some(stored)) {
        return None;
    }
    let coefficients = stored.get("coefficients").and_then(Value::as_array)?;
    if coefficients.is_empty() {
        return None;
    }
    if !coefficients.iter().all(|c| c.as_f64().is_some_and(f64::is_finite)) {
        return None;
    }
    Some(CurveFitState::from_json(stored))
}

/// Store (or with `None`, remove) the series' fit, leaving its other metadata alone.
pub fn set_curve_fit_state(dataset: &mut Dataset, curve_fit: Option<&CurveFitState>) {
    let mut meta = dataset.get_metadata();
    match curve_fit {
        Some(fit) => {
            meta.insert(CURVE_FIT_METADATA_KEY.into(), fit.to_json());
        }
        None => {
            meta.shift_remove(CURVE_FIT_METADATA_KEY);
        }
    }
    dataset.set_metadata(meta);
}

/// The fitted curve sampled as data-space points across its fit x-range (`samples + 1` points, 100 by default as
/// the overlay draws it). The UI maps them to pixels through the axes; this module has no pixel concept.
pub fn sample_curve_fit_line(curve_fit: &CurveFitState, samples: usize) -> Vec<Point2D> {
    let span = curve_fit.fit_x_max - curve_fit.fit_x_min;
    (0..=samples)
        .map(|i| {
            let x = curve_fit.fit_x_min + (span * i as f64) / samples as f64;
            Point2D { x, y: evaluate_curve_fit(curve_fit, x) }
        })
        .collect()
}

/// The default sample count of `sample_curve_fit_line`.
pub const DEFAULT_CURVE_SAMPLES: usize = 100;

/// Fit again with the settings the stored fit was made with, on the points as they now are: a fit is a statement about
/// the series, and one left over from before a point moved is a wrong one, in the card and in every file. `None`: the
/// series has its fit, or never had one. Otherwise why it no longer has one.
pub fn refresh_curve_fit(dataset: &mut Dataset, axes: &AnyAxes) -> Option<String> {
    let was = get_curve_fit_state(dataset)?;
    let options = RunCurveFitOptions { model: was.model.clone(), degree: was.degree as usize, restrict: was.restrict, x_min: was.x_min, x_max: was.x_max };
    match run_curve_fit(dataset, axes, &options) {
        Err(why) => {
            set_curve_fit_state(dataset, None);
            Some(why)
        }
        Ok(now) => {
            if now.n != was.n || now.coefficients != was.coefficients {
                set_curve_fit_state(dataset, Some(&now));
            }
            None
        }
    }
}
