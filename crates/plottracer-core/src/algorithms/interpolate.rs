//! Rust port of `algorithms/interpolate.ts`: interpolation assist for same-color curves that differ only by
//! dash pattern, where neither a color filter nor connectivity can separate them. The user places guide points
//! along one line and this fills in the curve between them.
//!
//! The guide points are the RECORD (measured off the figure); the samples between them are DERIVED, and every
//! sample says which it is, so a consumer can drop the derived ones (tenet 9).
//!
//! The curve is a centripetal Catmull-Rom spline (alpha 0.5), the variant that cannot cusp or self-intersect
//! between unevenly spaced anchors, which hand-placed guide points are.

use super::segment_fill::{js_hypot, js_round, Point2D};

const ALPHA: f64 = 0.5;

fn dist(a: Point2D, b: Point2D) -> f64 {
    js_hypot(a.x - b.x, a.y - b.y)
}

/// JavaScript's `x || fallback` for a number: 0 and NaN are falsy.
fn or(x: f64, fallback: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        fallback
    } else {
        x
    }
}

fn lerp(a: Point2D, b: Point2D, wa: f64, wb: f64) -> Point2D {
    Point2D { x: a.x * wa + b.x * wb, y: a.y * wa + b.y * wb }
}

/// One segment P1 to P2 (neighbors P0, P3) at `samples` positions over [t1, t2), centripetal knots.
fn segment(p0: Point2D, p1: Point2D, p2: Point2D, p3: Point2D, samples: usize) -> Vec<Point2D> {
    let t0 = 0.0;
    let t1 = or(t0 + dist(p0, p1).powf(ALPHA), t0 + 1e-6);
    let t2 = t1 + or(dist(p1, p2).powf(ALPHA), 1e-6);
    let t3 = t2 + or(dist(p2, p3).powf(ALPHA), 1e-6);
    (0..samples)
        .map(|s| {
            let t = t1 + ((t2 - t1) * s as f64) / samples as f64;
            let a1 = lerp(p0, p1, (t1 - t) / (t1 - t0), (t - t0) / (t1 - t0));
            let a2 = lerp(p1, p2, (t2 - t) / (t2 - t1), (t - t1) / (t2 - t1));
            let a3 = lerp(p2, p3, (t3 - t) / (t3 - t2), (t - t2) / (t3 - t2));
            let b1 = lerp(a1, a2, (t2 - t) / (t2 - t0), (t - t0) / (t2 - t0));
            let b2 = lerp(a2, a3, (t3 - t) / (t3 - t1), (t - t1) / (t3 - t1));
            lerp(b1, b2, (t2 - t) / (t2 - t1), (t - t1) / (t2 - t1))
        })
        .collect()
}

/// A sample of [`interpolate_curve_ordered`]: a point and whether it IS an anchor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderedSample {
    pub x: f64,
    pub y: f64,
    pub anchor: bool,
}

/// The default spacing between samples, in pixels.
pub const DEFAULT_SPACING: f64 = 4.0;

/// The spline through `anchors` in curve order, each sample tagged anchor or derived BY CONSTRUCTION, never by
/// float-equality matching: each segment's first sample is its start anchor, emitted with the anchor's exact
/// coordinates, and the last anchor is appended likewise. About one sample per `spacing` pixels of chord
/// (at least 1, at most 100,000 per segment). Fewer than 2 anchors: the anchors, each marked an anchor.
pub fn interpolate_curve_ordered(anchors: &[Point2D], spacing: f64) -> Vec<OrderedSample> {
    if anchors.len() < 2 {
        return anchors.iter().map(|p| OrderedSample { x: p.x, y: p.y, anchor: true }).collect();
    }
    let mut out = Vec::new();
    for i in 0..anchors.len() - 1 {
        let p1 = anchors[i];
        let p2 = anchors[i + 1];
        let p0 = if i > 0 { anchors[i - 1] } else { p1 };
        let p3 = if i + 2 < anchors.len() { anchors[i + 2] } else { p2 };
        let raw = js_round(dist(p1, p2) / spacing);
        let samples = if raw.is_finite() { raw.min(100000.0).max(1.0) as usize } else { 1 };
        for (s, q) in segment(p0, p1, p2, p3, samples).into_iter().enumerate() {
            if s == 0 {
                out.push(OrderedSample { x: p1.x, y: p1.y, anchor: true });
            } else {
                out.push(OrderedSample { x: q.x, y: q.y, anchor: false });
            }
        }
    }
    let last = anchors[anchors.len() - 1];
    out.push(OrderedSample { x: last.x, y: last.y, anchor: true });
    out
}
