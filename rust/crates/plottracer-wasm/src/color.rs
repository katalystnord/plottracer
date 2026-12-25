//! Bindings for colorBar and colorScale.
//!
//! A key's samples cross as five numbers each, `[t, r, g, b, noise]`. A scale crosses as its samples, a geometry
//! array `[fromX, fromY, toX, toY, thickness, tick0X, tick0Y, tick0Value, tick1X, tick1Y, tick1Value]` and `log`.
//! A refusal crosses as its TypeScript string, or undefined for none.

use crate::check;
use plottracer_core::algorithms::axis_ticks::Point2D;
use plottracer_core::algorithms::color_bar::{self, ColorBarBand, ColorBarSample, ColorBarStrip};
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::color_scale::{self, ColorScale, ColorScaleTick, ColorValueBand};
use wasm_bindgen::prelude::*;

fn rgb(c: &[f64]) -> Result<Rgb, JsError> {
    check::first(c, "color")
}

fn rgbs(flat: &[f64]) -> Vec<Rgb> {
    flat.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
}

fn samples(flat: &[f64]) -> Vec<ColorBarSample> {
    flat.chunks_exact(5).map(|s| ColorBarSample { t: s[0], rgb: [s[1], s[2], s[3]], noise: s[4] }).collect()
}

fn samples_flat(s: &[ColorBarSample]) -> Vec<f64> {
    s.iter().flat_map(|s| [s.t, s.rgb[0], s.rgb[1], s.rgb[2], s.noise]).collect()
}

pub(crate) fn scale(flat: &[f64], g: &[f64], log: bool) -> Result<ColorScale, JsError> {
    let g: [f64; 11] = check::first(g, "color key's geometry")?;
    let p = |i: usize| Point2D { x: g[i], y: g[i + 1] };
    Ok(ColorScale { edges: None,
        strip: ColorBarStrip { samples: samples(flat), from: p(0), to: p(2), thickness: g[4] },
        ticks: [ColorScaleTick { point: p(5), value: g[7] }, ColorScaleTick { point: p(8), value: g[10] }],
        log,
    })
}

fn opt_flat(v: Option<f64>) -> Vec<f64> {
    v.map_or(vec![], |v| vec![v])
}

#[wasm_bindgen(js_name = percentileOfSorted)]
pub fn percentile_of_sorted(sorted: &[f64], p: f64) -> f64 {
    color_bar::percentile_of_sorted(sorted, p)
}

#[wasm_bindgen(js_name = colorDistance)]
pub fn color_distance(a: &[f64], b: &[f64]) -> Result<f64, JsError> {
    Ok(color_bar::color_distance(rgb(a)?, rgb(b)?))
}

/// `medoidColor`: the colors flat, three numbers each; answers the medoid's index (so the bridge can return the
/// caller's own color, as the TypeScript does), or -1 for none.
#[wasm_bindgen(js_name = medoidColor)]
pub fn medoid_color(colors: &[f64]) -> i32 {
    let cs = rgbs(colors);
    match color_bar::medoid_color(&cs) {
        Some(m) => cs.iter().position(|c| c.iter().zip(m.iter()).all(|(a, b)| a.to_bits() == b.to_bits())).map_or(-1, |i| i as i32),
        None => -1,
    }
}

#[wasm_bindgen(js_name = checkStripGeometry)]
pub fn check_strip_geometry(fx: f64, fy: f64, tx: f64, ty: f64) -> Option<String> {
    color_bar::check_strip_geometry(Point2D { x: fx, y: fy }, Point2D { x: tx, y: ty }).map(|r| r.code().to_string())
}

#[wasm_bindgen(js_name = checkStripSamples)]
pub fn check_strip_samples(s: &[f64]) -> Option<String> {
    color_bar::check_strip_samples(&samples(s)).map(|r| r.code().to_string())
}

#[wasm_bindgen(js_name = countColorLevels)]
pub fn count_color_levels(s: &[f64]) -> usize {
    color_bar::count_color_levels(&samples(s))
}

/// `stripFromCorners`: `[fromX, fromY, toX, toY, thickness]`, or empty for null.
#[wasm_bindgen(js_name = stripFromCorners)]
pub fn strip_from_corners(ax: f64, ay: f64, bx: f64, by: f64) -> Vec<f64> {
    color_bar::strip_from_corners(Point2D { x: ax, y: ay }, Point2D { x: bx, y: by })
        .map_or(vec![], |(f, t, th)| vec![f.x, f.y, t.x, t.y, th])
}

/// `sampleColorBar`'s result: a refusal, or the strip's samples and thickness.
#[wasm_bindgen]
pub struct SampledStrip {
    reason: Option<String>,
    samples: Vec<f64>,
    thickness: f64,
}

