//! Rust port of `algorithms/nonlinearFit.ts`: standard nonlinear models solved by Levenberg-Marquardt.
//!
//! A fit is interpretation and stays separate from the record (tenet 9); the rule this module adds is that a fit
//! that does not converge says so, because a drawn line is read as a result.
//!
//! LM finds a local minimum, so the initial guess is the whole game: every model derives its start from the data
//! (an exact linear fit in transformed space for the log-linearizable three, measured features for the Gaussian and
//! the logistic), and each model states which points it can use, refusing rather than dropping the rest.

use super::curve_fit::{has_variation, js_number_to_string, js_to_exponential, js_to_precision, solve_linear_system};
pub use super::error_capture::Point2D;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitModelId {
    Exponential,
    Power,
    Logarithmic,
    Gaussian,
    Logistic,
}

impl FitModelId {
    pub fn as_str(self) -> &'static str {
        match self {
            FitModelId::Exponential => "exponential",
            FitModelId::Power => "power",
            FitModelId::Logarithmic => "logarithmic",
            FitModelId::Gaussian => "gaussian",
            FitModelId::Logistic => "logistic",
        }
    }
}

/// One model: what the user picks it by, its form, its parameters, and what it needs. The behavior (evaluate,
/// initial guess, domain, equation) is in the methods below.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitModel {
    pub id: FitModelId,
    pub label: &'static str,
    pub form: &'static str,
    pub param_names: &'static [&'static str],
    /// What the model needs, for the refusal when `initial_guess` returns `None`.
    pub requires: &'static str,
    /// What the domain gate checks, where it is narrower than `requires` (power law: only x > 0 is a domain
    /// requirement; y > 0 is the initial guess's).
    pub domain_requires: Option<&'static str>,
}

pub const FIT_MODELS: [FitModel; 5] = [
    FitModel {
        id: FitModelId::Exponential,
        label: "Exponential",
        form: "y = a·e^(b·x)",
        param_names: &["a", "b"],
        requires: "every y value to be greater than zero",
        domain_requires: None,
    },
    FitModel {
        id: FitModelId::Power,
        label: "Power law",
        form: "y = a·x^b",
        param_names: &["a", "b"],
        requires: "every x and y value to be greater than zero",
        domain_requires: Some("every x value to be greater than zero"),
    },
    FitModel {
        id: FitModelId::Logarithmic,
        label: "Logarithmic",
        form: "y = a + b·ln(x)",
        param_names: &["a", "b"],
        requires: "every x value to be greater than zero",
        domain_requires: None,
    },
    FitModel {
        id: FitModelId::Gaussian,
        label: "Gaussian peak",
        form: "y = a·exp(−(x−b)² / 2c²)",
        param_names: &["a", "b", "c"],
        requires: "a visible peak - at least three points",
        domain_requires: None,
    },
    FitModel {
        id: FitModelId::Logistic,
        label: "Logistic (S-curve)",
        form: "y = a / (1 + e^(−(x−b)/c))",
        param_names: &["a", "b", "c"],
        requires: "at least three points spanning the rise",
        domain_requires: None,
    },
];

pub fn find_fit_model(id: &str) -> Option<&'static FitModel> {
    FIT_MODELS.iter().find(|m| m.id.as_str() == id)
}

/// `Math.max` / `Math.min` over values: NaN wins, +0 is larger than -0, and the empty set is -/+ infinity.
fn js_max(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, |a, b| {
        if a.is_nan() || b.is_nan() {
            f64::NAN
        } else if a == b {
            if a.is_sign_positive() { a } else { b }
        } else {
            a.max(b)
        }
    })
}
fn js_min(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, |a, b| {
        if a.is_nan() || b.is_nan() {
            f64::NAN
        } else if a == b {
            if a.is_sign_negative() { a } else { b }
        } else {
            a.min(b)
        }
    })
}

