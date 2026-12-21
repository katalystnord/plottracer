//! Rust port of `core/dataset.ts`: one captured series.
//!
//! An ordered list of image-pixel points with optional per-point metadata, series-level properties, and the optional
//! slot/tuple structure that groups several points into one datum (box plots, error bars, bar corners). Pixels
//! only; the bound axes turn them into data.
//!
//! Indexes are `i64` because the TypeScript accepts any number and answers negative or out-of-range ones in
//! specific ways (refusal, `-1`, or JavaScript's `splice` rules), which this port keeps. A fractional index cannot be
//! expressed here; the TypeScript's `Number.isInteger` refusals for those have no Rust counterpart.
//!
//! Tuples name points BY INDEX, so every mutation that moves points also has to move those references; the methods
//! below say which ones do it themselves and which leave it to the caller (`remove_pixel_at_index` does not:
//! `refresh_tuples_after_pixel_removal` is the caller's second step).

use super::color::Color;
use serde_json::{Map, Value};
use std::fmt;

/// Per-point metadata. Null and absent are different claims in a project file (a written `null` versus no key),
/// though neither counts as carrying metadata.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum PixelMetadata {
    #[default]
    Absent,
    Null,
    Map(Map<String, Value>),
}

impl PixelMetadata {
    pub fn carries(&self) -> bool {
        matches!(self, PixelMetadata::Map(_))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PixelPoint {
    pub x: f64,
    pub y: f64,
    pub metadata: PixelMetadata,
}

/// One datum's slots: each the index of a point, or `None` for an unfilled slot.
pub type Tuple = Vec<Option<i64>>;

/// The TypeScript throws in these cases; the Rust returns them.
#[derive(Debug, Clone, PartialEq)]
pub enum DatasetError {
    /// `Dataset: no tuple at index N`: a tuple operation named a tuple that does not exist.
    NoTuple(i64),
    /// `get_tuple_index` met a hole in the tuple list (left by `add_empty_tuple_at` past the end).
    HoleInTuples,
}

impl fmt::Display for DatasetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DatasetError::NoTuple(i) => write!(f, "Dataset: no tuple at index {i}"),
            DatasetError::HoleInTuples => write!(f, "Dataset: a hole in the tuple list"),
        }
    }
}

impl std::error::Error for DatasetError {}

/// Radius `find_nearest_pixel` searches when the caller gives none.
pub const DEFAULT_SEARCH_RADIUS: f64 = 50.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    pub name: String,
    pub variable_names: Vec<String>,
    pub color_rgb: Color,
    /// Kept for the constructor's signature; nothing observable depends on it.
    #[allow(dead_code)]
    dimension: usize,
    points: Vec<PixelPoint>,
    point_metadata_keys: Vec<String>,
    series_metadata: Map<String, Value>,
    slot_names: Vec<String>,
    /// `None` is a hole in the list, which only `add_empty_tuple_at` past the end can leave.
    tuples: Vec<Option<Tuple>>,
    /// How many current points carry metadata; `has_metadata` is this above zero, which stays right through every
    /// add, remove, clear and reorder.
    metadata_count: usize,
}

impl Default for Dataset {
    fn default() -> Self {
        Dataset::new(None)
    }
}

/// JavaScript's `splice` start: a negative index counts from the end, and both ends clamp.
fn splice_start(index: i64, len: usize) -> usize {
    let len = len as i64;
    (if index < 0 { (len + index).max(0) } else { index.min(len) }) as usize
}

fn in_range(index: i64, len: usize) -> bool {
    index >= 0 && (index as usize) < len
}

/// `tuple[g]` as JavaScript reads it: past the end, negative, or a hole all read as no point.
fn slot(tuple: &Tuple, g: i64) -> Option<i64> {
    if in_range(g, tuple.len()) { tuple[g as usize] } else { None }
}

