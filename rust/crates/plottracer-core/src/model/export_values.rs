//! Rust port of `core/exportValues.ts`: the cells that go into an export for one captured point. Column headers
//! for an axes, and one point's values rounded to the figure's own resolution with dates rendered as text. Pure;
//! delimiters and layout belong to the exporters that call it.
//!
//! The TypeScript branches on the axes class; here an axes says how its row is laid out through
//! [`ExportableAxes::export_layout`], so a caller's own axes (or a test double) can take part as the TypeScript's
//! duck-typed ones do.

use super::dataset::PixelPoint;
use super::date_conversion::{format_date_number, MonthNames};
use super::export_precision::{half_pixel_resolution, round_to_resolution, PixelReadableAxes, PrecisionMode};
use super::plot_data_axes::AnyAxes;
use serde_json::Value;

/// A cell value; `Null` means "not measured" and is never turned into 0.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportValue {
    Text(String),
    Num(f64),
    Null,
}

/// How a row of values is laid out.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportLayout {
    /// The bar's label (read by its key, never invented), then the value.
    Bar,
    /// The first value is a time, rendered with this format when there is one.
    Recorder { time_format: Option<String> },
    /// Per dimension (X, Y): whether it is a date, and its format. A third value reads Y's, as the TypeScript's
    /// `isDate(i)` does.
    XY { is_date: [bool; 2], formats: [Option<String>; 2] },
    /// The values as they are.
    Plain,
}

pub trait ExportableAxes: PixelReadableAxes {
    fn get_axes_labels(&self) -> Vec<String>;
    fn export_layout(&self) -> ExportLayout {
        ExportLayout::Plain
    }
}

impl ExportableAxes for AnyAxes {
    fn get_axes_labels(&self) -> Vec<String> {
        self.as_axes().get_axes_labels()
    }
    fn export_layout(&self) -> ExportLayout {
        match self {
            AnyAxes::Bar(_) => ExportLayout::Bar,
            AnyAxes::CircularChartRecorder(a) => ExportLayout::Recorder { time_format: a.get_time_format().map(str::to_string) },
            AnyAxes::XY(a) => ExportLayout::XY {
                is_date: [a.is_date(0), a.is_date(1)],
                formats: [a.get_initial_date_format(0), a.get_initial_date_format(1)],
            },
            _ => ExportLayout::Plain,
        }
    }
}

/// The widest instant a JavaScript Date can hold, in milliseconds.
const MAX_DATE_MS: f64 = 8.64e15;

pub fn export_labels_for(axes: &dyn ExportableAxes) -> Vec<String> {
    axes.get_axes_labels()
}

/// Applies the format only to a number that is a valid Date instant; a missing format leaves the number as it is.
fn date_cell(value: Option<f64>, format: Option<&str>, names: &MonthNames) -> ExportValue {
    let Some(value) = value else { return ExportValue::Null };
    let Some(format) = format else { return ExportValue::Num(value) };
    if !value.is_finite() || value.abs() > MAX_DATE_MS {
        return ExportValue::Null;
    }
    ExportValue::Text(format_date_number(value, format, names))
}

fn rounded_values(axes: &dyn ExportableAxes, pixel: &PixelPoint, mode: PrecisionMode) -> Vec<f64> {
    let raw = axes.pixel_to_data(pixel.x, pixel.y);
    if mode == PrecisionMode::Full {
        return raw;
    }
    let resolution = half_pixel_resolution(axes, pixel.x, pixel.y);
    raw.iter()
        .enumerate()
        .map(|(i, &v)| if v.is_finite() { round_to_resolution(v, resolution.get(i).copied().unwrap_or(f64::NAN)) } else { v })
        .collect()
}

fn laid_out(axes: &dyn ExportableAxes, values: Vec<f64>, pixel: &PixelPoint, names: &MonthNames) -> Vec<ExportValue> {
    match axes.export_layout() {
        ExportLayout::Bar => {
            // An unlabeled bar exports an empty name rather than a made-up one.
            let label = match &pixel.metadata {
                super::dataset::PixelMetadata::Map(m) => match m.get("label") {
                    Some(Value::String(s)) => s.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            vec![ExportValue::Text(label), values.first().map_or(ExportValue::Null, |v| ExportValue::Num(*v))]
        }
        ExportLayout::Recorder { time_format } => {
            let mut out = vec![date_cell(values.first().copied(), time_format.as_deref(), names)];
            out.extend(values.iter().skip(1).map(|v| ExportValue::Num(*v)));
            out
        }
        ExportLayout::XY { is_date, formats } => values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let d = if i == 0 { 0 } else { 1 };
                if is_date[d] {
                    date_cell(Some(v), formats[d].as_deref(), names)
                } else {
                    ExportValue::Num(v)
                }
            })
            .collect(),
        ExportLayout::Plain => values.into_iter().map(ExportValue::Num).collect(),
    }
}

/// One point's export cells. `names` are the month names a `mmm`/`mmmm` date format prints (the host locale's in
/// the TypeScript). No NaN or infinity escapes: every exporter gets one "not measured" marker, `Null`.
pub fn value_at_pixel(axes: &dyn ExportableAxes, pixel: &PixelPoint, mode: PrecisionMode, names: &MonthNames) -> Vec<ExportValue> {
    laid_out(axes, rounded_values(axes, pixel, mode), pixel, names)
        .into_iter()
        .map(|c| match c {
            ExportValue::Num(v) if !v.is_finite() => ExportValue::Null,
            c => c,
        })
        .collect()
}
