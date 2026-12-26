//! Bindings for core/heatmapGrid. A SpanMap crosses as a JavaScript object with `toParam(v)` and `toValue(t)`.

use crate::check;
use plottracer_core::model::heatmap_grid::{self as hg, SpanMap};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// A JavaScript SpanMap.
    pub type JsSpanMap;
    #[wasm_bindgen(method, js_name = toParam)]
    pub fn to_param(this: &JsSpanMap, v: f64) -> f64;
    #[wasm_bindgen(method, js_name = toValue)]
    pub fn to_value(this: &JsSpanMap, t: f64) -> f64;
}

struct Map<'a>(&'a JsSpanMap);

impl SpanMap for Map<'_> {
    fn to_param(&self, v: f64) -> f64 {
        self.0.to_param(v)
    }
    fn to_value(&self, t: f64) -> f64 {
        self.0.to_value(t)
    }
}

#[wasm_bindgen(js_name = isPositionOnKey)]
pub fn is_position_on_key(t: f64) -> bool {
    hg::is_position_on_key(t)
}

/// `checkDividers`'s answer: the sorted dividers, or the refusal.
#[wasm_bindgen]
pub struct DividerCheck {
    dividers: Option<Vec<f64>>,
    reason: Option<String>,
}

#[wasm_bindgen]
impl DividerCheck {
    #[wasm_bindgen(getter)]
    pub fn dividers(&self) -> Option<Vec<f64>> {
        self.dividers.clone()
    }
    #[wasm_bindgen(getter)]
    pub fn reason(&self) -> Option<String> {
        self.reason.clone()
    }
}

#[wasm_bindgen(js_name = checkDividers)]
pub fn check_dividers(values: &[f64]) -> DividerCheck {
    match hg::check_dividers(values) {
        Ok(d) => DividerCheck { dividers: Some(d), reason: None },
        Err(r) => DividerCheck { dividers: None, reason: Some(r.as_str().to_string()) },
    }
}

#[wasm_bindgen(js_name = equalDividers)]
pub fn equal_dividers(from: f64, to: f64, count: f64) -> Result<Option<Vec<f64>>, JsError> {
    check::room::<f64>(count + 1.0, "dividers")?;
    Ok(hg::equal_dividers(from, to, count))
}

#[wasm_bindgen(js_name = moveDivider)]
pub fn move_divider(dividers: &[f64], index: f64, value: f64) -> Option<Vec<f64>> {
    hg::move_divider(dividers, index, value)
}

#[wasm_bindgen(js_name = insertDivider)]
pub fn insert_divider(dividers: &[f64], value: f64) -> Option<Vec<f64>> {
    hg::insert_divider(dividers, value)
}

#[wasm_bindgen(js_name = removeDivider)]
pub fn remove_divider(dividers: &[f64], index: f64) -> Option<Vec<f64>> {
    hg::remove_divider(dividers, index)
}

/// `cellsOf`: `[col, row, xMin, xMax, yMin, yMax]` per cell, or undefined for null.
#[wasm_bindgen(js_name = cellsOf)]
pub fn cells_of(x_dividers: &[f64], y_dividers: &[f64]) -> Option<Vec<f64>> {
    hg::cells_of(x_dividers, y_dividers)
        .map(|cs| cs.iter().flat_map(|c| [c.col as f64, c.row as f64, c.x_min, c.x_max, c.y_min, c.y_max]).collect())
}

/// `cellIndexAt`: `[col, row]`, or empty for null.
#[wasm_bindgen(js_name = cellIndexAt)]
pub fn cell_index_at(x_dividers: &[f64], y_dividers: &[f64], x: f64, y: f64) -> Vec<f64> {
    hg::cell_index_at(x_dividers, y_dividers, x, y).map_or(vec![], |(c, r)| vec![c as f64, r as f64])
}

#[wasm_bindgen(js_name = gridParamsFrom)]
pub fn grid_params_from(dividers: &[f64], v1: f64, v2: f64, map: Option<JsSpanMap>) -> Option<Vec<f64>> {
    let m = map.as_ref().map(Map);
    hg::grid_params_from(dividers, v1, v2, m.as_ref().map(|m| m as &dyn SpanMap))
}

#[wasm_bindgen(js_name = dividersFromParams)]
pub fn dividers_from_params(params: &[f64], v1: f64, v2: f64, map: Option<JsSpanMap>) -> Option<Vec<f64>> {
    let m = map.as_ref().map(Map);
    hg::dividers_from_params(params, v1, v2, m.as_ref().map(|m| m as &dyn SpanMap))
}