/// `tuple[g] = v` as JavaScript writes it: past the end grows the tuple with empty slots. A negative `g` sets a
/// property JavaScript arrays carry but never iterate; no slot changes, so here it is dropped.
fn set_slot(tuple: &mut Tuple, g: i64, v: Option<i64>) {
    if g < 0 {
        return;
    }
    let g = g as usize;
    if g >= tuple.len() {
        tuple.resize(g + 1, None);
    }
    tuple[g] = v;
}

impl Dataset {
    /// `dim` defaults to 2.
    pub fn new(dim: Option<usize>) -> Self {
        Dataset {
            name: "Default Dataset".into(),
            variable_names: vec!["x".into(), "y".into()],
            color_rgb: Color::rgba(200.0, 0.0, 0.0, 255.0),
            dimension: dim.unwrap_or(2),
            points: Vec::new(),
            point_metadata_keys: Vec::new(),
            series_metadata: Map::new(),
            slot_names: Vec::new(),
            tuples: Vec::new(),
            metadata_count: 0,
        }
    }

    pub fn has_metadata(&self) -> bool {
        self.metadata_count > 0
    }

    pub fn set_metadata_keys(&mut self, keys: Vec<String>) {
        self.point_metadata_keys = keys;
    }

    pub fn get_metadata_keys(&self) -> &[String] {
        &self.point_metadata_keys
    }

    /// Appends a point and returns its index.
    pub fn add_pixel(&mut self, x: f64, y: f64, metadata: PixelMetadata) -> usize {
        if metadata.carries() {
            self.metadata_count += 1;
        }
        self.points.push(PixelPoint { x, y, metadata });
        self.points.len() - 1
    }

    pub fn get_pixel(&self, index: i64) -> Option<&PixelPoint> {
        if in_range(index, self.points.len()) { Some(&self.points[index as usize]) } else { None }
    }

    pub fn get_all_pixels(&self) -> &[PixelPoint] {
        &self.points
    }

    /// Moves a point; an index that names no point is ignored.
    pub fn set_pixel_at(&mut self, index: i64, x: f64, y: f64) {
        if in_range(index, self.points.len()) {
            let p = &mut self.points[index as usize];
            p.x = x;
            p.y = y;
        }
    }

    /// Replaces a point's metadata; an index that names no point is ignored.
    pub fn set_metadata_at(&mut self, index: i64, metadata: PixelMetadata) {
        if !in_range(index, self.points.len()) {
            return;
        }
        let p = &mut self.points[index as usize];
        if p.metadata.carries() {
            self.metadata_count -= 1;
        }
        if metadata.carries() {
            self.metadata_count += 1;
        }
        p.metadata = metadata;
    }

    /// Inserts a point where JavaScript's `splice(index, 0, p)` would.
    ///
    /// Tuples name points by index, so every reference at or past `index` (the raw argument, as the TypeScript
    /// compares it) moves up with the point it refers to.
    pub fn insert_pixel(&mut self, index: i64, x: f64, y: f64, metadata: PixelMetadata) {
        if metadata.carries() {
            self.metadata_count += 1;
        }
        let at = splice_start(index, self.points.len());
        self.points.insert(at, PixelPoint { x, y, metadata });
        for tuple in self.tuples.iter_mut().flatten() {
            for v in tuple.iter_mut().flatten() {
                if *v >= index {
                    *v += 1;
                }
            }
        }
    }

    /// Removes a point; tuples are NOT updated (see `refresh_tuples_after_pixel_removal`).
    pub fn remove_pixel_at_index(&mut self, index: i64) {
        if in_range(index, self.points.len()) {
            self.drop_point(index as usize);
        }
    }

    /// Removes the last point and returns its index, or -1 when there is none.
    pub fn remove_last_pixel(&mut self) -> i64 {
        if self.points.is_empty() {
            return -1;
        }
        let last = self.points.len() - 1;
        self.drop_point(last);
        last as i64
    }

