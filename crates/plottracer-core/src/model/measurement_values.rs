//! Rust port of `core/measurementValues.ts`: what a measurement IS, numerically.
//!
//! A measurement's record is its PIXELS plus the tool that made it; the value is derived here on demand, never
//! stored (tenet 9). Measurements were once stored as formatted strings (`"45.0°"`), which baked a glyph into the
//! value and kept only four significant digits. Deriving also makes Set-scale retroactive for free: a later scale or
//! recalibration re-derives, the same way recalibrating an axis re-derives every data point.
//!
//! Field names follow WebPlotDigitizer's file contract where one exists (`Distance`, `Angle`, `Area`); `Slope` is
//! ours. Values are numbers, never strings, and the unit is reported beside them; formatting stays in the UI.

use super::math_functions::js;

/// The Measure tools. Slope is ours; the rest mirror WebPlotDigitizer's measurement types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureTool {
    Distance,
    Angle,
    Area,
    Slope,
}

/// Every instrument a RECORDED measurement can have been taken with: the four geometric tools plus the color
/// reading, which is an instrument in the same panel rather than a geometry. The file token for it is `colour`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordedMeasureTool {
    Distance,
    Angle,
    Area,
    Slope,
    Color,
}

/// The tokens a project file may name, in the TypeScript's order. A runtime list because the load door has to ask
/// whether a string from a file names an instrument at all.
pub const RECORDED_MEASURE_TOOLS: [&str; 5] = ["distance", "angle", "area", "slope", "colour"];

impl MeasureTool {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "distance" => MeasureTool::Distance,
            "angle" => MeasureTool::Angle,
            "area" => MeasureTool::Area,
            "slope" => MeasureTool::Slope,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            MeasureTool::Distance => "distance",
            MeasureTool::Angle => "angle",
            MeasureTool::Area => "area",
            MeasureTool::Slope => "slope",
        }
    }
}

impl RecordedMeasureTool {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "colour" => RecordedMeasureTool::Color,
            other => match MeasureTool::parse(other)? {
                MeasureTool::Distance => RecordedMeasureTool::Distance,
                MeasureTool::Angle => RecordedMeasureTool::Angle,
                MeasureTool::Area => RecordedMeasureTool::Area,
                MeasureTool::Slope => RecordedMeasureTool::Slope,
            },
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RecordedMeasureTool::Distance => "distance",
            RecordedMeasureTool::Angle => "angle",
            RecordedMeasureTool::Area => "area",
            RecordedMeasureTool::Slope => "slope",
            RecordedMeasureTool::Color => "colour",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

/// A pixel-to-real-world scale (Set-scale), independent of the chart axes.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureScale {
    pub unit_per_px: f64,
    pub unit: String,
}

/// The one thing Slope needs from the chart's axes. The calibrated axes types will implement this; any closure
/// `Fn(f64, f64) -> Vec<f64>` already does. A result shorter than two components means the point has no data
/// position, and the slope is then refused.
pub trait PixelToData {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64>;
}

impl<F: Fn(f64, f64) -> Vec<f64>> PixelToData for F {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        self(px, py)
    }
}

/// What a value needs beyond its own pixels. Both optional: an angle needs neither, and a distance with no scale is
/// still a real measurement, in pixels.
#[derive(Default, Clone, Copy)]
pub struct MeasureContext<'a> {
    pub scale: Option<&'a MeasureScale>,
    /// Only Slope uses it: the one measurement in the CHART's units.
    pub axes: Option<&'a dyn PixelToData>,
}

/// A derived measurement: raw numbers plus the unit they are in, never concatenated.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasurementValue {
    pub fields: Vec<String>,
    pub values: Vec<f64>,
    /// `°`, `px`, `px²`, a Set-scale unit (squared for an area), or empty for a dimensionless slope.
    pub unit: String,
}

fn value(field: &str, v: f64, unit: String) -> MeasurementValue {
    MeasurementValue { fields: vec![field.into()], values: vec![v], unit }
}

/// Shoelace area of a closed polygon, in px².
fn polygon_area(points: &[Point2D]) -> f64 {
    let mut cross = 0.0;
    for i in 0..points.len() {
        let p = points[i];
        let q = points[(i + 1) % points.len()];
        cross += p.x * q.y - q.x * p.y;
    }
    cross.abs() / 2.0
}

/// The first two data components of both points, or `None` when the axes cannot place either.
fn data_pair(points: &[Point2D], axes: &dyn PixelToData) -> Option<(f64, f64, f64, f64)> {
    let d1 = axes.pixel_to_data(points[0].x, points[0].y);
    let d2 = axes.pixel_to_data(points[1].x, points[1].y);
    Some((*d1.first()?, *d1.get(1)?, *d2.first()?, *d2.get(1)?))
}

/// The measurement `tool` makes from `points`, or `None` if the geometry is incomplete. Every call derives from
/// scratch, so screen, table and export cannot drift apart.
pub fn measurement_value(tool: MeasureTool, points: &[Point2D], ctx: MeasureContext) -> Option<MeasurementValue> {
    match tool {
        MeasureTool::Distance => {
            if points.len() < 2 {
                return None;
            }
            let (a, b) = (points[0], points[1]);
            let px = js::hypot(b.x - a.x, b.y - a.y);
            // No scale is not a failure: a length in pixels is an honest measurement.
            Some(match ctx.scale {
                Some(s) => value("Distance", px * s.unit_per_px, s.unit.clone()),
                None => value("Distance", px, "px".into()),
            })
        }
        MeasureTool::Area => {
            if points.len() < 3 {
                return None;
            }
            let px = polygon_area(points);
            Some(match ctx.scale {
                Some(s) => value("Area", px * s.unit_per_px * s.unit_per_px, format!("{}²", s.unit)),
                None => value("Area", px, "px²".into()),
            })
        }
        MeasureTool::Angle => {
            if points.len() < 3 {
                return None;
            }
            // [arm, vertex, arm], the order the canvas draws them in.
            let (a, v, b) = (points[0], points[1], points[2]);
            let (ux, uy) = (a.x - v.x, a.y - v.y);
            let (wx, wy) = (b.x - v.x, b.y - v.y);
            // atan2 of the cross/dot pair, not acos of the normalized dot: accurate near 0 and 180 degrees.
            let deg = js::atan2(ux * wy - uy * wx, ux * wx + uy * wy).abs() * 180.0 / std::f64::consts::PI;
            Some(value("Angle", deg, "°".into()))
        }
        MeasureTool::Slope => {
            if points.len() < 2 {
                return None;
            }
            let (x1, y1, x2, y2) = data_pair(points, ctx.axes?)?;
            // A vertical secant is Infinity, REPORTED rather than swallowed: it is the true answer.
            Some(value("Slope", (y2 - y1) / (x2 - x1), String::new()))
        }
    }
}

/// Slope's Δx and Δy in chart units, the detail the card shows beside the slope.
pub fn slope_deltas(points: &[Point2D], axes: Option<&dyn PixelToData>) -> Option<(f64, f64)> {
    if points.len() < 2 {
        return None;
    }
    let (x1, y1, x2, y2) = data_pair(points, axes?)?;
    Some((x2 - x1, y2 - y1))
}

/// The pixel-space magnitude, the secondary "12.5 px" note when a scale is in play; `None` for a slope.
pub fn measurement_pixel_value(tool: MeasureTool, points: &[Point2D]) -> Option<f64> {
    let raw = measurement_value(tool, points, MeasureContext::default())?;
    if tool == MeasureTool::Slope { None } else { Some(raw.values[0]) }
}
