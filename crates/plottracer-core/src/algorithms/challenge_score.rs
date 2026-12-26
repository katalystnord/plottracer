//! Rust port of `algorithms/challengeScore.ts`: Trace Challenge scoring.
//!
//! One currency, time: `adjusted = raw seconds + penalties`, lower is better, so rushing sloppily only trades
//! placement time for penalty time. A curve is scored point-to-curve both ways plus a coverage penalty (point count
//! is free); a scatter is matched one-to-one, and a miss or an extra costs seconds. All inputs are in data space;
//! `AxisRanges` normalizes error so units do not skew the tax.

use super::error_capture::js_hypot;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

/// Axis spans (max minus min) that normalize positional error to a fraction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisRanges {
    pub x_range: f64,
    pub y_range: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScoreFamily {
    Curve,
    Scatter,
}

/// A full axis range of positional error costs this many seconds (curves: the mean error; scatter: the sum).
pub const ERROR_SECONDS_PER_UNIT: f64 = 60.0;
/// A curve traced over none of its x-span adds this, scaled by the uncovered fraction.
pub const COVERAGE_PENALTY_S: f64 = 30.0;
/// A truth scatter point never placed.
pub const MISS_POINT_S: f64 = 15.0;
/// A placed scatter point matching no truth point.
pub const EXTRA_POINT_S: f64 = 10.0;
/// A truth curve never traced.
pub const MISS_SERIES_S: f64 = 45.0;
/// A spurious extra curve.
pub const EXTRA_SERIES_S: f64 = 30.0;
/// Scatter points farther apart than this (normalized) never match: that is a miss plus an extra.
pub const SCATTER_MATCH_THRESHOLD: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundBreakdown {
    pub matched_count: usize,
    pub misses: usize,
    pub extras: usize,
    /// Mean positional error of matched items, as a fraction of the axis range.
    pub mean_error_frac: f64,
    pub error_seconds: f64,
    pub coverage_seconds: f64,
    pub miss_seconds: f64,
    pub extra_seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundScore {
    pub raw_seconds: f64,
    pub penalty_seconds: f64,
    pub adjusted_seconds: f64,
    pub breakdown: RoundBreakdown,
}

/// Piecewise-linear y of a curve (sorted by x) at x; `None` outside its x-domain.
pub fn interp_y(sorted_by_x: &[Pt], x: f64) -> Option<f64> {
    let n = sorted_by_x.len();
    if n == 0 {
        return None;
    }
    if x < sorted_by_x[0].x || x > sorted_by_x[n - 1].x {
        return None;
    }
    for i in 1..n {
        let b = sorted_by_x[i];
        if x <= b.x {
            let a = sorted_by_x[i - 1];
            let t = if b.x == a.x { 0.0 } else { (x - a.x) / (b.x - a.x) };
            return Some(a.y + t * (b.y - a.y));
        }
    }
    Some(sorted_by_x[n - 1].y)
}

struct CurveFit {
    error_frac: f64,
    coverage_frac: f64,
}

fn mean_deviation(samples: &[Pt], line: &[Pt], y_range: f64) -> Option<f64> {
    let (mut sum, mut n) = (0.0f64, 0usize);
    for p in samples {
        if let Some(y) = interp_y(line, p.x) {
            sum += (p.y - y).abs() / y_range;
            n += 1;
        }
    }
    if n > 0 { Some(sum / n as f64) } else { None }
}

/// `Array.prototype.sort` by a numeric comparator: stable, and a NaN difference counts as equal.
fn sort_by_key(v: &mut [Pt], key: impl Fn(&Pt) -> f64) {
    v.sort_by(|a, b| {
        let d = key(a) - key(b);
        if d < 0.0 {
            std::cmp::Ordering::Less
        } else if d > 0.0 {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
}

/// One user series against one truth curve. The deviation is measured in both directions: user to truth catches a
/// click in the wrong place, truth to user catches structure skipped between clicks (two clicks at the curve's ends
/// once scored as well as a full trace). Truth samples outside the user's span are skipped, since coverage prices
/// that gap. The truth series must not be empty.
fn fit_curve_series(user: &[Pt], truth: &[Pt], r: &AxisRanges) -> CurveFit {
    let mut sorted_t = truth.to_vec();
    sort_by_key(&mut sorted_t, |p| p.x);
    let mut sorted_u = user.to_vec();
    sort_by_key(&mut sorted_u, |p| p.x);
    let t_xmin = sorted_t[0].x;
    let t_xmax = sorted_t[sorted_t.len() - 1].x;
    let mut t_span = t_xmax - t_xmin;
    if t_span == 0.0 || t_span.is_nan() {
        t_span = 1.0;
    }
    let (mut u_xmin, mut u_xmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in user {
        if p.x < u_xmin {
            u_xmin = p.x;
        }
        if p.x > u_xmax {
            u_xmax = p.x;
        }
    }
    let both: Vec<f64> = [mean_deviation(&sorted_u, &sorted_t, r.y_range), mean_deviation(&sorted_t, &sorted_u, r.y_range)]
        .into_iter()
        .flatten()
        .collect();
    let error_frac = if both.is_empty() { 1.0 } else { both.iter().fold(0.0, |s, d| s + d) / both.len() as f64 };
    let covered = if user.is_empty() { 0.0 } else { (js_min2(u_xmax, t_xmax) - js_max2(u_xmin, t_xmin)) / t_span };
    let coverage_frac = 1.0 - js_min2(1.0, js_max2(0.0, covered));
    CurveFit { error_frac, coverage_frac }
}

fn js_max2(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}
fn js_min2(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// Assign user series to truth series one-to-one by best fit (greedy global minimum), so series identity, color and
/// order do not matter.
fn score_curve_round(user_series: &[Vec<Pt>], truth_series: &[Vec<Pt>], r: &AxisRanges) -> RoundBreakdown {
    let mut pairs: Vec<(usize, usize, CurveFit, f64)> = Vec::new();
    for (u, us) in user_series.iter().enumerate() {
        for (t, ts) in truth_series.iter().enumerate() {
            let fit = fit_curve_series(us, ts, r);
            let cost = fit.error_frac + 0.5 * fit.coverage_frac;
            pairs.push((u, t, fit, cost));
        }
    }
    pairs.sort_by(|a, b| cmp_js(a.3 - b.3));
    let (mut used_u, mut used_t) = (Vec::new(), Vec::new());
    let mut matches: Vec<&CurveFit> = Vec::new();
    for p in &pairs {
        if used_u.contains(&p.0) || used_t.contains(&p.1) {
            continue;
        }
        used_u.push(p.0);
        used_t.push(p.1);
        matches.push(&p.2);
    }
    let (mut error_seconds, mut coverage_seconds, mut err_sum) = (0.0f64, 0.0f64, 0.0f64);
    for m in &matches {
        error_seconds += m.error_frac * ERROR_SECONDS_PER_UNIT;
        coverage_seconds += m.coverage_frac * COVERAGE_PENALTY_S;
        err_sum += m.error_frac;
    }
    let misses = truth_series.len() - matches.len();
    let extras = user_series.len() - matches.len();
    RoundBreakdown {
        matched_count: matches.len(),
        misses,
        extras,
        mean_error_frac: if matches.is_empty() { 1.0 } else { err_sum / matches.len() as f64 },
        error_seconds,
        coverage_seconds,
        miss_seconds: misses as f64 * MISS_SERIES_S,
        extra_seconds: extras as f64 * EXTRA_SERIES_S,
    }
}

fn cmp_js(d: f64) -> std::cmp::Ordering {
    if d < 0.0 {
        std::cmp::Ordering::Less
    } else if d > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// One-to-one nearest matching in normalized space, thresholded.
fn score_scatter_round(user: &[Pt], truth: &[Pt], r: &AxisRanges) -> RoundBreakdown {
    let nd = |a: &Pt, b: &Pt| js_hypot(&[(a.x - b.x) / r.x_range, (a.y - b.y) / r.y_range]);
    let mut pairs: Vec<(usize, usize, f64)> = Vec::new();
    for (u, up) in user.iter().enumerate() {
        for (t, tp) in truth.iter().enumerate() {
            let d = nd(up, tp);
            if d <= SCATTER_MATCH_THRESHOLD {
                pairs.push((u, t, d));
            }
        }
    }
    pairs.sort_by(|a, b| cmp_js(a.2 - b.2));
    let (mut used_u, mut used_t) = (vec![false; user.len()], vec![false; truth.len()]);
    let (mut err_sum, mut matched) = (0.0f64, 0usize);
    for &(u, t, d) in &pairs {
        if used_u[u] || used_t[t] {
            continue;
        }
        used_u[u] = true;
        used_t[t] = true;
        err_sum += d;
        matched += 1;
    }
    let misses = truth.len() - matched;
    let extras = user.len() - matched;
    RoundBreakdown {
        matched_count: matched,
        misses,
        extras,
        mean_error_frac: if matched > 0 { err_sum / matched as f64 } else { 1.0 },
        error_seconds: err_sum * ERROR_SECONDS_PER_UNIT,
        coverage_seconds: 0.0,
        miss_seconds: misses as f64 * MISS_POINT_S,
        extra_seconds: extras as f64 * EXTRA_POINT_S,
    }
}

/// Score one round: per-series point arrays in data space, and the elapsed placement time. A scatter round flattens
/// the series; a curve round needs every truth series non-empty.
pub fn score_round(
    family: ScoreFamily,
    user_series: &[Vec<Pt>],
    truth_series: &[Vec<Pt>],
    ranges: &AxisRanges,
    raw_seconds: f64,
) -> RoundScore {
    let breakdown = match family {
        ScoreFamily::Scatter => score_scatter_round(&user_series.concat(), &truth_series.concat(), ranges),
        ScoreFamily::Curve => score_curve_round(user_series, truth_series, ranges),
    };
    let penalty_seconds =
        breakdown.error_seconds + breakdown.coverage_seconds + breakdown.miss_seconds + breakdown.extra_seconds;
    RoundScore { raw_seconds, penalty_seconds, adjusted_seconds: raw_seconds + penalty_seconds, breakdown }
}

/// Score an ordered categorical round (bar: `[value]`; box: five letter values), items paired left to right because
/// order is the category identity. A category with no user item is a miss, a surplus user item an extra.
pub fn score_ordered_round(user_items: &[Vec<f64>], truth_items: &[Vec<f64>], value_range: f64, raw_seconds: f64) -> RoundScore {
    let n = user_items.len().min(truth_items.len());
    let mut err_sum = 0.0f64;
    for i in 0..n {
        let (u, t) = (&user_items[i], &truth_items[i]);
        let m = u.len().min(t.len());
        let mut e = 0.0f64;
        for k in 0..m {
            e += (u[k] - t[k]).abs() / value_range;
        }
        err_sum += if m > 0 { e / m as f64 } else { 1.0 };
    }
    let misses = truth_items.len().saturating_sub(user_items.len());
    let extras = user_items.len().saturating_sub(truth_items.len());
    let breakdown = RoundBreakdown {
        matched_count: n,
        misses,
        extras,
        mean_error_frac: if n > 0 { err_sum / n as f64 } else { 1.0 },
        error_seconds: err_sum * ERROR_SECONDS_PER_UNIT,
        coverage_seconds: 0.0,
        miss_seconds: misses as f64 * MISS_POINT_S,
        extra_seconds: extras as f64 * EXTRA_POINT_S,
    };
    let penalty_seconds = breakdown.error_seconds + breakdown.miss_seconds + breakdown.extra_seconds;
    RoundScore { raw_seconds, penalty_seconds, adjusted_seconds: raw_seconds + penalty_seconds, breakdown }
}
