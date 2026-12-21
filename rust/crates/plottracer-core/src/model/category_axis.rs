//! Rust port of `core/categoryAxis.ts`: a category axis, an ordered NAME LIST that one or more datasets share, plus
//! the band geometry that divides and labels the axis on the figure.
//!
//! Not a calibrated axis: no measured value depends on it. A bar's value comes from the value axis; ticks only
//! divide and label, so a misplaced tick costs a mislabeled row, visible and fixed by a drag, never a wrong number.
//!
//! A dataset records its category as an INDEX into this list (`metadata.categoryIndex`), not a copied string, so a
//! rename reaches every bound series at once. Names are always strings and never coerced ("2019" stays text).
//!
//! The band mechanism is COMPOSED from `model::banded_axis`. The one fact kept here is the count: for a category
//! axis the number of bands IS the name list's length, synchronized on regeneration rather than stored twice.
//!
//! The band geometry functions are re-exported, as the TypeScript re-exports them.

pub use super::banded_axis::{
    band_index_for_param, divider_params_from, generate_tick_params, param_at_point, point_at_param, tick_count_for,
    CategoryAxisPoint, CategoryClicks, TickConvention,
};
use super::banded_axis::BandedAxis;

fn is_whole(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0
}

fn index_in(index: f64, len: usize) -> Option<usize> {
    (is_whole(index) && index >= 0.0 && index < len as f64).then_some(index as usize)
}

#[derive(Debug, Clone, PartialEq)]
pub struct CategoryAxis {
    pub name: String,
    categories: Vec<String>,
    bands: BandedAxis,
    /// Whether the user DECLARED how many categories there are. Not the same as a nonempty list: categories also
    /// arrive one at a time as bars are captured, and reading one for the other filed the first bar one way and
    /// every later bar the other (a past defect).
    count_declared: bool,
    /// The stage's ending: the user said the ticks are where they want them. Not the same as "the ticks exist",
    /// which is true the moment the calibration walk finishes. On the model, so a reopened project does not ask
    /// again.
    marked: bool,
    clicked: CategoryClicks,
}

impl Default for CategoryAxis {
    fn default() -> Self {
        CategoryAxis {
            name: "Category".into(),
            categories: Vec::new(),
            bands: BandedAxis::new(),
            count_declared: false,
            marked: false,
            clicked: CategoryClicks::Ticks,
        }
    }
}

impl CategoryAxis {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a category and returns its index. Deliberately does not regenerate (see `ticks_are_stale`).
    pub fn add_category(&mut self, name: String) -> usize {
        self.categories.push(name);
        self.categories.len() - 1
    }

    /// Renames in place; false for an index that names no category.
    pub fn rename_category(&mut self, index: f64, new_name: String) -> bool {
        match index_in(index, self.categories.len()) {
            Some(i) => {
                self.categories[i] = new_name;
                true
            }
            None => false,
        }
    }

    pub fn get_categories(&self) -> &[String] {
        &self.categories
    }

    pub fn get_category_count(&self) -> usize {
        self.categories.len()
    }

    /// The first category of that name, or -1.
    pub fn get_category_index(&self, name: &str) -> i64 {
        self.categories.iter().position(|c| c == name).map_or(-1, |i| i as i64)
    }

    /// `order[new] = old`, refused (false, untouched) unless `order` is a permutation of `0..count`. Bound
    /// datasets' `categoryIndex` must be remapped by the caller in the same operation: this list cannot see them.
    pub fn reorder_categories(&mut self, order: &[f64]) -> bool {
        let n = self.categories.len();
        if order.len() != n {
            return false;
        }
        let mut seen = vec![false; n];
        for &old in order {
            match index_in(old, n) {
                Some(i) if !seen[i] => seen[i] = true,
                _ => return false,
            }
        }
        self.categories = order.iter().map(|&old| self.categories[old as usize].clone()).collect();
        true
    }

    /// Removes a category, shifting later indexes down. Not guarded against orphaning a bound tuple: that check and
    /// the remap belong to the caller, which can see the datasets.
    pub fn remove_category(&mut self, index: f64) -> bool {
        match index_in(index, self.categories.len()) {
            Some(i) => {
                self.categories.remove(i);
                true
            }
            None => false,
        }
    }

