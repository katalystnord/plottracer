//! Bindings for core/bandedAxis: its functions and the BandedAxis class. A point crosses as x and y, a list of
//! points flat, a convention and a clicks kind as their TypeScript strings.

use crate::check;
use plottracer_core::model::banded_axis::{self as ba, CategoryAxisPoint as P, CategoryClicks, Outside, TickConvention};
use wasm_bindgen::prelude::*;

fn convention(s: &str) -> Result<TickConvention, JsError> {
    TickConvention::parse(s).ok_or_else(|| JsError::new(&format!("not a tick convention: {s}")))
}

fn flat(ps: &[P]) -> Vec<f64> {
    ps.iter().flat_map(|p| [p.x, p.y]).collect()
}

fn index(i: Option<usize>) -> Option<u32> {
    i.map(|i| i as u32)
}

#[wasm_bindgen(js_name = tickCountFor)]
pub fn tick_count_for(c: &str, category_count: f64) -> Result<usize, JsError> {
    Ok(ba::tick_count_for(convention(c)?, category_count))
}

#[wasm_bindgen(js_name = generateTickParams)]
pub fn generate_tick_params(c: &str, category_count: f64) -> Result<Vec<f64>, JsError> {
    check::room::<f64>(category_count, "ticks")?;
    Ok(ba::generate_tick_params(convention(c)?, category_count))
}

#[wasm_bindgen(js_name = dividerParamsFrom)]
pub fn divider_params_from(c: &str, tick_params: &[f64]) -> Result<Vec<f64>, JsError> {
    Ok(ba::divider_params_from(convention(c)?, tick_params))
}

/// `edgesFromClicks`: the two edges flat.
#[wasm_bindgen(js_name = edgesFromClicks)]
#[allow(clippy::too_many_arguments)]
pub fn edges_from_clicks(ax: f64, ay: f64, bx: f64, by: f64, count: f64, c: &str, clicked: &str) -> Result<Vec<f64>, JsError> {
    let clicked = CategoryClicks::parse(clicked).ok_or_else(|| JsError::new(&format!("not a clicks kind: {clicked}")))?;
    Ok(flat(&ba::edges_from_clicks(P { x: ax, y: ay }, P { x: bx, y: by }, count, convention(c)?, clicked)))
}

#[wasm_bindgen(js_name = bandIndexForParam)]
pub fn band_index_for_param(t: f64, dividers: &[f64]) -> Option<u32> {
    index(ba::band_index_for_param(t, dividers))
}

#[wasm_bindgen(js_name = bandCoordinateForParam)]
pub fn band_coordinate_for_param(t: f64, dividers: &[f64]) -> Option<f64> {
    ba::band_coordinate_for_param(t, dividers)
}

/// `bandIndexIn`: `refuse` true for 'refuse', false for 'clamp'.
#[wasm_bindgen(js_name = bandIndexIn)]
pub fn band_index_in(dividers: &[f64], v: f64, refuse: bool) -> Option<u32> {
    index(ba::band_index_in(dividers, v, if refuse { Outside::Refuse } else { Outside::Clamp }))
}

#[wasm_bindgen(js_name = paramOfSpan)]
pub fn param_of_span(v: f64, from: f64, to: f64) -> f64 {
    ba::param_of_span(v, from, to)
}

#[wasm_bindgen(js_name = valueOfSpan)]
pub fn value_of_span(t: f64, from: f64, to: f64) -> f64 {
    ba::value_of_span(t, from, to)
}

/// `pointAtParam`: the edges as `[ax, ay, bx, by]`.
#[wasm_bindgen(js_name = pointAtParam)]
pub fn point_at_param(edges: &[f64], t: f64) -> Result<Vec<f64>, JsError> {
    let edges: [f64; 4] = check::first(edges, "axis's edges")?;
    let p = ba::point_at_param(&[P { x: edges[0], y: edges[1] }, P { x: edges[2], y: edges[3] }], t);
    Ok(vec![p.x, p.y])
}

#[wasm_bindgen(js_name = paramAtPoint)]
pub fn param_at_point(edges: &[f64], x: f64, y: f64) -> Result<f64, JsError> {
    let edges: [f64; 4] = check::first(edges, "axis's edges")?;
    Ok(ba::param_at_point(&[P { x: edges[0], y: edges[1] }, P { x: edges[2], y: edges[3] }], P { x, y }))
}

/// The BandedAxis class.
#[wasm_bindgen]
pub struct BandedAxis {
    inner: ba::BandedAxis,
}