/// A number as the equations print it: exponential outside [1e-4, 1e6), else five significant figures with the
/// trailing zeros dropped.
fn fmt(n: f64) -> String {
    if !n.is_finite() {
        return js_number_to_string(n);
    }
    if n != 0.0 && (n.abs() < 1e-4 || n.abs() >= 1e6) {
        return js_to_exponential(n, 4);
    }
    js_number_to_string(js_to_precision(n, 5).parse::<f64>().unwrap())
}

fn signed(n: f64) -> String {
    if n >= 0.0 { format!(" + {}", fmt(n)) } else { format!(" − {}", fmt(n.abs())) }
}

/// Ordinary least squares for y = m x + c: exact, and the seed for the log-linearizable models. `None` for fewer
/// than two distinct x.
fn linear_fit(pts: &[Point2D]) -> Option<(f64, f64)> {
    let n = pts.len() as f64;
    if pts.len() < 2 {
        return None;
    }
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    for p in pts {
        sx += p.x;
        sy += p.y;
        sxx += p.x * p.x;
        sxy += p.x * p.y;
    }
    let denom = n * sxx - sx * sx;
    if denom.abs() < 1e-12 {
        return None;
    }
    let m = (n * sxy - sx * sy) / denom;
    Some((m, (sy - m * sx) / n))
}

impl FitModel {
    /// y for one x, given parameters.
    pub fn evaluate(&self, p: &[f64], x: f64) -> f64 {
        match self.id {
            FitModelId::Exponential => p[0] * js_exp(p[1] * x),
            FitModelId::Power => p[0] * x.powf(p[1]),
            FitModelId::Logarithmic => p[0] + p[1] * js_ln(x),
            FitModelId::Gaussian => {
                let c = p[2];
                if c == 0.0 {
                    return f64::NAN;
                }
                let d = x - p[1];
                p[0] * js_exp(-(d * d) / (2.0 * c * c))
            }
            FitModelId::Logistic => {
                let c = p[2];
                if c == 0.0 {
                    return f64::NAN;
                }
                p[0] / (1.0 + js_exp(-(x - p[1]) / c))
            }
        }
    }

    /// A starting point derived from the data, or `None` when the data cannot support one (the caller then refuses
    /// with `requires` rather than starting somewhere arbitrary).
    pub fn initial_guess(&self, pts: &[Point2D]) -> Option<Vec<f64>> {
        match self.id {
            // ln y = ln a + b x
            FitModelId::Exponential => {
                let usable: Vec<Point2D> = pts.iter().filter(|p| p.y > 0.0).map(|p| Point2D { x: p.x, y: js_ln(p.y) }).collect();
                if usable.len() < 2 {
                    return None;
                }
                let (m, c) = linear_fit(&usable)?;
                Some(vec![js_exp(c), m])
            }
            // ln y = ln a + b ln x
            FitModelId::Power => {
                let usable: Vec<Point2D> =
                    pts.iter().filter(|p| p.x > 0.0 && p.y > 0.0).map(|p| Point2D { x: js_ln(p.x), y: js_ln(p.y) }).collect();
                if usable.len() < 2 {
                    return None;
                }
                let (m, c) = linear_fit(&usable)?;
                Some(vec![js_exp(c), m])
            }
            // linear in its parameters, so this start is already the exact solution and LM confirms it
            FitModelId::Logarithmic => {
                let usable: Vec<Point2D> = pts.iter().filter(|p| p.x > 0.0).map(|p| Point2D { x: js_ln(p.x), y: p.y }).collect();
                if usable.len() < 2 {
                    return None;
                }
                let (m, c) = linear_fit(&usable)?;
                Some(vec![c, m])
            }
            // the tallest point is the peak; the spread of x weighted by y is the width
            FitModelId::Gaussian => {
                if pts.len() < 3 {
                    return None;
                }
                let mut peak = pts[0];
                for p in pts {
                    if p.y > peak.y {
                        peak = *p;
                    }
                }
                let weights: Vec<f64> = pts.iter().map(|p| js_max([p.y, 0.0].into_iter())).collect();
                let wsum = weights.iter().fold(0.0, |s, w| s + w);
                let mut c = if wsum > 0.0 {
                    let mut var_sum = 0.0;
                    for (p, w) in pts.iter().zip(&weights) {
                        let d = p.x - peak.x;
                        var_sum += w * d * d;
                    }
                    (var_sum / wsum).sqrt()
                } else {
                    0.0
                };
                if !c.is_finite() || c <= 0.0 {
                    c = (js_max(pts.iter().map(|p| p.x)) - js_min(pts.iter().map(|p| p.x))) / 4.0;
                    if c == 0.0 || c.is_nan() {
                        c = 1.0;
                    }
                }
                Some(vec![peak.y, peak.x, c])
            }
            // plateau from the largest y, midpoint where y is nearest half that, width an eighth of the x span
            FitModelId::Logistic => {
                if pts.len() < 3 {
                    return None;
                }
                let a = js_max(pts.iter().map(|p| p.y));
                let half = a / 2.0;
                let mut mid = pts[0];
                for p in pts {
                    if (p.y - half).abs() < (mid.y - half).abs() {
                        mid = *p;
                    }
                }
                let span = js_max(pts.iter().map(|p| p.x)) - js_min(pts.iter().map(|p| p.x));
                let c = if span > 0.0 { span / 8.0 } else { 1.0 };
                Some(vec![a, mid.x, c])
            }
        }
    }

