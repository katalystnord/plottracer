//! Bindings for errorBar, errorExtent, errorCapture and errorBarFind. A role crosses as its TypeScript string.

use crate::check;
use crate::marshal::{bars_flat, bars_of, points_of, role, tuples, Axes2, FromXy, IndexTest, PointLookup};
use plottracer_core::algorithms::error_bar::{self, ErrorBarCorner, ErrorCapSeries};
use plottracer_core::algorithms::error_bar_find::{self, ErrorEnd, RasterImage};
use plottracer_core::algorithms::error_capture::{self, DataPixelMapping, Point2D};
use plottracer_core::algorithms::error_extent;
use wasm_bindgen::prelude::*;

fn corners(xy: &[f64]) -> Vec<ErrorBarCorner> {
    xy.chunks_exact(2).map(|p| ErrorBarCorner { x: p[0], y: p[1] }).collect()
}

/// `matchCapToDatum`: -1 for none.
#[wasm_bindgen(js_name = matchCapToDatum)]
pub fn match_cap_to_datum(data: &[f64], cx: f64, cy: f64, r: &str) -> Result<i32, JsError> {
    Ok(error_bar::match_cap_to_datum(&corners(data), &ErrorBarCorner { x: cx, y: cy }, role(r)?).map_or(-1, |i| i as i32))
}

/// `resolveErrorBars`: each series as a role and a count of caps, the caps concatenated.
#[wasm_bindgen(js_name = resolveErrorBars)]
pub fn resolve_error_bars(data: &[f64], roles: Vec<String>, counts: &[u32], caps: &[f64]) -> Result<Vec<f64>, JsError> {
    let all = corners(caps);
    let each = check::pieces(counts.iter().map(|&n| n as usize), 1, &all, "list of error caps")?;
    let mut series = Vec::new();
    for (r, caps) in roles.iter().zip(each) {
        series.push(ErrorCapSeries { role: role(r)?, caps: caps.to_vec() });
    }
    Ok(bars_flat(&error_bar::resolve_error_bars(&corners(data), &series)))
}

#[wasm_bindgen(js_name = errorExtentSlots)]
pub fn error_extent_slots() -> Vec<String> {
    error_extent::error_extent_slots()
}

#[wasm_bindgen(js_name = ownSlotCount)]
pub fn own_slot_count(slot_names: Vec<String>) -> usize {
    error_extent::own_slot_count(&slot_names)
}

#[wasm_bindgen(js_name = errorGroupCount)]
pub fn error_group_count(slot_names: Vec<String>) -> usize {
    error_extent::error_group_count(&slot_names)
}

#[wasm_bindgen(js_name = hasErrorSlots)]
pub fn has_error_slots(slot_names: Vec<String>) -> bool {
    error_extent::has_error_slots(&slot_names)
}

#[wasm_bindgen(js_name = slotForRole)]
pub fn slot_for_role(r: &str, slot_names: Vec<String>, value_index: usize) -> Result<usize, JsError> {
    Ok(error_extent::slot_for_role(role(r)?, &slot_names, value_index))
}

/// `roleForSlot`: `[role index in ERROR_ROLES, valueIndex]`, or empty for null.
#[wasm_bindgen(js_name = roleForSlot)]
pub fn role_for_slot(slot: f64, slot_names: Vec<String>) -> Vec<f64> {
    if slot.fract() != 0.0 || !slot.is_finite() {
        return vec![]; // the TypeScript finds no role at a fractional slot
    }
    error_extent::role_for_slot(slot as i64, &slot_names).map_or(vec![], |(r, v)| vec![r.index() as f64, v as f64])
}

#[wasm_bindgen(js_name = ownSlotNames)]
pub fn own_slot_names(slot_names: Vec<String>) -> Vec<String> {
    error_extent::own_slot_names(&slot_names)
}

#[wasm_bindgen(js_name = errorTailNames)]
pub fn error_tail_names(slot_names: Vec<String>) -> Vec<String> {
    error_extent::error_tail_names(&slot_names)
}

#[wasm_bindgen(js_name = errorSlotNames)]
pub fn error_slot_names(base: &str, own_slots: Vec<String>, group_labels: Vec<String>) -> Vec<String> {
    error_extent::error_slot_names(base, &own_slots, &group_labels)
}

/// `errorBarsFromTuples`: tuples as lengths and entries (-1 empty), `pointAt` as a lookup.
#[wasm_bindgen(js_name = errorBarsFromTuples)]
pub fn error_bars_from_tuples(lengths: &[u32], entries: &[i32], point_at: &PointLookup, slot_names: Vec<String>) -> Result<Vec<f64>, JsError> {
    let t = tuples(lengths, entries)?;
    let lookup = |i: usize| {
        let p = point_at.at(i);
        (p.len() == 2).then(|| (p[0], p[1]))
    };
    Ok(bars_flat(&error_extent::error_bars_from_tuples(&t, lookup, &slot_names)))
}

/// `deltasFromBar`: one bar as `bars_flat` writes it; answers `[yUpper, yLower, xLeft, xRight, mask]`.
#[wasm_bindgen(js_name = deltasFromBar)]
pub fn deltas_from_bar(bar: &[f64]) -> Result<Vec<f64>, JsError> {
    let [bar] = check::first(&bars_of(bar), "error bar")?;
    let d = error_extent::deltas_from_bar(&bar);
    let all = [d.y_upper, d.y_lower, d.x_left, d.x_right];
    let mask = all.iter().enumerate().fold(0u32, |m, (i, v)| if v.is_some() { m | 1 << i } else { m });
    let mut out: Vec<f64> = all.iter().map(|v| v.unwrap_or(f64::NAN)).collect();
    out.push(mask as f64);
    Ok(out)
}

