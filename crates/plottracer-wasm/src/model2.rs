//! Bindings for exportPrecision, barInterval, measurementValues, heatmapLabels and axes/logScale. An axes object
//! crosses as `marshal::Axes2` (its pixelToData and dataToPixel as callbacks).

use crate::check;
use crate::marshal::Axes2;
use plottracer_core::model::axes::log_scale;
use plottracer_core::model::bar_interval::{self as bi, BarEnd, BarInterval};
use plottracer_core::model::export_precision::{self as ep, DataMappableAxes, PixelReadableAxes, PrecisionMode};
use plottracer_core::model::heatmap_labels as hl;
use plottracer_core::model::measurement_values::{self as mv, MeasureContext, MeasureScale, MeasureTool, Point2D};
use wasm_bindgen::prelude::*;

struct JsAxes<'a>(&'a Axes2);

impl PixelReadableAxes for JsAxes<'_> {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        self.0.to_data(px, py)
    }
}

impl DataMappableAxes for JsAxes<'_> {
    fn data_to_pixel(&self, x: f64, y: f64) -> (f64, f64) {
        let p = self.0.to_pixel(x, y);
        (p.first().copied().unwrap_or(f64::NAN), p.get(1).copied().unwrap_or(f64::NAN))
    }
}

#[wasm_bindgen(js_name = halfPixelResolution)]
pub fn half_pixel_resolution(axes: &Axes2, px: f64, py: f64) -> Vec<f64> {
    ep::half_pixel_resolution(&JsAxes(axes), px, py)
}

#[wasm_bindgen(js_name = roundToResolution)]
pub fn round_to_resolution(v: f64, half_step: f64) -> f64 {
    ep::round_to_resolution(v, half_step)
}

#[wasm_bindgen(js_name = resolutionAtData)]
pub fn resolution_at_data(axes: &Axes2, coords: &[f64]) -> Vec<f64> {
    ep::resolution_at_data(&JsAxes(axes), coords)
}

/// A rounder's `scalarAt` (`full` for `FULL_PRECISION_ROUNDER`, else `makeRounder(axes, 'auto')`).
#[wasm_bindgen(js_name = rounderScalarAt)]
pub fn rounder_scalar_at(axes: &Axes2, full: bool, value: f64, coords: &[f64], dim: usize) -> f64 {
    let a = JsAxes(axes);
    ep::make_rounder(&a, if full { PrecisionMode::Full } else { PrecisionMode::Auto }).scalar_at(value, coords, dim)
}

/// A rounder's `at`, as `rounderScalarAt`.
#[wasm_bindgen(js_name = rounderAt)]
pub fn rounder_at(axes: &Axes2, full: bool, coords: &[f64], dim: usize) -> f64 {
    let a = JsAxes(axes);
    ep::make_rounder(&a, if full { PrecisionMode::Full } else { PrecisionMode::Auto }).at(coords, dim)
}

#[wasm_bindgen(js_name = nearEndIsFirst)]
pub fn near_end_is_first(v1: f64, v2: f64, baseline: f64) -> bool {
    bi::near_end_is_first(v1, v2, baseline)
}

fn interval_flat(r: Option<BarInterval>) -> Vec<f64> {
    r.map_or(vec![], |r| vec![r.min, r.max, r.near, r.far, if r.on_baseline { 1.0 } else { 0.0 }])
}

/// `barInterval`: `[min, max, near, far, onBaseline]`, or empty for null.
#[wasm_bindgen(js_name = barInterval)]
pub fn bar_interval(v1: f64, v2: f64, baseline: f64, resolution: f64) -> Vec<f64> {
    interval_flat(bi::bar_interval(v1, v2, baseline, resolution))
}

/// `barSeating`: the two ends as `[value, px, py]`; answered as `barInterval`.
#[wasm_bindgen(js_name = barSeating)]
pub fn bar_seating(a: &[f64], b: &[f64], baseline: f64, axes: &Axes2) -> Result<Vec<f64>, JsError> {
    let end = |e: &[f64]| check::first(e, "bar's end").map(|[value, px, py]| BarEnd { value, px, py });
    Ok(interval_flat(bi::bar_seating(end(a)?, end(b)?, baseline, &JsAxes(axes))))
}

fn tool(s: &str) -> Result<MeasureTool, JsError> {
    MeasureTool::parse(s).ok_or_else(|| JsError::new(&format!("not a measure tool: {s}")))
}

fn points(xy: &[f64]) -> Vec<Point2D> {
    xy.chunks_exact(2).map(|p| Point2D { x: p[0], y: p[1] }).collect()
}

/// `measurementValue`'s answer: its fields, values and unit, or none.
#[wasm_bindgen]
pub struct Measured {
    some: bool,
    fields: Vec<String>,
    values: Vec<f64>,
    unit: String,
}

