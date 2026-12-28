//! Rust port of `core/axes/xy.ts`: Cartesian X/Y axes (also used for histograms). Four clicks with known values
//! define an affine map between pixels and the axes' coordinates, so rotated and skewed charts read correctly.
//! Either axis may be logarithmic, including an all-negative "negative decade" axis, and values may be dates.

use super::axis_break::{AxisBreak, BREAK_VALUES};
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
    breaks: [Option<AxisBreak>; 2],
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
        breaks: [None; 2],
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
    broken: [bool; 2],
    break_fault: Option<&'static str>,
    metadata: AxesMetadata,
}

impl Default for XYAxes {
    fn default() -> Self {
        XYAxes { calibration: None, fit: empty_fit(), log_x: false, log_y: false, aligned: false, broken: [false; 2], break_fault: None, metadata: AxesMetadata::new() }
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
                self.break_fault = self.solve_breaks(calib, clock).err();
                if self.break_fault.is_some() {
                    self.fit = empty_fit();
                }
                self.break_fault.is_none()
            }
            None => false,
        }
    }

    /// Which axes leave out a stretch, X and Y: said before `calibrate`, which then reads three points more for each, after
    /// the usual four: the break, and two numbers past it.
    pub fn set_broken(&mut self, x: bool, y: bool) {
        self.broken = [x, y];
    }

    pub fn is_broken(&self) -> [bool; 2] {
        self.broken
    }

    /// Where the break of the Y axis stands, in pixels.
    pub fn y_break_pixel(&self) -> Option<(f64, f64)> {
        self.fit.breaks[1]?;
        self.calibration.as_ref()?.get_point(if self.broken[0] { 7 } else { 4 }).map(|p| (p.px, p.py))
    }

    /// Why the break could not be used, where that is what refused the calibration.
    pub fn break_fault(&self) -> Option<&'static str> {
        self.break_fault
    }

    fn solve_breaks(&mut self, calib: &Calibration, clock: &Clock) -> Result<(), &'static str> {
        let mut next = 4;
        for axis in 0..2 {
            if !self.broken[axis] {
                continue;
            }
            let p: Vec<_> = (next..next + 3).filter_map(|i| calib.get_point(i)).collect();
            next += 3;
            let [at, a, b] = &p[..] else { return Err(BREAK_VALUES) };
            let f = &self.fit;
            let (scale, date, before) = if axis == 0 { (f.scale_x, f.date_x, (f.refs.x1, f.refs.x2)) } else { (f.scale_y, f.date_y, (f.refs.y3, f.refs.y4)) };
            let stands = |px: f64, py: f64| mat::mat2_times_vec(f.forward, [px, py])[axis] + f.offset[axis];
            let said = |v: Option<&CalValue>| parse_single_value(v, clock).filter(|v| v.is_date == date).map_or(f64::NAN, |v| to_axis(scale, v.value));
            let value = |q: &crate::model::calibration::CalibrationPoint| said(if axis == 0 { q.dx.as_ref() } else { q.dy.as_ref() });
            self.fit.breaks[axis] = Some(AxisBreak::new(before, stands(at.px, at.py), [(stands(a.px, a.py), value(a)), (stands(b.px, b.py), value(b))])?);
        }
        Ok(())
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
        let mut forward = mat::mat2_product([du, 0.0, 0.0, dv], mat::mat2_inverse(basis));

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
        let det = mat::mat2_det(forward);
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
            inverse: mat::mat2_inverse(forward),
            refs: XYBounds { x1: u1, x2: u2, y3: v3, y4: v4 },
            date_x: x1.is_date,
            date_y: y1.is_date,
            format_x: x2.format,
            format_y: y2.format,
            breaks: [None; 2],
        })
    }

    pub fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        let f = &self.fit;
        let [u, v] = [(f.scale_x, x), (f.scale_y, y)].map(|(s, v)| to_axis(s, v));
        // a value in the stretch left out has no place
        let on = |axis: usize, w: f64| f.breaks[axis].as_ref().map_or(w, |b| b.place(w).unwrap_or(f64::NAN));
        let rel: Vec2 = [on(0, u) - f.offset[0], on(1, v) - f.offset[1]];
        if rel[0].is_nan() || rel[1].is_nan() {
            return (f64::NAN, f64::NAN);
        }
        let [px, py] = mat::mat2_times_vec(f.inverse, rel);
        (px, py)
    }

    pub fn is_date(&self, var_index: usize) -> bool {
        if var_index == 0 { self.fit.date_x } else { self.fit.date_y }
    }

    pub fn typed_date_format(&self, var_index: usize) -> Option<String> {
        if var_index == 0 { self.fit.format_x.clone() } else { self.fit.format_y.clone() }
    }

    pub fn is_log_x(&self) -> bool {
        self.log_x
    }

    pub fn x_log_is_negative(&self) -> bool {
        self.fit.scale_x == Scale::NegLog
    }

    pub fn is_log_y(&self) -> bool {
        self.log_y
    }

    pub fn y_log_is_negative(&self) -> bool {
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
        let [u, v] = mat::mat2_times_vec(f.forward, [to_pixel(px), to_pixel(py)]);
        let on = |axis: usize, u: f64| f.breaks[axis].as_ref().map_or(u, |b| b.read(u));
        vec![from_axis(f.scale_x, on(0, u + f.offset[0])), from_axis(f.scale_y, on(1, v + f.offset[1]))]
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
    fn clicks_needed(&self) -> usize {
        4
    }
    fn value_count(&self) -> usize {
        2
    }
    fn value_names(&self) -> Vec<String> {
        vec!["X".into(), "Y".into()]
    }
}