#[wasm_bindgen]
impl SampledStrip {
    #[wasm_bindgen(getter)]
    pub fn reason(&self) -> Option<String> {
        self.reason.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn samples(&self) -> Vec<f64> {
        self.samples.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn thickness(&self) -> f64 {
        self.thickness
    }
}

/// `sampleColorBar`: `thickness` NaN for the default.
#[wasm_bindgen(js_name = sampleColorBar)]
#[allow(clippy::too_many_arguments)]
pub fn sample_color_bar(src: &[u8], width: usize, height: usize, fx: f64, fy: f64, tx: f64, ty: f64, thickness: f64) -> Result<SampledStrip, JsError> {
    check::image(src, width, height)?;
    let th = (!thickness.is_nan()).then_some(thickness);
    Ok(match color_bar::sample_color_bar(src, width, height, Point2D { x: fx, y: fy }, Point2D { x: tx, y: ty }, th) {
        Ok(s) => SampledStrip { reason: None, samples: samples_flat(&s.samples), thickness: s.thickness },
        Err(r) => SampledStrip { reason: Some(r.code().to_string()), samples: vec![], thickness: f64::NAN },
    })
}

/// `positionOnStrip`: one number, or empty for null.
#[wasm_bindgen(js_name = positionOnStrip)]
pub fn position_on_strip(fx: f64, fy: f64, tx: f64, ty: f64, px: f64, py: f64) -> Vec<f64> {
    opt_flat(color_bar::position_on_strip(Point2D { x: fx, y: fy }, Point2D { x: tx, y: ty }, Point2D { x: px, y: py }))
}

/// `colorAtPosition`: three channels, or empty for null.
#[wasm_bindgen(js_name = colorAtPosition)]
pub fn color_at_position(s: &[f64], t: f64) -> Vec<f64> {
    color_bar::color_at_position(&samples(s), t).map_or(vec![], |c| c.to_vec())
}

fn band_flat(b: &ColorBarBand) -> [f64; 4] {
    [b.t, b.t_low, b.t_high, b.distance]
}

/// `invertColor`: the reading's band `[t, tLow, tHigh, distance]` then each rival's, or empty for null.
#[wasm_bindgen(js_name = invertColor)]
pub fn invert_color(s: &[f64], c: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(color_bar::invert_color(&samples(s), rgb(c)?).map_or(vec![], |r| {
        let mut out = band_flat(&r.band).to_vec();
        for rival in &r.rivals {
            out.extend_from_slice(&band_flat(rival));
        }
        out
    }))
}

/// `lookupColor`: one number, or empty for null.
#[wasm_bindgen(js_name = lookupColor)]
pub fn lookup_color(s: &[f64], c: &[f64], sample_noise: f64) -> Result<Vec<f64>, JsError> {
    Ok(opt_flat(color_bar::lookup_color(&samples(s), rgb(c)?, sample_noise)))
}

#[wasm_bindgen(js_name = checkColorScale)]
pub fn check_color_scale(s: &[f64], g: &[f64], log: bool) -> Result<Option<String>, JsError> {
    Ok(color_scale::check_color_scale(&scale(s, g, log)?).map(|r| r.code().to_string()))
}

#[wasm_bindgen(js_name = checkColorScaleValues)]
pub fn check_color_scale_values(a: f64, b: f64, log: bool) -> Option<String> {
    color_scale::check_color_scale_values(a, b, log).map(|r| r.code().to_string())
}

#[wasm_bindgen(js_name = positionAtValue)]
pub fn position_at_value(s: &[f64], g: &[f64], log: bool, value: f64) -> Result<Vec<f64>, JsError> {
    Ok(opt_flat(color_scale::position_at_value(&scale(s, g, log)?, value)))
}

#[wasm_bindgen(js_name = valueAtParam)]
pub fn value_at_param(t: f64, ta: f64, tb: f64, va: f64, vb: f64, log: bool) -> Vec<f64> {
    opt_flat(color_scale::value_at_param(t, ta, tb, va, vb, log))
}

#[wasm_bindgen(js_name = valueAtPosition)]
pub fn value_at_position(s: &[f64], g: &[f64], log: bool, t: f64) -> Result<Vec<f64>, JsError> {
    Ok(opt_flat(color_scale::value_at_position(&scale(s, g, log)?, t)))
}

fn value_band_flat(b: &ColorValueBand) -> [f64; 4] {
    [b.value, b.low, b.high, b.distance]
}

/// `readColor`: `[atKeyLimit]` then `[value, low, high, distance]` for the reading and each rival, or
/// empty for null.
#[wasm_bindgen(js_name = readColor)]
pub fn read_color(s: &[f64], g: &[f64], log: bool, c: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(color_scale::read_color(&scale(s, g, log)?, rgb(c)?).map_or(vec![], |r| {
        let mut out = vec![if r.at_key_limit { 1.0 } else { 0.0 }];
        out.extend_from_slice(&value_band_flat(&r.band));
        for rival in &r.rivals {
            out.extend_from_slice(&value_band_flat(rival));
        }
        out
    }))
}
