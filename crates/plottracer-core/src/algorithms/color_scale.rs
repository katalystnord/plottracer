//! Rust port of `algorithms/colorScale.ts`: the color bar as an AXIS, position on the key to a value.
//!
//! A color bar is not a special mechanism, it is a third axis: `color_bar` answers where on the key a color
//! is, and this does what every axis does with a position, two labelled points and their printed numbers, with
//! the same log rule the value axes use (`model::axes::log_scale`).
//!
//! The two clicked ticks are NOT the two ends of the strip: the ramp starts where the ink starts, while the
//! labels sit wherever the figure's tick machinery put them. Assuming otherwise put a 0.6 degree bias into
//! every cell of a 160 degree figure. The strip is one measurement and the scale another.
//!
//! `ln` and `exp` are V8's (fdlibm, `find_lines::geom::js`), so values match the TypeScript bit for bit.
//!
//! The confidence survives the mapping: an interval converts through any monotone scale by its two ends, so on
//! a log key the band comes out asymmetric, as it should.

use super::color_bar::{invert_color, position_on_strip, ColorBarStrip, Point2D};
use super::color_filter::Rgb;
use super::find_lines::geom::js;
use crate::model::axes::log_scale::log_positive_endpoints_usable;

/// A labelled tick on the key: a point on (or beside) the strip, and the number printed there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorScaleTick {
    pub point: Point2D,
    pub value: f64,
}

/// A calibrated color key. A project file stores its GEOMETRY and re-samples the image on load, so the load
/// path comes back through `sample_color_bar` and its refusals.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorScale {
    pub strip: ColorBarStrip,
    /// In click order, not magnitude order: plenty of keys run high to low.
    pub ticks: [ColorScaleTick; 2],
    /// The same log axis the value axes have.
    pub log: bool,
    /// The edges of its bands, for a key drawn in bands: a color on it is worth a range, not a value.
    pub edges: Option<Vec<super::color_bands::KeyEdge>>,
}

/// Why a color scale cannot be used. Codes, not sentences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorScaleRefusal {
    /// The two ticks land on the same position along the key.
    TicksCoincide,
    /// The two ticks carry the same number, so the key would have no span.
    TicksEqualValue,
    /// A tick's value is not a finite number.
    TickNotANumber,
    /// A log key needs both labelled values strictly positive.
    LogNeedsPositive,
}

impl ColorScaleRefusal {
    pub fn code(self) -> &'static str {
        match self {
            Self::TicksCoincide => "ticks-coincide",
            Self::TicksEqualValue => "ticks-equal-value",
            Self::TickNotANumber => "tick-not-a-number",
            Self::LogNeedsPositive => "log-needs-positive",
        }
    }
}

/// How far apart, in pixels along the strip, two ticks must be to be two ticks. A DEGENERACY guard, not a
/// precision one: a coarse scale from two close labels is still a real answer.
pub const MIN_TICK_SEPARATION_PX: f64 = 1.0;

/// A value read off the key, with the interval it could not be told apart from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorValueBand {
    pub value: f64,
    /// The interval's ends, ordered low to high in VALUE, whichever way the key runs.
    pub low: f64,
    pub high: f64,
    /// How far off the ramp the queried color sat, in RGB units.
    pub distance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorValueReading {
    pub band: ColorValueBand,
    /// The reading's band reaches an END of the key. Where a clipped cell hides: a figure whose data runs past
    /// its key draws those cells in the extreme color, which matches the ramp exactly and reads back as the limit
    /// with total confidence. A cell legitimately at the limit reads the same way, and saying so is the only
    /// honest option.
    pub at_key_limit: bool,
    /// Other values the color is equally consistent with. Non-empty means AMBIGUOUS, not imprecise.
    pub rivals: Vec<ColorValueBand>,
}

fn strip_length_px(strip: &ColorBarStrip) -> f64 {
    let (dx, dy) = (strip.to.x - strip.from.x, strip.to.y - strip.from.y);
    (dx * dx + dy * dy).sqrt()
}

/// The model's own guard, at every entrance (the second tick entered, a project file loaded). None when usable.
pub fn check_color_scale(scale: &ColorScale) -> Option<ColorScaleRefusal> {
    let [a, b] = scale.ticks;
    if let Some(r) = check_color_scale_values(a.value, b.value, scale.log) {
        return Some(r);
    }
    let ta = position_on_strip(scale.strip.from, scale.strip.to, a.point);
    let tb = position_on_strip(scale.strip.from, scale.strip.to, b.point);
    let (Some(ta), Some(tb)) = (ta, tb) else { return Some(ColorScaleRefusal::TicksCoincide) };
    if (tb - ta).abs() * strip_length_px(&scale.strip) < MIN_TICK_SEPARATION_PX {
        return Some(ColorScaleRefusal::TicksCoincide);
    }
    None
}

