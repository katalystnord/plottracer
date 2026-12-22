//! Rust port of `core/axes/polar.ts`: polar (r, theta) axes. Three clicks: the origin, then two points of known
//! radius, the first with a known angle. A circular figure is read by pixel distance and screen angle; a
//! distorted one (tilted, squashed, photographed) through the affine map the two clicks fix exactly, which needs
//! the second point's angle too.

use super::axes_shared::{copy_metadata, parse_plain_number, to_pixel};
use super::log_scale::log_positive_endpoints_usable;
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::{CalValue, Calibration};
use crate::model::export_precision::DataMappableAxes;
use crate::model::math_functions::{js, mat, sine_between, taninverse, Mat2x2, Vec2, MIN_READABLE_SINE};
use std::f64::consts::PI;

const TWO_PI: f64 = 2.0 * PI;
const SELF_CHECK_TOLERANCE: f64 = 1e-6;

/// Settings that shape every reading, captured at calibration time.
#[derive(Debug, Clone, Copy)]
struct Frame {
    x0: f64,
    y0: f64,
    degrees: bool,
    log_r: bool,
}

#[derive(Debug, Clone, Copy)]
enum Reading {
    /// Radius by pixel distance, angle by screen direction.
    Circular {
        d1: f64,
        rho1: f64,
        /// Radial coordinate per pixel of distance.
        slope: f64,
        /// Screen angle that reads as zero.
        alpha: f64,
        clockwise: bool,
    },
    /// An affine picture of a true polar plot, undone by `unmap`.
    Distorted {
        unmap: Mat2x2,
        rho0: f64,
        /// +1 when the radial value grows outward.
        sigma: f64,
        /// -1 for a clockwise figure.
        s: f64,
    },
}

#[derive(Debug, Clone, Copy)]
struct Fit {
    calibrated: bool,
    frame: Frame,
    reading: Reading,
}

fn empty_fit() -> Fit {
    Fit {
        calibrated: false,
        frame: Frame { x0: 0.0, y0: 0.0, degrees: false, log_r: false },
        reading: Reading::Circular { d1: 0.0, rho1: 0.0, slope: f64::NAN, alpha: 0.0, clockwise: false },
    }
}

/// Screen angle of a pixel about the origin, anticlockwise (image y is down).
fn screen_angle(frame: &Frame, px: f64, py: f64) -> f64 {
    taninverse(-(py - frame.y0), px - frame.x0)
}

/// A free-text slot read with `Number()`; None means it was left blank.
fn loose_number(slot: Option<&CalValue>) -> Option<f64> {
    match slot {
        None => None,
        Some(CalValue::Num(n)) => Some(*n + 0.0),
        Some(CalValue::Str(s)) => {
            let t = js::trim(s);
            if t.is_empty() { None } else { Some(js::string_to_number(t)) }
        }
    }
}

/// Smallest distance between two angles, in radians, ignoring whole turns.
fn angle_gap(a: f64, b: f64) -> f64 {
    let d = (((a - b) % TWO_PI) + TWO_PI) % TWO_PI;
    d.min(TWO_PI - d)
}

/// Radial coordinate and angle in radians for a distorted figure.
fn read_distorted(frame: &Frame, unmap: Mat2x2, rho0: f64, sigma: f64, s: f64, px: f64, py: f64) -> (f64, f64) {
    let [u, v] = mat::mult2x2_vec(unmap, [px - frame.x0, py - frame.y0]);
    let mut theta = s * js::atan2(v, u);
    if theta < 0.0 {
        theta += TWO_PI;
    }
    (sigma * (u * u + v * v).sqrt() + rho0, theta)
}

#[derive(Debug, Clone)]
pub struct PolarAxes {
    pub calibration: Option<Calibration>,
    fit: Fit,
    circular: bool,
    degrees: bool,
    clockwise: bool,
    log_r: bool,
    metadata: AxesMetadata,
}