    /// The nearest point within `threshold` pixels (inclusive), or -1. `None` searches `DEFAULT_SEARCH_RADIUS`.
    /// A NaN radius finds nothing, since NaN fails every comparison. A radius given as text goes through
    /// `js_parse_float` first, as the TypeScript does.
    pub fn find_nearest_pixel(&self, x: f64, y: f64, threshold: Option<f64>) -> i64 {
        let radius = threshold.unwrap_or(DEFAULT_SEARCH_RADIUS);
        let mut best = -1;
        let mut best_distance = f64::INFINITY;
        for (i, p) in self.points.iter().enumerate() {
            let d = (p.x - x).hypot(p.y - y);
            if d <= radius && d < best_distance {
                best = i as i64;
                best_distance = d;
            }
        }
        best
    }

    /// Removes the point `find_nearest_pixel` finds and returns its index, or -1. Tuples are not updated.
    pub fn remove_nearest_pixel(&mut self, x: f64, y: f64, threshold: Option<f64>) -> i64 {
        let found = self.find_nearest_pixel(x, y, threshold);
        if found >= 0 {
            self.drop_point(found as usize);
        }
        found
    }

    /// Empties the points, the point-metadata keys, the series metadata, the slots and the tuples. Name, variable
    /// names and color stay.
    pub fn clear_all(&mut self) {
        self.points.clear();
        self.point_metadata_keys.clear();
        self.series_metadata = Map::new();
        self.slot_names.clear();
        self.tuples.clear();
        self.metadata_count = 0;
    }

    /// `order[new] = old`. Refuses (false, nothing changed) unless `order` is a permutation of `0..count`. Tuple
    /// references follow their points; a reference to no current point becomes an empty slot.
    pub fn reorder_pixels(&mut self, order: &[i64]) -> bool {
        let n = self.points.len();
        if order.len() != n {
            return false;
        }
        let mut seen = vec![false; n];
        for &old in order {
            if !in_range(old, n) || seen[old as usize] {
                return false;
            }
            seen[old as usize] = true;
        }
        let mut new_index_of = vec![0i64; n];
        for (fresh, &old) in order.iter().enumerate() {
            new_index_of[old as usize] = fresh as i64;
        }
        self.points = order.iter().map(|&old| self.points[old as usize].clone()).collect();
        for tuple in self.tuples.iter_mut().flatten() {
            for s in tuple.iter_mut() {
                if let Some(v) = *s {
                    *s = if in_range(v, n) { Some(new_index_of[v as usize]) } else { None };
                }
            }
        }
        true
    }

    pub fn get_count(&self) -> usize {
        self.points.len()
    }

    pub fn get_slot_names(&self) -> &[String] {
        &self.slot_names
    }

    pub fn set_slot_names(&mut self, names: Vec<String>) {
        self.slot_names = names;
    }

    /// Sets the slot names, and gives an untupled series one tuple per point (that point in slot 0) so nothing
    /// captured is orphaned. Existing tuples already describe the grouping and are kept.
    pub fn adopt_slots(&mut self, names: Vec<String>) {
        let width = names.len();
        self.slot_names = names;
        if !self.tuples.is_empty() {
            return;
        }
        self.tuples = (0..self.points.len()).map(|i| Some(blank_tuple(width, i as i64))).collect();
    }

    pub fn has_slots(&self) -> bool {
        !self.slot_names.is_empty()
    }

    pub fn get_point_groups_count(&self) -> usize {
        self.slot_names.len()
    }

    fn tuple_at(&self, tuple_index: i64) -> Option<&Tuple> {
        if in_range(tuple_index, self.tuples.len()) { self.tuples[tuple_index as usize].as_ref() } else { None }
    }

    fn tuple_at_mut(&mut self, tuple_index: i64) -> Option<&mut Tuple> {
        if in_range(tuple_index, self.tuples.len()) { self.tuples[tuple_index as usize].as_mut() } else { None }
    }

    fn require_tuple(&mut self, tuple_index: i64) -> Result<&mut Tuple, DatasetError> {
        self.tuple_at_mut(tuple_index).ok_or(DatasetError::NoTuple(tuple_index))
    }

    /// The slot `pixel_index` fills in that tuple, or -1.
    pub fn get_slot_index_in_tuple(&self, tuple_index: i64, pixel_index: i64) -> i64 {
        self.tuple_at(tuple_index)
            .and_then(|t| t.iter().position(|v| *v == Some(pixel_index)))
            .map_or(-1, |g| g as i64)
    }