    /// Can the model be evaluated at this point at all? Separate from the guess, which may need only some points:
    /// a point outside the domain makes every residual non-finite, and the refusal should name the reason.
    pub fn domain(&self, p: &Point2D) -> bool {
        match self.id {
            FitModelId::Power | FitModelId::Logarithmic => p.x > 0.0,
            _ => true,
        }
    }

    fn has_domain(&self) -> bool {
        matches!(self.id, FitModelId::Power | FitModelId::Logarithmic)
    }

    /// The equation written out with the fitted numbers.
    pub fn format_equation(&self, p: &[f64]) -> String {
        match self.id {
            FitModelId::Exponential => format!("y = {}·e^({}·x)", fmt(p[0]), fmt(p[1])),
            FitModelId::Power => format!("y = {}·x^{}", fmt(p[0]), fmt(p[1])),
            FitModelId::Logarithmic => format!("y = {}{}·ln(x)", fmt(p[0]), signed(p[1])),
            FitModelId::Gaussian => format!("y = {}·exp(−(x{})² / 2·{}²)", fmt(p[0]), signed(-p[1]), fmt(p[2])),
            FitModelId::Logistic => format!("y = {} / (1 + e^(−(x{}) / {}))", fmt(p[0]), signed(-p[1]), fmt(p[2])),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NonlinearFitResult {
    pub params: Vec<f64>,
    /// Did it settle, or did it run out of iterations? Reported, never hidden.
    pub converged: bool,
    pub iterations: usize,
    /// Sum of squared residuals at the returned parameters.
    pub sse: f64,
}

fn sum_squares(model: &FitModel, params: &[f64], pts: &[Point2D]) -> f64 {
    let mut s = 0.0;
    for p in pts {
        let r = p.y - model.evaluate(params, p.x);
        if !r.is_finite() {
            return f64::INFINITY;
        }
        s += r * r;
    }
    s
}

/// Levenberg-Marquardt with a numeric (central-difference) Jacobian. `max_iterations` and `tolerance` are the
/// TypeScript's options (defaults 200 and 1e-10).
///
/// `None` only when the very first evaluation is unusable; otherwise the best parameters reached, with `converged`
/// saying whether it settled, so the caller can tell "the answer" from "where it got to".
pub fn levenberg_marquardt(
    model: &FitModel,
    points: &[Point2D],
    start: &[f64],
    max_iterations: usize,
    tolerance: f64,
) -> Option<NonlinearFitResult> {
    let n = start.len();
    let mut params = start.to_vec();
    let mut sse = sum_squares(model, &params, points);
    if !sse.is_finite() {
        return None;
    }
    let mut lambda = 1e-3f64;
    let mut iterations = 0;
    let mut converged = false;

    while iterations < max_iterations {
        // the step is scaled to each parameter, so a large and a small one are perturbed comparably
        let mut jac: Vec<Vec<f64>> = Vec::new();
        let mut residuals: Vec<f64> = Vec::new();
        let mut bad = false;
        'points: for p in points {
            let base = model.evaluate(&params, p.x);
            if !base.is_finite() {
                bad = true;
                break;
            }
            residuals.push(p.y - base);
            let mut row = Vec::with_capacity(n);
            for j in 0..n {
                let h = (params[j].abs() * 1e-6).max(1e-8);
                let mut up = params.clone();
                up[j] += h;
                let mut dn = params.clone();
                dn[j] -= h;
                let fu = model.evaluate(&up, p.x);
                let fd = model.evaluate(&dn, p.x);
                if !fu.is_finite() || !fd.is_finite() {
                    bad = true;
                    break 'points;
                }
                row.push((fu - fd) / (2.0 * h));
            }
            jac.push(row);
        }
        if bad {
            break;
        }

        let mut jtj = vec![vec![0.0f64; n]; n];
        let mut jtr = vec![0.0f64; n];
        for (row, r) in jac.iter().zip(&residuals) {
            for a in 0..n {
                jtr[a] += row[a] * r;
                for b in 0..n {
                    jtj[a][b] += row[a] * row[b];
                }
            }
        }

        // damped normal equations, damping the DIAGONAL (not adding lambda I) so the step stays scale-aware
        let mut stepped = false;
        for _attempt in 0..12 {
            let a: Vec<Vec<f64>> = jtj
                .iter()
                .enumerate()
                .map(|(i, row)| {
                    row.iter()
                        .enumerate()
                        .map(|(j, &v)| if i == j { v + lambda * (if v == 0.0 { 1.0 } else { v.abs() }) } else { v })
                        .collect()
                })
                .collect();
            let Ok(delta) = solve_linear_system(&a, &jtr) else {
                // singular even when damped: damp harder rather than give up
                lambda *= 10.0;
                continue;
            };
            let trial: Vec<f64> = params.iter().zip(&delta).map(|(v, d)| v + d).collect();
            let trial_sse = sum_squares(model, &trial, points);
            if trial_sse.is_finite() && trial_sse < sse {
                let improvement = sse - trial_sse;
                params = trial;
                let relative = improvement / (if sse == 0.0 || sse.is_nan() { 1.0 } else { sse });
                sse = trial_sse;
                lambda = (lambda / 10.0).max(1e-12);
                stepped = true;
                if relative < tolerance {
                    converged = true;
                }
                break;
            }
            lambda *= 10.0;
            if lambda > 1e12 {
                break;
            }
        }

        if converged {
            iterations += 1;
            break;
        }
        if !stepped {
            // no downhill step from here: a minimum as far as LM can tell, which counts as settled
            converged = true;
            iterations += 1;
            break;
        }
        iterations += 1;
    }
    Some(NonlinearFitResult { params, converged, iterations, sse })
}

/// Goodness of fit for any model. For a nonlinear model R² is a courtesy (not a share of explained variance, and
/// it can be negative); the RMS residual is the honest headline. R² is `None` with no variation to explain.
pub fn model_fit_stats(model: &FitModel, params: &[f64], points: &[Point2D]) -> (Option<f64>, f64) {
    let mean_y = points.iter().fold(0.0, |s, p| s + p.y) / points.len() as f64;
    let (mut ss_res, mut ss_tot) = (0.0f64, 0.0f64);
    for p in points {
        let r = p.y - model.evaluate(params, p.x);
        ss_res += r * r;
        ss_tot += (p.y - mean_y) * (p.y - mean_y);
    }
    let r2 = if has_variation(ss_tot, points.len(), mean_y) { Some(1.0 - ss_res / ss_tot) } else { None };
    (r2, (ss_res / points.len() as f64).sqrt())
}

#[derive(Clone, Debug, PartialEq)]
pub struct FitModelOutcome {
    pub params: Vec<f64>,
    pub r_squared: Option<f64>,
    pub rms: f64,
    pub converged: bool,
    pub iterations: usize,
    pub equation: String,
}

/// Fit one model to points, start to finish. Refuses, naming what the model needs, rather than fitting a subset of
/// the data behind the user's back. `Err` holds the TypeScript's `{ error }` message.
pub fn fit_model(model: &FitModel, points: &[Point2D]) -> Result<FitModelOutcome, String> {
    if points.len() < model.param_names.len() {
        return Err(format!(
            "Not enough points for {} - need at least {}, have {}.",
            model.label,
            model.param_names.len(),
            points.len()
        ));
    }
    // domain first: a point the model cannot be evaluated at makes every residual non-finite
    if model.has_domain() && !points.iter().all(|p| model.domain(p)) {
        return Err(format!("{} needs {}.", model.label, model.domain_requires.unwrap_or(model.requires)));
    }
    let Some(start) = model.initial_guess(points) else {
        return Err(format!("{} needs {}.", model.label, model.requires));
    };
    let Some(result) = levenberg_marquardt(model, points, &start, 200, 1e-10) else {
        return Err(format!("{} could not be fitted to these points.", model.label));
    };
    let (r_squared, rms) = model_fit_stats(model, &result.params, points);
    if !rms.is_finite() {
        return Err(format!("{} could not be fitted to these points.", model.label));
    }
    Ok(FitModelOutcome {
        equation: model.format_equation(&result.params),
        params: result.params,
        r_squared,
        rms,
        converged: result.converged,
        iterations: result.iterations,
    })
}

// --- Math.exp and Math.log as V8 computes them ---
//
// V8 takes these from FreeBSD's fdlibm (e_exp.c, e_log.c), which are not correctly rounded; libm's differ in the last
// bit on about 10% (exp) and 5% (log) of inputs (measured against node 24 on 200,000 values). Levenberg-Marquardt
// compares relative improvements against 1e-10 and stops on the first step that falls under it, so a last-bit
// difference in a residual changes the iteration count and from there every parameter. Ported here, these match
// node bit for bit on 300,000 inputs across the ranges (and V8's one special case, exp(1) = Math.E). Math.pow needed
// no port: libm's agreed on all 200,000.
//
// The two functions below are derived from fdlibm, under this notice:
//
// ====================================================
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//
// Developed at SunPro, a Sun Microsystems, Inc. business.
// Permission to use, copy, modify, and distribute this
// software is freely granted, provided that this notice
// is preserved.
// ====================================================

fn hw(x: f64) -> i32 { (x.to_bits() >> 32) as i32 }
fn lw(x: f64) -> u32 { x.to_bits() as u32 }
fn from_words(hi: u32, lo: u32) -> f64 { f64::from_bits(((hi as u64) << 32) | lo as u64) }
fn c(b: u64) -> f64 { f64::from_bits(b) }

pub(crate) fn js_exp(x: f64) -> f64 {
    let ln2hi = [c(0x3fe62e42fee00000), c(0xbfe62e42fee00000)];
    let ln2lo = [c(0x3dea39ef35793c76), c(0xbdea39ef35793c76)];
    let half = [0.5, -0.5];
    let huge = 1.0e300;
    let o_threshold = c(0x40862E42FEFA39EF);
    let u_threshold = c(0xc0874910D52D3051);
    let invln2 = c(0x3ff71547652b82fe);
    let (p1, p2, p3, p4, p5) = (c(0x3FC555555555553E), c(0xBF66C16C16BEBD93), c(0x3F11566AAF25DE2C), c(0xBEBBBD41C5D26BF1), c(0x3E66376972BEA4D0));
    let twom1000 = c(0x0170000000000000);
    let mut x = x;
    let mut hx = hw(x) as u32;
    let xsb = ((hx >> 31) & 1) as usize;
    hx &= 0x7fffffff;
    if hx >= 0x40862E42 {
        if hx >= 0x7ff00000 {
            if ((hx & 0xfffff) | lw(x)) != 0 { return x + x; }
            return if xsb == 0 { x } else { 0.0 };
        }
        if x > o_threshold { return huge * huge; }
        if x < u_threshold { return twom1000 * twom1000; }
    }
    let (mut hi, mut lo, k): (f64, f64, i32);
    hi = 0.0; lo = 0.0;
    if hx > 0x3fd62e42 {
        if hx < 0x3FF0A2B2 {
            if x == 1.0 { return std::f64::consts::E; }
            hi = x - ln2hi[xsb]; lo = ln2lo[xsb]; k = 1 - xsb as i32 - xsb as i32;
        } else {
            k = (invln2 * x + half[xsb]) as i32;
            let t = k as f64;
            hi = x - t * ln2hi[0];
            lo = t * ln2lo[0];
        }
        x = hi - lo;
    } else if hx < 0x3e300000 {
        if huge + x > 1.0 { return 1.0 + x; }
        k = 0;
    } else {
        k = 0;
    }
    let t = x * x;
    let twopk = if k >= -1021 { from_words((0x3ff00000 + (k << 20)) as u32, 0) } else { from_words((0x3ff00000 + ((k + 1000) << 20)) as u32, 0) };
    let cc = x - t * (p1 + t * (p2 + t * (p3 + t * (p4 + t * p5))));
    if k == 0 { return 1.0 - ((x * cc) / (cc - 2.0) - x); }
    let y = 1.0 - ((lo - (x * cc) / (2.0 - cc)) - hi);
    if k >= -1021 {
        if k == 1024 { return y * 2.0 * c(0x7fe0000000000000); }
        y * twopk
    } else {
        y * twopk * twom1000
    }
}

pub(crate) fn js_ln(x: f64) -> f64 {
    let ln2_hi = c(0x3fe62e42fee00000);
    let ln2_lo = c(0x3dea39ef35793c76);
    let two54 = c(0x4350000000000000);
    let (lg1, lg2, lg3, lg4, lg5, lg6, lg7) = (c(0x3FE5555555555593), c(0x3FD999999997FA04), c(0x3FD2492494229359), c(0x3FCC71C51D8E78AF), c(0x3FC7466496CB03DE), c(0x3FC39A09D078C69F), c(0x3FC2F112DF3E5244));
    let mut x = x;
    let mut hx = hw(x);
    let lx = lw(x);
    let mut k: i32 = 0;
    if hx < 0x00100000 {
        if ((hx & 0x7fffffff) as u32 | lx) == 0 { return f64::NEG_INFINITY; }
        if hx < 0 { return f64::NAN; }
        k -= 54;
        x *= two54;
        hx = hw(x);
    }
    if hx >= 0x7ff00000 { return x + x; }
    k += (hx >> 20) - 1023;
    hx &= 0x000fffff;
    let i = (hx + 0x95f64) & 0x100000;
    x = from_words((hx | (i ^ 0x3ff00000)) as u32, lw(x));
    k += i >> 20;
    let f = x - 1.0;
    if (0x000fffff & (2 + hx)) < 3 {
        if f == 0.0 {
            if k == 0 { return 0.0; }
            let dk = k as f64;
            return dk * ln2_hi + dk * ln2_lo;
        }
        let r = f * f * (0.5 - 0.33333333333333333 * f);
        if k == 0 { return f - r; }
        let dk = k as f64;
        return dk * ln2_hi - ((r - dk * ln2_lo) - f);
    }
    let s = f / (2.0 + f);
    let dk = k as f64;
    let z = s * s;
    let mut i = hx - 0x6147a;
    let w = z * z;
    let j = 0x6b851 - hx;
    let t1 = w * (lg2 + w * (lg4 + w * lg6));
    let t2 = z * (lg1 + w * (lg3 + w * (lg5 + w * lg7)));
    i |= j;
    let r = t2 + t1;
    if i > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 { f - (hfsq - s * (hfsq + r)) } else { dk * ln2_hi - ((hfsq - (s * (hfsq + r) + dk * ln2_lo)) - f) }
    } else if k == 0 {
        f - s * (f - r)
    } else {
        dk * ln2_hi - ((s * (f - r) - dk * ln2_lo) - f)
    }
}