/// `roleFromDrag`: the role's string, or undefined for null.
#[wasm_bindgen(js_name = roleFromDrag)]
pub fn role_from_drag(dx: f64, dy: f64, cx: f64, cy: f64) -> Option<String> {
    error_capture::role_from_drag(Point2D { x: dx, y: dy }, Point2D { x: cx, y: cy }).map(|r| r.as_str().to_string())
}

#[wasm_bindgen(js_name = oppositeRole)]
pub fn opposite_role(r: &str) -> Result<String, JsError> {
    Ok(error_capture::opposite_role(role(r)?).as_str().to_string())
}

struct JsAxes<'a>(&'a Axes2);

impl DataPixelMapping for JsAxes<'_> {
    fn pixel_to_data(&self, x: f64, y: f64) -> Vec<f64> {
        self.0.to_data(x, y)
    }
    fn data_to_pixel(&self, x: f64, y: f64) -> Point2D {
        let p = self.0.to_pixel(x, y);
        Point2D { x: p.first().copied().unwrap_or(f64::NAN), y: p.get(1).copied().unwrap_or(f64::NAN) }
    }
}

/// `capFreeDirection`: `[x, y]`, or empty for null.
#[wasm_bindgen(js_name = capFreeDirection)]
pub fn cap_free_direction(axes: &Axes2, dx: f64, dy: f64, r: &str) -> Result<Vec<f64>, JsError> {
    Ok(error_capture::cap_free_direction(&JsAxes(axes), Point2D { x: dx, y: dy }, role(r)?).map_or(vec![], |p| p.xy().to_vec()))
}

#[wasm_bindgen(js_name = freeAxisFor)]
pub fn free_axis_for(r: &str) -> Result<String, JsError> {
    Ok(error_capture::free_axis_for(role(r)?).to_string())
}

/// `constrainCap`: `direction` empty for null.
#[wasm_bindgen(js_name = constrainCap)]
pub fn constrain_cap(dx: f64, dy: f64, cx: f64, cy: f64, direction: &[f64]) -> Vec<f64> {
    let dir = (direction.len() == 2).then(|| Point2D { x: direction[0], y: direction[1] });
    error_capture::constrain_cap(Point2D { x: dx, y: dy }, Point2D { x: cx, y: cy }, dir).xy().to_vec()
}

#[wasm_bindgen(js_name = mirrorCap)]
pub fn mirror_cap(dx: f64, dy: f64, cx: f64, cy: f64) -> Vec<f64> {
    error_capture::mirror_cap(Point2D { x: dx, y: dy }, Point2D { x: cx, y: cy }).xy().to_vec()
}

/// `nearestPixel`: the winner's index, or -1 for null.
#[wasm_bindgen(js_name = nearestPixel)]
pub fn nearest_pixel(candidates: &[f64], px: f64, py: f64, max_distance: f64, skip: Option<IndexTest>) -> i32 {
    let test = skip.as_ref().map(|s| move |i: usize| s.test(i));
    let skip_fn: Option<&dyn Fn(usize) -> bool> = test.as_ref().map(|f| f as &dyn Fn(usize) -> bool);
    error_capture::nearest_pixel(&points_of!(Point2D, candidates), Point2D { x: px, y: py }, max_distance, skip_fn)
        .map_or(-1, |(i, _)| i as i32)
}

#[wasm_bindgen(js_name = errorSeriesName)]
pub fn error_series_name(base: &str, r: &str) -> Result<String, JsError> {
    Ok(error_capture::error_series_name(base, role(r)?))
}

#[wasm_bindgen(js_name = errorSeriesBase)]
pub fn error_series_base(name: &str, r: &str) -> Result<String, JsError> {
    Ok(error_capture::error_series_base(name, role(r)?))
}

/// An error end as `[kind, x, y, capped]`: kind 1 found, 0 absent with no stem, 2 absent as running on.
fn end_flat(e: ErrorEnd) -> [f64; 4] {
    match e {
        ErrorEnd::Found { end, capped } => [1.0, end.x, end.y, if capped { 1.0 } else { 0.0 }],
        ErrorEnd::Absent { why } => [if why == error_bar_find::AbsentWhy::RunsOn { 2.0 } else { 0.0 }, f64::NAN, f64::NAN, 0.0],
    }
}

#[wasm_bindgen(js_name = findErrorEnd)]
#[allow(clippy::too_many_arguments)]
pub fn find_error_end(data: &[u8], width: usize, height: usize, x: f64, y: f64, dx: f64, dy: f64, paper: &[f64], max_length: f64) -> Result<Vec<f64>, JsError> {
    check::image(data, width, height)?;
    let paper = check::first(paper, "paper color")?;
    let img = RasterImage { data, width, height };
    Ok(end_flat(error_bar_find::find_error_end(&img, Point2D { x, y }, Point2D { x: dx, y: dy }, paper, max_length)).to_vec())
}

#[wasm_bindgen(js_name = findErrorEnds)]
#[allow(clippy::too_many_arguments)]
pub fn find_error_ends(data: &[u8], width: usize, height: usize, x: f64, y: f64, dx: f64, dy: f64, paper: &[f64], max_forward: f64, max_back: f64) -> Result<Vec<f64>, JsError> {
    check::image(data, width, height)?;
    let paper = check::first(paper, "paper color")?;
    let img = RasterImage { data, width, height };
    let [a, b] = error_bar_find::find_error_ends(&img, Point2D { x, y }, Point2D { x: dx, y: dy }, paper, max_forward, max_back);
    Ok([end_flat(a), end_flat(b)].concat())
}
