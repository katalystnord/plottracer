//! Rust port of `algorithms/geometry.ts`: arc length, area and curvature over a natural cubic spline (arc length and
//! area follow Engauge's approach; curvature is an original addition), and the lasso's point-in-polygon test.

pub use super::error_capture::Point2D;

pub const GEOMETRY_ARC_SUBSTEPS: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct NaturalSpline {
    pub values: Vec<f64>,
    /// The second derivative at each knot (zero at both ends).
    pub m: Vec<f64>,
}

/// Natural cubic spline over knots t = 0..n-1 (h = 1): M[i-1] + 4 M[i] + M[i+1] = 6 (v[i+1] - 2 v[i] + v[i-1]),
/// M[0] = M[n-1] = 0, solved by the Thomas algorithm.
pub fn fit_natural_spline(values: &[f64]) -> NaturalSpline {
    let n = values.len();
    let mut m_out = vec![0.0f64; n];
    if n > 2 {
        let m = n - 2;
        let mut c = vec![0.0f64; m];
        let mut d = vec![0.0f64; m];
        c[0] = 1.0 / 4.0;
        d[0] = (6.0 * (values[2] - 2.0 * values[1] + values[0])) / 4.0;
        for i in 1..m {
            let denom = 4.0 - c[i - 1];
            c[i] = 1.0 / denom;
            let rhs = 6.0 * (values[i + 2] - 2.0 * values[i + 1] + values[i]);
            d[i] = (rhs - d[i - 1]) / denom;
        }
        let mut x = vec![0.0f64; m];
        x[m - 1] = d[m - 1];
        for k in (0..m - 1).rev() {
            x[k] = d[k] - c[k] * x[k + 1];
        }
        m_out[1..(m + 1)].copy_from_slice(&x[..m]);
    }
    NaturalSpline { values: values.to_vec(), m: m_out }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplineEval {
    pub value: f64,
    pub d1: f64,
    pub d2: f64,
}

/// The spline and its first and second derivatives (with respect to t) at t. NaN where a knot is missing (fewer
/// than two, or second derivatives for fewer than there are values).
pub fn eval_spline(spline: &NaturalSpline, t: f64) -> SplineEval {
    let n = spline.values.len() as f64;
    let mut i = t.floor();
    if i >= n - 1.0 {
        i = n - 2.0;
    }
    if i < 0.0 {
        i = 0.0;
    }
    let s = t - i;
    let k = i as usize;
    let at = |list: &[f64], k: usize| list.get(k).copied().unwrap_or(f64::NAN);
    let (v0, v1, m0, m1) = (at(&spline.values, k), at(&spline.values, k + 1), at(&spline.m, k), at(&spline.m, k + 1));
    let value = v0 * (1.0 - s) + v1 * s + (((1.0 - s).powf(3.0) - (1.0 - s)) * m0) / 6.0 + ((s.powf(3.0) - s) * m1) / 6.0;
    let d1 = -v0 + v1 + ((-3.0 * (1.0 - s) * (1.0 - s) + 1.0) * m0) / 6.0 + ((3.0 * s * s - 1.0) * m1) / 6.0;
    let d2 = (1.0 - s) * m0 + s * m1;
    SplineEval { value, d1, d2 }
}

/// Points in dataset order, no sorting or filtering (a closed or looping curve needs its order). The same question
/// curve fitting answers, so the same function: a slotted dataset contributes slot 0 only, or a datum's caps would be
/// measured as curve samples. Seam: plain data, as `curve_fit::get_fit_points`.
pub fn get_geometry_points(
    pixels: &[(f64, f64)],
    tuples: Option<&[Vec<Option<usize>>]>,
    pixel_to_data: &dyn Fn(f64, f64) -> Vec<f64>,
) -> Vec<Point2D> {
    super::curve_fit::get_fit_points(pixels, tuples, pixel_to_data)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeometryPerPoint {
    pub x: f64,
    pub y: f64,
    pub cumulative_length: f64,
    pub curvature: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GeometryResult {
    pub arc_length: f64,
    pub area: f64,
    /// "Enclosed area" or "Area under curve".
    pub area_label: &'static str,
    pub per_point: Vec<GeometryPerPoint>,
    /// The largest curvature and its point.
    pub max_curvature: (f64, usize),
}

/// Arc length, area and per-point curvature. `None` for fewer than 2 points: the measures have no meaning there, and
/// the spline would read past its knots. The guard is here, in the model, because the model has more than one
/// entrance.
pub fn compute_geometry(points: &[Point2D], closed: bool) -> Option<GeometryResult> {
    if points.len() < 2 {
        return None;
    }
    let n = points.len();
    let sx = fit_natural_spline(&points.iter().map(|p| p.x).collect::<Vec<_>>());
    let sy = fit_natural_spline(&points.iter().map(|p| p.y).collect::<Vec<_>>());

    // densify each unit interval, tracking the cumulative arc length at each knot
    let mut dense: Vec<Point2D> = Vec::new();
    let mut cum_at_knot = vec![0.0f64; n];
    let mut cum = 0.0f64;
    let mut prev = Point2D { x: eval_spline(&sx, 0.0).value, y: eval_spline(&sy, 0.0).value };
    dense.push(prev);
    for i in 0..n - 1 {
        for s in 1..=GEOMETRY_ARC_SUBSTEPS {
            let t = i as f64 + s as f64 / GEOMETRY_ARC_SUBSTEPS as f64;
            let pt = Point2D { x: eval_spline(&sx, t).value, y: eval_spline(&sy, t).value };
            cum += ((pt.x - prev.x) * (pt.x - prev.x) + (pt.y - prev.y) * (pt.y - prev.y)).sqrt();
            dense.push(pt);
            prev = pt;
        }
        cum_at_knot[i + 1] = cum;
    }
    let arc_length = cum;

    let area = if closed {
        let mut shoelace = 0.0;
        for a in 0..dense.len() {
            let (p1, p2) = (dense[a], dense[(a + 1) % dense.len()]);
            shoelace += p1.x * p2.y - p2.x * p1.y;
        }
        shoelace.abs() / 2.0
    } else {
        let mut trap = 0.0;
        for b in 0..dense.len() - 1 {
            trap += 0.5 * (dense[b].y + dense[b + 1].y) * (dense[b + 1].x - dense[b].x);
        }
        trap
    };

    let mut per_point = Vec::with_capacity(n);
    let mut max_curvature = (f64::NEG_INFINITY, 0usize);
    for k in 0..n {
        let ex = eval_spline(&sx, k as f64);
        let ey = eval_spline(&sy, k as f64);
        let denom = (ex.d1 * ex.d1 + ey.d1 * ey.d1).powf(1.5);
        let curvature = if denom > 1e-12 { (ex.d1 * ey.d2 - ey.d1 * ex.d2).abs() / denom } else { 0.0 };
        per_point.push(GeometryPerPoint { x: points[k].x, y: points[k].y, cumulative_length: cum_at_knot[k], curvature });
        if curvature > max_curvature.0 {
            max_curvature = (curvature, k);
        }
    }
    Some(GeometryResult {
        arc_length,
        area,
        area_label: if closed { "Enclosed area" } else { "Area under curve" },
        per_point,
        max_curvature,
    })
}

/// Is `pt` inside the ring `polygon` (implicitly closed)? Even-odd ray cast; fewer than 3 vertices contain nothing.
/// Used by the Select tool's lasso.
pub fn point_in_polygon(pt: Point2D, polygon: &[Point2D]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[j]);
        let straddles = (a.y > pt.y) != (b.y > pt.y);
        if straddles && pt.x < ((b.x - a.x) * (pt.y - a.y)) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}
