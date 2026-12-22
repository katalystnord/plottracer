//! Rust port of `core/plotDataReadV3.ts`: WebPlotDigitizer's legacy version 3 project files (the `{ "wpd": ... }`
//! envelope): one axes at most, its data series, and the distance and angle measurements. Interoperability at the
//! file level only.
//!
//! Deviation on damaged files: a series name that is not text is converted with `String(v)`, since a dataset's
//! name is text here.

use super::axes::bar::BarAxes;
use super::axes::image::ImageAxes;
use super::axes::map::MapAxes;
use super::axes::polar::PolarAxes;
use super::axes::ternary::TernaryAxes;
use super::axes::xy::XYAxes;
use super::calibration::CalValue;
use super::connected_points::ConnectedPoints;
use super::dataset::{Dataset, PixelMetadata};
use super::date_conversion::Clock;
use super::plot_data::PlotData;
use super::plot_data_axes::{calibration_from, AnyAxes, PlotAxes};
use super::plot_data_format::{iterate, iterate_or_empty, js_string, js_truthy, missing, prop, real_finite, ReadError};
use serde_json::{Map, Value};

/// The single axes a version 3 file describes, or None for a type this format did not have (its series still
/// load, bound to nothing).
fn legacy_axes(wpd: Option<&Value>, ty: &str, clock: &Clock) -> Result<Option<AnyAxes>, ReadError> {
    let params = prop(wpd, "axesParameters")?;
    let param = |k: &str| if missing(params) { None } else { prop(params, k).ok().flatten() };
    let cal = |dims: usize| calibration_from(prop(wpd, "calibration").ok().flatten(), dims);
    Ok(Some(match ty {
        "XYAxes" => {
            let mut a = XYAxes::new();
            a.calibrate(&cal(2)?, js_truthy(param("isLogX")), js_truthy(param("isLogY")), false, clock);
            AnyAxes::XY(a)
        }
        "BarAxes" => {
            let mut a = BarAxes::new();
            a.calibrate(&cal(2)?, js_truthy(param("isLog")), false);
            AnyAxes::Bar(a)
        }
        "PolarAxes" => {
            let mut a = PolarAxes::new();
            a.calibrate(&cal(2)?, js_truthy(param("isDegrees")), js_truthy(param("isClockwise")), false, true);
            AnyAxes::Polar(a)
        }
        "TernaryAxes" => {
            let mut a = TernaryAxes::new();
            a.calibrate(&cal(3)?, js_truthy(param("isRange100")));
            AnyAxes::Ternary(a)
        }
        "MapAxes" => {
            let mut a = MapAxes::new();
            let length = match param("scaleLength") {
                Some(Value::Number(n)) => CalValue::Num(n.as_f64().unwrap_or(f64::NAN)),
                v => CalValue::Str(js_string(v)),
            };
            a.calibrate(&cal(2)?, &length, param("unitString").and_then(Value::as_str), Some("top-left"), &CalValue::Num(0.0));
            AnyAxes::Map(a)
        }
        "ImageAxes" => {
            let mut a = ImageAxes::new();
            a.calibrate();
            AnyAxes::Image(a)
        }
        _ => return Ok(None),
    }))
}

/// A connection list for a measurement: numbers as they are, anything else (null, from a NaN) as NaN.
pub(crate) fn connection(c: &Value) -> Vec<f64> {
    match c {
        Value::Array(a) => a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect(),
        _ => Vec::new(),
    }
}

/// `Ok(false)` when the file cannot be read; `Err` where the TypeScript throws (a missing required part), which
/// the caller also reports as false.
pub fn read_version3(plot: &mut PlotData, wpd: &Value, clock: &Clock) -> Result<bool, ReadError> {
    let wpd = Some(wpd);
    let axes_type = prop(wpd, "axesType")?;
    if missing(axes_type) {
        return Ok(true);
    }
    let ty = axes_type.and_then(Value::as_str).unwrap_or("");
    if ty != "ImageAxes" && (missing(prop(wpd, "calibration")?) || missing(prop(wpd, "axesParameters")?)) {
        return Ok(false);
    }

    let axes = legacy_axes(wpd, ty, clock)?;
    let axes_id = axes.map(|a| plot.add_axes(PlotAxes::new(a)));
    let is_map = axes_id.and_then(|id| plot.axes(id)).is_some_and(|a| matches!(a.axes, AnyAxes::Map(_)));

    for series in iterate_or_empty(prop(wpd, "dataSeries")?)? {
        let series = Some(&series);
        let mut ds = Dataset::new(None);
        let name = prop(series, "name")?;
        ds.name = name.and_then(Value::as_str).map_or_else(|| js_string(name), str::to_string);
        let Some(Value::Array(raw_keys)) = prop(series, "metadataKeys")? else { return Err(ReadError) };
        let mut keys = Vec::with_capacity(raw_keys.len());
        for k in raw_keys {
            // `k.toLowerCase()` throws on anything but text.
            keys.push(k.as_str().ok_or(ReadError)?.to_lowercase());
        }
        let first_key = keys.first().cloned();
        if first_key.is_some() {
            ds.set_metadata_keys(keys);
        }
        for p in iterate(prop(series, "data")?)? {
            let p = Some(&p);
            let (Some(x), Some(y)) = (real_finite(prop(p, "x")?), real_finite(prop(p, "y")?)) else { continue };
            match &first_key {
                None => {
                    ds.add_pixel(x, y, PixelMetadata::Absent);
                }
                Some(key) => {
                    // Only the first key and value were ever meaningful in this format. An undefined value leaves
                    // the key out, as JSON does.
                    let mut m = Map::new();
                    if let Some(Value::Array(meta)) = prop(p, "metadata")? {
                        if let Some(v) = meta.first() {
                            m.insert(key.clone(), v.clone());
                        }
                    }
                    ds.add_pixel(x, y, PixelMetadata::Map(m));
                }
            }
        }
        let id = plot.add_dataset(ds);
        plot.set_axes_for_dataset(id, axes_id);
    }

    let distances = prop(wpd, "distanceMeasurementData")?;
    if !missing(distances) {
        let mut ms = ConnectedPoints::distance();
        for c in iterate(distances)? {
            ms.add_connection(connection(&c));
        }
        let id = plot.add_measurement(ms, false);
        if is_map {
            plot.set_axes_for_measurement(id, axes_id);
        }
    }
    let angles = prop(wpd, "angleMeasurementData")?;
    if !missing(angles) {
        let mut ms = ConnectedPoints::angle();
        for c in iterate(angles)? {
            ms.add_connection(connection(&c));
        }
        plot.add_measurement(ms, false);
    }
    Ok(true)
}
