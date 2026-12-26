//! Rust port of `core/axes/logScale.ts`: whether a log axis's two calibration endpoints can be logged.
//!
//! The model's own refusal, for the entrances that never inspect `calibrate()`'s result (loading a project, the
//! importers). The rule differs per axis, which is why it lives in one place: an XY axis may run through the
//! negative decades, a radius or a bar/spider value has no negative branch.

/// XY's rule: both endpoints finite, neither zero, and the two share a sign. An all-negative pair is a
/// negative-decade axis, which the caller reflects before taking the logarithm.
pub fn log_endpoints_usable(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) if a.is_finite() && b.is_finite() => a != 0.0 && b != 0.0 && (a > 0.0) == (b > 0.0),
        _ => false,
    }
}

/// A scale with no negative branch (polar radius, bar value, spider spoke): both endpoints finite and strictly
/// positive.
pub fn log_positive_endpoints_usable(a: Option<f64>, b: Option<f64>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0)
}
