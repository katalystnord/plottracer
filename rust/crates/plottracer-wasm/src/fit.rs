//! Bindings for curveFit and geometry.

use crate::check;
use crate::marshal::{flat, points_of, tuples, FromXy, PointMap};
use plottracer_core::algorithms::error_capture::Point2D;
use plottracer_core::algorithms::{curve_fit, geometry};
use wasm_bindgen::prelude::*;

/// `solveLinearSystem`: `a` row-major with `b.len()` rows of `cols` numbers.
#[wasm_bindgen(js_name = solveLinearSystem)]
pub fn solve_linear_system(a: &[f64], cols: usize, b: &[f64]) -> Result<Vec<f64>, JsError> {
    let rows: Vec<Vec<f64>> = if cols == 0 { vec![vec![]; b.len()] } else { a.chunks(cols).map(|r| r.to_vec()).collect() };
    curve_fit::solve_linear_system(&rows, b).map_err(|e| JsError::new(&e))
}

#[wasm_bindgen(js_name = fitPolynomial)]
pub fn fit_polynomial(xy: &[f64], degree: usize) -> Result<Vec<f64>, JsError> {
    check::room::<f64>((degree as f64 + 1.0).powi(2), "polynomial terms")?;
    curve_fit::fit_polynomial(&points_of!(Point2D, xy), degree).map_err(|e| JsError::new(&e))
}

#[wasm_bindgen(js_name = evaluatePolynomial)]
pub fn evaluate_polynomial(coefficients: &[f64], x: f64) -> f64 {
    curve_fit::evaluate_polynomial(coefficients, x)
}

#[wasm_bindgen(js_name = hasVariation)]
pub fn has_variation(ss_tot: f64, n: usize, mean_y: f64) -> bool {
    curve_fit::has_variation(ss_tot, n, mean_y)
}

/// `computeFitStats`: `[rSquared or NaN, rms]`.
#[wasm_bindgen(js_name = computeFitStats)]
pub fn compute_fit_stats(xy: &[f64], coefficients: &[f64]) -> Vec<f64> {
    let s = curve_fit::compute_fit_stats(&points_of!(Point2D, xy), coefficients);
    vec![s.r_squared.unwrap_or(f64::NAN), s.rms]
}

/// `getFitPoints` through its seam: the dataset's pixels flat, its tuples (lengths and entries, -1 empty) when it
/// has slots, and the axes' `pixelToData`.
#[wasm_bindgen(js_name = getFitPoints)]
pub fn get_fit_points(pixels: &[f64], has_slots: bool, lengths: &[u32], entries: &[i32], axes: &PointMap) -> Result<Vec<f64>, JsError> {
    let px: Vec<(f64, f64)> = pixels.chunks_exact(2).map(|p| (p[0], p[1])).collect();
    let t = if has_slots { Some(tuples(lengths, entries)?) } else { None };
    Ok(flat(&curve_fit::get_fit_points(&px, t.as_deref(), &|x, y| axes.map(x, y))))
}

/// `getGeometryPoints`, the same seam as `getFitPoints`.
#[wasm_bindgen(js_name = getGeometryPoints)]
pub fn get_geometry_points(pixels: &[f64], has_slots: bool, lengths: &[u32], entries: &[i32], axes: &PointMap) -> Result<Vec<f64>, JsError> {
    let px: Vec<(f64, f64)> = pixels.chunks_exact(2).map(|p| (p[0], p[1])).collect();
    let t = if has_slots { Some(tuples(lengths, entries)?) } else { None };
    Ok(flat(&geometry::get_geometry_points(&px, t.as_deref(), &|x, y| axes.map(x, y))))
}

#[wasm_bindgen(js_name = formatPolynomial)]
pub fn format_polynomial(coefficients: &[f64]) -> String {
    curve_fit::format_polynomial(coefficients)
}

/// `fitNaturalSpline`: the second derivatives `M`.
#[wasm_bindgen(js_name = fitNaturalSpline)]
pub fn fit_natural_spline(values: &[f64]) -> Vec<f64> {
    geometry::fit_natural_spline(values).m
}

/// `evalSpline`: `[value, d1, d2]`.
#[wasm_bindgen(js_name = evalSpline)]
pub fn eval_spline(values: &[f64], m: &[f64], t: f64) -> Vec<f64> {
    let s = geometry::eval_spline(&geometry::NaturalSpline { values: values.to_vec(), m: m.to_vec() }, t);
    vec![s.value, s.d1, s.d2]
}

/// `computeGeometry`, or empty for null: `[arcLength, area, closedLabel, maxCurvature, maxIndex]` then
/// `[x, y, cumulativeLength, curvature]` per point. `closedLabel` is 1 for "Enclosed area".
#[wasm_bindgen(js_name = computeGeometry)]
pub fn compute_geometry(xy: &[f64], closed: bool) -> Vec<f64> {
    let Some(g) = geometry::compute_geometry(&points_of!(Point2D, xy), closed) else { return vec![] };
    let mut out = vec![g.arc_length, g.area, if g.area_label == "Enclosed area" { 1.0 } else { 0.0 }, g.max_curvature.0, g.max_curvature.1 as f64];
    for p in &g.per_point {
        out.extend_from_slice(&[p.x, p.y, p.cumulative_length, p.curvature]);
    }
    out
}

#[wasm_bindgen(js_name = pointInPolygon)]
pub fn point_in_polygon(x: f64, y: f64, polygon: &[f64]) -> bool {
    geometry::point_in_polygon(Point2D::from_xy(x, y), &points_of!(Point2D, polygon))
}
