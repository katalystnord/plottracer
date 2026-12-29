//! Rust port of `core/plotDataAxes.ts`: how each axes type travels in a version 4 project file, the flags written
//! next to its calibration points, and how an entry is turned back into a calibrated axes. Writing and reading sit
//! side by side per type so the two directions are easy to check against each other.
//!
//! The axes classes carry a fixed display name (`Axes::name`); the name a project gives an axes is per instance,
//! so [`PlotAxes`] holds it beside the axes.
//!
//! Deviations from the TypeScript, all on damaged files: a non-string `name`, `rotationTime` or `unitString` (null
//! included) cannot be stored as it was read, since the Rust axes take text: the name and the rotation time are
//! converted with `String(v)`, a missing or non-string unit is absent. A `rotationDirection` other than
//! `clockwise` is read as anticlockwise (the TypeScript computes with it the same way, but writes the odd text
//! back). `isRotated` is coerced to a boolean. Spider and pie axes keep metadata that is not an object as it was
//! read in the TypeScript; here it reads as empty, as the other types read it. Calibration values other than numbers and text are read as absent.

use super::axes::bar::BarAxes;
use super::axes::circular_chart_recorder::{CircularChartRecorderAxes, RotationDirection, RotationTime};
use super::axes::image::ImageAxes;
use super::axes::map::MapAxes;
use super::axes::pie::PieAxes;
use super::axes::polar::PolarAxes;
use super::axes::spider::SpiderAxes;
use super::axes::ternary::TernaryAxes;
use super::axes::types::{Axes, AxesMetadata, PixelReadableAxes};
use super::axes::xy::XYAxes;
use super::calibration::{CalValue, Calibration};
use super::date_conversion::Clock;
use super::export_precision::DataMappableAxes;
use super::math_functions::js;
use super::plot_data_format::{
    iterate_or_empty, js_parse_int, js_string, js_truthy, missing, prop, real_finite, Json, ReadError,
};
use serde_json::Value;

/// Any of the nine axes types a project holds.
#[derive(Debug, Clone)]
pub enum AnyAxes {
    XY(XYAxes),
    Bar(BarAxes),
    Polar(PolarAxes),
    Ternary(TernaryAxes),
    Map(MapAxes),
    Image(ImageAxes),
    CircularChartRecorder(CircularChartRecorderAxes),
    Spider(SpiderAxes),
    Pie(PieAxes),
}

impl AnyAxes {
    pub fn as_axes(&self) -> &dyn Axes {
        match self {
            AnyAxes::XY(a) => a,
            AnyAxes::Bar(a) => a,
            AnyAxes::Polar(a) => a,
            AnyAxes::Ternary(a) => a,
            AnyAxes::Map(a) => a,
            AnyAxes::Image(a) => a,
            AnyAxes::CircularChartRecorder(a) => a,
            AnyAxes::Spider(a) => a,
            AnyAxes::Pie(a) => a,
        }
    }

    pub fn as_axes_mut(&mut self) -> &mut dyn Axes {
        match self {
            AnyAxes::XY(a) => a,
            AnyAxes::Bar(a) => a,
            AnyAxes::Polar(a) => a,
            AnyAxes::Ternary(a) => a,
            AnyAxes::Map(a) => a,
            AnyAxes::Image(a) => a,
            AnyAxes::CircularChartRecorder(a) => a,
            AnyAxes::Spider(a) => a,
            AnyAxes::Pie(a) => a,
        }
    }

    pub fn as_mappable(&self) -> &dyn DataMappableAxes {
        match self {
            AnyAxes::XY(a) => a,
            AnyAxes::Bar(a) => a,
            AnyAxes::Polar(a) => a,
            AnyAxes::Ternary(a) => a,
            AnyAxes::Map(a) => a,
            AnyAxes::Image(a) => a,
            AnyAxes::CircularChartRecorder(a) => a,
            AnyAxes::Spider(a) => a,
            AnyAxes::Pie(a) => a,
        }
    }

    pub fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        self.as_axes().pixel_to_data(px, py)
    }
}