    /// Place the two edges that ARE the axis, and regenerate the ticks. Refuses a degenerate axis.
    pub fn set_axis_edges(&mut self, a: CategoryAxisPoint, b: CategoryAxisPoint) -> bool {
        if !self.bands.set_edges(a, b) {
            return false;
        }
        self.regenerate_ticks();
        true
    }

    pub fn get_axis_edges(&self) -> Option<&[CategoryAxisPoint; 2]> {
        self.bands.get_edges()
    }

    pub fn has_geometry(&self) -> bool {
        self.bands.has_geometry()
    }

    pub fn mark_categories(&mut self) {
        self.marked = true;
    }

    pub fn categories_marked(&self) -> bool {
        self.marked
    }

    pub fn get_clicked(&self) -> CategoryClicks {
        self.clicked
    }

    pub fn set_clicked(&mut self, clicked: CategoryClicks) {
        self.clicked = clicked;
    }

    pub fn get_convention(&self) -> TickConvention {
        self.bands.get_convention()
    }

    /// Switching convention regenerates: the marks move and the user sees which matches the figure.
    pub fn set_convention(&mut self, convention: TickConvention) -> bool {
        if !self.bands.set_convention(convention) {
            return false;
        }
        self.regenerate_ticks();
        true
    }

    /// Declare how many categories the figure has: the name list is resized (new ones blank, never an invented
    /// name; shrinking drops the trailing ones) and the ticks regenerate. Refuses anything but a positive whole
    /// number.
    pub fn set_category_count(&mut self, count: f64) -> bool {
        if !is_whole(count) || count < 1.0 {
            return false;
        }
        self.categories.resize(count as usize, String::new());
        self.count_declared = true;
        self.regenerate_ticks();
        true
    }

    /// Rebuild the evenly spaced ticks, discarding adjustments. The count is synchronized here and only here; an
    /// empty list takes `clear_bands`, since zero bands is not a count `BandedAxis` will accept.
    pub fn regenerate_ticks(&mut self) -> bool {
        let declared = self.categories.len();
        if declared >= 1 {
            self.bands.set_count(declared as f64);
        } else {
            self.bands.clear_bands();
        }
        self.bands.has_geometry()
    }

    /// Restore ticks from a loaded file (see `BandedAxis::restore_tick_params`), measured against the name list's
    /// length, synchronized first so a stale band count cannot silently decide the load.
    pub fn restore_tick_params(&mut self, params: &[f64], adjusted: bool) -> bool {
        let declared = self.categories.len();
        if declared >= 1 {
            if declared as f64 != self.bands.get_count() {
                self.bands.set_count(declared as f64);
            }
        } else {
            self.bands.clear_bands();
        }
        self.bands.restore_tick_params(params, adjusted)
    }

    /// Whether the ticks no longer match the NAME LIST: only after a category was added or removed through the
    /// naming path without a regeneration.
    pub fn ticks_are_stale(&self) -> bool {
        self.bands.has_geometry()
            && self.bands.get_tick_params().len() != tick_count_for(self.get_convention(), self.categories.len() as f64)
    }

    pub fn get_tick_params(&self) -> &[f64] {
        self.bands.get_tick_params()
    }

    pub fn get_tick_points(&self) -> Vec<CategoryAxisPoint> {
        self.bands.get_tick_points()
    }

    pub fn get_divider_params(&self) -> Vec<f64> {
        self.bands.get_divider_params()
    }

    pub fn get_divider_points(&self) -> Vec<CategoryAxisPoint> {
        self.bands.get_divider_points()
    }

    pub fn has_adjustments(&self) -> bool {
        self.bands.has_adjustments()
    }

    pub fn has_declared_count(&self) -> bool {
        self.count_declared
    }

    /// Restoring a loaded file's declared-count flag.
    pub fn mark_count_declared(&mut self) {
        self.count_declared = true;
    }

    /// Drag one tick; see `BandedAxis::move_tick`.
    pub fn move_tick(&mut self, index: f64, point: CategoryAxisPoint) -> bool {
        self.bands.move_tick(index, point)
    }

    /// Which category `point` belongs to: a declaration, not a guess from whichever series was captured first.
    pub fn band_index_at(&self, point: CategoryAxisPoint) -> Option<usize> {
        self.bands.band_index_at(point)
    }

    /// Where `point` sits among the categories as a continuous coordinate, for a measured extent.
    pub fn band_coordinate_at(&self, point: CategoryAxisPoint) -> Option<f64> {
        self.bands.band_coordinate_at(point)
    }
}
