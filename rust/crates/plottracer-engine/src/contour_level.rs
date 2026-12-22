//! Rust port of `engine/contourLevel.ts`: a contour line's LEVEL, the one value a contour series carries that an
//! XY series does not.
//!
//! A number on the series, not in its name: every library that draws contours from lines takes the level as a
//! number beside the vertices (R's `contourLines()`, matplotlib's `ContourSet`). Stored the way the error relation
//! is, one key in the series' own metadata, so typing a level and opening a file both pass `get_contour_level`.

use plottracer_core::model::calibration::CalValue;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_core::model::input_parser::{InputParser, Parsed};
use plottracer_core::model::math_functions::js;
use serde_json::{json, Value};

/// Where a level came from: typed, read from the line's own label (and accepted), read off the color key, or
/// interpolated from the levels around it. An interpolated level stays editable; the source is what lets the
/// screen show it as interpolated points are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContourLevelSource {
    Typed,
    Label,
    Key,
    Interpolated,
}

impl ContourLevelSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Typed => "typed",
            Self::Label => "label",
            Self::Key => "key",
            Self::Interpolated => "interpolated",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "typed" => Some(Self::Typed),
            "label" => Some(Self::Label),
            "key" => Some(Self::Key),
            "interpolated" => Some(Self::Interpolated),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContourLevel {
    pub value: f64,
    pub source: ContourLevelSource,
}

const CONTOUR_LEVEL_METADATA_KEY: &str = "contourLevel";

/// The level `dataset` carries, or None, also for anything a file holds that is not a finite number with a
/// known source.
pub fn get_contour_level(dataset: &Dataset) -> Option<ContourLevel> {
    let meta = dataset.get_metadata();
    let raw = meta.get(CONTOUR_LEVEL_METADATA_KEY)?.as_object()?;
    let value = raw.get("value")?.as_f64()?;
    let source = ContourLevelSource::parse(raw.get("source")?.as_str()?)?;
    Some(ContourLevel { value, source })
}

/// The refusal [`set_contour_level`] returns for a non-finite level.
pub const LEVEL_NOT_A_NUMBER: &str = "A contour level must be a number.";

/// Set (or, with None, clear) the level. Refuses anything but a finite number and returns the refusal to show.
pub fn set_contour_level(dataset: &mut Dataset, level: Option<ContourLevel>) -> Option<&'static str> {
    if let Some(l) = level {
        if !l.value.is_finite() {
            return Some(LEVEL_NOT_A_NUMBER);
        }
    }
    let mut meta = dataset.get_metadata();
    match level {
        Some(l) => {
            meta.insert(CONTOUR_LEVEL_METADATA_KEY.into(), json!({ "value": Value::from(l.value), "source": l.source.as_str() }));
        }
        None => {
            meta.remove(CONTOUR_LEVEL_METADATA_KEY);
        }
    }
    dataset.set_metadata(meta);
    None
}

/// A typed level, read by [`parse_contour_level`].
#[derive(Debug, Clone, PartialEq)]
pub enum TypedLevel {
    /// The field was blank: clear the level.
    Clear,
    Value(f64),
    /// The refusal to show; the level was not changed.
    Error(String),
}

/// A level as the user TYPED it, parsed the way every value in the app is (`model::input_parser`: the WHOLE string
/// must be a number, so "1,000" and "5 kJ" are refused), so the level field cannot read a number differently from
/// the calibration fields beside it. Dates and lists are refused. The clock only places a bare time on a day,
/// which cannot make a refused text a number, so a fixed UTC clock is used.
pub fn parse_contour_level(text: &str) -> TypedLevel {
    let t = js::trim(text);
    if t.is_empty() {
        return TypedLevel::Clear;
    }
    let mut ip = InputParser::new();
    let clock = Clock::new(0.0, &Utc);
    let v = ip.parse(Some(&CalValue::Str(t.to_string())), &clock);
    match v {
        Some(Parsed::Number(n)) if ip.is_valid && !ip.is_date && n.is_finite() => TypedLevel::Value(n),
        _ => TypedLevel::Error(format!("\"{t}\" is not a number - the level was not changed.")),
    }
}
