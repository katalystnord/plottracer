//! How values cross the boundary, shared by the bindings.
//!
//! A list of points crosses as one flat `[x0, y0, x1, y1, ...]` array. A list of blobs crosses as nine numbers
//! per blob (`BLOB_STRIDE`: centroid x and y, area, diameter, bbox min x, min y, max x, max y, member count or -1
//! for no members) plus every blob's members concatenated in one Int32Array.

use crate::check;
use plottracer_core::algorithms::blob_detect::{Blob, BlobBox};
use plottracer_core::algorithms::segment_fill::Point2D;
use wasm_bindgen::prelude::*;

pub(crate) fn points(xy: &[f64]) -> Vec<Point2D> {
    xy.chunks_exact(2).map(|p| Point2D { x: p[0], y: p[1] }).collect()
}

pub(crate) fn flat_points(ps: &[Point2D]) -> Vec<f64> {
    flat(ps)
}

/// NaN, the bridge's "absent", as None.
pub(crate) fn opt(v: f64) -> Option<f64> {
    (!v.is_nan()).then_some(v)
}

pub(crate) const BLOB_STRIDE: usize = 9;

pub(crate) fn blobs(meta: &[f64], members: &[i32]) -> Result<Vec<Blob>, JsError> {
    // a blob without members has -1 of them, which as a size is none
    let each = check::pieces(meta.chunks_exact(BLOB_STRIDE).map(|m| m[8] as usize), 1, members, "list of blob members")?;
    Ok(meta
        .chunks_exact(BLOB_STRIDE)
        .zip(each)
        .map(|(m, own)| {
            let members = (m[8] >= 0.0).then(|| own.to_vec());
            Blob {
                centroid: Point2D { x: m[0], y: m[1] },
                area: m[2],
                diameter: m[3],
                bbox: BlobBox { min_x: m[4], min_y: m[5], max_x: m[6], max_y: m[7] },
                members,
            }
        })
        .collect())
}

/// A list of blobs on its way back to the bridge.
#[wasm_bindgen]
pub struct BlobList {
    meta: Vec<f64>,
    members: Vec<i32>,
}

