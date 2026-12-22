//! How values cross the boundary, shared by the bindings.
//!
//! A list of points crosses as one flat `[x0, y0, x1, y1, ...]` array. A list of blobs crosses as nine numbers
//! per blob (`BLOB_STRIDE`: centroid x and y, area, diameter, bbox min x, min y, max x, max y, member count or -1
//! for no members) plus every blob's members concatenated in one Int32Array.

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

pub(crate) fn blobs(meta: &[f64], members: &[i32]) -> Vec<Blob> {
    let mut at = 0usize;
    meta.chunks_exact(BLOB_STRIDE)
        .map(|m| {
            let members = (m[8] >= 0.0).then(|| {
                let n = m[8] as usize;
                let s = members[at..at + n].to_vec();
                at += n;
                s
            });
            Blob {
                centroid: Point2D { x: m[0], y: m[1] },
                area: m[2],
                diameter: m[3],
                bbox: BlobBox { min_x: m[4], min_y: m[5], max_x: m[6], max_y: m[7] },
                members,
            }
        })
        .collect()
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
        $xy.chunks_exact(2).map(|p| <$t>::from_xy(p[0], p[1])).collect::<Vec<$t>>()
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
pub(crate) fn tuples(lengths: &[u32], entries: &[i32]) -> Vec<Vec<Option<usize>>> {
    let mut at = 0;
    lengths
        .iter()
        .map(|&n| {
            let t = entries[at..at + n as usize].iter().map(|&e| (e >= 0).then_some(e as usize)).collect();
            at += n as usize;
            t
        })
        .collect()
}