/// The half of the check that needs only the two typed numbers, so the calibration walk can refuse before any
/// strip exists. The same rule from both places, never a second copy.
pub fn check_color_scale_values(a: f64, b: f64, log: bool) -> Option<ColorScaleRefusal> {
    if !a.is_finite() || !b.is_finite() {
        return Some(ColorScaleRefusal::TickNotANumber);
    }
    if a == b {
        return Some(ColorScaleRefusal::TicksEqualValue);
    }
    // A magnitude scale has no negative branch, and log(0) calibrates "successfully" to -Infinity.
    if log && !log_positive_endpoints_usable(Some(a), Some(b)) {
        return Some(ColorScaleRefusal::LogNeedsPositive);
    }
    None
}

/// The two ticks' positions on a scale `check_color_scale` accepted.
fn tick_params(scale: &ColorScale) -> (f64, f64) {
    let [a, b] = scale.ticks;
    let p = |pt| position_on_strip(scale.strip.from, scale.strip.to, pt).expect("checked");
    (p(a.point), p(b.point))
}

/// Where a VALUE sits along the key, the inverse of `value_at_position`. The third axis inverts like the other
/// two: editing a cell's value MOVES it along the key, exactly as editing y moves a point. None for an unusable
/// key, a non-finite value, or one a log key cannot represent.
pub fn position_at_value(scale: &ColorScale, value: f64) -> Option<f64> {
    if !value.is_finite() || check_color_scale(scale).is_some() {
        return None;
    }
    let [a, b] = scale.ticks;
    let (ta, tb) = tick_params(scale);
    if scale.log {
        if value <= 0.0 {
            return None;
        }
        let (la, lb) = (js::ln(a.value), js::ln(b.value));
        if lb == la {
            return None;
        }
        return Some(ta + ((js::ln(value) - la) / (lb - la)) * (tb - ta));
    }
    if b.value == a.value {
        return None;
    }
    Some(ta + ((value - a.value) / (b.value - a.value)) * (tb - ta))
}

/// THE KEY'S SCALE, and the only expression of it: what position `t` is worth given ticks at `ta`/`tb` worth
/// `va`/`vb`. Extracted so the key's calibrated extent can be shown before any strip is sampled without a
/// second copy of the formula.
///
/// It EXTRAPOLATES outside `ta..tb` on purpose: the labels are rarely at the ramp's ends. On a log key the
/// RESULT is checked too: two ticks a couple of pixels apart send the exponent off the end of a double, and a
/// flat 0 there is a number somebody could believe, so a non-finite or non-positive result is None.
pub fn value_at_param(t: f64, ta: f64, tb: f64, va: f64, vb: f64, log: bool) -> Option<f64> {
    if !t.is_finite() || !ta.is_finite() || !tb.is_finite() || tb == ta {
        return None;
    }
    let u = (t - ta) / (tb - ta);
    if log {
        if !(va > 0.0) || !(vb > 0.0) {
            return None;
        }
        let (la, lb) = (js::ln(va), js::ln(vb));
        let value = js::exp(la + u * (lb - la));
        return if value.is_finite() && value > 0.0 { Some(value) } else { None };
    }
    Some(va + u * (vb - va))
}

/// What a position along the key is worth. None for a scale `check_color_scale` refuses, or a non-finite `t`.
pub fn value_at_position(scale: &ColorScale, t: f64) -> Option<f64> {
    if !t.is_finite() || check_color_scale(scale).is_some() {
        return None;
    }
    let [a, b] = scale.ticks;
    let (ta, tb) = tick_params(scale);
    value_at_param(t, ta, tb, a.value, b.value, scale.log)
}

fn js_min2(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

fn js_max2(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// Read a color as a value on this key: what it is worth, the interval it cannot be told apart from, how far
/// off the ramp it sat, and any rival values. None when the scale is unusable, the strip too short to invert, or
/// the key cannot answer at this color (a log key whose exponent runs off a double).
pub fn read_color(scale: &ColorScale, rgb: Rgb) -> Option<ColorValueReading> {
    if check_color_scale(scale).is_some() {
        return None;
    }
    let reading = invert_color(&scale.strip.samples, rgb)?;
    // A band with any end the key cannot answer is no band (v2.9.1): no reading for the main band, and such a
    // rival is left out, never a band of 0 to 0.
    let band = |t: f64, t_low: f64, t_high: f64, distance: f64| {
        let value = value_at_position(scale, t)?;
        let (low_end, high_end) = (value_at_position(scale, t_low)?, value_at_position(scale, t_high)?);
        Some(ColorValueBand { value, low: js_min2(low_end, high_end), high: js_max2(low_end, high_end), distance })
    };
    let b = reading.band;
    let main = band(b.t, b.t_low, b.t_high, b.distance)?;
    let s = &scale.strip.samples;
    let (first, last) = (s[0].t, s[s.len() - 1].t);
    Some(ColorValueReading {
        band: main,
        at_key_limit: b.t_low <= first || b.t_high >= last,
        rivals: reading.rivals.iter().filter_map(|r| band(r.t, r.t_low, r.t_high, r.distance)).collect(),
    })
}
