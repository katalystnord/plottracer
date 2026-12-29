//! Rust port of `core/axes/pie.ts`: pie, donut, half-pie and gauge figures. Original work, not a port of any
//! other digitizer.
//!
//! The model: a pie shows FRACTIONS OF A WHOLE, so it cannot fail to add up. The one number that turns a shape
//! into values is the whole (asked once, prefilled 100): `value = (sector angle / sweep) x total`. Left at 100 the
//! values are percent; typed as the figure's printed total they come out in the figure's own units. That value is
//! what gets stored, because it regenerates both the pie and a bar chart of it.
//!
//! * 360 degrees is never a constant: the sweep is what the figure draws, which folds pie, half pie, donut and
//!   gauge into one path.
//! * Explosion is not a special case: translation and scaling preserve angles, so a sector is measured at its own
//!   apex (`angle_at` takes the apex).
//! * The frame is an ellipse with the circle as its degenerate case: a tilted pie is an affine image of a circle,
//!   and measuring in the (a, b) basis undoes that map for both.
//! * In perspective the slices of a tilted pie do not meet in the middle of its outline. Where they do (`meeting`) fixes
//!   the projection: the outline stays an ellipse, straight lines stay straight, and the inverse of it is applied to each
//!   edge before its angle is taken.
//! * No error number: boundaries are shared between neighbors, so a second click measures the user's aim.

use super::axes_shared::copy_metadata;
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::Calibration;
use crate::model::export_precision::DataMappableAxes;
use crate::model::math_functions::{circle_fit_residual, fit_circle, fit_ellipse, js, Vec2};
use std::f64::consts::PI;

const TWO_PI: f64 = PI * 2.0;

/// Any angle into [0, 2pi). Snaps the top of the range back to zero: a fitted center lands a few ulps off, so a
/// boundary at exactly 0 degrees would otherwise flicker to 359.9999 degrees. The epsilon (1e-9 rad) is far below
/// any angle a click resolves and far above the float noise it absorbs.
fn normalize_angle(a: f64) -> f64 {
    let r = a % TWO_PI;
    let positive = if r < 0.0 { r + TWO_PI } else { r };
    if TWO_PI - positive < 1e-9 { 0.0 } else { positive }
}

/// A place on a disc of radius 1 seen from straight above, on the same disc seen in perspective with its middle at `tip`:
/// the outline stays, straight lines stay straight, and those from the middle run from the tip.
pub fn in_perspective(p: (f64, f64), tip: (f64, f64)) -> (f64, f64) {
    projected(p, tip, 1.0)
}

/// The other way: a place on the disc seen in perspective, on the one seen from straight above.
pub fn from_above(p: (f64, f64), tip: (f64, f64)) -> (f64, f64) {
    projected(p, tip, -1.0)
}

fn projected(p: (f64, f64), tip: (f64, f64), way: f64) -> (f64, f64) {
    let m = tip.0.hypot(tip.1);
    if m < 1e-9 || m >= 1.0 {
        return p;
    }
    let (ex, ey) = (tip.0 / m, tip.1 / m);
    let (along, beside, m) = (p.0 * ex + p.1 * ey, p.1 * ex - p.0 * ey, way * m);
    // far outside there is no such place: what is looked at there is little farther than the outline
    let by = (1.0 + m * along).max(0.2);
    let (along, beside) = ((along + m) / by, beside * (1.0 - m * m).sqrt() / by);
    (along * ex - beside * ey, along * ey + beside * ex)
}

/// Where the slices of a tilted pie meet, as it is typed: percent of the half height above the middle of the outline, below
/// it where negative, or of the half width beside it with the word `left` or `right`. As shares to the right and down.
pub fn meeting_from_text(text: &str) -> Option<(f64, f64)> {
    let mut words = text.split_whitespace();
    let (number, side) = (words.next().unwrap_or("0"), words.next().unwrap_or("above"));
    let share = number.trim_end_matches('%').replace(',', ".").parse::<f64>().ok().filter(|v| v.abs() <= 90.0)? / 100.0;
    match (side, words.next()) {
        ("above", None) => Some((0.0, -share)),
        ("below", None) => Some((0.0, share)),
        ("left", None) => Some((-share, 0.0)),
        ("right", None) => Some((share, 0.0)),
        _ => None,
    }
}

pub fn meeting_text((right, down): (f64, f64)) -> String {
    let percent = |v: f64| js::number_to_string((v * 1000.0).round() / 10.0);
    match right {
        r if r.abs() <= down.abs() => percent(if down == 0.0 { 0.0 } else { -down }),
        r if r < 0.0 => format!("{} left", percent(-r)),
        r => format!("{} right", percent(r)),
    }
}