impl PixelReadableAxes for AnyAxes {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        self.as_axes().pixel_to_data(px, py)
    }
}

impl DataMappableAxes for AnyAxes {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        self.as_mappable().data_to_pixel(x, y)
    }
}

/// An axes as a project holds it: the axes and the name the project gave it.
#[derive(Debug, Clone)]
pub struct PlotAxes {
    pub name: String,
    pub axes: AnyAxes,
}

impl PlotAxes {
    /// A new axes under its type's default name (`XY`, `Bar`, ...), as a freshly built TypeScript axes has.
    pub fn new(axes: AnyAxes) -> Self {
        PlotAxes { name: axes.as_axes().name().to_string(), axes }
    }
}

/// The `type` strings the loader builds; any other axes entry is skipped.
pub const DESERIALIZED_AXES_TYPES: [&str; 9] = [
    "XYAxes",
    "BarAxes",
    "PolarAxes",
    "TernaryAxes",
    "MapAxes",
    "SpiderAxes",
    "PieAxes",
    "ImageAxes",
    "CircularChartRecorderAxes",
];

pub fn axes_type_name(ax: &AnyAxes) -> &'static str {
    match ax {
        AnyAxes::XY(_) => "XYAxes",
        AnyAxes::Bar(_) => "BarAxes",
        AnyAxes::Polar(_) => "PolarAxes",
        AnyAxes::Ternary(_) => "TernaryAxes",
        AnyAxes::Map(_) => "MapAxes",
        AnyAxes::Image(_) => "ImageAxes",
        AnyAxes::CircularChartRecorder(_) => "CircularChartRecorderAxes",
        AnyAxes::Spider(_) => "SpiderAxes",
        AnyAxes::Pie(_) => "PieAxes",
    }
}

/// The type-specific flags, in the order they are written.
pub fn axes_flags(ax: &AnyAxes) -> Vec<(String, Json)> {
    let b = |k: &str, v: bool| (k.to_string(), Json::Bool(v));
    match ax {
        AnyAxes::XY(a) => {
            let mut flags = vec![b("isLogX", a.is_log_x()), b("isLogY", a.is_log_y()), b("noRotation", a.no_rotation())];
            // only where there is one: any other file is as it was
            flags.extend(["isBrokenX", "isBrokenY"].into_iter().zip(a.is_broken()).filter(|k| k.1).map(|(k, v)| b(k, v)));
            flags
        }
        AnyAxes::Bar(a) => [
            b("isLog", a.is_log()),
            b("isRotated", a.is_rotated()),
            b("hasBaseline", a.has_declared_baseline()),
            ("baselineValue".into(), Json::Num(a.get_baseline_value())),
            b("isStacked", a.is_stacked()),
            b("candlesFlipped", a.candles_flipped()),
        ]
        .into_iter()
        .chain(a.is_broken().then(|| b("isBroken", true)))
        .collect(),
        AnyAxes::Polar(a) => vec![
            b("isDegrees", a.angles_in_degrees()),
            b("isClockwise", a.angles_run_clockwise()),
            b("isLog", a.radius_is_log()),
            b("isCircular", a.is_circular_plot()),
        ],
        AnyAxes::Ternary(a) => vec![b("isRange100", a.sums_to_hundred())],
        AnyAxes::Map(a) => vec![
            ("scaleLength".into(), Json::Num(a.scale_bar_length())),
            ("unitString".into(), a.get_units().map_or(Json::Undefined, |u| Json::Str(u.to_string()))),
            ("originLocation".into(), Json::Str(a.origin_corner().as_str().into())),
            ("imageHeight".into(), Json::Num(a.picture_height())),
        ],
        AnyAxes::CircularChartRecorder(a) => vec![
            ("startTime".into(), a.start_text().map_or(Json::Null, |s| Json::Str(s.to_string()))),
            ("rotationTime".into(), Json::Str(a.turn_period().as_str().to_string())),
            (
                "rotationDirection".into(),
                Json::Str(
                    if a.turn_direction() == RotationDirection::Clockwise { "clockwise" } else { "anticlockwise" }
                        .into(),
                ),
            ),
        ],
        AnyAxes::Spider(a) => vec![b("isLog", a.is_log())],
        AnyAxes::Image(_) | AnyAxes::Pie(_) => Vec::new(),
    }
}

