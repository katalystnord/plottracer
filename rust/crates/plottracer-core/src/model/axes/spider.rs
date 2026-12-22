//! Rust port of `core/axes/spider.ts`: spider / radar / Kiviat charts. Original work, not a port.
//!
//! Not polar axes: a spider chart has no continuous angle. Each spoke is a SEPARATE 1-D axis with its own scale,
//! and the angle between spokes is a rendering convention, never a measured number, so no angle is recorded
//! (tenet 9); ray directions exist only as calibration geometry used to project a click.
//!
//! The model: one origin click shared by every spoke; per spoke, ONE click on a known point (its direction and
//! distance in one measurement) plus that point's value and the axis's printed name; a click is recorded by
//! projecting it onto a ray, and the perpendicular distance from that ray is reported so a click on the wrong
//! spoke can be warned about rather than silently snapped. The center value is stored PER SPOKE even though the
//! UI asks once, so a later per-axis override stays a UI change instead of a file migration.

use super::axes_shared::copy_metadata;
use super::log_scale::log_positive_endpoints_usable;
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::{CalValue, Calibration};
use crate::model::date_conversion::EPOCH_UTC;
use crate::model::export_precision::DataMappableAxes;
use crate::model::input_parser::{InputParser, Parsed};
use crate::model::math_functions::js;

/// One calibrated spoke: a 1-D scale running from the shared origin outwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Spoke {
    /// The axis's printed name, transcribed from the figure.
    pub name: String,
    /// Unit vector from the origin towards the known point, in pixel space.
    pub ux: f64,
    pub uy: f64,
    /// Pixel distance from the origin to the known point. Always > 0.
    pub length_px: f64,
    /// The value the figure prints at the known point.
    pub known_value: f64,
    /// The value at the shared origin, per spoke.
    pub centre_value: f64,
}

/// Where a pixel falls relative to one spoke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpokeProjection {
    /// Index of the spoke this was measured against.
    pub index: usize,
    /// The value read off that spoke's scale.
    pub value: f64,
    /// Distance along the ray from the origin, in pixels; negative is behind the origin.
    pub along_px: f64,
    /// PERPENDICULAR distance from the ray, in pixels: what the capture workflow warns on.
    pub off_ray_px: f64,
}

#[derive(Debug, Clone, Default)]
pub struct SpiderAxes {
    pub calibration: Option<Calibration>,
    is_calibrated: bool,
    metadata: AxesMetadata,
    is_log_scale: bool,
    x0: f64,
    y0: f64,
    spokes: Vec<Spoke>,
}

/// A plain number (not a date, not a list) as the input parser reads it. Dates are refused here, so the clock
/// cannot matter.
fn plain_value(ip: &mut InputParser, v: Option<&CalValue>) -> Option<f64> {
    match ip.parse(v, &EPOCH_UTC) {
        Some(Parsed::Number(n)) if ip.is_valid && !ip.is_date => Some(n),
        _ => None,
    }
}

