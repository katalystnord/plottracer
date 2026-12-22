//! Rust port of `engine/geometryPanel.ts`: the Geometry card's run policy on top of `algorithms::geometry`.
//! Refuse a series whose TYPE has slots (a Box Plot's values are independent measurements, not a traced curve),
//! then compute; the model itself refuses fewer than 2 points. XY axes only, enforced by the UI as for Curve Fit.
//!
//! Geometry is a saved, series-bound output: the REQUEST (open curve or closed polygon) persists in the series
//! metadata under `geometry`. The result is not stored; it is derived live from the current points, so it
//! recomputes on every edit and cannot go stale.

use crate::curve_fit_panel::fit_points_of;
use plottracer_core::algorithms::curve_fit::js_to_precision;
use plottracer_core::algorithms::error_extent::own_slot_names;
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::geometry::{compute_geometry, GeometryResult};
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::plot_data_axes::AnyAxes;
use serde_json::{Map, Value};

/// The persisted geometry request: its presence means geometry is on for the series; `closed` chooses an open
/// curve or a closed polygon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeometryState {
    pub closed: bool,
}

const GEOMETRY_METADATA_KEY: &str = "geometry";

/// The stored request, or `None` when there is none. Any stored value other than null counts as a request, as
/// the TypeScript's `?? null` reads it; `closed` is the JavaScript truthiness of its `closed` field, which is how
/// every caller uses it (`?.closed ?? false` feeding a boolean).
pub fn get_geometry_state(dataset: &Dataset) -> Option<GeometryState> {
    let meta = dataset.get_metadata();
    let stored = meta.get(GEOMETRY_METADATA_KEY)?;
    if stored.is_null() {
        return None;
    }
    let closed = match stored.get("closed") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    };
    Some(GeometryState { closed })
}

/// Store (or with `None`, remove) the request, leaving the series' other outputs alone. Cleared means removed,
/// not left behind as an empty record.
pub fn set_geometry_state(dataset: &mut Dataset, state: Option<GeometryState>) {
    let mut meta = dataset.get_metadata();
    match state {
        Some(s) => {
            let mut obj = Map::new();
            obj.insert("closed".into(), Value::Bool(s.closed));
            meta.insert(GEOMETRY_METADATA_KEY.into(), Value::Object(obj));
        }
        None => {
            meta.shift_remove(GEOMETRY_METADATA_KEY);
        }
    }
    dataset.set_metadata(meta);
}

/// The card's summary, line by line, so an agent is told what the person reads.
pub fn geometry_summary(result: &GeometryResult) -> String {
    [
        format!("Arc length = {}", js_to_precision(result.arc_length, 6)),
        format!("{} = {}", result.area_label, js_to_precision(result.area, 6)),
        format!(
            "Max curvature = {} at point {}",
            js_to_precision(result.max_curvature.0, 6),
            js::num_to_string(result.max_curvature.1 as f64 + 1.0)
        ),
    ]
    .join("\n")
}

/// The refusal for a series whose type has slots.
pub const GEOMETRY_SLOTS_REFUSAL: &str = "Geometry statistics don't apply to datasets with slots (Box Plot / Error Bar Groups) - those are tuples of independent measurements, not a single traced curve.";
/// The refusal for fewer than 2 points, naming the requirement rather than the failure.
pub const GEOMETRY_TOO_FEW_REFUSAL: &str = "Need at least 2 points to compute geometry statistics.";

/// Compute the series' geometry. `Err` carries the sentence the card shows.
///
/// The slot test asks about the type's OWN slots: an XY scatter that acquired error extents is still a traced
/// curve. The point-count test is the model's (one refusal, not a second copy of the same predicate here).
pub fn run_geometry(dataset: &Dataset, axes: &AnyAxes, closed: bool) -> Result<GeometryResult, String> {
    if !own_slot_names(dataset.get_slot_names()).is_empty() {
        return Err(GEOMETRY_SLOTS_REFUSAL.into());
    }
    compute_geometry(&fit_points_of(dataset, axes), closed).ok_or_else(|| GEOMETRY_TOO_FEW_REFUSAL.into())
}