/// A calibration value as written: a number, a text, or null.
pub fn cal_value_json(v: &Option<CalValue>) -> Json {
    match v {
        None => Json::Null,
        Some(CalValue::Num(n)) => Json::Num(*n),
        Some(CalValue::Str(s)) => Json::Str(s.clone()),
    }
}

/// The calibration points of an axes as written to the file. An axes that holds no calibration at all (never
/// calibrated) writes an empty list rather than failing the whole save.
pub fn calibration_points_of(ax: &AnyAxes) -> Vec<Json> {
    let Some(cal) = ax.as_axes().calibration() else { return Vec::new() };
    (0..cal.get_count() as i64)
        .filter_map(|i| cal.get_point(i))
        .map(|p| {
            Json::Obj(vec![
                ("px".into(), Json::Num(p.px)),
                ("py".into(), Json::Num(p.py)),
                ("dx".into(), cal_value_json(&p.dx)),
                ("dy".into(), cal_value_json(&p.dy)),
                ("dz".into(), cal_value_json(&p.dz)),
            ])
        })
        .collect()
}

/// A calibration value read from a file: numbers and text are kept as they are, anything else is absent.
fn cal_value(v: Option<&Value>) -> Option<CalValue> {
    match v {
        Some(Value::Number(n)) => Some(CalValue::Num(n.as_f64().unwrap_or(f64::NAN))),
        Some(Value::String(s)) => Some(CalValue::Str(s.clone())),
        _ => None,
    }
}

