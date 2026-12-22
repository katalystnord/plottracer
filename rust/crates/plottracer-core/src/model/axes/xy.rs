//! Rust port of `core/axes/xy.ts`: Cartesian X/Y axes (also used for histograms). Four clicks with known values
//! define an affine map between pixels and the axes' coordinates, so rotated and skewed charts read correctly.
//! Either axis may be logarithmic, including an all-negative "negative decade" axis, and values may be dates.

use super::axes_shared::{copy_metadata, parse_single_value, to_pixel, ParsedValue};
use super::log_scale::log_endpoints_usable;
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::{CalValue, Calibration};
use crate::model::date_conversion::Clock;
use crate::model::export_precision::DataMappableAxes;
use crate::model::math_functions::{js, mat, Mat2x2, Vec2};

/// How a value maps onto its axis coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scale {
    Linear,
    Log,
    NegLog,
}

fn to_axis(scale: Scale, v: f64) -> f64 {
    match scale {
        Scale::Log => js::log10(v),
        Scale::NegLog => js::log10(-v),
        Scale::Linear => v,
    }
}

fn from_axis(scale: Scale, u: f64) -> f64 {
    match scale {
        Scale::Log => js::pow(10.0, u),
        Scale::NegLog => -js::pow(10.0, u),
        Scale::Linear => u,
    }
}

/// Axis coordinates of the four reference values (`getBounds` maps them back to values).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct XYBounds {
    pub x1: f64,
    pub x2: f64,
    pub y3: f64,
    pub y4: f64,
}

/// Everything a successful calibration derives; replaced whole each time.
#[derive(Debug, Clone)]
struct Fit {
    calibrated: bool,
    scale_x: Scale,
    scale_y: Scale,
    forward: Mat2x2,
    offset: Vec2,
    inverse: Mat2x2,
    refs: XYBounds,
    date_x: bool,
    date_y: bool,
    format_x: Option<String>,
    format_y: Option<String>,
}

fn empty_fit() -> Fit {
    Fit {
        calibrated: false,
        scale_x: Scale::Linear,
        scale_y: Scale::Linear,
        forward: [0.0; 4],
        offset: [0.0; 2],
        inverse: [0.0; 4],
        refs: XYBounds::default(),
        date_x: false,
        date_y: false,
        format_x: None,
        format_y: None,
    }
}

/// The scale for one axis, or None when its references cannot be logged.
fn scale_for(is_log: bool, a: f64, b: f64) -> Option<Scale> {
    if !is_log {
        return Some(Scale::Linear);
    }
    if !log_endpoints_usable(Some(a), Some(b)) {
        return None;
    }
    Some(if a < 0.0 { Scale::NegLog } else { Scale::Log })
}

/// Both references parsed, and both dates or both plain numbers.
fn pair_of(a: Option<&CalValue>, b: Option<&CalValue>, clock: &Clock) -> Option<(ParsedValue, ParsedValue)> {
    let pa = parse_single_value(a, clock)?;
    let pb = parse_single_value(b, clock)?;
    if pa.is_date != pb.is_date {
        return None;
    }
    Some((pa, pb))
}

/// Which way the value axis runs on screen (an XY figure is always reported upright).
#[derive(Debug, Clone, PartialEq)]
pub struct XYOrientation {
    pub axes: String,
    pub direction: String,
    pub angle: f64,
}

#[derive(Debug, Clone)]
pub struct XYAxes {
    pub calibration: Option<Calibration>,
    fit: Fit,
    log_x: bool,
    log_y: bool,
    aligned: bool,
    metadata: AxesMetadata,
}

impl Default for XYAxes {
    fn default() -> Self {
        XYAxes { calibration: None, fit: empty_fit(), log_x: false, log_y: false, aligned: false, metadata: AxesMetadata::new() }
    }
}

impl XYAxes {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_bounds(&self) -> XYBounds {
        let Fit { scale_x, scale_y, refs, .. } = &self.fit;
        XYBounds {
            x1: from_axis(*scale_x, refs.x1),
            x2: from_axis(*scale_x, refs.x2),
            y3: from_axis(*scale_y, refs.y3),
            y4: from_axis(*scale_y, refs.y4),
        }
    }

    /// Each call starts from nothing, so no earlier calibration can leak in. The declared flags are kept even on
    /// refusal so a saved project writes back what the user chose. `clock` places a bare-time reference value
    /// (`12:30`) on today's date in its zone.
    pub fn calibrate(&mut self, calib: &Calibration, is_log_x: bool, is_log_y: bool, no_rotation_correction: bool, clock: &Clock) -> bool {
        self.calibration = Some(calib.clone());
        self.fit = empty_fit();
        self.log_x = is_log_x;
        self.log_y = is_log_y;
        self.aligned = no_rotation_correction;
        match Self::solve(calib, is_log_x, is_log_y, no_rotation_correction, clock) {
            Some(fit) => {
                self.fit = fit;
                true
            }
            None => false,
        }
    }