#[wasm_bindgen]
impl BlobList {
    #[wasm_bindgen(getter)]
    pub fn meta(&self) -> Vec<f64> {
        self.meta.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn members(&self) -> Vec<i32> {
        self.members.clone()
    }
}

impl BlobList {
    pub(crate) fn of(bs: &[Blob]) -> BlobList {
        let mut meta = Vec::with_capacity(bs.len() * BLOB_STRIDE);
        let mut members = Vec::new();
        for b in bs {
            let n = b.members.as_ref().map_or(-1.0, |m| {
                members.extend_from_slice(m);
                m.len() as f64
            });
            meta.extend_from_slice(&[b.centroid.x, b.centroid.y, b.area, b.diameter, b.bbox.min_x, b.bbox.min_y, b.bbox.max_x, b.bbox.max_y, n]);
        }
        BlobList { meta, members }
    }
}

/// Points of any of the core's `Point2D` types from a flat array.
macro_rules! points_of {
    ($t:path, $xy:expr) => {
        $xy.chunks_exact(2).map(|p| <$t as $crate::marshal::FromXy>::from_xy(p[0], p[1])).collect::<Vec<$t>>()
    };
}
pub(crate) use points_of;

/// The core's several `Point2D` types (one per TypeScript module that declares its own) built from x and y.
pub(crate) trait FromXy {
    fn from_xy(x: f64, y: f64) -> Self;
    fn xy(&self) -> [f64; 2];
}

macro_rules! from_xy {
    ($($t:path),*) => {$(
        impl FromXy for $t {
            fn from_xy(x: f64, y: f64) -> Self {
                Self { x, y }
            }
            fn xy(&self) -> [f64; 2] {
                [self.x, self.y]
            }
        }
    )*};
}
from_xy!(plottracer_core::algorithms::segment_fill::Point2D, plottracer_core::algorithms::error_capture::Point2D, plottracer_core::algorithms::axis_ticks::Point2D);

/// Points of any `Point2D` type as a flat array.
pub(crate) fn flat<P: FromXy>(ps: &[P]) -> Vec<f64> {
    ps.iter().flat_map(|p| p.xy()).collect()
}

#[wasm_bindgen]
extern "C" {
    /// A JavaScript object with `map(x, y)`, a pixel-to-data (or any point-to-point) mapping, answering a
    /// Float64Array.
    pub type PointMap;
    #[wasm_bindgen(method)]
    pub fn map(this: &PointMap, x: f64, y: f64) -> Vec<f64>;
}

/// Tuples crossing as their lengths and their entries concatenated, -1 for an empty slot.
pub(crate) fn tuples(lengths: &[u32], entries: &[i32]) -> Result<Vec<Vec<Option<usize>>>, JsError> {
    let each = check::pieces(lengths.iter().map(|&n| n as usize), 1, entries, "list of tuple entries")?;
    Ok(each.into_iter().map(|t| t.iter().map(|&e| (e >= 0).then_some(e as usize)).collect()).collect())
}

/// An error role from its TypeScript string.
pub(crate) fn role(s: &str) -> Result<plottracer_core::algorithms::error_bar::ErrorRole, JsError> {
    plottracer_core::algorithms::error_bar::ErrorRole::parse(s).ok_or_else(|| JsError::new(&format!("not an error role: {s}")))
}

/// Numbers per error bar (see `bars_flat`).
pub(crate) const BAR_STRIDE: usize = 9;

/// Error bars as nine numbers each: x, y, yUpper, yLower, xLeft, xRight, tupleIndex, valueIndex, and a bit mask of
/// which optional fields are present (bit 0 y through bit 6 valueIndex).
pub(crate) fn bars_flat(bars: &[plottracer_core::algorithms::error_bar::ErrorBarPoint]) -> Vec<f64> {
    let mut out = Vec::with_capacity(bars.len() * BAR_STRIDE);
    for b in bars {
        let opts = [b.y, b.y_upper, b.y_lower, b.x_left, b.x_right, b.tuple_index.map(|v| v as f64), b.value_index.map(|v| v as f64)];
        let mut mask = 0u32;
        out.push(b.x);
        for (i, o) in opts.iter().enumerate() {
            if o.is_some() {
                mask |= 1 << i;
            }
            out.push(o.unwrap_or(f64::NAN));
        }
        out.push(mask as f64);
    }
    out
}

/// The inverse of `bars_flat`.
pub(crate) fn bars_of(flat: &[f64]) -> Vec<plottracer_core::algorithms::error_bar::ErrorBarPoint> {
    flat.chunks_exact(BAR_STRIDE)
        .map(|b| {
            let mask = b[8] as u32;
            let at = |i: usize| (mask & (1 << i) != 0).then_some(b[i + 1]);
            plottracer_core::algorithms::error_bar::ErrorBarPoint {
                x: b[0],
                y: at(0),
                y_upper: at(1),
                y_lower: at(2),
                x_left: at(3),
                x_right: at(4),
                tuple_index: at(5).map(|v| v as usize),
                value_index: at(6).map(|v| v as usize),
            }
        })
        .collect()
}

#[wasm_bindgen]
extern "C" {
    /// A JavaScript object with `at(i)`, answering a point as `[x, y]` or an empty array for none.
    pub type PointLookup;
    #[wasm_bindgen(method)]
    pub fn at(this: &PointLookup, i: usize) -> Vec<f64>;

    /// A JavaScript object with `test(i)`, a yes-or-no question about an index.
    pub type IndexTest;
    #[wasm_bindgen(method)]
    pub fn test(this: &IndexTest, i: usize) -> bool;

    /// A JavaScript object with `toData(x, y)` and `toPixel(x, y)`: an axes' two directions, each answering a
    /// Float64Array.
    pub type Axes2;
    #[wasm_bindgen(method, js_name = toData)]
    pub fn to_data(this: &Axes2, x: f64, y: f64) -> Vec<f64>;
    #[wasm_bindgen(method, js_name = toPixel)]
    pub fn to_pixel(this: &Axes2, x: f64, y: f64) -> Vec<f64>;
}

/// A category axis from its TypeScript string.
pub(crate) fn category_axis(s: &str) -> Result<plottracer_core::algorithms::category_extent::CategoryAxis, JsError> {
    plottracer_core::algorithms::category_extent::CategoryAxis::parse(s).ok_or_else(|| JsError::new(&format!("not a category axis: {s}")))
}

#[wasm_bindgen]
extern "C" {
    /// A JavaScript object with `test(x0, y0, x1, y1)`, a yes-or-no question about a box.
    pub type BoxTest;
    #[wasm_bindgen(method)]
    pub fn test(this: &BoxTest, x0: f64, y0: f64, x1: f64, y1: f64) -> bool;
}