impl Default for BandedAxis {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl BandedAxis {
    #[wasm_bindgen(constructor)]
    pub fn new() -> BandedAxis {
        BandedAxis { inner: ba::BandedAxis::new() }
    }
    #[wasm_bindgen(js_name = setEdges)]
    pub fn set_edges(&mut self, ax: f64, ay: f64, bx: f64, by: f64) -> bool {
        self.inner.set_edges(P { x: ax, y: ay }, P { x: bx, y: by })
    }
    #[wasm_bindgen(js_name = moveEdges)]
    pub fn move_edges(&mut self, ax: f64, ay: f64, bx: f64, by: f64) -> bool {
        self.inner.move_edges(P { x: ax, y: ay }, P { x: bx, y: by })
    }
    /// The edges flat, or undefined for none.
    #[wasm_bindgen(js_name = getEdges)]
    pub fn get_edges(&self) -> Option<Vec<f64>> {
        self.inner.get_edges().map(|e| flat(e))
    }
    #[wasm_bindgen(js_name = hasGeometry)]
    pub fn has_geometry(&self) -> bool {
        self.inner.has_geometry()
    }
    #[wasm_bindgen(js_name = getConvention)]
    pub fn get_convention(&self) -> String {
        self.inner.get_convention().as_str().to_string()
    }
    /// False for a string that is not a convention, as the TypeScript refuses one.
    #[wasm_bindgen(js_name = setConvention)]
    pub fn set_convention(&mut self, c: &str) -> bool {
        TickConvention::parse(c).is_some_and(|c| self.inner.set_convention(c))
    }
    #[wasm_bindgen(js_name = getCount)]
    pub fn get_count(&self) -> f64 {
        self.inner.get_count()
    }
    #[wasm_bindgen(js_name = clearBands)]
    pub fn clear_bands(&mut self) {
        self.inner.clear_bands()
    }
    #[wasm_bindgen(js_name = setCount)]
    pub fn set_count(&mut self, count: f64) -> Result<bool, JsError> {
        check::room::<f64>(count, "ticks")?;
        Ok(self.inner.set_count(count))
    }
    pub fn regenerate(&mut self) -> bool {
        self.inner.regenerate()
    }
    #[wasm_bindgen(js_name = restoreTickParams)]
    pub fn restore_tick_params(&mut self, params: &[f64], adjusted: bool) -> bool {
        self.inner.restore_tick_params(params, adjusted)
    }
    #[wasm_bindgen(js_name = ticksAreStale)]
    pub fn ticks_are_stale(&self) -> bool {
        self.inner.ticks_are_stale()
    }
    #[wasm_bindgen(js_name = getTickParams)]
    pub fn get_tick_params(&self) -> Vec<f64> {
        self.inner.get_tick_params().to_vec()
    }
    #[wasm_bindgen(js_name = getTickPoints)]
    pub fn get_tick_points(&self) -> Vec<f64> {
        flat(&self.inner.get_tick_points())
    }
    #[wasm_bindgen(js_name = getDividerParams)]
    pub fn get_divider_params(&self) -> Vec<f64> {
        self.inner.get_divider_params()
    }
    #[wasm_bindgen(js_name = getDividerPoints)]
    pub fn get_divider_points(&self) -> Vec<f64> {
        flat(&self.inner.get_divider_points())
    }
    #[wasm_bindgen(js_name = hasAdjustments)]
    pub fn has_adjustments(&self) -> bool {
        self.inner.has_adjustments()
    }
    #[wasm_bindgen(js_name = moveTick)]
    pub fn move_tick(&mut self, index: f64, x: f64, y: f64) -> bool {
        self.inner.move_tick(index, P { x, y })
    }
    #[wasm_bindgen(js_name = bandIndexAt)]
    pub fn band_index_at(&self, x: f64, y: f64) -> Option<u32> {
        index(self.inner.band_index_at(P { x, y }))
    }
    #[wasm_bindgen(js_name = bandCoordinateAt)]
    pub fn band_coordinate_at(&self, x: f64, y: f64) -> Option<f64> {
        self.inner.band_coordinate_at(P { x, y })
    }
}

fn clicks(s: &str) -> Result<CategoryClicks, JsError> {
    CategoryClicks::parse(s).ok_or_else(|| JsError::new(&format!("not a clicks kind: {s}")))
}

/// The CategoryAxis class. Its `name` is a plain field the bridge keeps.
#[wasm_bindgen]
pub struct CategoryAxis {
    inner: plottracer_core::model::category_axis::CategoryAxis,
}

impl Default for CategoryAxis {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl CategoryAxis {
    #[wasm_bindgen(constructor)]
    pub fn new() -> CategoryAxis {
        CategoryAxis { inner: plottracer_core::model::category_axis::CategoryAxis::new() }
    }
    #[wasm_bindgen(js_name = addCategory)]
    pub fn add_category(&mut self, name: String) -> usize {
        self.inner.add_category(name)
    }
    #[wasm_bindgen(js_name = renameCategory)]
    pub fn rename_category(&mut self, index: f64, new_name: String) -> bool {
        self.inner.rename_category(index, new_name)
    }
    #[wasm_bindgen(js_name = getCategories)]
    pub fn get_categories(&self) -> Vec<String> {
        self.inner.get_categories().to_vec()
    }
    #[wasm_bindgen(js_name = getCategoryCount)]
    pub fn get_category_count(&self) -> usize {
        self.inner.get_category_count()
    }
    #[wasm_bindgen(js_name = getCategoryIndex)]
    pub fn get_category_index(&self, name: &str) -> f64 {
        self.inner.get_category_index(name) as f64
    }
    #[wasm_bindgen(js_name = reorderCategories)]
    pub fn reorder_categories(&mut self, order: &[f64]) -> bool {
        self.inner.reorder_categories(order)
    }
    #[wasm_bindgen(js_name = removeCategory)]
    pub fn remove_category(&mut self, index: f64) -> bool {
        self.inner.remove_category(index)
    }
    #[wasm_bindgen(js_name = setAxisEdges)]
    pub fn set_axis_edges(&mut self, ax: f64, ay: f64, bx: f64, by: f64) -> bool {
        self.inner.set_axis_edges(P { x: ax, y: ay }, P { x: bx, y: by })
    }
    #[wasm_bindgen(js_name = getAxisEdges)]
    pub fn get_axis_edges(&self) -> Option<Vec<f64>> {
        self.inner.get_axis_edges().map(|e| flat(e))
    }
    #[wasm_bindgen(js_name = hasGeometry)]
    pub fn has_geometry(&self) -> bool {
        self.inner.has_geometry()
    }
    #[wasm_bindgen(js_name = markCategories)]
    pub fn mark_categories(&mut self) {
        self.inner.mark_categories()
    }
    #[wasm_bindgen(js_name = categoriesMarked)]
    pub fn categories_marked(&self) -> bool {
        self.inner.categories_marked()
    }
    #[wasm_bindgen(js_name = getClicked)]
    pub fn get_clicked(&self) -> String {
        self.inner.get_clicked().as_str().to_string()
    }
    #[wasm_bindgen(js_name = setClicked)]
    pub fn set_clicked(&mut self, clicked: &str) -> Result<(), JsError> {
        self.inner.set_clicked(clicks(clicked)?);
        Ok(())
    }
    #[wasm_bindgen(js_name = getConvention)]
    pub fn get_convention(&self) -> String {
        self.inner.get_convention().as_str().to_string()
    }
    /// False for a string that is not a convention, as the TypeScript refuses one.
    #[wasm_bindgen(js_name = setConvention)]
    pub fn set_convention(&mut self, c: &str) -> bool {
        TickConvention::parse(c).is_some_and(|c| self.inner.set_convention(c))
    }
    #[wasm_bindgen(js_name = setCategoryCount)]
    pub fn set_category_count(&mut self, count: f64) -> Result<bool, JsError> {
        check::room::<String>(count, "categories")?;
        Ok(self.inner.set_category_count(count))
    }
    #[wasm_bindgen(js_name = regenerateTicks)]
    pub fn regenerate_ticks(&mut self) -> bool {
        self.inner.regenerate_ticks()
    }
    #[wasm_bindgen(js_name = restoreTickParams)]
    pub fn restore_tick_params(&mut self, params: &[f64], adjusted: bool) -> bool {
        self.inner.restore_tick_params(params, adjusted)
    }
    #[wasm_bindgen(js_name = ticksAreStale)]
    pub fn ticks_are_stale(&self) -> bool {
        self.inner.ticks_are_stale()
    }
    #[wasm_bindgen(js_name = getTickParams)]
    pub fn get_tick_params(&self) -> Vec<f64> {
        self.inner.get_tick_params().to_vec()
    }
    #[wasm_bindgen(js_name = getTickPoints)]
    pub fn get_tick_points(&self) -> Vec<f64> {
        flat(&self.inner.get_tick_points())
    }
    #[wasm_bindgen(js_name = getDividerParams)]
    pub fn get_divider_params(&self) -> Vec<f64> {
        self.inner.get_divider_params()
    }
    #[wasm_bindgen(js_name = getDividerPoints)]
    pub fn get_divider_points(&self) -> Vec<f64> {
        flat(&self.inner.get_divider_points())
    }
    #[wasm_bindgen(js_name = hasAdjustments)]
    pub fn has_adjustments(&self) -> bool {
        self.inner.has_adjustments()
    }
    #[wasm_bindgen(js_name = hasDeclaredCount)]
    pub fn has_declared_count(&self) -> bool {
        self.inner.has_declared_count()
    }
    #[wasm_bindgen(js_name = markCountDeclared)]
    pub fn mark_count_declared(&mut self) {
        self.inner.mark_count_declared()
    }
    #[wasm_bindgen(js_name = moveTick)]
    pub fn move_tick(&mut self, index: f64, x: f64, y: f64) -> bool {
        self.inner.move_tick(index, P { x, y })
    }
    #[wasm_bindgen(js_name = bandIndexAt)]
    pub fn band_index_at(&self, x: f64, y: f64) -> Option<u32> {
        index(self.inner.band_index_at(P { x, y }))
    }
    #[wasm_bindgen(js_name = bandCoordinateAt)]
    pub fn band_coordinate_at(&self, x: f64, y: f64) -> Option<f64> {
        self.inner.band_coordinate_at(P { x, y })
    }
}