    fn solve(calib: &Calibration, is_log_x: bool, is_log_y: bool, axis_aligned: bool, clock: &Clock) -> Option<Fit> {
        if calib.get_count() < 4 {
            return None;
        }
        let p1 = calib.get_point(0)?;
        let p2 = calib.get_point(1)?;
        let p3 = calib.get_point(2)?;
        let p4 = calib.get_point(3)?;

        let (x1, x2) = pair_of(p1.dx.as_ref(), p2.dx.as_ref(), clock)?;
        let (y1, y2) = pair_of(p3.dy.as_ref(), p4.dy.as_ref(), clock)?;
        if x1.value == x2.value || y1.value == y2.value {
            return None;
        }

        let scale_x = scale_for(is_log_x, x1.value, x2.value)?;
        let scale_y = scale_for(is_log_y, y1.value, y2.value)?;

        let u1 = to_axis(scale_x, x1.value);
        let u2 = to_axis(scale_x, x2.value);
        let v3 = to_axis(scale_y, y1.value);
        let v4 = to_axis(scale_y, y2.value);
        let du = u1 - u2;
        let dv = v3 - v4;

        // Columns: the X reference direction and the Y reference direction. The map sends the first to (dU, 0)
        // and the second to (0, dV), which makes each reference line a line of constant value on the other axis.
        let basis: Mat2x2 = [p1.px - p2.px, p3.px - p4.px, p1.py - p2.py, p3.py - p4.py];
        let mut forward = mat::mult2x2([du, 0.0, 0.0, dv], mat::inv2x2(basis));

        if axis_aligned {
            let [a, b, c, d] = forward;
            forward = if (a * d).abs() > (b * c).abs() {
                [(u2 - u1) / (p2.px - p1.px), 0.0, 0.0, (v4 - v3) / (p4.py - p3.py)]
            } else {
                [0.0, (u2 - u1) / (p2.py - p1.py), (v4 - v3) / (p4.px - p3.px), 0.0]
            };
        }

        let [a, b, c, d] = forward;
        let offset: Vec2 = [u1 - a * p1.px - b * p1.py, v3 - c * p3.px - d * p3.py];
        let det = mat::det2x2(forward);
        // Coincident references or parallel axis lines leave nothing to read by.
        if !forward.iter().chain(offset.iter()).chain([det].iter()).all(|v| v.is_finite()) || det == 0.0 {
            return None;
        }

        Some(Fit {
            calibrated: true,
            scale_x,
            scale_y,
            forward,
            offset,
            inverse: mat::inv2x2(forward),
            refs: XYBounds { x1: u1, x2: u2, y3: v3, y4: v4 },
            date_x: x1.is_date,
            date_y: y1.is_date,
            format_x: x2.format,
            format_y: y2.format,
        })
    }

    pub fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        let f = &self.fit;
        let rel: Vec2 = [to_axis(f.scale_x, x) - f.offset[0], to_axis(f.scale_y, y) - f.offset[1]];
        let [px, py] = mat::mult2x2_vec(f.inverse, rel);
        (px, py)
    }

    pub fn is_date(&self, var_index: usize) -> bool {
        if var_index == 0 { self.fit.date_x } else { self.fit.date_y }
    }

    pub fn get_initial_date_format(&self, var_index: usize) -> Option<String> {
        if var_index == 0 { self.fit.format_x.clone() } else { self.fit.format_y.clone() }
    }

    pub fn is_log_x(&self) -> bool {
        self.log_x
    }

    pub fn is_log_x_negative(&self) -> bool {
        self.fit.scale_x == Scale::NegLog
    }

    pub fn is_log_y(&self) -> bool {
        self.log_y
    }

    pub fn is_log_y_negative(&self) -> bool {
        self.fit.scale_y == Scale::NegLog
    }

    pub fn no_rotation(&self) -> bool {
        self.aligned
    }

    pub fn get_orientation(&self) -> XYOrientation {
        XYOrientation { axes: "Y".into(), direction: "increasing".into(), angle: 90.0 }
    }
}

impl PixelReadableAxes for XYAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        let f = &self.fit;
        let [u, v] = mat::mult2x2_vec(f.forward, [to_pixel(px), to_pixel(py)]);
        vec![from_axis(f.scale_x, u + f.offset[0]), from_axis(f.scale_y, v + f.offset[1])]
    }
}

impl DataMappableAxes for XYAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        XYAxes::data_to_pixel(self, x, y)
    }
}

impl Axes for XYAxes {
    fn calibration(&self) -> Option<&Calibration> {
        self.calibration.as_ref()
    }
    fn is_calibrated(&self) -> bool {
        self.fit.calibrated
    }
    fn get_metadata(&self) -> AxesMetadata {
        copy_metadata(Some(&self.metadata))
    }
    fn set_metadata(&mut self, obj: &AxesMetadata) {
        self.metadata = copy_metadata(Some(obj));
    }
    fn name(&self) -> &str {
        "XY"
    }
    fn num_calibration_points_required(&self) -> usize {
        4
    }
    fn get_dimensions(&self) -> usize {
        2
    }
    fn get_axes_labels(&self) -> Vec<String> {
        vec!["X".into(), "Y".into()]
    }
}