impl Default for PolarAxes {
    fn default() -> Self {
        PolarAxes {
            calibration: None,
            fit: empty_fit(),
            circular: true,
            degrees: false,
            clockwise: false,
            log_r: false,
            metadata: AxesMetadata::new(),
        }
    }
}

impl PolarAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every call starts from nothing; the declarations are kept as passed so a refused axes still saves what the
    /// user chose. `is_circular` is true unless the figure is distorted (the TypeScript's default).
    pub fn calibrate(&mut self, calib: &Calibration, is_degrees: bool, is_clockwise: bool, is_log_r: bool, is_circular: bool) -> bool {
        self.calibration = Some(calib.clone());
        self.fit = empty_fit();
        self.circular = is_circular;
        self.degrees = is_degrees;
        self.clockwise = is_clockwise;
        self.log_r = is_log_r;
        match self.solve(calib) {
            Some(fit) => {
                self.fit = fit;
                true
            }
            None => false,
        }
    }

    fn solve(&self, calib: &Calibration) -> Option<Fit> {
        if calib.get_count() < 3 {
            return None;
        }
        let o = calib.get_point(0)?;
        let p1 = calib.get_point(1)?;
        let p2 = calib.get_point(2)?;

        let r1 = parse_plain_number(p1.dx.as_ref());
        let theta1_typed = parse_plain_number(p1.dy.as_ref());
        let r2 = parse_plain_number(p2.dx.as_ref());
        let (r1, theta1_typed, r2) = (r1?, theta1_typed?, r2?);
        if r1 == r2 {
            return None;
        }
        if self.log_r && !log_positive_endpoints_usable(Some(r1), Some(r2)) {
            return None;
        }

        let frame = Frame { x0: o.px, y0: o.py, degrees: self.degrees, log_r: self.log_r };
        let to_rad = if self.degrees { PI / 180.0 } else { 1.0 };
        let theta1 = theta1_typed * to_rad;
        let rho = |r: f64| if self.log_r { js::log10(r) } else { r };
        let rho1 = rho(r1);
        let rho2 = rho(r2);

        let reading = if self.circular {
            let d1 = js::hypot(p1.px - o.px, p1.py - o.py);
            let d2 = js::hypot(p2.px - o.px, p2.py - o.py);
            let slope = (rho2 - rho1) / (d2 - d1);
            // Equal distances from the origin leave no radial scale to read by.
            if !slope.is_finite() {
                return None;
            }
            let phi1 = screen_angle(&frame, p1.px, p1.py);
            let alpha = if self.clockwise { phi1 + theta1 } else { phi1 - theta1 };
            Reading::Circular { d1, rho1, slope, alpha, clockwise: self.clockwise }
        } else {
            self.solve_distorted(&frame, o.dx.as_ref(), p2.dy.as_ref(), [p1.px, p1.py], [p2.px, p2.py], rho1, rho2, theta1, &rho)?
        };
        Some(Fit { calibrated: true, frame, reading })
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_distorted(
        &self,
        frame: &Frame,
        center_slot: Option<&CalValue>,
        theta2_slot: Option<&CalValue>,
        p1: Vec2,
        p2: Vec2,
        rho1: f64,
        rho2: f64,
        theta1: f64,
        rho: &dyn Fn(f64) -> f64,
    ) -> Option<Reading> {
        let c0 = loose_number(center_slot).unwrap_or(0.0);
        if !c0.is_finite() || (frame.log_r && !(c0 > 0.0)) {
            return None;
        }
        let rho0 = rho(c0);

        let theta2_typed = loose_number(theta2_slot)?;
        if !theta2_typed.is_finite() {
            return None;
        }
        let theta2 = theta2_typed * if frame.degrees { PI / 180.0 } else { 1.0 };

        // Both references must lie on the same side of the center value.
        let a1 = rho1 - rho0;
        let a2 = rho2 - rho0;
        if a1 == 0.0 || a2 == 0.0 || (a1 > 0.0) != (a2 > 0.0) {
            return None;
        }
        let sigma = if a1 > 0.0 { 1.0 } else { -1.0 };
        let s = if self.clockwise { -1.0 } else { 1.0 };

        // Where the two references sit on an undistorted plot.
        let q1: Vec2 = [a1.abs() * js::cos(s * theta1), a1.abs() * js::sin(s * theta1)];
        let q2: Vec2 = [a2.abs() * js::cos(s * theta2), a2.abs() * js::sin(s * theta2)];
        let cross = q1[0] * q2[1] - q1[1] * q2[0];
        if !cross.is_finite() || sine_between(q1[0], q1[1], q2[0], q2[1]) < MIN_READABLE_SINE {
            return None;
        }

        // The map from the undistorted plot to the screen, about the origin.
        let e1: Vec2 = [p1[0] - frame.x0, p1[1] - frame.y0];
        let e2: Vec2 = [p2[0] - frame.x0, p2[1] - frame.y0];
        let to_screen = mat::mult2x2([e1[0], e2[0], e1[1], e2[1]], mat::inv2x2([q1[0], q2[0], q1[1], q2[1]]));
        let det = mat::det2x2(to_screen);
        let [m00, m01, m10, m11] = to_screen;
        // A figure seen almost edge-on cannot be undone reliably.
        if !det.is_finite() || sine_between(m00, m10, m01, m11) < MIN_READABLE_SINE {
            return None;
        }

        let unmap = mat::inv2x2(to_screen);
        let back_to = |p: Vec2, want_rho: f64, want_theta: f64| -> bool {
            let (got_rho, got_theta) = read_distorted(frame, unmap, rho0, sigma, s, p[0], p[1]);
            let tol = SELF_CHECK_TOLERANCE * (rho1 - rho2).abs().max(want_rho.abs()).max(1.0);
            got_rho.is_finite()
                && got_theta.is_finite()
                && (got_rho - want_rho).abs() <= tol
                && angle_gap(got_theta, want_theta) <= SELF_CHECK_TOLERANCE
        };
        if back_to(p1, rho1, theta1) && back_to(p2, rho2, theta2) {
            Some(Reading::Distorted { unmap, rho0, sigma, s })
        } else {
            None
        }
    }

    pub fn is_circular_plot(&self) -> bool {
        self.circular
    }

    pub fn is_theta_degrees(&self) -> bool {
        self.degrees
    }

    pub fn is_theta_clockwise(&self) -> bool {
        self.clockwise
    }

    pub fn is_radial_log(&self) -> bool {
        self.log_r
    }

    /// There is no unique inverse a caller could rely on; kept as a stub returning (0, 0).
    pub fn data_to_pixel(&self, _r: f64, _theta: f64) -> (f64, f64) {
        (0.0, 0.0)
    }
}

