//! Bindings for the bar family: categoryExtent, hatchJoin, ruleJoin, barSplit, barOutline and detectedBars. Blobs
//! cross as `marshal::BLOB_STRIDE` records; a category axis as "x" or "y".

use crate::check;
use crate::marshal::{blobs, category_axis, BlobList, BoxTest};
use plottracer_core::algorithms::bar_outline::{self, Box};
use plottracer_core::algorithms::bar_split::{self, RunColumn, SplitOptions};
use plottracer_core::algorithms::category_extent;
use plottracer_core::algorithms::detected_bars::{self, BarBox, DetectedBarProposal};
use plottracer_core::algorithms::hatch_join;
use plottracer_core::algorithms::rule_join::{self, SeveringRule};
use wasm_bindgen::prelude::*;

/// One of `extentReaders`' four readers on one blob: `which` 0 valueLo, 1 valueHi, 2 catLo, 3 catHi.
#[wasm_bindgen(js_name = extentRead)]
pub fn extent_read(axis: &str, which: u8, meta: &[f64], members: &[i32]) -> Result<f64, JsError> {
    let r = category_extent::extent_readers(category_axis(axis)?);
    let [b] = &check::first(&blobs(meta, members)?, "blob list")?;
    Ok(match which {
        0 => r.value_lo(b),
        1 => r.value_hi(b),
        2 => r.cat_lo(b),
        _ => r.cat_hi(b),
    })
}

/// `sameCategoryExtent`: the two blobs as one list.
#[wasm_bindgen(js_name = sameCategoryExtent)]
pub fn same_category_extent(meta: &[f64], members: &[i32], axis: &str) -> Result<bool, JsError> {
    let [a, b] = check::first(&blobs(meta, members)?, "blob list")?;
    Ok(category_extent::same_category_extent(&a, &b, category_axis(axis)?))
}

/// A join's result: the blobs and how many were joined.
#[wasm_bindgen]
pub struct JoinResult {
    blobs: BlobList,
    joined: usize,
}

#[wasm_bindgen]
impl JoinResult {
    #[wasm_bindgen(getter)]
    pub fn meta(&self) -> Vec<f64> {
        self.blobs.meta()
    }
    #[wasm_bindgen(getter)]
    pub fn members(&self) -> Vec<i32> {
        self.blobs.members()
    }
    #[wasm_bindgen(getter)]
    pub fn joined(&self) -> usize {
        self.joined
    }
}

/// `joinAcrossHatch`: `dividers` undefined for none.
#[wasm_bindgen(js_name = joinAcrossHatch)]
pub fn join_across_hatch(meta: &[f64], members: &[i32], axis: &str, dividers: Option<Vec<f64>>) -> Result<JoinResult, JsError> {
    let r = hatch_join::join_across_hatch(&blobs(meta, members)?, category_axis(axis)?, dividers.as_deref());
    Ok(JoinResult { blobs: BlobList::of(&r.blobs), joined: r.joined })
}

#[wasm_bindgen(js_name = joinAcrossRule)]
pub fn join_across_rule(meta: &[f64], members: &[i32], axis: &str, at_pixel: f64, tolerance_px: f64) -> Result<JoinResult, JsError> {
    let (bs, joined) = rule_join::join_across_rule(&blobs(meta, members)?, category_axis(axis)?, SeveringRule { at_pixel, tolerance_px });
    Ok(JoinResult { blobs: BlobList::of(&bs), joined })
}

fn columns(flat: &[f64]) -> Vec<RunColumn> {
    flat.chunks_exact(3).map(|c| RunColumn { at: c[0], min: c[1], max: c[2] }).collect()
}