    /// Slot `group_index` of every tuple (a hole in the list reads as an empty slot), or nothing when the slot is
    /// past the declared slot names.
    pub fn get_pixel_indexes_in_group(&self, group_index: i64) -> Vec<Option<i64>> {
        if group_index >= self.slot_names.len() as i64 {
            return Vec::new();
        }
        self.tuples.iter().map(|t| t.as_ref().and_then(|t| slot(t, group_index))).collect()
    }

    /// Removes slot `group_index` from every tuple, at JavaScript's `splice` position (a negative index counts from
    /// each tuple's end). Nothing happens past the declared slot names.
    pub fn remove_slot_from_tuples(&mut self, group_index: i64) {
        if group_index >= self.slot_names.len() as i64 {
            return;
        }
        for tuple in self.tuples.iter_mut().flatten() {
            let at = splice_start(group_index, tuple.len());
            if at < tuple.len() {
                tuple.remove(at);
            }
        }
    }

    /// Appends a tuple with `pixel_index` in slot 0 and returns its index, or `None` if some tuple already starts
    /// with that point.
    pub fn add_tuple(&mut self, pixel_index: i64) -> Option<usize> {
        if self.tuples.iter().flatten().any(|t| t.first().copied().flatten() == Some(pixel_index)) {
            return None;
        }
        self.tuples.push(Some(blank_tuple(self.slot_names.len(), pixel_index)));
        Some(self.tuples.len() - 1)
    }

    /// Puts an all-empty tuple at `tuple_index` unless one is there. Past the end, the gap is left as holes. A
    /// negative index is ignored (the TypeScript sets a property no other method iterates).
    pub fn add_empty_tuple_at(&mut self, tuple_index: i64) {
        if tuple_index < 0 || self.tuple_at(tuple_index).is_some() {
            return;
        }
        let i = tuple_index as usize;
        if i >= self.tuples.len() {
            self.tuples.resize(i + 1, None);
        }
        self.tuples[i] = Some(vec![None; self.slot_names.len()]);
    }

    /// Puts `pixel_index` in slot `group_index`, unless the tuple already holds that point anywhere.
    pub fn add_to_tuple_at(&mut self, tuple_index: i64, group_index: i64, pixel_index: i64) -> Result<(), DatasetError> {
        let tuple = self.require_tuple(tuple_index)?;
        if tuple.contains(&Some(pixel_index)) {
            return Ok(());
        }
        set_slot(tuple, group_index, Some(pixel_index));
        Ok(())
    }

    pub fn swap_tuple_slots(&mut self, tuple_index: i64, group_a: i64, group_b: i64) {
        let Some(tuple) = self.tuple_at_mut(tuple_index) else { return };
        let a = slot(tuple, group_a);
        let b = slot(tuple, group_b);
        set_slot(tuple, group_a, b);
        set_slot(tuple, group_b, a);
    }

    pub fn remove_tuple(&mut self, tuple_index: i64) {
        if in_range(tuple_index, self.tuples.len()) {
            self.tuples.remove(tuple_index as usize);
        }
    }

    /// Empties the first slot holding `pixel_index`.
    pub fn remove_from_tuple_at(&mut self, tuple_index: i64, pixel_index: i64) -> Result<(), DatasetError> {
        let tuple = self.require_tuple(tuple_index)?;
        if let Some(g) = tuple.iter().position(|v| *v == Some(pixel_index)) {
            tuple[g] = None;
        }
        Ok(())
    }

    /// The first tuple holding `pixel_index`, or -1. A hole met before a match is an error, as in the TypeScript;
    /// the loader never produces one.
    pub fn get_tuple_index(&self, pixel_index: i64) -> Result<i64, DatasetError> {
        for (i, t) in self.tuples.iter().enumerate() {
            match t {
                None => return Err(DatasetError::HoleInTuples),
                Some(t) if t.contains(&Some(pixel_index)) => return Ok(i as i64),
                Some(_) => {}
            }
        }
        Ok(-1)
    }