impl PixelReadableAxes for PolarAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        let px = to_pixel(px);
        let py = to_pixel(py);
        let Fit { frame, reading, .. } = &self.fit;
        let (rho, theta) = match *reading {
            Reading::Distorted { unmap, rho0, sigma, s } => read_distorted(frame, unmap, rho0, sigma, s, px, py),
            Reading::Circular { d1, rho1, slope, alpha, clockwise } => {
                let d = js::hypot(px - frame.x0, py - frame.y0);
                let rho = slope * (d - d1) + rho1;
                let phi = screen_angle(frame, px, py);
                // One correction only: readings are deliberately not folded into a single turn.
                let mut theta = if clockwise { alpha - phi } else { phi - alpha };
                if theta < 0.0 {
                    theta += TWO_PI;
                }
                (rho, theta)
            }
        };
        let r = if frame.log_r { js::pow(10.0, rho) } else { rho };
        vec![r, if frame.degrees { (theta * 180.0) / PI } else { theta }]
    }
}

impl DataMappableAxes for PolarAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        PolarAxes::data_to_pixel(self, x, y)
    }
}

impl Axes for PolarAxes {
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
        "Polar"
    }
    fn num_calibration_points_required(&self) -> usize {
        3
    }
    fn get_dimensions(&self) -> usize {
        2
    }
    fn get_axes_labels(&self) -> Vec<String> {
        vec!["r".into(), "\u{3b8}".into()]
    }
}