/// `splitRunAtDividers`: columns `[at, min, max]` each, `minColumns` NaN for the default. Answers
/// `[pieceCount, ...pieces, ...emptyBands]`, a piece as `[from, to, atFrom, atTo, hasMin, min, hasMax, max, columns]`.
#[wasm_bindgen(js_name = splitRunAtDividers)]
pub fn split_run_at_dividers(cols: &[f64], dividers: &[f64], min_columns: f64) -> Vec<f64> {
    let options = SplitOptions { min_columns: (!min_columns.is_nan()).then(|| min_columns.max(0.0).ceil() as usize) };
    let r = bar_split::split_run_at_dividers(&columns(cols), dividers, options);
    let mut out = vec![r.pieces.len() as f64];
    for p in &r.pieces {
        let flag = |v: Option<f64>| [if v.is_some() { 1.0 } else { 0.0 }, v.unwrap_or(f64::NAN)];
        out.extend_from_slice(&[p.from, p.to, p.at_from, p.at_to]);
        out.extend_from_slice(&flag(p.min));
        out.extend_from_slice(&flag(p.max));
        out.push(p.columns as f64);
    }
    out.extend(r.empty_bands.iter().map(|&b| b as f64));
    out
}

/// `reconcileWithExpected`: `[expected, found, complete, ...emptyBands]`.
#[wasm_bindgen(js_name = reconcileWithExpected)]
pub fn reconcile_with_expected(found: usize, empty_bands: &[u32], expected: usize) -> Vec<f64> {
    let bands: Vec<usize> = empty_bands.iter().map(|&b| b as usize).collect();
    let r = bar_split::reconcile_with_expected(found, &bands, expected);
    let mut out = vec![r.expected as f64, r.found as f64, if r.complete { 1.0 } else { 0.0 }];
    out.extend(r.empty_bands.iter().map(|&b| b as f64));
    out
}

/// `runColumnsFromMembers`: `[at, min, max]` per column.
#[wasm_bindgen(js_name = runColumnsFromMembers)]
pub fn run_columns_from_members(members: &[i32], width: usize, axis: &str) -> Result<Vec<f64>, JsError> {
    Ok(bar_split::run_columns_from_members(members, width, category_axis(axis)?).iter().flat_map(|c| [c.at, c.min, c.max]).collect())
}

/// `extendAcrossOutline`: the box as `[minX, minY, maxX, maxY]`, answered the same way.
#[wasm_bindgen(js_name = extendAcrossOutline)]
pub fn extend_across_outline(data: &[u8], width: usize, height: usize, b: &[f64], axis: &str, fill_luma: f64) -> Result<Vec<f64>, JsError> {
    check::image(data, width, height)?;
    let [min_x, min_y, max_x, max_y] = check::first(b, "box")?;
    let r = bar_outline::extend_across_outline(data, width, height, Box { min_x, min_y, max_x, max_y }, category_axis(axis)?, fill_luma);
    Ok(vec![r.min_x, r.min_y, r.max_x, r.max_y])
}

#[derive(Clone)]
enum Kept {
    Given,
    Made(BarBox),
}

/// `withDetectedBars` on `n` given boxes: proposals `[x0, y0, x1, y1, score]` each, `belongs` and `inDataArea`
/// asked of a box. Answers undefined when the given boxes stand, else `[x0, y0, x1, y1]` per box to `make`.
#[wasm_bindgen(js_name = withDetectedBars)]
pub fn with_detected_bars(n: usize, detected: &[f64], belongs: &BoxTest, in_data_area: &BoxTest) -> Result<Option<Vec<f64>>, JsError> {
    check::room::<Kept>(n as f64, "boxes")?;
    let proposals: Vec<DetectedBarProposal> =
        detected.chunks_exact(5).map(|d| DetectedBarProposal { x0: d[0], y0: d[1], x1: d[2], y1: d[3], score: d[4] }).collect();
    let given = vec![Kept::Given; n];
    let ask = |t: &BoxTest, b: &BarBox| t.test(b.start.x, b.start.y, b.end.x, b.end.y);
    let out = detected_bars::with_detected_bars(&given, &proposals, |b| ask(belongs, b), |b| ask(in_data_area, b), |b| Kept::Made(*b));
    // the given boxes come back only as a whole, untouched; a made list holds nothing else
    if out.iter().any(|k| matches!(k, Kept::Given)) {
        return Ok(None);
    }
    Ok(Some(
        out.iter()
            .flat_map(|k| match k {
                Kept::Made(b) => [b.start.x, b.start.y, b.end.x, b.end.y],
                Kept::Given => [f64::NAN; 4],
            })
            .collect(),
    ))
}