    pub fn get_tuple(&self, tuple_index: i64) -> Option<&Tuple> {
        self.tuple_at(tuple_index)
    }

    /// Counts holes too, as the TypeScript's array length does.
    pub fn get_tuple_count(&self) -> usize {
        self.tuples.len()
    }

    pub fn get_all_tuples(&self) -> &[Option<Tuple>] {
        &self.tuples
    }

    pub fn is_tuple_empty(&self, tuple_index: i64) -> Result<bool, DatasetError> {
        let tuple = self.tuple_at(tuple_index).ok_or(DatasetError::NoTuple(tuple_index))?;
        Ok(tuple.iter().all(|v| v.is_none()))
    }

    /// Appends `count` empty slots to every tuple.
    ///
    /// Deviation: the iterating mutators (this, `refresh_tuples_after_pixel_removal`, `insert_pixel`,
    /// `reorder_pixels`, `remove_slot_from_tuples`) skip holes, where the TypeScript throws a TypeError on one.
    pub fn refresh_tuples_after_group_add(&mut self, count: usize) {
        for tuple in self.tuples.iter_mut().flatten() {
            tuple.extend(std::iter::repeat_n(None, count));
        }
    }

    /// After a point was removed: references to it become empty slots, later ones move down by one.
    pub fn refresh_tuples_after_pixel_removal(&mut self, removed: i64) {
        for tuple in self.tuples.iter_mut().flatten() {
            for s in tuple.iter_mut() {
                if let Some(v) = *s {
                    if v == removed {
                        *s = None;
                    } else if v > removed {
                        *s = Some(v - 1);
                    }
                }
            }
        }
    }

    /// A copy of the series metadata.
    ///
    /// The TypeScript round-trips through JSON to detach the copy and to apply the file format's rules (undefined
    /// dropped, NaN as null); a `serde_json::Value` already obeys them. Keys come back in serde_json's map order,
    /// not insertion order.
    pub fn get_metadata(&self) -> Map<String, Value> {
        self.series_metadata.clone()
    }

    pub fn set_metadata(&mut self, obj: Map<String, Value>) {
        self.series_metadata = obj;
    }

    fn drop_point(&mut self, index: usize) {
        let gone = self.points.remove(index);
        if gone.metadata.carries() {
            self.metadata_count -= 1;
        }
    }
}

/// A tuple of `width` empty slots with `first` in slot 0 (a zero-width tuple still gets that one slot).
fn blank_tuple(width: usize, first: i64) -> Tuple {
    let mut t = vec![None; width.max(1)];
    t[0] = Some(first);
    t
}

/// JavaScript's `parseFloat`: leading whitespace skipped, then the longest prefix that is a decimal number
/// (optional sign, digits, point, exponent) or `Infinity`; NaN when there is none. `find_nearest_pixel`'s callers
/// pass a radius typed as text through this, as the TypeScript does.
pub fn js_parse_float(text: &str) -> f64 {
    let s = text.trim_start_matches(is_js_whitespace);
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if s[i..].starts_with("Infinity") {
        return if b.first() == Some(&b'-') { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let int_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut mantissa_digits = i - int_start;
    if i < b.len() && b[i] == b'.' {
        let frac_start = i + 1;
        let mut j = frac_start;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        mantissa_digits += j - frac_start;
        if mantissa_digits > 0 {
            i = j;
        }
    }
    if mantissa_digits == 0 {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            i = j;
        }
    }
    let mut num = &s[..i];
    if num.ends_with('.') {
        num = &num[..num.len() - 1];
    }
    num.parse().unwrap_or(f64::NAN)
}

/// ECMAScript's WhiteSpace and LineTerminator code points, which is what its `trim` and `parseFloat` skip. Not
/// Rust's `char::is_whitespace`: that one also takes U+0085 and leaves U+FEFF.
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}' | '\u{000B}' | '\u{000C}' | '\u{0020}' | '\u{00A0}' | '\u{FEFF}' | '\u{000A}' | '\u{000D}'
            | '\u{2028}' | '\u{2029}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}