#[derive(Debug, Clone)]
pub struct PieAxes {
    pub calibration: Option<Calibration>,
    is_calibrated: bool,
    metadata: AxesMetadata,
    /// Center of the pie, in pixels.
    cx: f64,
    cy: f64,
    /// Center to rim: the first frame axis. Its length is the radius of a true circle.
    ax: f64,
    ay: f64,
    /// The second frame axis: perpendicular to `a` and of equal length for a circle; from the fitted ellipse for
    /// a tilted pie.
    bx: f64,
    by: f64,
    /// Where the slices of a tilted pie in perspective meet, in the frame about the outline's middle; (0, 0) in all others.
    tip: (f64, f64),
    /// How much of a turn the figure draws (2pi full, pi half). Transcribed on the rim step, never derived from a
    /// slice click, which would mix calibration with sampling and break on a donut's rings.
    sweep: f64,
    /// The whole as asked once, prefilled 100. Only the default: each series stores its own total, since each
    /// ring of a donut is its own whole.
    default_total: f64,
    /// RMS distance of the outline points from the fitted circle, in pixels.
    residual: f64,
}

impl Default for PieAxes {
    fn default() -> Self {
        PieAxes {
            calibration: None,
            is_calibrated: false,
            metadata: AxesMetadata::new(),
            cx: 0.0,
            cy: 0.0,
            ax: 0.0,
            ay: 0.0,
            bx: 0.0,
            by: 0.0,
            tip: (0.0, 0.0),
            sweep: TWO_PI,
            default_total: 100.0,
            residual: 0.0,
        }
    }
}