#[wasm_bindgen]
impl Measured {
    #[wasm_bindgen(getter)]
    pub fn some(&self) -> bool {
        self.some
    }
    #[wasm_bindgen(getter)]
    pub fn fields(&self) -> Vec<String> {
        self.fields.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn values(&self) -> Vec<f64> {
        self.values.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn unit(&self) -> String {
        self.unit.clone()
    }
}

/// `measurementValue`: the scale as `unitPerPx` and `unit` (`unit` undefined for no scale), the axes when given.
#[wasm_bindgen(js_name = measurementValue)]
pub fn measurement_value(t: &str, xy: &[f64], unit_per_px: f64, unit: Option<String>, axes: Option<Axes2>) -> Result<Measured, JsError> {
    let scale = unit.map(|unit| MeasureScale { unit_per_px, unit });
    let map = axes.as_ref().map(|a| move |x: f64, y: f64| a.to_data(x, y));
    let ctx = MeasureContext { scale: scale.as_ref(), axes: map.as_ref().map(|m| m as &dyn mv::PixelToData) };
    Ok(match mv::measurement_value(tool(t)?, &points(xy), ctx) {
        Some(v) => Measured { some: true, fields: v.fields, values: v.values, unit: v.unit },
        None => Measured { some: false, fields: vec![], values: vec![], unit: String::new() },
    })
}

/// `slopeDeltas`: `[dx, dy]`, or empty for null.
#[wasm_bindgen(js_name = slopeDeltas)]
pub fn slope_deltas(xy: &[f64], axes: Option<Axes2>) -> Vec<f64> {
    let map = axes.as_ref().map(|a| move |x: f64, y: f64| a.to_data(x, y));
    mv::slope_deltas(&points(xy), map.as_ref().map(|m| m as &dyn mv::PixelToData)).map_or(vec![], |(dx, dy)| vec![dx, dy])
}

/// `measurementPixelValue`: one number, or empty for null.
#[wasm_bindgen(js_name = measurementPixelValue)]
pub fn measurement_pixel_value(t: &str, xy: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(mv::measurement_pixel_value(tool(t)?, &points(xy)).map_or(vec![], |v| vec![v]))
}

#[wasm_bindgen(js_name = parseLabelList)]
pub fn parse_label_list(text: &str) -> Vec<String> {
    hl::parse_label_list(text)
}

#[wasm_bindgen(js_name = formatLabelList)]
pub fn format_label_list(labels: Vec<String>) -> String {
    hl::format_label_list(&labels)
}

#[wasm_bindgen(js_name = labelAt)]
pub fn label_at(labels: Vec<String>, index: f64) -> String {
    hl::label_at(&labels, index)
}

#[wasm_bindgen(js_name = reindexLabels)]
pub fn reindex_labels(labels: Vec<String>, cell_count: f64, reversed: bool) -> Result<Vec<String>, JsError> {
    check::room::<String>(cell_count, "labels")?;
    Ok(hl::reindex_labels(&labels, cell_count, reversed))
}

#[wasm_bindgen(js_name = labelCoverage)]
pub fn label_coverage(labels: Vec<String>, cell_count: f64) -> String {
    hl::label_coverage(&labels, cell_count)
}

#[wasm_bindgen(js_name = logEndpointsUsable)]
pub fn log_endpoints_usable(a: Option<f64>, b: Option<f64>) -> bool {
    log_scale::log_endpoints_usable(a, b)
}

#[wasm_bindgen(js_name = logPositiveEndpointsUsable)]
pub fn log_positive_endpoints_usable(a: Option<f64>, b: Option<f64>) -> bool {
    log_scale::log_positive_endpoints_usable(a, b)
}

/// A measurement container (`ConnectedPoints` and its three subclasses, which differ only in connectivity).
#[wasm_bindgen]
pub struct ConnectedPoints {
    inner: plottracer_core::model::connected_points::ConnectedPoints,
}

#[wasm_bindgen]
impl ConnectedPoints {
    #[wasm_bindgen(constructor)]
    pub fn new(connectivity: i32) -> ConnectedPoints {
        ConnectedPoints { inner: plottracer_core::model::connected_points::ConnectedPoints::new(connectivity) }
    }
    #[wasm_bindgen(getter)]
    pub fn connectivity(&self) -> i32 {
        self.inner.connectivity()
    }
    #[wasm_bindgen(js_name = addConnection)]
    pub fn add_connection(&mut self, plist: Vec<f64>) {
        self.inner.add_connection(plist);
    }
    /// The connection, or undefined; a fractional index finds none, as the TypeScript's integer test.
    #[wasm_bindgen(js_name = getConnectionAt)]
    pub fn connection_points(&self, index: f64) -> Option<Vec<f64>> {
        if index.fract() != 0.0 || !index.is_finite() {
            return None;
        }
        self.inner.connection_points(index as i64).map(|c| c.to_vec())
    }
    #[wasm_bindgen(js_name = connectionCount)]
    pub fn connection_count(&self) -> usize {
        self.inner.connection_count()
    }
    #[wasm_bindgen(js_name = getDistance)]
    pub fn get_distance(&self, index: f64) -> Option<f64> {
        if index.fract() != 0.0 || !index.is_finite() {
            return None;
        }
        self.inner.get_distance(index as i64)
    }
}
