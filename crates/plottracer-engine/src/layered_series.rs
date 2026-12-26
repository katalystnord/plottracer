//! Rust port of `engine/layeredSeries.ts`: we do not support layered graphs yet, and we say so. That is all.
//!
//! What survives is the answer to one question: does this figure hold series of more than one shape? The app says
//! so and does nothing else.

use plottracer_core::algorithms::error_extent::own_slot_names;
use plottracer_core::model::math_functions::js;
use std::collections::HashSet;

/// One series, as this module needs to see it.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesShape {
    pub name: String,
    /// The series' own slot names, in capture order.
    pub slots: Vec<String>,
}

/// The error tail is not part of the shape (`own_slot_names` is the app's answer to that everywhere): without
/// this, capturing one error cap on one bar series declared an ordinary chart layered. Case- and
/// space-insensitive: a file writing `min` where we write `Min` is the same shape.
fn shape_key(slots: &[String]) -> Vec<String> {
    own_slot_names(slots).iter().map(|s| js::trim(s).to_lowercase()).collect()
}

/// Does this figure hold series of more than one shape?
pub fn is_layered(series: &[SeriesShape]) -> bool {
    series.iter().map(|s| shape_key(&s.slots)).collect::<HashSet<_>>().len() > 1
}

/// What the user is told: a statement, not an offer.
pub const LAYERED_NOT_SUPPORTED: &str = "This project holds series of different kinds on one graph. PlotTracer does not support layered graphs yet, so the series are shown and read separately, each under its own columns.";

/// The notice, or None when there is nothing to tell.
pub fn layered_notice(series: &[SeriesShape]) -> Option<&'static str> {
    if is_layered(series) { Some(LAYERED_NOT_SUPPORTED) } else { None }
}