impl SpiderAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Calibrate from a variable-length point list: point 0 is the shared origin, points 1..N one known point per
    /// spoke, carrying `dx` = the value printed there, `dy` = the value at the center for that spoke, `dz` = the
    /// axis's name. Refuses (rather than reporting success on input it cannot use): fewer than 2 points, a spoke
    /// point on the origin, a value that is not a plain number or is a date, center equal to the known value, and
    /// on a log axis a value that is not strictly positive.
    pub fn calibrate(&mut self, calibration: &Calibration, is_log: bool) -> bool {
        self.calibration = Some(calibration.clone());
        self.is_calibrated = false;
        self.spokes.clear();
        self.is_log_scale = is_log;

        let count = calibration.get_count();
        if count < 2 {
            return false;
        }
        let origin = calibration.get_point(0).unwrap();
        self.x0 = origin.px;
        self.y0 = origin.py;

        let mut ip = InputParser::new();
        let mut spokes = Vec::new();
        for i in 1..count {
            let cp = calibration.get_point(i as i64).unwrap();
            let dx = cp.px - self.x0;
            let dy = cp.py - self.y0;
            let length_px = (dx * dx + dy * dy).sqrt();
            if !(length_px > 0.0) {
                return false;
            }
            let Some(known_value) = plain_value(&mut ip, cp.dx.as_ref()) else { return false };
            let Some(centre_value) = plain_value(&mut ip, cp.dy.as_ref()) else { return false };
            if known_value == centre_value {
                return false;
            }
            if is_log && !log_positive_endpoints_usable(Some(known_value), Some(centre_value)) {
                return false;
            }
            spokes.push(Spoke {
                // A name is transcription, not measurement: an unnamed spoke stays unnamed (the UI shows "Axis N").
                name: match &cp.dz {
                    None => String::new(),
                    Some(CalValue::Str(s)) => s.clone(),
                    Some(CalValue::Num(n)) => js::number_to_string(*n),
                },
                ux: dx / length_px,
                uy: dy / length_px,
                length_px,
                known_value,
                centre_value,
            });
        }
        self.spokes = spokes;
        self.is_calibrated = true;
        true
    }

    /// Read a pixel against ONE named spoke: the capture path. The axis identity is never guessed from geometry;
    /// `off_ray_px` says how far the click was from the ray it was recorded against.
    pub fn project_on_spoke(&self, index: usize, px: f64, py: f64) -> Option<SpokeProjection> {
        let spoke = self.spokes.get(index)?;
        if !self.is_calibrated {
            return None;
        }
        let dx = px - self.x0;
        let dy = py - self.y0;
        let along_px = dx * spoke.ux + dy * spoke.uy;
        // Perpendicular component: the rejection of (dx, dy) from the unit ray.
        let perp_x = dx - along_px * spoke.ux;
        let perp_y = dy - along_px * spoke.uy;
        Some(SpokeProjection {
            index,
            value: self.value_at_distance(spoke, along_px),
            along_px,
            off_ray_px: (perp_x * perp_x + perp_y * perp_y).sqrt(),
        })
    }

    /// The spoke this pixel lies closest to, measured to the RAY, not the infinite line: on a chart with an even
    /// number of equally spaced axes every spoke has a collinear opposite, and line distance alone ties them.
    pub fn nearest_spoke(&self, px: f64, py: f64) -> Option<SpokeProjection> {
        let mut best = None;
        let mut best_distance = f64::INFINITY;
        for i in 0..self.spokes.len() {
            // The TypeScript asserts this is present; on an uncalibrated axes (no spokes) the loop does not run.
            let Some(projection) = self.project_on_spoke(i, px, py) else { continue };
            let distance = if projection.along_px >= 0.0 {
                projection.off_ray_px
            } else {
                js::hypot(projection.along_px, projection.off_ray_px)
            };
            if distance < best_distance {
                best_distance = distance;
                best = Some(projection);
            }
        }
        best
    }

    /// Pixel position of `value` along spoke `index`: the inverse of `project_on_spoke`. Real, not a stub. Where
    /// there is no pixel (an unknown spoke, a non-positive value on a log axis) this answers (NaN, NaN), never
    /// (0, 0), which is both a real coordinate and the stub sentinel.
    pub fn data_to_pixel(&self, index: usize, value: f64) -> (f64, f64) {
        let Some(spoke) = self.spokes.get(index).filter(|_| self.is_calibrated) else { return (f64::NAN, f64::NAN) };
        let fraction = if self.is_log_scale {
            if !(value > 0.0) {
                return (f64::NAN, f64::NAN);
            }
            (js::ln(value) - js::ln(spoke.centre_value)) / (js::ln(spoke.known_value) - js::ln(spoke.centre_value))
        } else {
            (value - spoke.centre_value) / (spoke.known_value - spoke.centre_value)
        };
        let along_px = fraction * spoke.length_px;
        (self.x0 + along_px * spoke.ux, self.y0 + along_px * spoke.uy)
    }

    /// The scale along one spoke, evaluated at a pixel distance from the origin.
    fn value_at_distance(&self, spoke: &Spoke, along_px: f64) -> f64 {
        let fraction = along_px / spoke.length_px;
        if self.is_log_scale {
            let log_centre = js::ln(spoke.centre_value);
            return js::exp(log_centre + (js::ln(spoke.known_value) - log_centre) * fraction);
        }
        spoke.centre_value + (spoke.known_value - spoke.centre_value) * fraction
    }

    pub fn get_spokes(&self) -> &[Spoke] {
        &self.spokes
    }

    pub fn get_spoke_count(&self) -> usize {
        self.spokes.len()
    }

    /// Rename one spoke. A name carries no geometry, so this changes a label and nothing else, and must not go
    /// through a re-calibration (a typo fix must never be able to drop the calibration).
    pub fn set_spoke_name(&mut self, index: usize, name: &str) -> bool {
        match self.spokes.get_mut(index) {
            Some(spoke) => {
                spoke.name = name.to_string();
                true
            }
            None => false,
        }
    }

    /// The axis's printed name, or its positional fallback when it was never named.
    pub fn get_spoke_label(&self, index: usize) -> String {
        match self.spokes.get(index) {
            None => String::new(),
            Some(s) if !s.name.is_empty() => s.name.clone(),
            Some(_) => format!("Axis {}", index + 1),
        }
    }

    pub fn get_origin(&self) -> (f64, f64) {
        (self.x0, self.y0)
    }

    pub fn is_log(&self) -> bool {
        self.is_log_scale
    }
}

impl PixelReadableAxes for SpiderAxes {
    /// One value per pixel, read off the NEAREST spoke: the live cursor readout (capture uses project_on_spoke).
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        vec![self.nearest_spoke(px, py).map_or(f64::NAN, |p| p.value)]
    }
}

impl DataMappableAxes for SpiderAxes {
    /// `x` is the spoke index, as in the TypeScript; a negative or fractional index has no spoke.
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        if x >= 0.0 && x.fract() == 0.0 {
            SpiderAxes::data_to_pixel(self, x as usize, y)
        } else {
            (f64::NAN, f64::NAN)
        }
    }
}

impl Axes for SpiderAxes {
    fn calibration(&self) -> Option<&Calibration> {
        self.calibration.as_ref()
    }
    fn is_calibrated(&self) -> bool {
        self.is_calibrated
    }
    fn get_metadata(&self) -> AxesMetadata {
        copy_metadata(Some(&self.metadata))
    }
    fn set_metadata(&mut self, obj: &AxesMetadata) {
        self.metadata = copy_metadata(Some(obj));
    }
    fn name(&self) -> &str {
        "Spider"
    }
    /// Variable by construction: as many spokes as the figure drew, and 2 (origin plus one spoke) as the floor.
    fn num_calibration_points_required(&self) -> usize {
        if self.is_calibrated { self.spokes.len() + 1 } else { 2 }
    }
    fn get_dimensions(&self) -> usize {
        2
    }
    fn get_axes_labels(&self) -> Vec<String> {
        vec!["Axis".into(), "Value".into()]
    }
}
