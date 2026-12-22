//! Rust port of `core/axes/circularChartRecorder.ts`: axes for a circular chart recorder disc, paper that turns
//! once a week or a day under a pen on a pivoting arm. Magnitude is the distance from the chart center; time is
//! the paper's rotation, recovered by following the pen's arc (lines of equal time are arcs, not radii). Five
//! clicks: three on one pen arc, two more on the outer magnitude circle.
//!
//! One period after the start is taken on the LOCAL calendar, so the same clock time comes round again (a week
//! across a daylight-saving change is 167 or 169 hours). The TypeScript uses the host's zone; here the caller's
//! [`Clock`] carries the zone (and "now", for a bare-time start).

use super::axes_shared::{copy_metadata, parse_plain_number, parse_single_value, to_pixel};
use super::types::{Axes, AxesMetadata, PixelReadableAxes};
use crate::model::calibration::{CalValue, Calibration, CalibrationPoint};
use crate::model::date_conversion::{add_local_days, Clock, TimeZone};
use crate::model::export_precision::DataMappableAxes;
use crate::model::math_functions::{get_circle_from_3pts, js, normalize_angle_deg, taninverse, Circle};
use std::f64::consts::PI;

const DEG: f64 = 180.0 / PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RotationDirection {
    #[default]
    Anticlockwise,
    Clockwise,
}

/// How long one turn of the paper takes. `Other` keeps a value read from a file that is neither; it is stored
/// and refused, as in the TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum RotationTime {
    #[default]
    Week,
    Day,
    Other(String),
}

impl RotationTime {
    pub fn parse(text: &str) -> Self {
        match text {
            "week" => RotationTime::Week,
            "day" => RotationTime::Day,
            other => RotationTime::Other(other.to_string()),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            RotationTime::Week => "week",
            RotationTime::Day => "day",
            RotationTime::Other(s) => s,
        }
    }
}

fn usable_circle(c: &Circle) -> bool {
    c.x0.is_finite() && c.y0.is_finite() && c.radius.is_finite() && c.radius > 0.0
}

/// One period after `t` on `zone`'s calendar, so the same clock time comes round again. None for an unknown
/// period; NaN where JavaScript's Date would give NaN.
fn period_after(zone: &dyn TimeZone, t: f64, period: &RotationTime) -> Option<f64> {
    let days = match period {
        RotationTime::Week => 7.0,
        RotationTime::Day => 1.0,
        RotationTime::Other(_) => return None,
    };
    Some(add_local_days(zone, t, days))
}

#[derive(Debug, Clone)]
pub struct CircularChartRecorderAxes {
    pub calibration: Option<Calibration>,
    pub x_chart: f64,
    pub y_chart: f64,
    pub x_pen: f64,
    pub y_pen: f64,
    pub r_pen: f64,
    pub r_max: f64,
    pub r_min: f64,
    pub r_min_px: f64,
    pub r_max_px: f64,
    pub chart_to_pen_dist: f64,
    pub thetac0: f64,
    /// +1 or -1: which side of the center-to-pivot line the pen arc bulges toward.
    pub pen_side: f64,
    pub theta_start_offset: f64,
    pub time_format: Option<String>,
    pub time0: f64,
    pub time_max: f64,
    pub t_start: Option<f64>,
    pub t_end: Option<f64>,
    pub rotation_direction: RotationDirection,
    pub rotation_time: RotationTime,
    calibrated: bool,
    start_time_text: Option<String>,
    metadata: AxesMetadata,
}

impl Default for CircularChartRecorderAxes {
    fn default() -> Self {
        CircularChartRecorderAxes {
            calibration: None,
            x_chart: 0.0,
            y_chart: 0.0,
            x_pen: 0.0,
            y_pen: 0.0,
            r_pen: 0.0,
            r_max: 0.0,
            r_min: 0.0,
            r_min_px: 0.0,
            r_max_px: 0.0,
            chart_to_pen_dist: 0.0,
            thetac0: 0.0,
            pen_side: 1.0,
            theta_start_offset: 0.0,
            time_format: None,
            time0: 0.0,
            time_max: 0.0,
            t_start: None,
            t_end: None,
            rotation_direction: RotationDirection::Anticlockwise,
            rotation_time: RotationTime::Week,
            calibrated: false,
            start_time_text: None,
            metadata: AxesMetadata::new(),
        }
    }
}