impl PieAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Calibrate from points around the OUTLINE (three or more), with the center and radius FITTED rather than
    /// clicked: a donut has no visible center to click, and fitting the rim replaces an eyeball guess with
    /// arithmetic.
    ///
    /// The total and sweep belong to the figure, not its projection, so they are set before the tilted branch. A
    /// total or sweep that cannot produce a reading is refused (non-finite, a total <= 0, a sweep outside
    /// (0, 360]): a zero total reads every slice as a plausible 0, and the session's own guard draws the same
    /// line. Collinear points describe no circle and are refused too.
    pub fn calibrate(&mut self, calibration: &Calibration, default_total: f64, sweep_degrees: f64, tilted: bool) -> bool {
        self.calibration = Some(calibration.clone());
        self.is_calibrated = false;
        self.tip = (0.0, 0.0);

        let pts: Vec<Vec2> =
            (0..calibration.get_count() as i64).filter_map(|i| calibration.get_point(i)).map(|p| [p.px, p.py]).collect();
        if !default_total.is_finite() || default_total <= 0.0 {
            return false;
        }
        if !sweep_degrees.is_finite() || sweep_degrees <= 0.0 || sweep_degrees > 360.0 {
            return false;
        }
        self.default_total = default_total;
        self.sweep = (sweep_degrees * PI) / 180.0;

        if tilted {
            // The fitted semi-axes ARE the images of two orthogonal circle radii, so expressing a pixel in that
            // basis (see angle_at) applies the inverse map implicitly.
            let Some(ell) = fit_ellipse(&pts) else { return false };
            self.cx = ell.x0;
            self.cy = ell.y0;
            self.ax = ell.ax;
            self.ay = ell.ay;
            self.bx = ell.bx;
            self.by = ell.by;
            // Residual against the CIRCLE, so it stays a comparable "how round is this?" number.
            self.residual = fit_circle(&pts).map_or(0.0, |c| circle_fit_residual(&pts, &c));
            self.is_calibrated = true;
            return true;
        }

        let Some(circle) = fit_circle(&pts) else { return false };
        self.residual = circle_fit_residual(&pts, &circle);
        self.cx = circle.x0;
        self.cy = circle.y0;
        // A circle is the degenerate ellipse: any orthogonal basis of equal length gives the same angle
        // differences, so the frame is axis-aligned at the fitted radius; b is a turned a quarter (image y runs
        // down, which fixes the handedness consistently).
        self.ax = circle.radius;
        self.ay = 0.0;
        self.bx = -self.ay;
        self.by = self.ax;
        self.is_calibrated = true;
        true
    }

    /// Where the slices of a tilted pie meet: `right` and `down` of the middle of its outline, as shares of its half width
    /// and half height. After `calibrate`.
    pub fn set_meeting(&mut self, (right, down): (f64, f64)) {
        let (wide, high) = (js::hypot(self.ax, self.bx), js::hypot(self.ay, self.by));
        self.tip = (0.0, 0.0);
        if let Some((u, v, ..)) = self.frame_coords(self.cx + right * wide, self.cy + down * high, None) {
            self.tip = (u, v);
        }
    }

    /// The place an ordinary slice is measured about, in pixels: the middle of the outline, but in perspective.
    pub fn get_meeting(&self) -> (f64, f64) {
        self.pixel_of(self.tip)
    }

    fn pixel_of(&self, (u, v): (f64, f64)) -> (f64, f64) {
        (self.cx + self.ax * u + self.bx * v, self.cy + self.ay * u + self.by * v)
    }

    fn is_in_perspective(&self) -> bool {
        self.tip != (0.0, 0.0)
    }

    /// The direction of a pixel from `apex` on the pie seen from straight above, and where the apex is on it.
    fn above(&self, px: f64, py: f64, apex: Option<(f64, f64)>) -> Option<((f64, f64), (f64, f64))> {
        let at = |x: f64, y: f64| self.frame_coords(x, y, None).map(|(u, v, ..)| from_above((u, v), self.tip));
        let origin = match apex {
            Some((x, y)) => at(x, y)?,
            None => (0.0, 0.0),
        };
        let p = at(px, py)?;
        Some(((p.0 - origin.0, p.1 - origin.1), origin))
    }

    /// The drawn extent of the whole, in radians.
    pub fn get_sweep(&self) -> f64 {
        self.sweep
    }

    /// How far the outline points stray from the fitted circle (RMS pixels). Reported, never acted on.
    pub fn get_fit_residual(&self) -> f64 {
        self.residual
    }

    /// What ONE PIXEL of movement at the rim is worth in the units of `total`: the honest limit on the digits a
    /// reading may show.
    pub fn value_per_pixel(&self, total: f64) -> f64 {
        let r = self.get_radius();
        if !(r > 0.0) || !(self.sweep > 0.0) {
            return 0.0;
        }
        (1.0 / r / self.sweep) * total.abs()
    }

    /// The fitted radius, in pixels.
    pub fn get_radius(&self) -> f64 {
        js::hypot(self.ax, self.ay)
    }

    /// The total asked once for the whole figure: the value each new series starts from.
    pub fn get_default_total(&self) -> f64 {
        self.default_total
    }

    /// Center of the pie in pixels: the default apex for every unexploded sector.
    pub fn get_centre(&self) -> (f64, f64) {
        (self.cx, self.cy)
    }

    /// Basis coordinates (u, v) of a pixel about the apex, or None for a degenerate frame.
    fn frame_coords(&self, px: f64, py: f64, apex: Option<(f64, f64)>) -> Option<(f64, f64, f64, f64)> {
        let (ox, oy) = apex.unwrap_or((self.cx, self.cy));
        let det = self.ax * self.by - self.ay * self.bx;
        if det == 0.0 {
            return None;
        }
        let dx = px - ox;
        let dy = py - oy;
        Some(((dx * self.by - dy * self.bx) / det, (self.ax * dy - self.ay * dx) / det, ox, oy))
    }

    /// The angle of a pixel about `apex` (default: the calibrated center), in the pie's own frame, radians in
    /// [0, 2pi). 0 for a degenerate frame, which the guards refuse before it ships a number.
    pub fn angle_at(&self, px: f64, py: f64, apex: Option<(f64, f64)>) -> f64 {
        if self.is_in_perspective() {
            return self.above(px, py, apex).map_or(0.0, |((u, v), _)| normalize_angle(js::atan2(v, u)));
        }
        match self.frame_coords(px, py, apex) {
            None => 0.0,
            Some((u, v, ..)) => normalize_angle(js::atan2(v, u)),
        }
    }

    /// The point on the rim at the same angle as (px, py). It cannot change the reading: it scales (u, v) by a
    /// positive factor, which does not move atan2. Normalized in the (a, b) frame, not by nearest-point geometry,
    /// which on a tilted pie would turn the boundary. Dead center has no angle to keep and is returned as is.
    pub fn snap_to_rim(&self, px: f64, py: f64, apex: Option<(f64, f64)>) -> (f64, f64) {
        if self.is_in_perspective() {
            return match self.above(px, py, apex) {
                Some(((u, v), o)) if js::hypot(u, v) > 0.0 => {
                    let len = js::hypot(u, v);
                    self.pixel_of(in_perspective((o.0 + u / len, o.1 + v / len), self.tip))
                }
                _ => (px, py),
            };
        }
        let Some((u, v, ox, oy)) = self.frame_coords(px, py, apex) else { return (px, py) };
        let len = js::hypot(u, v);
        if len == 0.0 {
            return (px, py);
        }
        (ox + (self.ax * u + self.bx * v) / len, oy + (self.ay * u + self.by * v) / len)
    }

    /// The value of the sector from `start_angle` to `end_angle` (radians, travelling positively):
    /// `(angle / sweep) x total`, where `total` is the SERIES' total.
    pub fn sector_value(&self, start_angle: f64, end_angle: f64, total: f64) -> f64 {
        let extent = normalize_angle(end_angle - start_angle);
        (extent / self.sweep) * total
    }

    /// Not implemented: a value names a sector's angular width, a whole arc rather than a point. Returns (0, 0).
    pub fn data_to_pixel(&self, _x: f64, _y: f64) -> (f64, f64) {
        (0.0, 0.0)
    }
}

impl PixelReadableAxes for PieAxes {
    /// One pixel carries no value on a pie, so this reports its ANGLE in degrees, which is what can honestly be
    /// shown while a boundary is placed.
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        vec![(self.angle_at(px, py, None) * 180.0) / PI]
    }
}

impl DataMappableAxes for PieAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        PieAxes::data_to_pixel(self, x, y)
    }
}

impl Axes for PieAxes {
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
        "Pie"
    }
    /// Three points define a circle; more give a least-squares fit and a residual.
    fn clicks_needed(&self) -> usize {
        3
    }
    fn value_count(&self) -> usize {
        1
    }
    fn value_names(&self) -> Vec<String> {
        vec!["Value".into()]
    }
}
