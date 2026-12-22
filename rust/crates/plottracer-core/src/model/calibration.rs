//! Rust port of `core/calibration.ts`: an ordered list of calibration points, each pairing a pixel position with
//! two or three values exactly as the user entered them (nothing is parsed here), plus a set of selected point
//! indices for the UI. Every axes class reads its reference points from one of these.

/// A value as typed or read from a project file: a number or a text. Absent (null or undefined in the TypeScript)
/// is `None` wherever one of these appears.
#[derive(Debug, Clone, PartialEq)]
pub enum CalValue {
    Num(f64),
    Str(String),
}

impl From<f64> for CalValue {
    fn from(v: f64) -> Self {
        CalValue::Num(v)
    }
}
impl From<&str> for CalValue {
    fn from(v: &str) -> Self {
        CalValue::Str(v.to_string())
    }
}
impl From<String> for CalValue {
    fn from(v: String) -> Self {
        CalValue::Str(v)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationPoint {
    pub px: f64,
    pub py: f64,
    pub dx: Option<CalValue>,
    pub dy: Option<CalValue>,
    /// Always `None` on a calibration with fewer than three slots.
    pub dz: Option<CalValue>,
}

#[derive(Debug, Clone, PartialEq)]
struct StoredPoint {
    px: f64,
    py: f64,
    /// One entry per value slot; the third exists only for 3-slot calibrations.
    values: Vec<Option<CalValue>>,
}

/// Search radius, in pixels, when the caller gives none.
const DEFAULT_PICK_RADIUS: f64 = 50.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Calibration {
    slots: usize,
    points: Vec<StoredPoint>,
    selected: Vec<i64>,
}

impl Default for Calibration {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Calibration {
    /// `dim` defaults to 2.
    pub fn new(dim: Option<usize>) -> Self {
        Calibration { slots: dim.unwrap_or(2), points: Vec::new(), selected: Vec::new() }
    }

    pub fn get_count(&self) -> usize {
        self.points.len()
    }

    pub fn get_dimensions(&self) -> usize {
        self.slots
    }

    pub fn add_point(&mut self, px: f64, py: f64, dx: Option<CalValue>, dy: Option<CalValue>, dz: Option<CalValue>) {
        let values = self.slot_values(dx, dy, dz);
        self.points.push(StoredPoint { px, py, values });
    }

    pub fn get_point(&self, index: i64) -> Option<CalibrationPoint> {
        let p = self.at(index)?;
        Some(CalibrationPoint {
            px: p.px,
            py: p.py,
            dx: p.values[0].clone(),
            dy: p.values[1].clone(),
            dz: if self.slots >= 3 { p.values.get(2).cloned().flatten() } else { None },
        })
    }

    pub fn change_point_px(&mut self, index: i64, npx: f64, npy: f64) {
        if let Some(p) = self.at_mut(index) {
            p.px = npx;
            p.py = npy;
        }
    }

    pub fn set_data_at(&mut self, index: i64, dx: Option<CalValue>, dy: Option<CalValue>, dz: Option<CalValue>) {
        let values = self.slot_values(dx, dy, dz);
        if let Some(p) = self.at_mut(index) {
            p.values = values;
        }
    }

    /// Index of the closest point within `threshold` pixels (inclusive), or -1. Only a strictly closer point
    /// displaces an earlier one, so ties go to the lowest index; a NaN distance never passes the comparisons.
    pub fn find_nearest_point(&self, x: f64, y: f64, threshold: Option<f64>) -> i64 {
        let limit = threshold.unwrap_or(DEFAULT_PICK_RADIUS);
        let mut best = -1i64;
        let mut best_dist = f64::INFINITY;
        for (i, p) in self.points.iter().enumerate() {
            let dx = p.px - x;
            let dy = p.py - y;
            let d = (dx * dx + dy * dy).sqrt();
            if d <= limit && (best == -1 || d < best_dist) {
                best = i as i64;
                best_dist = d;
            }
        }
        best
    }

    /// Any index is accepted, as in the TypeScript (selection is UI state, not validated against the points).
    pub fn select_point(&mut self, index: i64) {
        if !self.selected.contains(&index) {
            self.selected.push(index);
        }
    }

    pub fn select_nearest_point(&mut self, x: f64, y: f64, threshold: Option<f64>) {
        let i = self.find_nearest_point(x, y, threshold);
        if i != -1 {
            self.select_point(i);
        }
    }

    pub fn get_selected_points(&self) -> Vec<i64> {
        self.selected.clone()
    }

    pub fn unselect_all(&mut self) {
        self.selected.clear();
    }

    pub fn is_point_selected(&self, index: i64) -> bool {
        self.selected.contains(&index)
    }

    fn at(&self, index: i64) -> Option<&StoredPoint> {
        if index >= 0 { self.points.get(index as usize) } else { None }
    }

    fn at_mut(&mut self, index: i64) -> Option<&mut StoredPoint> {
        if index >= 0 { self.points.get_mut(index as usize) } else { None }
    }

    /// A third value is kept only when the calibration has a third slot, so it can never end up anywhere else.
    fn slot_values(&self, dx: Option<CalValue>, dy: Option<CalValue>, dz: Option<CalValue>) -> Vec<Option<CalValue>> {
        if self.slots >= 3 { vec![dx, dy, dz] } else { vec![dx, dy] }
    }
}