impl CircularChartRecorderAxes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Back to a never-calibrated state, so no calibration leaks into the next.
    fn clear(&mut self) {
        self.calibrated = false;
        self.x_chart = 0.0;
        self.y_chart = 0.0;
        self.x_pen = 0.0;
        self.y_pen = 0.0;
        self.r_pen = 0.0;
        self.r_max = 0.0;
        self.r_min = 0.0;
        self.r_min_px = 0.0;
        self.r_max_px = 0.0;
        self.chart_to_pen_dist = 0.0;
        self.thetac0 = 0.0;
        self.theta_start_offset = 0.0;
        self.pen_side = 1.0;
        self.time_format = None;
        self.time0 = 0.0;
        self.time_max = 0.0;
        self.t_start = None;
        self.t_end = None;
    }

    /// The clicks, the typed start time and the two choices are kept in every case, so a refused axes still saves
    /// them; everything derived starts from nothing. `clock` gives the zone whose calendar a period is counted on,
    /// and "now" for a bare-time value.
    pub fn calibrate(
        &mut self,
        calib: &Calibration,
        start_time_input: Option<&str>,
        rotation_time: RotationTime,
        rotation_direction: RotationDirection,
        clock: &Clock,
    ) -> bool {
        self.calibration = Some(calib.clone());
        self.clear();
        self.start_time_text = start_time_input.map(str::to_string);
        self.rotation_time = rotation_time.clone();
        self.rotation_direction = rotation_direction;
        self.calibrated = self.solve(calib, start_time_input, &rotation_time, clock);
        if !self.calibrated {
            self.clear();
        }
        self.calibrated
    }

    fn solve(&mut self, calib: &Calibration, start_time_input: Option<&str>, rotation_time: &RotationTime, clock: &Clock) -> bool {
        if calib.get_count() < 5 {
            return false;
        }
        let pts: Vec<Option<CalibrationPoint>> = (0..5).map(|i| calib.get_point(i)).collect();
        let [Some(p0), Some(p1), Some(p2), Some(p3), Some(p4)] = [&pts[0], &pts[1], &pts[2], &pts[3], &pts[4]].map(|p| p.clone())
        else {
            return false;
        };

        let t0 = parse_single_value(p0.dx.as_ref(), clock);
        let start = parse_single_value(start_time_input.map(|s| CalValue::Str(s.to_string())).as_ref(), clock);
        let (Some(t0), Some(start)) = (t0, start) else { return false };
        let time_max = period_after(clock.zone, t0.value, rotation_time);
        let t_end = period_after(clock.zone, start.value, rotation_time);
        let (Some(time_max), Some(t_end)) = (time_max, t_end) else { return false };

        let r0 = parse_plain_number(p0.dy.as_ref());
        let r2 = parse_plain_number(p2.dy.as_ref());
        let (Some(r0), Some(r2)) = (r0, r2) else { return false };
        if r0 == r2 {
            return false;
        }

        let at = |p: &CalibrationPoint| [p.px, p.py];
        let pen = get_circle_from_3pts([at(&p0), at(&p1), at(&p2)]);
        let chart = get_circle_from_3pts([at(&p2), at(&p3), at(&p4)]);
        if !usable_circle(&pen) || !usable_circle(&chart) {
            return false;
        }

        self.x_pen = pen.x0;
        self.y_pen = pen.y0;
        self.r_pen = pen.radius;
        self.x_chart = chart.x0;
        self.y_chart = chart.y0;
        self.chart_to_pen_dist = js::hypot(pen.x0 - chart.x0, pen.y0 - chart.y0);
        self.r_min = r0;
        self.r_max = r2;
        self.r_min_px = js::hypot(p0.px - chart.x0, p0.py - chart.y0);
        self.r_max_px = js::hypot(p2.px - chart.x0, p2.py - chart.y0);
        // Image y grows downward and is not flipped here, so these angles run clockwise on screen; readings use
        // the same convention throughout.
        self.thetac0 = taninverse(pen.y0 - chart.y0, pen.x0 - chart.x0) * DEG;

        // Which side of the center-to-pivot line the pen arc bulges toward.
        let ux = pen.x0 - chart.x0;
        let uy = pen.y0 - chart.y0;
        let side = [&p0, &p1, &p2].iter().fold(0.0, |sum, p| sum + ux * (p.py - chart.y0) - uy * (p.px - chart.x0));
        self.pen_side = if side >= 0.0 { 1.0 } else { -1.0 };

        self.time0 = t0.value;
        self.time_format = if t0.is_date { t0.format.clone() } else { None };
        self.time_max = time_max;
        self.t_start = Some(start.value);
        self.t_end = Some(t_end);
        self.theta_start_offset = (360.0 * (start.value - t0.value)) / (time_max - t0.value);
        true
    }

    /// No inverse is offered; kept as a stub returning (0, 0).
    pub fn data_to_pixel(&self, _t: f64, _r: f64) -> (f64, f64) {
        (0.0, 0.0)
    }

    pub fn get_start_time(&self) -> Option<&str> {
        self.start_time_text.as_deref()
    }

    pub fn get_rotation_time(&self) -> &RotationTime {
        &self.rotation_time
    }

    pub fn get_rotation_direction(&self) -> RotationDirection {
        self.rotation_direction
    }

    pub fn get_time_format(&self) -> Option<&str> {
        self.time_format.as_deref()
    }

    pub fn get_initial_date_format(&self, col: usize) -> Option<&str> {
        if col == 0 { self.time_format.as_deref() } else { None }
    }

    /// The time column is always a date column, calibrated or not.
    pub fn is_date(&self, col: usize) -> bool {
        col == 0
    }
}

