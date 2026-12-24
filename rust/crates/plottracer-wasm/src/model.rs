//! Bindings for core/'s pure functions: mathFunctions, dateConversion and inputParser.
//!
//! The host's time zone and clock cross as a `Zone` (a JavaScript object whose `offset(ms)` answers
//! `-new Date(ms).getTimezoneOffset()`, minutes east of UTC) and `now` (`Date.now()`), so the Rust reads dates
//! exactly as the TypeScript does in whatever zone the process runs in. The locale's month names cross as two
//! lists of twelve.

use crate::check;
use plottracer_core::model::calibration::CalValue;
use plottracer_core::model::date_conversion::{self as dc, Clock, MonthNames, TimeZone};
use plottracer_core::model::input_parser::{InputParser as CoreParser, Parsed};
use plottracer_core::model::math_functions::{self as mfn, mat, Circle, Ellipse, Vec2};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// The host's time zone: `offset(ms)` is the offset in effect at that UTC instant, in minutes east of UTC.
    pub type Zone;
    #[wasm_bindgen(method)]
    pub fn offset(this: &Zone, ms: f64) -> f64;
}

struct JsZone<'a>(&'a Zone);

impl TimeZone for JsZone<'_> {
    fn offset_ms(&self, utc_ms: f64) -> f64 {
        self.0.offset(utc_ms) * 60_000.0
    }
}

fn arr4(m: &[f64]) -> Result<[f64; 4], JsError> {
    check::first(m, "matrix")
}

fn arr2(v: &[f64]) -> Result<[f64; 2], JsError> {
    check::first(v, "vector")
}

fn vec2s(xy: &[f64]) -> Vec<Vec2> {
    xy.chunks_exact(2).map(|p| [p[0], p[1]]).collect()
}

#[wasm_bindgen(js_name = taninverse)]
pub fn angle_of(y: f64, x: f64) -> f64 {
    mfn::angle_of(y, x)
}

#[wasm_bindgen(js_name = sqDist2d)]
pub fn distance_squared(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    mfn::distance_squared(x1, y1, x2, y2)
}

#[wasm_bindgen(js_name = dist2d)]
pub fn distance_between(x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    mfn::distance_between(x1, y1, x2, y2)
}

#[wasm_bindgen(js_name = matDet2x2)]
pub fn mat_det2x2(m: &[f64]) -> Result<f64, JsError> {
    Ok(mat::mat2_det(arr4(m)?))
}

#[wasm_bindgen(js_name = matInv2x2)]
pub fn mat_inv2x2(m: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(mat::mat2_inverse(arr4(m)?).to_vec())
}

#[wasm_bindgen(js_name = matMult2x2)]
pub fn mat_mult2x2(a: &[f64], b: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(mat::mat2_product(arr4(a)?, arr4(b)?).to_vec())
}

#[wasm_bindgen(js_name = matMult2x2Vec)]
pub fn mat_mult2x2_vec(m: &[f64], v: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(mat::mat2_times_vec(arr4(m)?, arr2(v)?).to_vec())
}

#[wasm_bindgen(js_name = matMultVec2x2)]
pub fn mat_mult_vec2x2(v: &[f64], m: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(mat::vec_times_mat2(arr2(v)?, arr4(m)?).to_vec())
}

fn circle_flat(c: Circle) -> Vec<f64> {
    vec![c.x0, c.y0, c.radius]
}

/// `getCircleFrom3Pts`: three points flat; `[x0, y0, radius]`.
#[wasm_bindgen(js_name = getCircleFrom3Pts)]
pub fn circle_through(xy: &[f64]) -> Result<Vec<f64>, JsError> {
    let xy: [f64; 6] = check::first(xy, "three points")?;
    Ok(circle_flat(mfn::circle_through([[xy[0], xy[1]], [xy[2], xy[3]], [xy[4], xy[5]]])))
}

/// `fitCircle`: `[x0, y0, radius]`, or empty for null.
#[wasm_bindgen(js_name = fitCircle)]
pub fn fit_circle(xy: &[f64]) -> Vec<f64> {
    mfn::fit_circle(&vec2s(xy)).map_or(vec![], circle_flat)
}

/// `fitEllipse`: `[x0, y0, ax, ay, bx, by]`, or empty for null.
#[wasm_bindgen(js_name = fitEllipse)]
pub fn fit_ellipse(xy: &[f64]) -> Vec<f64> {
    mfn::fit_ellipse(&vec2s(xy)).map_or(vec![], |e: Ellipse| vec![e.x0, e.y0, e.ax, e.ay, e.bx, e.by])
}

