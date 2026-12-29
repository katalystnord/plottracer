//! Rust port of `core/axes/bar.ts`: a one-dimensional value axis for bar-like charts (bars, box plots,
//! candlesticks). Two clicks with known values define a line; a pixel reads by projecting it onto that line. The
//! class also keeps the figure's baseline, stacked and flipped-candle declarations, and derives the bars'
//! baseline from an optional third click on the category line.

use super::axis_break::{AxisBreak, BREAK_VALUES};
use super::axes_shared::{copy_metadata, parse_plain_number, to_pixel};
use super::log_scale::log_positive_endpoints_usable;
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::bar_interval::BASELINE_TOLERANCE_PX;
use crate::model::calibration::Calibration;
use crate::model::export_precision::DataMappableAxes;
use crate::model::math_functions::{js, angle_of};
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrientationAxes {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Increasing,
    Decreasing,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orientation {
    pub axes: OrientationAxes,
    pub direction: Direction,
    /// Degrees, anticlockwise on screen.
    pub angle: f64,
}

/// Half-width, in degrees, of the band around each compass direction.
const ORIENTATION_TOLERANCE: f64 = 30.0;

/// Classifies the direction from (x1, y1) to (x2, y2); the angle is anticlockwise on screen.
fn orientation_of(x1: f64, y1: f64, x2: f64, y2: f64) -> Orientation {
    let angle = (angle_of(-(y2 - y1), x2 - x1) * 180.0) / PI;
    let near = |target: f64| (angle - target).abs() < ORIENTATION_TOLERANCE;
    use Direction::*;
    use OrientationAxes::*;
    let (axes, direction) = if near(90.0) {
        (Y, Increasing)
    } else if near(270.0) {
        (Y, Decreasing)
    } else if near(0.0) || near(360.0) {
        (X, Increasing)
    } else if near(180.0) {
        (X, Decreasing)
    } else {
        // Diagonals fall between the bands and are treated as an upright axis.
        (Y, Increasing)
    };
    Orientation { axes, direction, angle }
}

/// What a successful calibration derives; replaced whole on every call.
#[derive(Debug, Clone)]
struct Fit {
    calibrated: bool,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    v1: f64,
    v2: f64,
    /// Axis coordinates (log10 of the value on a log axis).
    w1: f64,
    w2: f64,
    log: bool,
    orientation: Orientation,
    gap: Option<AxisBreak>,
}

fn empty_fit() -> Fit {
    Fit {
        calibrated: false,
        x1: 0.0,
        y1: 0.0,
        x2: 0.0,
        y2: 0.0,
        v1: 0.0,
        v2: 0.0,
        w1: 0.0,
        w2: 0.0,
        log: false,
        orientation: Orientation { axes: OrientationAxes::Y, direction: Direction::Increasing, angle: 0.0 },
        gap: None,
    }
}

#[derive(Debug, Clone)]
pub struct BarAxes {
    /// The calibration last passed to `calibrate` (a copy; the TypeScript holds the caller's object). The third
    /// click `get_baseline_value` reads lives here: add it through `calibration.as_mut()`.
    pub calibration: Option<Calibration>,
    fit: Fit,
    log: bool,
    rotated: bool,
    // Per-figure declarations: they belong to the figure, not to a calibration, so calibrate() leaves them alone.
    declared_baseline_has: bool,
    declared_baseline_value: f64,
    stacked: bool,
    flipped: bool,
    broken: bool,
    break_fault: Option<&'static str>,
    metadata: AxesMetadata,
}

impl Default for BarAxes {
    fn default() -> Self {
        BarAxes {
            calibration: None,
            fit: empty_fit(),
            log: false,
            rotated: false,
            declared_baseline_has: true,
            declared_baseline_value: 0.0,
            stacked: false,
            flipped: false,
            broken: false,
            break_fault: None,
            metadata: AxesMetadata::new(),
        }
    }
}

impl BarAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every call starts from nothing. The declared flags are kept as passed so a refused axes still saves what
    /// the user chose.
    pub fn calibrate(&mut self, calibration: &Calibration, is_log: bool, is_rotated: bool) -> bool {
        self.calibration = Some(calibration.clone());
        self.fit = empty_fit();
        self.log = is_log;
        self.rotated = is_rotated;
        match Self::solve(calibration, is_log, is_rotated) {
            Some(fit) => {
                self.fit = fit;
                self.break_fault = self.solve_break(calibration).err();
                if self.break_fault.is_some() {
                    self.fit = empty_fit();
                }
                self.break_fault.is_none()
            }
            None => false,
        }
    }

    /// Whether the value axis leaves out a stretch: said before `calibrate`, which then reads three points after the usual
    /// four: the break, and two numbers past it.
    pub fn set_broken(&mut self, broken: bool) {
        self.broken = broken;
    }

    pub fn is_broken(&self) -> bool {
        self.broken
    }

    /// Where the break of the value axis stands, in pixels.
    pub fn break_pixel(&self) -> Option<(f64, f64)> {
        self.fit.gap?;
        self.calibration.as_ref()?.get_point(4).map(|p| (p.px, p.py))
    }

    /// Why the break could not be used, where that is what refused the calibration.
    pub fn break_fault(&self) -> Option<&'static str> {
        self.break_fault
    }

    fn solve_break(&mut self, calibration: &Calibration) -> Result<(), &'static str> {
        if !self.broken {
            return Ok(());
        }
        let p: Vec<_> = (4..7).filter_map(|i| calibration.get_point(i)).collect();
        let [at, a, b] = &p[..] else { return Err(BREAK_VALUES) };
        let f = &self.fit;
        let value = |q: &crate::model::calibration::CalibrationPoint| {
            let v = parse_plain_number(q.dy.as_ref()).unwrap_or(f64::NAN);
            if f.log { if v > 0.0 { js::log10(v) } else { f64::NAN } } else { v }
        };
        let gap = AxisBreak::new((f.w1, f.w2), self.stands(at.px, at.py), [(self.stands(a.px, a.py), value(a)), (self.stands(b.px, b.py), value(b))])?;
        self.fit.gap = Some(gap);
        Ok(())
    }

    /// What the scale before a break reads at a pixel, in the axis's coordinate.
    fn stands(&self, px: f64, py: f64) -> f64 {
        let f = &self.fit;
        let dx = f.x2 - f.x1;
        let dy = f.y2 - f.y1;
        let t = ((px - f.x1) * dx + (py - f.y1) * dy) / (dx * dx + dy * dy);
        f.w1 + t * (f.w2 - f.w1)
    }

    fn solve(calibration: &Calibration, is_log: bool, is_rotated: bool) -> Option<Fit> {
        if calibration.get_count() < 2 {
            return None;
        }
        let a = calibration.get_point(0)?;
        let b = calibration.get_point(1)?;
        let v1 = parse_plain_number(a.dy.as_ref())?;
        let v2 = parse_plain_number(b.dy.as_ref())?;
        if v1 == v2 {
            return None;
        }
        if is_log && !log_positive_endpoints_usable(Some(v1), Some(v2)) {
            return None;
        }
        // Two clicks on one pixel define no line to project onto.
        if a.px == b.px && a.py == b.py {
            return None;
        }

        let mut x2 = b.px;
        let mut y2 = b.py;
        if !is_rotated {
            // Square the line up to whichever image axis it was meant to follow.
            if orientation_of(a.px, a.py, x2, y2).axes == OrientationAxes::Y {
                x2 = a.px;
            } else {
                y2 = a.py;
            }
        }
        let w = |v: f64| if is_log { js::log10(v) } else { v };
        Some(Fit {
            calibrated: true,
            x1: a.px,
            y1: a.py,
            x2,
            y2,
            v1,
            v2,
            w1: w(v1),
            w2: w(v2),
            log: is_log,
            orientation: orientation_of(a.px, a.py, x2, y2),
            gap: None,
        })
    }

    /// The pixel of `value` on the calibrated line; (NaN, NaN) where there is none (uncalibrated, a non-positive
    /// value on a log axis, or no span).
    pub fn data_to_pixel(&self, value: f64) -> (f64, f64) {
        let f = &self.fit;
        let span = f.w2 - f.w1;
        if !f.calibrated || (f.log && !(value > 0.0)) || span == 0.0 {
            return (f64::NAN, f64::NAN);
        }
        let w = if f.log { js::log10(value) } else { value };
        // a value in the stretch left out has no place
        let Some(w) = f.gap.map_or(Some(w), |g| g.place(w)) else { return (f64::NAN, f64::NAN) };
        let t = (w - f.w1) / span;
        (f.x1 + t * (f.x2 - f.x1), f.y1 + t * (f.y2 - f.y1))
    }

    pub fn is_log(&self) -> bool {
        self.log
    }

    pub fn is_rotated(&self) -> bool {
        self.rotated
    }

    pub fn set_baseline(&mut self, has: bool, value: f64) {
        self.declared_baseline_has = has;
        self.declared_baseline_value = if value.is_finite() { value } else { 0.0 };
    }

    pub fn has_declared_baseline(&self) -> bool {
        self.declared_baseline_has
    }

    pub fn set_stacked(&mut self, stacked: bool) {
        self.stacked = stacked;
    }

    pub fn is_stacked(&self) -> bool {
        self.stacked
    }

    pub fn set_candles_flipped(&mut self, flipped: bool) {
        self.flipped = flipped;
    }

    pub fn candles_flipped(&self) -> bool {
        self.flipped
    }

    /// The value bars are measured from. A third click on the category line says where the bars stand; zero wins
    /// when it is on the drawn axis (within a couple of pixels, or on the side of that click where the axis
    /// runs), because a bar chart's baseline is zero unless the axis cannot reach it.
    pub fn get_baseline_value(&self) -> f64 {
        if let Some(tick) = self.calibration.as_ref().and_then(|c| c.get_point(2)) {
            let b = self.pixel_to_data(tick.px, tick.py)[0];
            if b.is_finite() {
                if self.fit.log {
                    return b;
                }
                let f = &self.fit;
                let px_per_unit = js::hypot(f.x2 - f.x1, f.y2 - f.y1) / (f.v2 - f.v1).abs();
                if b.abs() * px_per_unit <= BASELINE_TOLERANCE_PX {
                    return 0.0;
                }
                let far = if (f.v1 - b).abs() >= (f.v2 - b).abs() { f.v1 } else { f.v2 };
                return if js::sign(0.0 - b) == js::sign(far - b) { 0.0 } else { b };
            }
        }
        self.declared_baseline_value
    }

    pub fn orientation_from_clicks(&self) -> Orientation {
        let f = &self.fit;
        orientation_of(f.x1, f.y1, f.x2, f.y2)
    }

    pub fn get_orientation(&self) -> Orientation {
        self.fit.orientation
    }
}

impl PixelReadableAxes for BarAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        let f = &self.fit;
        let w = self.stands(to_pixel(px), to_pixel(py));
        let w = f.gap.map_or(w, |g| g.read(w));
        vec![if f.log { js::pow(10.0, w) } else { w }]
    }
}

impl DataMappableAxes for BarAxes {
    /// The second argument is unused, as in the TypeScript.
    fn data_to_pixel(&self, x: f64, _y: f64) -> (f64, f64) {
        BarAxes::data_to_pixel(self, x)
    }
}

impl Axes for BarAxes {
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
        "Bar"
    }
    fn clicks_needed(&self) -> usize {
        2
    }
    fn value_count(&self) -> usize {
        2
    }
    fn value_names(&self) -> Vec<String> {
        vec!["Category".into(), "Y".into()]
    }
}
