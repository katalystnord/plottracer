//! Rust port of `engine/measureCapture.ts`: what a click in the Measure tool DOES, keep collecting or close a
//! measurement. A measurement's record is its PIXELS plus the tool; values are derived on demand (which is what
//! makes Set-scale retroactive), so this returns points and, for a slope, a raw number, never a display string.

use plottracer_core::model::math_functions::js;
use plottracer_core::model::measurement_values::{Point2D, RecordedMeasureTool};

/// What the click means.
#[derive(Debug, Clone, PartialEq)]
pub enum MeasureClickResult {
    /// Not enough points yet: hold these and wait.
    Collect { points: Vec<Point2D> },
    /// Both set-scale points are down; the value-and-unit form takes over.
    ScaleDraft { points: Vec<Point2D>, distance_px: f64 },
    Refuse { message: String },
    /// Close the measurement. `slope` is the raw quotient, for the slope tool only.
    Record { tool: RecordedMeasureTool, points: Vec<Point2D>, label_at: Point2D, slope: Option<f64> },
}

/// The Measure card's refusal for an area with too few corners.
pub const AREA_NEEDS_THREE: &str = "Place at least 3 points to close an area.";

/// The refusal for a slope on a figure with no calibrated XY chart.
pub const SLOPE_NEEDS_XY: &str = "Calibrate an XY chart first to measure a slope.";

fn mid(a: Point2D, b: Point2D) -> Point2D {
    Point2D { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }
}

/// Snap a measurement vertex onto a nearby active-series data point. The threshold is about 12 SCREEN px (divided
/// by the zoom), so the snap feels the same at every magnification; ties keep the first point, and a click with
/// nothing near it is returned untouched.
pub fn snap_to_nearest_point(px: f64, py: f64, points: &[(f64, f64)], canvas_scale: f64) -> Point2D {
    let snap_thresh = 12.0 / plottracer_core::algorithms::find_lines::geom::js::max(canvas_scale, 1e-4);
    let mut best = snap_thresh;
    let mut out = Point2D { x: px, y: py };
    for &(qx, qy) in points {
        let d = js::hypot(qx - px, qy - py);
        if d < best {
            best = d;
            out = Point2D { x: qx, y: qy };
        }
    }
    out
}

/// A data position component as the TypeScript's arithmetic reads it: a null component counts as 0, a missing
/// one as NaN (`undefined`).
fn component(d: &[Option<f64>], i: usize) -> f64 {
    match d.get(i) {
        Some(Some(v)) => *v,
        Some(None) => 0.0,
        None => f64::NAN,
    }
}

/// Resolve one Measure click.
///
/// `tool` None behaves as Area (accumulate until the user closes it). `to_data` (pixel to data, for the slope
/// only) is the calibrated axes' inverse; `slope_ready` says a calibrated XY chart exists.
pub fn resolve_measure_click(
    point: Point2D,
    pending: &[Point2D],
    setting_scale: bool,
    tool: Option<RecordedMeasureTool>,
    slope_ready: bool,
    to_data: Option<&dyn Fn(f64, f64) -> Vec<Option<f64>>>,
) -> MeasureClickResult {
    let mut points = pending.to_vec();
    points.push(point);

    // Set-scale outranks the tool: two clicks a known real distance apart
    if setting_scale {
        if points.len() < 2 {
            return MeasureClickResult::Collect { points };
        }
        let (a, b) = (points[0], points[1]);
        let distance_px = js::hypot(b.x - a.x, b.y - a.y);
        return MeasureClickResult::ScaleDraft { points, distance_px };
    }

    match tool {
        // one click is the whole measurement: a color has no geometry to collect
        Some(RecordedMeasureTool::Color) => {
            MeasureClickResult::Record { tool: RecordedMeasureTool::Color, points: vec![point], label_at: point, slope: None }
        }
        Some(RecordedMeasureTool::Slope) => {
            let Some(to_data) = to_data.filter(|_| slope_ready) else {
                return MeasureClickResult::Refuse { message: SLOPE_NEEDS_XY.into() };
            };
            if points.len() < 2 {
                return MeasureClickResult::Collect { points };
            }
            let (a, b) = (points[0], points[1]);
            let (d1, d2) = (to_data(a.x, a.y), to_data(b.x, b.y));
            let slope = (component(&d2, 1) - component(&d1, 1)) / (component(&d2, 0) - component(&d1, 0));
            MeasureClickResult::Record { tool: RecordedMeasureTool::Slope, label_at: mid(a, b), points, slope: Some(slope) }
        }
        Some(RecordedMeasureTool::Distance) => {
            if points.len() < 2 {
                return MeasureClickResult::Collect { points };
            }
            let label_at = mid(points[0], points[1]);
            MeasureClickResult::Record { tool: RecordedMeasureTool::Distance, points, label_at, slope: None }
        }
        Some(RecordedMeasureTool::Angle) => {
            if points.len() < 3 {
                return MeasureClickResult::Collect { points };
            }
            // clicks arrive VERTEX FIRST; the record stores [arm, vertex, arm], the order the canvas and the
            // value read. Getting it wrong measures at an arm and still looks plausible.
            let (v, a, b) = (points[0], points[1], points[2]);
            MeasureClickResult::Record { tool: RecordedMeasureTool::Angle, points: vec![a, v, b], label_at: v, slope: None }
        }
        // Area, and a tool not yet chosen: accumulate; the card's Finish closes it
        Some(RecordedMeasureTool::Area) | None => MeasureClickResult::Collect { points },
    }
}

/// A px-to-real-world-unit reference, as the UI holds it and the project file writes it.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureScaleValue {
    pub unit_per_px: f64,
    pub unit: String,
}

/// A finished Set-scale draft as a reference, or why it cannot be one.
///
/// The PIXEL SPAN is checked, not only the typed number: a double-click lands both points in one place, and
/// `known / 0` is Infinity, which a project file writes as null and reopens as a confident 0 for every distance.
/// Each refusal names its own cause. The unit is a label, so an empty one falls back to "unit".
pub fn scale_from_draft(distance_px: Option<f64>, value_input: &str, unit_input: &str) -> Result<MeasureScaleValue, String> {
    let Some(d) = distance_px.filter(|d| d.is_finite() && *d > 0.0) else {
        return Err("Those two clicks are in the same place - put them at each end of a known distance.".into());
    };
    let known = js::parse_float(value_input);
    if !known.is_finite() || known <= 0.0 {
        return Err("Enter a positive known distance to set the scale.".into());
    }
    let u = js::trim(unit_input);
    Ok(MeasureScaleValue { unit_per_px: known / d, unit: if u.is_empty() { "unit" } else { u }.to_string() })
}