#[wasm_bindgen(js_name = circleFitResidual)]
pub fn circle_fit_residual(xy: &[f64], x0: f64, y0: f64, radius: f64) -> f64 {
    mfn::circle_fit_residual(&vec2s(xy), &Circle { x0, y0, radius })
}

#[wasm_bindgen(js_name = normalizeAngleDeg)]
pub fn wrap_degrees(angle_deg: f64) -> f64 {
    mfn::wrap_degrees(angle_deg)
}

#[wasm_bindgen(js_name = sineBetween)]
pub fn sine_between(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    mfn::sine_between(ax, ay, bx, by)
}

/// `dateConversion.parse` of `String(input)`: one number, or empty for null.
#[wasm_bindgen(js_name = parseDate)]
pub fn parse_date(text: &str, now: f64, zone: &Zone) -> Vec<f64> {
    let z = JsZone(zone);
    dc::parse(text, &Clock::new(now, &z)).map_or(vec![], |t| vec![t])
}

#[wasm_bindgen(js_name = getFormatString)]
pub fn date_format_of(date_string: &str) -> String {
    dc::date_format_of(date_string)
}

/// `formatDateNumber`, with the locale's long and short month names.
#[wasm_bindgen(js_name = formatDateNumber)]
pub fn date_text(date_number: f64, format_string: &str, long: Vec<String>, short: Vec<String>) -> Result<String, JsError> {
    let l: [String; 12] = check::first(&long, "month names")?;
    let s: [String; 12] = check::first(&short, "short month names")?;
    Ok(dc::date_text(date_number, format_string, &MonthNames { long: l.each_ref().map(String::as_str), short: s.each_ref().map(String::as_str) }))
}

/// `InputParser`: the state the TypeScript class keeps, and its `parse`.
#[wasm_bindgen]
pub struct InputParser {
    inner: CoreParser,
}

impl Default for InputParser {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl InputParser {
    #[wasm_bindgen(constructor)]
    pub fn new() -> InputParser {
        InputParser { inner: CoreParser::new() }
    }
    #[wasm_bindgen(getter, js_name = isValid)]
    pub fn is_valid(&self) -> bool {
        self.inner.is_valid
    }
    #[wasm_bindgen(getter, js_name = isDate)]
    pub fn is_date(&self) -> bool {
        self.inner.is_date
    }
    #[wasm_bindgen(getter, js_name = isArray)]
    pub fn is_array(&self) -> bool {
        self.inner.is_array
    }
    #[wasm_bindgen(getter)]
    pub fn formatting(&self) -> Option<String> {
        self.inner.formatting.clone()
    }

    /// Parse a string (`text` defined) or a number (`text` undefined), or nothing at all (`absent`). Answers the
    /// kind (0 null, 1 a number, 2 numbers, 3 date strings) and the value through `numbers` and `strings`.
    #[wasm_bindgen(js_name = parseValue)]
    pub fn parse_value(&mut self, absent: bool, text: Option<String>, num: f64, now: f64, zone: &Zone) -> ParsedValue {
        let z = JsZone(zone);
        let clock = Clock::new(now, &z);
        let input = if absent { None } else { Some(text.map_or(CalValue::Num(num), CalValue::Str)) };
        match self.inner.parse(input.as_ref(), &clock) {
            None => ParsedValue { kind: 0, numbers: vec![], strings: vec![] },
            Some(Parsed::Number(n)) => ParsedValue { kind: 1, numbers: vec![n], strings: vec![] },
            Some(Parsed::Numbers(ns)) => ParsedValue { kind: 2, numbers: ns, strings: vec![] },
            Some(Parsed::Dates(ds)) => ParsedValue { kind: 3, numbers: vec![], strings: ds },
        }
    }
}

/// What `InputParser.parseValue` read.
#[wasm_bindgen]
pub struct ParsedValue {
    kind: u8,
    numbers: Vec<f64>,
    strings: Vec<String>,
}

#[wasm_bindgen]
impl ParsedValue {
    #[wasm_bindgen(getter)]
    pub fn kind(&self) -> u8 {
        self.kind
    }
    #[wasm_bindgen(getter)]
    pub fn numbers(&self) -> Vec<f64> {
        self.numbers.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn strings(&self) -> Vec<String> {
        self.strings.clone()
    }
}