/// A pixel coordinate read from a file. The TypeScript stores whatever is there; a non-number is NaN here.
fn coordinate(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// A calibration of `dims` slots from a file's point list (missing reads as none). Fails on a list that is not
/// iterable or an entry that is null, as the TypeScript throws there.
pub fn calibration_from(points: Option<&Value>, dims: usize) -> Result<Calibration, ReadError> {
    let mut cal = Calibration::new(Some(dims));
    for p in iterate_or_empty(points)? {
        let p = Some(&p);
        cal.add_point(
            coordinate(prop(p, "px")?),
            coordinate(prop(p, "py")?),
            cal_value(prop(p, "dx")?),
            cal_value(prop(p, "dy")?),
            cal_value(prop(p, "dz")?),
        );
    }
    Ok(cal)
}

fn number_or(v: Option<&Value>, fallback: f64) -> f64 {
    real_finite(v).unwrap_or(fallback)
}

/// A value read as text, or None when it is not text.
fn text(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}

/// Builds and calibrates one axes from a version 4 entry, or None for a type the loader does not know. A refused
/// calibration still yields the axes (it keeps its points), so nothing the user clicked is lost. `clock` places a
/// bare-time calibration value on today's date.
pub fn axes_from_entry(e: &Value, clock: &Clock) -> Result<Option<PlotAxes>, ReadError> {
    let e = Some(e);
    let ty = prop(e, "type")?;
    let ty = text(ty).unwrap_or("");
    let dims = if ty == "TernaryAxes" || ty == "SpiderAxes" { 3 } else { 2 };
    let flag = |k: &str| -> Result<bool, ReadError> { Ok(js_truthy(prop(e, k)?)) };
    let cal = || calibration_from(prop(e, "calibrationPoints").ok().flatten(), dims);
    let axes = match ty {
        "XYAxes" => {
            let mut a = XYAxes::new();
            a.set_broken(flag("isBrokenX")?, flag("isBrokenY")?);
            a.calibrate(&cal()?, flag("isLogX")?, flag("isLogY")?, flag("noRotation")?, clock);
            AnyAxes::XY(a)
        }
        "BarAxes" => {
            let mut a = BarAxes::new();
            a.set_broken(flag("isBroken")?);
            a.calibrate(&cal()?, flag("isLog")?, flag("isRotated")?);
            let has = prop(e, "hasBaseline")?;
            let declared = if missing(has) { true } else { js_truthy(has) };
            a.set_baseline(declared, number_or(prop(e, "baselineValue")?, 0.0));
            a.set_stacked(flag("isStacked")?);
            a.set_candles_flipped(flag("candlesFlipped")?);
            AnyAxes::Bar(a)
        }
        "PolarAxes" => {
            let mut a = PolarAxes::new();
            // Every file from before the flag, WebPlotDigitizer's included, is circular.
            let circular = match prop(e, "isCircular")? {
                None => true,
                v => js_truthy(v),
            };
            a.calibrate(&cal()?, flag("isDegrees")?, flag("isClockwise")?, flag("isLog")?, circular);
            AnyAxes::Polar(a)
        }
        "TernaryAxes" => {
            let mut a = TernaryAxes::new();
            a.calibrate(&cal()?, flag("isRange100")?);
            AnyAxes::Ternary(a)
        }
        "MapAxes" => {
            let mut a = MapAxes::new();
            let origin = match prop(e, "originLocation")? {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.as_str()),
                // Not an origin name: stored as top-left and refused, as the TypeScript does.
                Some(_) => Some(""),
            };
            let height = prop(e, "imageHeight")?;
            let height = if missing(height) { 0.0 } else { js_parse_int(&js_string(height)) };
            let length = match prop(e, "scaleLength")? {
                Some(Value::Number(n)) => CalValue::Num(n.as_f64().unwrap_or(f64::NAN)),
                v => CalValue::Str(js_string(v)),
            };
            a.calibrate(&cal()?, &length, text(prop(e, "unitString")?), origin, &CalValue::Num(height));
            AnyAxes::Map(a)
        }
        "SpiderAxes" => {
            let mut a = SpiderAxes::new();
            a.calibrate(&cal()?, flag("isLog")?);
            AnyAxes::Spider(a)
        }
        "PieAxes" => {
            let mut a = PieAxes::new();
            let meta = prop(e, "metadata")?;
            let meta_of = |k: &str| if missing(meta) { None } else { prop(meta, k).ok().flatten() };
            let or = |v: Option<&Value>, d: &str| if missing(v) { d.to_string() } else { js_string(v) };
            let total = js::parse_float(&or(meta_of("pieTotal"), "100"));
            let sweep = js::parse_float(&or(meta_of("pieSweep"), "360"));
            let tilted = or(meta_of("pieTilted"), "false") == "true";
            a.calibrate(&cal()?, total, sweep, tilted);
            if let Some(tip) = crate::model::axes::pie::meeting_from_text(&or(meta_of("pieMeets"), "0")).filter(|_| tilted) {
                a.set_meeting(tip);
            }
            AnyAxes::Pie(a)
        }
        "ImageAxes" => {
            let mut a = ImageAxes::new();
            a.calibrate();
            AnyAxes::Image(a)
        }
        "CircularChartRecorderAxes" => {
            let mut a = CircularChartRecorderAxes::new();
            let time = match prop(e, "rotationTime")? {
                v if missing(v) => RotationTime::Week,
                v => RotationTime::parse(&js_string(v)),
            };
            let direction = match text(prop(e, "rotationDirection")?) {
                Some("clockwise") => RotationDirection::Clockwise,
                _ => RotationDirection::Anticlockwise,
            };
            a.calibrate(&cal()?, text(prop(e, "startTime")?), time, direction, clock);
            AnyAxes::CircularChartRecorder(a)
        }
        _ => return Ok(None),
    };
    let mut ax = PlotAxes::new(axes);
    let name = prop(e, "name")?;
    ax.name = text(name).map_or_else(|| js_string(name), str::to_string);
    if let Some(meta) = prop(e, "metadata")? {
        let copy: AxesMetadata = match meta {
            Value::Object(m) => m.clone(),
            _ => AxesMetadata::new(),
        };
        ax.axes.as_axes_mut().set_metadata(&copy);
    }
    Ok(Some(ax))
}