impl PixelReadableAxes for CircularChartRecorderAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        let px = to_pixel(px);
        let py = to_pixel(py);
        let dx = px - self.x_chart;
        let dy = py - self.y_chart;
        let r_px = js::hypot(dx, dy);
        let magnitude = ((self.r_max - self.r_min) * (r_px - self.r_min_px)) / (self.r_max_px - self.r_min_px) + self.r_min;

        // Follow the pen arc back to where it meets the paper's time line. A point slightly out of the pen's
        // reach reads as the arc's end.
        let d = self.chart_to_pen_dist;
        let cos_alpha = (d * d + r_px * r_px - self.r_pen * self.r_pen) / (2.0 * d * r_px);
        // `Math.min(1, Math.max(-1, x))` passes NaN through, as f64::clamp does.
        let alpha = js::acos(cos_alpha.clamp(-1.0, 1.0));
        let screen = taninverse(dy, dx);
        let paper = normalize_angle_deg((screen - self.pen_side * alpha) * DEG);

        let sense = if self.rotation_direction == RotationDirection::Clockwise { -1.0 } else { 1.0 };
        let turn = normalize_angle_deg(sense * (paper - self.thetac0) - self.theta_start_offset) / 360.0;
        let t_start = self.t_start.unwrap_or(0.0);
        let time = (self.t_end.unwrap_or(0.0) - t_start) * turn + t_start;
        vec![time, magnitude]
    }
}

impl DataMappableAxes for CircularChartRecorderAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        CircularChartRecorderAxes::data_to_pixel(self, x, y)
    }
}

impl Axes for CircularChartRecorderAxes {
    fn calibration(&self) -> Option<&Calibration> {
        self.calibration.as_ref()
    }
    fn is_calibrated(&self) -> bool {
        self.calibrated
    }
    fn get_metadata(&self) -> AxesMetadata {
        copy_metadata(Some(&self.metadata))
    }
    fn set_metadata(&mut self, obj: &AxesMetadata) {
        self.metadata = copy_metadata(Some(obj));
    }
    fn name(&self) -> &str {
        "Circular Chart"
    }
    fn num_calibration_points_required(&self) -> usize {
        5
    }
    fn get_dimensions(&self) -> usize {
        2
    }
    fn get_axes_labels(&self) -> Vec<String> {
        vec!["Time".into(), "Magnitude".into()]
    }
}
