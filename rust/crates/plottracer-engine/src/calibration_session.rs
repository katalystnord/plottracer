//! Rust port of `engine/calibrationSession.ts`: the calibration and capture session, the heart of the app.
//!
//! A framework-agnostic state machine. A graph type's declaration ([`AxesTypeConfig`]) is a walk of steps, each
//! one physical click plus the typed values that fill one Calibration point's dx/dy/dz slots; the session walks
//! it (placing, confirming, refusing at the click), builds the axes, and then holds the captured datasets read
//! against them: points, the slot/tuple structure that groups several points into one datum (box plots, bars,
//! error caps, pie sectors), labels, and the layers that sit ON TOP of the calibration (the heatmap's record, the
//! masked regions, the data area) and are never part of it.
//!
//! Rules this keeps from the TypeScript, each a past defect:
//! - Every read of the step list goes through [`CalibrationSession::get_steps`] (a spider's steps are unrolled,
//!   options can reshape a step), never the config's fixed steps.
//! - Any change to the calibration (a point moved, placed or retyped, an option or a global field) LOSES it: the
//!   figure is not calibrated until Calibrate is pressed again. Only the axes go; points stay as pixels.
//! - The model has more than one entrance (the walk, a load, an undo restore, reset): each clears or validates the
//!   same state.
//!
//! Relationships are by index, not by object: one axes, many datasets; each dataset its own slot cursor.
//! Dates are read with the session's clock (`set_clock`), UTC at the system time by default.

use plottracer_core::algorithms::error_bar::ERROR_ROLES;
use plottracer_core::algorithms::error_extent::{error_group_count, has_error_slots, slot_for_role};
use plottracer_core::model::banded_axis::edges_from_clicks;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::category_axis::{CategoryAxis, CategoryAxisPoint, CategoryClicks, TickConvention};
use plottracer_core::model::color::Color;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::{Clock, TimeZone, Utc};
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data::PlotData;
use plottracer_core::model::plot_data_axes::{AnyAxes, PlotAxes};
use plottracer_core::model::plot_data_format::{HeatmapLayer, NotDataRegion, Rect};
use serde_json::{json, Map, Value};

use crate::axes_type_configs::{
    check_guards, default_option_values, must_differ, AxesTypeConfig, BuildAxesContext, CalibStepInfo,
    RepeatingStepInfo, StrMap, ValueSlot,
};
pub use crate::canvas_overlays::{CapHandle, PlacedCalibPoint, PointRole};
use crate::data_area::{with_corner_moved, Corner, DataArea};
use crate::error_relation::{clear_error_relations_to, retarget_error_relations};
use crate::series_names::{dataset_name_error, unique_dataset_name};

// ---------------------------------------------------------------------------------------------------------------
// Constants and small helpers
// ---------------------------------------------------------------------------------------------------------------

/// Series metadata marking a line Find lines traced. Pieces split off it carry it too.
pub const FOUND_LINE_KEY: &str = "foundLine";
/// Which found line a series is (a cut piece keeps its line's), so a place to check can name the line by its
/// current name.
pub const FOUND_LINE_ID_KEY: &str = "foundLineId";
/// Set on a series whose name a person typed. A name without it, of the form "Series N", is one PlotTracer gave
/// and keeps up to date.
pub const TYPED_NAME_KEY: &str = "typedName";

/// matplotlib's "tab10" ordering, for auto-coloring new series; the UI's swatches offer the same colors.
pub const SERIES_COLOR_PALETTE: [[u8; 3]; 8] = [
    [31, 119, 180],
    [255, 127, 14],
    [44, 160, 44],
    [214, 39, 40],
    [148, 103, 189],
    [140, 86, 75],
    [227, 119, 194],
    [127, 127, 127],
];

/// Further distinct colors once the palette's eight are in use: the light halves of the same families, then the
/// two it leaves out.
const SERIES_COLOR_EXTRA: [[u8; 3]; 12] = [
    [174, 199, 232],
    [255, 187, 120],
    [152, 223, 138],
    [255, 152, 150],
    [197, 176, 213],
    [196, 156, 148],
    [247, 182, 210],
    [199, 199, 199],
    [188, 189, 34],
    [23, 190, 207],
    [219, 219, 141],
    [158, 218, 229],
];

/// The first color no series in `used` has (fifteen found pieces once shared eight colors, so which was which
/// could not be seen). Past the listed ones, hues a golden angle apart.
pub fn free_series_colour(used: &[[f64; 3]]) -> [f64; 3] {
    let taken = |c: [f64; 3]| used.iter().any(|u| *u == c);
    for c in SERIES_COLOR_PALETTE.iter().chain(SERIES_COLOR_EXTRA.iter()) {
        let c = [c[0] as f64, c[1] as f64, c[2] as f64];
        if !taken(c) {
            return c;
        }
    }
    let mut k = 0u64;
    loop {
        let h = (k as f64 * 137.508) % 360.0;
        let f = |n: f64| {
            let t = (n + h / 30.0) % 12.0;
            js::round(255.0 * (0.45 - 0.35 * (-1f64).max((t - 3.0).min(9.0 - t).min(1.0))))
        };
        let c = [f(0.0), f(8.0), f(4.0)];
        if !taken(c) {
            return c;
        }
        k += 1;
    }
}

/// "Series n", or the next number up that no name in `taken` holds; never "Series 2 (2)", which reads as a count.
fn free_series_number_name<S: AsRef<str>>(mut n: usize, taken: &[S]) -> String {
    let t: Vec<&str> = taken.iter().map(|x| js::trim(x.as_ref())).collect();
    while t.contains(&format!("Series {n}").as_str()) {
        n += 1;
    }
    format!("Series {n}")
}

/// `^(Series|Line) \d+$`.
fn is_given_name_text(s: &str) -> bool {
    let rest = s.strip_prefix("Series ").or_else(|| s.strip_prefix("Line "));
    rest.is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
}

fn rgb_of(c: &Color) -> [f64; 3] {
    let v = c.get_rgb();
    [ch(&v[0]), ch(&v[1]), ch(&v[2])]
}

fn ch(c: &plottracer_core::model::color::Channel) -> f64 {
    use plottracer_core::model::color::Channel;
    match c {
        Channel::Value(n) => *n,
        _ => f64::NAN,
    }
}

fn color_from(rgb: [f64; 3]) -> Color {
    Color::rgba(rgb[0], rgb[1], rgb[2], 255.0)
}

// ---------------------------------------------------------------------------------------------------------------
// Public shapes
// ---------------------------------------------------------------------------------------------------------------

/// Where the next Place Point click will file its pixel: `tuple_index: None` starts a new tuple at group 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotCursor {
    pub tuple_index: Option<i64>,
    pub group_index: i64,
}

impl SlotCursor {
    pub const FRESH: SlotCursor = SlotCursor { tuple_index: None, group_index: 0 };
    pub fn to_json(&self) -> Value {
        json!({ "tupleIndex": self.tuple_index, "groupIndex": self.group_index })
    }
    pub fn from_json(v: &Value) -> Option<SlotCursor> {
        let o = v.as_object()?;
        Some(SlotCursor { tuple_index: o.get("tupleIndex").and_then(Value::as_f64).map(|x| x as i64), group_index: o.get("groupIndex")?.as_f64()? as i64 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalibrationClickResult {
    AwaitingValue,
    PointPlaced,
    Ignored,
}

impl CalibrationClickResult {
    pub fn as_str(self) -> &'static str {
        match self {
            CalibrationClickResult::AwaitingValue => "awaiting-value",
            CalibrationClickResult::PointPlaced => "point-placed",
            CalibrationClickResult::Ignored => "ignored",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataPointClickResult {
    PointAdded,
    Ignored,
}

impl DataPointClickResult {
    pub fn as_str(self) -> &'static str {
        match self {
            DataPointClickResult::PointAdded => "point-added",
            DataPointClickResult::Ignored => "ignored",
        }
    }
}

/// Summary of one series for the series list.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetInfo {
    pub index: usize,
    pub name: String,
    pub color: [f64; 3],
    pub point_count: usize,
    pub active: bool,
}

/// One point as the table shows it: its pixel and, once calibrated, its reading.
#[derive(Debug, Clone, PartialEq)]
pub struct PointView {
    pub px: f64,
    pub py: f64,
    pub data: Option<Vec<f64>>,
}

/// The calibration INPUTS (placed handles, options, global fields) without the data: what reproduces a
/// calibration in a different session (a graph-type change that keeps its calibration).
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationInputs {
    pub placed: Placed,
    pub option_values: StrMap,
    pub global_values: StrMap,
}

/// The placed calibration points by step key, in insertion order (the TypeScript's object key order).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Placed(pub Vec<(String, PlacedCalibPoint)>);

impl Placed {
    pub fn get(&self, key: &str) -> Option<&PlacedCalibPoint> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, p)| p)
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut PlacedCalibPoint> {
        self.0.iter_mut().find(|(k, _)| k == key).map(|(_, p)| p)
    }
    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    /// Assignment: a key already present keeps its place.
    pub fn set(&mut self, key: &str, p: PlacedCalibPoint) {
        match self.get_mut(key) {
            Some(slot) => *slot = p,
            None => self.0.push((key.to_string(), p)),
        }
    }
    pub fn remove(&mut self, key: &str) {
        self.0.retain(|(k, _)| k != key);
    }
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (k, p) in &self.0 {
            m.insert(k.clone(), json!({ "px": p.px, "py": p.py, "values": p.values }));
        }
        Value::Object(m)
    }
    pub fn from_json(v: &Value) -> Placed {
        let mut out = Placed::default();
        if let Some(o) = v.as_object() {
            for (k, p) in o {
                let values = p["values"].as_array().map(|a| a.iter().map(|s| s.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
                out.0.push((k.clone(), PlacedCalibPoint { px: num_of(&p["px"]), py: num_of(&p["py"]), values }));
            }
        }
        out
    }
}

fn num_of(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => f64::NAN,
    }
}

fn str_map_json(m: &StrMap) -> Value {
    Value::Object(m.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect())
}

fn str_map_from(v: &Value) -> StrMap {
    v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect()).unwrap_or_default()
}

/// The whole mutable state, for the undo stack. The datasets and axes ride on the project model's own
/// serialize/deserialize (lossless, and it handles the uncalibrated case); everything else is session-only
/// bookkeeping the project model does not hold. Only ever restored into the session that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub placed: Placed,
    pub step_index: usize,
    pub pending_pixel: Option<(f64, f64)>,
    pub calibration_error: Option<String>,
    pub active_dataset_index: usize,
    pub global_values: StrMap,
    /// Part of the snapshot because toggling one re-calibrates, so an undo that did not restore it would leave the
    /// data and the settings disagreeing.
    pub option_values: StrMap,
    /// The spider's spoke count: the one piece of shape an uncalibrated session cannot re-derive from plot data.
    pub repeat_count: usize,
    /// Pie's exploded-slice capture in progress. The tuple index points into the very datasets this snapshot
    /// restores, so it is captured rather than left stale.
    pub exploded_apex_pending: bool,
    pub pending_exploded_tuple: Option<i64>,
    pub pending_apex: Option<(f64, f64)>,
    /// Per-dataset slot cursor, in plot data's dataset order.
    pub cursors: Vec<SlotCursor>,
    pub plot_data: Value,
}

fn xy_json(p: Option<(f64, f64)>, kx: &str, ky: &str) -> Value {
    match p {
        None => Value::Null,
        Some((x, y)) => {
            let mut m = Map::new();
            m.insert(kx.into(), json!(x));
            m.insert(ky.into(), json!(y));
            Value::Object(m)
        }
    }
}

fn xy_from(v: &Value, kx: &str, ky: &str) -> Option<(f64, f64)> {
    if v.is_null() {
        return None;
    }
    Some((num_of(&v[kx]), num_of(&v[ky])))
}

impl SessionSnapshot {
    pub fn to_json(&self) -> Value {
        json!({
            "placed": self.placed.to_json(),
            "stepIndex": self.step_index,
            "pendingPixel": xy_json(self.pending_pixel, "px", "py"),
            "calibrationError": self.calibration_error,
            "optionValues": str_map_json(&self.option_values),
            "activeDatasetIndex": self.active_dataset_index,
            "globalValues": str_map_json(&self.global_values),
            "repeatCount": self.repeat_count,
            "explodedApexPending": self.exploded_apex_pending,
            "pendingExplodedTuple": self.pending_exploded_tuple,
            "pendingApex": xy_json(self.pending_apex, "x", "y"),
            "cursors": self.cursors.iter().map(SlotCursor::to_json).collect::<Vec<_>>(),
            "plotData": self.plot_data,
        })
    }

    pub fn from_json(v: &Value) -> SessionSnapshot {
        SessionSnapshot {
            placed: Placed::from_json(&v["placed"]),
            step_index: v["stepIndex"].as_f64().unwrap_or(0.0) as usize,
            pending_pixel: xy_from(&v["pendingPixel"], "px", "py"),
            calibration_error: v["calibrationError"].as_str().map(str::to_string),
            active_dataset_index: v["activeDatasetIndex"].as_f64().unwrap_or(0.0) as usize,
            global_values: str_map_from(&v["globalValues"]),
            option_values: str_map_from(&v["optionValues"]),
            repeat_count: v["repeatCount"].as_f64().unwrap_or(0.0) as usize,
            exploded_apex_pending: v["explodedApexPending"].as_bool().unwrap_or(false),
            pending_exploded_tuple: v["pendingExplodedTuple"].as_f64().map(|x| x as i64),
            pending_apex: xy_from(&v["pendingApex"], "x", "y"),
            cursors: v["cursors"].as_array().map(|a| a.iter().filter_map(SlotCursor::from_json).collect()).unwrap_or_default(),
            plot_data: v["plotData"].clone(),
        }
    }
}

/// A slot cursor the dataset can honour: one pointing past the rebuilt tuple list starts a new tuple instead of
/// throwing on the next click.
fn valid_cursor_for(dataset: &Dataset, cursor: Option<&SlotCursor>) -> SlotCursor {
    let Some(c) = cursor else { return SlotCursor::FRESH };
    let Some(t) = c.tuple_index else { return *c };
    if t < 0 || t as usize >= dataset.get_all_tuples().len() {
        return SlotCursor::FRESH;
    }
    *c
}

fn cal_str(s: &str) -> Option<CalValue> {
    Some(CalValue::Str(s.to_string()))
}

// ---------------------------------------------------------------------------------------------------------------
// The session
// ---------------------------------------------------------------------------------------------------------------

pub struct CalibrationSession {
    pub(crate) config: AxesTypeConfig,
    placed: Placed,
    step_index: usize,
    /// A step the user CHOSE (its chip), which the next click places whatever else is placed.
    chosen_step: bool,
    pending_pixel: Option<(f64, f64)>,
    axes: Option<PlotAxes>,
    /// The calibration a change just lost, kept only for `read_with_last_calibration`.
    last_axes: Option<PlotAxes>,
    calibration_error: Option<String>,
    datasets: Vec<Dataset>,
    /// Each dataset's own slot cursor, index-aligned with `datasets`.
    cursors: Vec<SlotCursor>,
    active_dataset_index: usize,
    global_values: StrMap,
    option_values: StrMap,
    /// Natural height of the loaded image; only a map's bottom-left origin reads it.
    image_height: f64,
    /// The canonical category list and the marked category axis. Present on every session; types without
    /// categories never read or write it.
    category_axis: CategoryAxis,
    /// Steps whose pixel arrived by common-origin REUSE, so withdrawing the offer takes back exactly what it
    /// placed. Cleared wherever `placed` is.
    reused_step_keys: Vec<String>,
    /// The heatmap's record: a layer on top of the calibration, so a re-calibration cannot reach it.
    heatmap_layer: Option<HeatmapLayer>,
    not_data_regions: Vec<NotDataRegion>,
    data_area: Option<DataArea>,
    /// How many times the repeating step group is unrolled (the spider's spoke count); 0 for fixed shapes.
    repeat_count: usize,
    /// Armed by "Slice is exploded": the next sector's first click places its own APEX.
    exploded_apex_pending: bool,
    pending_exploded_tuple: Option<i64>,
    pending_apex: Option<(f64, f64)>,
    clock_now: Option<f64>,
    zone: &'static dyn TimeZone,
}

impl CalibrationSession {
    pub fn new(config: AxesTypeConfig) -> Self {
        let option_values = default_option_values(&config);
        let mut global_values = StrMap::new();
        for gf in &config.global_fields {
            if let Some(d) = gf.default_value {
                global_values.insert(gf.key.to_string(), d.to_string());
            }
        }
        let repeat_count = config.repeating_step.as_ref().map_or(0, |r| r.min);
        let mut s = CalibrationSession {
            config,
            placed: Placed::default(),
            step_index: 0,
            chosen_step: false,
            pending_pixel: None,
            axes: None,
            last_axes: None,
            calibration_error: None,
            datasets: Vec::new(),
            cursors: Vec::new(),
            active_dataset_index: 0,
            global_values,
            option_values,
            image_height: 0.0,
            category_axis: CategoryAxis::new(),
            reused_step_keys: Vec::new(),
            heatmap_layer: None,
            not_data_regions: Vec::new(),
            data_area: None,
            repeat_count,
            exploded_apex_pending: false,
            pending_exploded_tuple: None,
            pending_apex: None,
            clock_now: None,
            zone: &Utc,
        };
        let first = s.build_dataset("Series 1".into(), 0);
        s.datasets.push(first);
        s.cursors.push(SlotCursor::FRESH);
        s
    }

    /// Fixes the instant and zone dates are read in (a bare time is placed on today's date). Default: the system
    /// time, UTC.
    pub fn set_clock(&mut self, now_ms: Option<f64>, zone: &'static dyn TimeZone) {
        self.clock_now = now_ms;
        self.zone = zone;
    }

    fn clock(&self) -> Clock<'static> {
        match self.clock_now {
            Some(t) => Clock::new(t, self.zone),
            None => Clock::system(self.zone),
        }
    }

    // ------------------------------------------------------------------ steps

    /// The steps this session walks: the fixed steps (reshaped by the options where the type does that), plus
    /// `repeat_count` copies of the repeating group. Every read of the step list comes through here.
    pub fn get_steps(&self) -> Vec<CalibStepInfo> {
        let fixed = self
            .config
            .steps_for_options(&self.config.fixed_steps, &self.option_values)
            .unwrap_or_else(|| self.config.fixed_steps.clone());
        let Some(repeating) = &self.config.repeating_step else { return fixed };
        let mut steps = fixed;
        for i in 1..=self.repeat_count {
            let mut st = repeating.step.clone();
            st.key = format!("{}{i}", repeating.step.key);
            st.label = repeating.step.label.replacen('#', &i.to_string(), 1);
            st.prompt = repeating.step.prompt.replacen('#', &i.to_string(), 1);
            for vf in &mut st.value_fields {
                vf.key = format!("{}{i}", vf.key);
            }
            steps.push(st);
        }
        steps
    }

    pub fn get_repeat_count(&self) -> usize {
        self.repeat_count
    }

    pub fn get_repeating_step_info(&self) -> Option<&RepeatingStepInfo> {
        self.config.repeating_step.as_ref()
    }

    /// One more repeat (one more spoke). False for a type with no repeating group, or once calibrated.
    pub fn add_repeat(&mut self) -> bool {
        if self.config.repeating_step.is_none() || self.axes.is_some() {
            return false;
        }
        self.repeat_count += 1;
        true
    }

    /// Drops the LAST repeat and anything placed for it; refuses below `min`, and clamps the step cursor so it
    /// stays on a step that exists.
    pub fn remove_repeat(&mut self) -> bool {
        let Some(repeating) = &self.config.repeating_step else { return false };
        if self.axes.is_some() || self.repeat_count <= repeating.min {
            return false;
        }
        let steps = self.get_steps();
        let removed = steps[self.config.fixed_steps.len() + self.repeat_count - 1].key.clone();
        self.placed.remove(&removed);
        self.repeat_count -= 1;
        let n = self.get_steps().len();
        if self.step_index > n {
            self.step_index = n;
        }
        if self.pending_pixel.is_some() && self.step_index == n {
            self.pending_pixel = None;
        }
        true
    }

    pub fn get_options(&self) -> &StrMap {
        &self.option_values
    }

    /// Sets one calibration option. A change loses the calibration; a step the option reshapes keeps its pixel and
    /// gives back only values typed for fields it no longer has.
    pub fn set_option(&mut self, key: &str, value: &str) {
        self.option_values.insert(key.to_string(), value.to_string());
        self.lose_calibration();
        // An option can reshape the step a pixel is waiting under: keep the pixel, complete the point.
        if let Some((px, py)) = self.pending_pixel {
            self.complete_valueless_step(px, py);
        }
        // Values are read positionally, so a step whose field list was reshaped after it was placed gives its
        // values back (a step that now takes nothing is simply finished), and the walk returns to the earliest.
        {
            let all = self.get_steps();
            let mut earliest: Option<usize> = None;
            let mut earliest_point: Option<PlacedCalibPoint> = None;
            for (at, st) in all.iter().enumerate() {
                let Some(point) = self.placed.get(&st.key).cloned() else { continue };
                if point.values.len() == st.value_fields.len() {
                    continue;
                }
                if st.value_fields.is_empty() {
                    self.placed.set(&st.key, PlacedCalibPoint { px: point.px, py: point.py, values: vec![] });
                    continue;
                }
                self.placed.remove(&st.key);
                self.reused_step_keys.retain(|k| k != &st.key);
                if earliest.is_none_or(|e| at < e) {
                    earliest = Some(at);
                    earliest_point = Some(point);
                }
            }
            if let Some(e) = earliest {
                self.step_index = e;
                self.pending_pixel = earliest_point.map(|p| (p.px, p.py));
                return;
            }
        }
        // An option can invalidate values already typed (Log on a key holding 0): asked once every point is placed.
        let steps = self.get_steps();
        if steps.iter().all(|st| self.placed.has(&st.key)) {
            if let Some(last) = steps.last() {
                let p = self.placed.get(&last.key).cloned();
                self.calibration_error = self.problem_with(&last.key, p);
            }
        }
    }

    pub fn set_image_height(&mut self, height: f64) {
        self.image_height = height;
    }

    /// A new series with the graph type's capture shape: its default slots, or the slots derived from the live
    /// axes (a spider's spokes).
    fn build_dataset(&self, name: String, palette_index: usize) -> Dataset {
        let mut dataset = Dataset::new(Some(self.config.data_dim));
        dataset.name = name;
        let rgb = if palette_index == 0 {
            let c = SERIES_COLOR_PALETTE[0];
            [c[0] as f64, c[1] as f64, c[2] as f64]
        } else {
            let used: Vec<[f64; 3]> = self.datasets.iter().map(|d| rgb_of(&d.color_rgb)).collect();
            free_series_colour(&used)
        };
        dataset.color_rgb = color_from(rgb);
        if let Some(slots) = &self.config.default_slots {
            dataset.set_slot_names(slots.iter().map(|s| s.to_string()).collect());
        }
        if let Some(derived) = self.derived_slots() {
            if !derived.is_empty() {
                dataset.set_slot_names(derived);
            }
        }
        dataset
    }

    fn derived_slots(&self) -> Option<Vec<String>> {
        let axes = self.axes.as_ref()?;
        self.config.slots_from_axes(&axes.axes)
    }

    pub fn get_config(&self) -> &AxesTypeConfig {
        &self.config
    }

    pub fn get_calibration_inputs(&self) -> CalibrationInputs {
        CalibrationInputs { placed: self.placed.clone(), option_values: self.option_values.clone(), global_values: self.global_values.clone() }
    }

    /// Adopts a calibration from a COMPATIBLE config and re-runs it. Defaults first, then the given values (options
    /// filtered to this config's keys). Data is untouched.
    pub fn adopt_calibration(&mut self, inputs: &CalibrationInputs) -> bool {
        self.placed = inputs.placed.clone();
        self.step_index = self.get_steps().len();
        self.global_values = StrMap::new();
        for gf in &self.config.global_fields {
            if let Some(d) = gf.default_value {
                self.global_values.insert(gf.key.to_string(), d.to_string());
            }
        }
        for (k, v) in &inputs.global_values {
            self.global_values.insert(k.clone(), v.clone());
        }
        let valid: Vec<&str> = self.config.options.iter().flatten().map(|o| o.key).collect();
        self.option_values = default_option_values(&self.config);
        for (k, v) in &inputs.option_values {
            if valid.contains(&k.as_str()) {
                self.option_values.insert(k.clone(), v.clone());
            }
        }
        self.run_calibration()
    }

    /// Runs a read with the last calibration's axes while a change has left the figure not calibrated (the table
    /// greys these values out); calibrated, or never calibrated, the read runs as it is.
    pub fn read_with_last_calibration<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
        if self.axes.is_some() || self.last_axes.is_none() {
            return read(self);
        }
        self.axes = self.last_axes.clone();
        let out = read(self);
        self.axes = None;
        out
    }

    pub fn shows_last_calibration(&self) -> bool {
        self.axes.is_none() && self.last_axes.is_some()
    }

    pub fn is_calibrated(&self) -> bool {
        self.axes.is_some()
    }

    /// The step the walk asks for, or None. A calibrated figure can still have unplaced steps (an import arrives
    /// with its category axis unplaced): the first of them is asked for.
    pub fn get_current_step(&self) -> Option<CalibStepInfo> {
        let steps = self.get_steps();
        if self.chosen_step {
            return steps.get(self.step_index).cloned();
        }
        if self.axes.is_some() {
            return steps.into_iter().find(|s| !self.placed.has(&s.key));
        }
        steps.get(self.step_index).cloned()
    }

    /// Which step the card highlights, derived from `get_current_step` so chip and prompt cannot disagree.
    pub fn get_step_index(&self) -> usize {
        if self.axes.is_some() && !self.chosen_step {
            let steps = self.get_steps();
            return steps.iter().position(|s| !self.placed.has(&s.key)).unwrap_or(steps.len());
        }
        self.step_index
    }

    pub fn get_placed_points(&self) -> &Placed {
        &self.placed
    }

    pub fn get_pending_pixel(&self) -> Option<(f64, f64)> {
        self.pending_pixel
    }

    pub fn get_calibration_error(&self) -> Option<&str> {
        self.calibration_error.as_deref()
    }

    pub fn get_global_field_values(&self) -> &StrMap {
        &self.global_values
    }

    /// A global field feeds buildAxes exactly as an option does, so a change loses the calibration.
    pub fn set_global_field_value(&mut self, key: &str, value: &str) {
        self.global_values.insert(key.to_string(), value.to_string());
        self.lose_calibration();
    }

    pub fn get_axes(&self) -> Option<&AnyAxes> {
        self.axes.as_ref().map(|a| &a.axes)
    }

    pub fn get_plot_axes(&self) -> Option<&PlotAxes> {
        self.axes.as_ref()
    }

    /// The active series.
    pub fn get_dataset(&self) -> &Dataset {
        &self.datasets[self.active_dataset_index]
    }

    pub fn get_dataset_mut(&mut self) -> &mut Dataset {
        &mut self.datasets[self.active_dataset_index]
    }

    pub fn get_datasets(&self) -> &[Dataset] {
        &self.datasets
    }

    pub fn get_dataset_count(&self) -> usize {
        self.datasets.len()
    }

    pub fn get_active_dataset_index(&self) -> usize {
        self.active_dataset_index
    }

    pub fn get_dataset_infos(&self) -> Vec<DatasetInfo> {
        self.datasets
            .iter()
            .enumerate()
            .map(|(index, d)| DatasetInfo {
                index,
                name: d.name.clone(),
                color: rgb_of(&d.color_rgb),
                point_count: datum_count(d),
                active: index == self.active_dataset_index,
            })
            .collect()
    }

    // ------------------------------------------------------------------ the walk

    /// A canvas click in calibrate mode. A finished figure has no current step, so the click is ignored.
    pub fn handle_calibration_click(&mut self, px: f64, py: f64) -> CalibrationClickResult {
        let Some(step) = self.get_current_step() else { return CalibrationClickResult::Ignored };
        if let Some(t) = &self.config.category_ticks {
            if step.key == t.start_step || step.key == t.end_step {
                self.adopt_tick_clicks();
            }
        }
        if self.complete_valueless_step(px, py) {
            return CalibrationClickResult::PointPlaced;
        }
        self.pending_pixel = Some((px, py));
        CalibrationClickResult::AwaitingValue
    }

    /// After a point is placed the walk asks for the first point still missing; placing on a calibrated figure is
    /// a change to its calibration, so it loses it.
    fn after_placing(&mut self) {
        let steps = self.get_steps();
        self.chosen_step = false;
        self.step_index = steps.iter().position(|st| !self.placed.has(&st.key)).unwrap_or(steps.len());
        self.lose_calibration();
    }

    pub fn is_step_chosen(&self) -> bool {
        self.chosen_step
    }

    /// Makes `key` the step the next click places, whatever else is placed (its chip).
    pub fn choose_step(&mut self, key: &str) -> bool {
        let Some(at) = self.get_steps().iter().position(|st| st.key == key) else { return false };
        self.step_index = at;
        self.chosen_step = true;
        self.pending_pixel = None;
        true
    }

    /// Any change to the calibration loses it: only the axes go; the placed points and the data stay as pixels.
    fn lose_calibration(&mut self) {
        if self.axes.is_none() {
            return;
        }
        self.last_axes = self.axes.take();
        if self.chosen_step {
            return;
        }
        let steps = self.get_steps();
        self.step_index = steps.iter().position(|st| !self.placed.has(&st.key)).unwrap_or(steps.len());
    }

    /// Places the current step from a pixel when it asks for nothing typed. One rule for every entrance (a click,
    /// a reused pixel, an option that reshapes the step under a waiting pixel).
    fn complete_valueless_step(&mut self, px: f64, py: f64) -> bool {
        let Some(step) = self.get_current_step() else { return false };
        if !step.value_fields.is_empty() {
            return false;
        }
        self.placed.set(&step.key, PlacedCalibPoint { px, py, values: vec![] });
        self.pending_pixel = None;
        self.after_placing();
        true
    }

    /// Placed steps whose pixel the current step may reuse. Never the same axis's other end (a singular
    /// transform), and nothing on a repeating type (a spider's origin is shared by construction).
    pub fn get_reusable_steps(&self) -> Vec<CalibStepInfo> {
        if self.axes.is_some() || self.pending_pixel.is_some() {
            return Vec::new();
        }
        let Some(current) = self.get_current_step() else { return Vec::new() };
        if self.config.repeating_step.is_some() {
            return Vec::new();
        }
        self.get_steps()
            .into_iter()
            .filter(|s| s.key != current.key && self.placed.has(&s.key) && !must_differ(&self.config, &s.key, &current.key))
            .collect()
    }

    /// Reuses a placed step's pixel for the current step. The offer never clobbers a pixel the user is holding;
    /// what the offer placed is remembered so unticking it can take it back.
    pub fn reuse_step_pixel(&mut self, from_key: &str, from_offer: bool) -> bool {
        if self.axes.is_some() {
            return false;
        }
        let Some(step) = self.get_current_step() else { return false };
        let Some(source) = self.placed.get(from_key).cloned() else { return false };
        if from_offer && self.pending_pixel.is_some() {
            return false;
        }
        if self.complete_valueless_step(source.px, source.py) {
            if from_offer {
                self.add_reused(&step.key);
            }
            return true;
        }
        if from_offer {
            self.add_reused(&step.key);
        }
        self.pending_pixel = Some((source.px, source.py));
        true
    }

    fn add_reused(&mut self, key: &str) {
        if !self.reused_step_keys.iter().any(|k| k == key) {
            self.reused_step_keys.push(key.to_string());
        }
    }

    /// Un-places every step whose pixel arrived by the offer (never one clicked by hand) and returns the walk to
    /// the first of them.
    pub fn withdraw_reused_pixels(&mut self) -> bool {
        if self.axes.is_some() {
            return false;
        }
        let steps = self.get_steps();
        let mut earliest: Option<usize> = None;
        for key in std::mem::take(&mut self.reused_step_keys) {
            let at = steps.iter().position(|st| st.key == key);
            if self.placed.has(&key) {
                self.placed.remove(&key);
                if let Some(a) = at {
                    if earliest.is_none_or(|e| a < e) {
                        earliest = Some(a);
                    }
                }
                continue;
            }
            // A reuse can still be pending, on a step that takes a typed value.
            if let Some(a) = at {
                if self.pending_pixel.is_some() && a == self.step_index {
                    self.pending_pixel = None;
                    if earliest.is_none_or(|e| a < e) {
                        earliest = Some(a);
                    }
                }
            }
        }
        let Some(e) = earliest else { return false };
        self.step_index = e;
        self.pending_pixel = None;
        true
    }

    /// Confirms the pending point's values, one per field of the current step. Refused AT THE CLICK when the
    /// type's own rules already reject them (asked once the walk would be complete); the pixel then stays pending.
    pub fn confirm_calibration_values(&mut self, values: &[String]) -> bool {
        let Some(step) = self.get_current_step() else { return false };
        let Some((px, py)) = self.pending_pixel else { return false };
        if values.len() != step.value_fields.len() {
            return false;
        }
        let Some(filled) = fill_values(&step, values) else { return false };
        let candidate = PlacedCalibPoint { px, py, values: filled };
        let completes = self.get_steps().iter().all(|st| st.key == step.key || self.placed.has(&st.key));
        let problem = if completes { self.problem_with(&step.key, Some(candidate.clone())) } else { None };
        if problem.is_some() {
            self.calibration_error = problem;
            return false;
        }
        self.calibration_error = None;
        self.placed.set(&step.key, candidate);
        self.pending_pixel = None;
        self.after_placing();
        true
    }

    /// What the type's rules say about placing `candidate` at `key` (None removes it), on the walk as far as it
    /// goes. One authority for the click path and the value-edit path.
    fn problem_with(&self, key: &str, candidate: Option<PlacedCalibPoint>) -> Option<String> {
        let steps = self.get_steps();
        let mut trial = self.placed.clone();
        match candidate {
            Some(c) => trial.set(key, c),
            None => trial.remove(key),
        }
        let mut cal = Calibration::new(Some(self.config.calibration_dimensions.unwrap_or(2)));
        for st in &steps {
            let Some(p) = trial.get(&st.key) else { break };
            let (dx, dy, dz) = slot_values(st, p, true);
            cal.add_point(p.px, p.py, cal_str(&dx), cal_str(&dy), cal_str(&dz));
        }
        check_guards(&self.config, &cal, &self.option_values, &self.global_values, &steps, &self.clock())
    }

    /// Builds the calibration and the axes from the placed points and the global fields.
    pub fn run_calibration(&mut self) -> bool {
        let steps = self.get_steps();
        let mut points = Vec::new();
        for st in &steps {
            match self.placed.get(&st.key) {
                Some(p) => points.push(p.clone()),
                None => return false,
            }
        }
        for gf in &self.config.global_fields {
            if self.global_values.get(gf.key).is_none_or(|v| js::trim(v).is_empty()) {
                self.calibration_error = Some(format!("Enter a value for \"{}\" before calibrating.", gf.label));
                return false;
            }
        }
        let mut cal = Calibration::new(Some(self.config.calibration_dimensions.unwrap_or(2)));
        // A stored point carrying a different number of values cannot be read positionally: refused, not misread.
        if let Some(m) = steps.iter().zip(&points).find(|(st, p)| p.values.len() != st.value_fields.len()) {
            self.calibration_error = Some(format!("The values recorded for {} do not match what that step asks for - re-enter them.", m.0.label));
            return false;
        }
        for (st, p) in steps.iter().zip(&points) {
            let (dx, dy, dz) = slot_values(st, p, false);
            cal.add_point(p.px, p.py, cal_str(&dx), cal_str(&dy), cal_str(&dz));
        }
        // Refusals run before the axes class sees anything: every axes class reports success on degenerate input.
        let clock = self.clock();
        if let Some(e) = check_guards(&self.config, &cal, &self.option_values, &self.global_values, &steps, &clock) {
            self.calibration_error = Some(e);
            return false;
        }
        let ctx = BuildAxesContext { global_values: &self.global_values, options: &self.option_values, image_height: self.image_height, clock: &clock };
        match self.config.build_axes(&mut cal, &ctx) {
            Err(e) => {
                self.calibration_error = Some(e);
                false
            }
            Ok(axes) => {
                self.calibration_error = None;
                // Nothing is carried across from the old axes: the heatmap's record lives on the session.
                self.axes = Some(PlotAxes::new(axes));
                self.last_axes = None;
                self.apply_axes_derived_slots();
                if self.config.category_ticks.is_some() {
                    self.apply_calibrated_category_axis();
                }
                true
            }
        }
    }

    /// Names every series' slots after the calibrated axes (a spider's spokes). A series holding points whose
    /// slot COUNT differs keeps the names it was captured under: renaming would assert a pairing nobody measured.
    fn apply_axes_derived_slots(&mut self) {
        let Some(names) = self.derived_slots() else { return };
        if names.is_empty() {
            return;
        }
        for (d, c) in self.datasets.iter_mut().zip(self.cursors.iter_mut()) {
            let has_points = d.get_count() > 0;
            if has_points && d.get_slot_names().len() != names.len() {
                continue;
            }
            d.set_slot_names(names.clone());
            if !has_points {
                *c = SlotCursor::FRESH;
            }
        }
    }

    /// Renames a spider spoke: relabels the live axes and its calibration point (the persisted copy), never
    /// re-derives, so a typo fix cannot drop the calibration.
    pub fn set_spoke_name(&mut self, index: usize, name: &str) -> bool {
        let Some(repeating) = &self.config.repeating_step else { return false };
        if self.config.axes_kind.as_str() != "spider" {
            return false;
        }
        let key = format!("{}{}", repeating.step.key, index + 1);
        let Some(field_index) = repeating.step.value_fields.iter().position(|f| f.field == ValueSlot::Dz) else {
            return false;
        };
        let Some(point) = self.placed.get_mut(&key) else { return false };
        while point.values.len() <= field_index {
            point.values.push(String::new());
        }
        point.values[field_index] = name.to_string();
        let calibration_index = self.config.fixed_steps.len() + index;
        if let Some(PlotAxes { axes: AnyAxes::Spider(sp), .. }) = &mut self.axes {
            if let Some(cal) = sp.calibration.as_mut() {
                if let Some(cp) = cal.get_point(calibration_index as i64) {
                    let dx = cp.dx.clone().or(cal_str(""));
                    let dy = cp.dy.clone().or(cal_str(""));
                    cal.set_data_at(calibration_index as i64, dx, dy, cal_str(name));
                }
            }
            sp.set_spoke_name(index, name);
        }
        if self.axes.is_some() {
            self.apply_axes_derived_slots();
        }
        true
    }

    /// Corrects the VALUES of a placed calibration point, its pixel kept; the same guard as the walk.
    pub fn set_calibration_values(&mut self, key: &str, values: &[String]) -> bool {
        let Some(step) = self.get_steps().into_iter().find(|st| st.key == key) else { return false };
        let Some(point) = self.placed.get(key).cloned() else { return false };
        if values.len() != step.value_fields.len() {
            return false;
        }
        let Some(filled) = fill_values(&step, values) else { return false };
        let complete = self.get_steps().iter().all(|st| self.placed.has(&st.key));
        let problem = if complete { self.problem_with(key, Some(PlacedCalibPoint { px: point.px, py: point.py, values: filled.clone() })) } else { None };
        if problem.is_some() {
            self.calibration_error = problem;
            return false;
        }
        self.placed.get_mut(key).expect("present").values = filled;
        self.lose_calibration();
        true
    }

    /// Drags a placed calibration point. Dragging a reused point adopts it: the position is the user's now.
    pub fn update_calib_point_pixel(&mut self, key: &str, px: f64, py: f64) {
        let Some(point) = self.placed.get_mut(key) else { return };
        point.px = px;
        point.py = py;
        self.reused_step_keys.retain(|k| k != key);
        self.lose_calibration();
    }

    // ------------------------------------------------------------------ category ticks (the calibration's half)

    pub fn get_category_axis(&self) -> &CategoryAxis {
        &self.category_axis
    }

    pub fn supports_category_ticks(&self) -> bool {
        self.config.category_ticks.is_some()
    }

    /// Puts the calibrated category axis into the model: its edges from the two tick clicks and the count typed on
    /// the second. Only when the ends actually moved (rebuilding regenerates the ticks and would throw away ticks
    /// the user dragged); re-declaring the same count does not rebuild either.
    fn apply_calibrated_category_axis(&mut self) -> bool {
        let Some(ticks) = &self.config.category_ticks else { return false };
        let (Some(a), Some(b)) = (self.placed.get(ticks.start_step).cloned(), self.placed.get(ticks.end_step).cloned()) else {
            return false;
        };
        let declared = js::string_to_number(b.values.first().map_or("", |s| s.as_str()));
        if !(declared.is_finite() && declared.trunc() == declared) || declared < 1.0 {
            return false;
        }
        let want = edges_from_clicks(
            CategoryAxisPoint { x: a.px, y: a.py },
            CategoryAxisPoint { x: b.px, y: b.py },
            declared,
            self.category_axis.get_convention(),
            self.category_axis.get_clicked(),
        );
        let near = |p: &CategoryAxisPoint, q: &CategoryAxisPoint| js::hypot(p.x - q.x, p.y - q.y) < 1e-6;
        let same = self.category_axis.get_axis_edges().is_some_and(|e| near(&e[0], &want[0]) && near(&e[1], &want[1]));
        if !same && !self.category_axis.set_axis_edges(want[0], want[1]) {
            return false;
        }
        if self.category_axis.get_category_count() as f64 != declared {
            if !self.category_axis.set_category_count(declared) {
                return false;
            }
        } else {
            self.category_axis.mark_count_declared();
        }
        true
    }

    pub fn set_category_count(&mut self, count: f64) -> bool {
        if !self.supports_category_ticks() {
            return false;
        }
        self.category_axis.set_category_count(count)
    }

    /// The categorical stage's ending: "these ticks are where the boundaries are".
    pub fn mark_categories(&mut self) -> bool {
        if !self.supports_category_ticks() || !self.category_axis.has_geometry() {
            return false;
        }
        self.category_axis.mark_categories();
        true
    }

    /// A project saved before v2.7 clicked the axis's outer edges; a fresh click follows today's prompt (a tick
    /// mark), so both handles first move onto the tick marks those edges imply. The categories do not move.
    fn adopt_tick_clicks(&mut self) {
        if self.category_axis.get_clicked() == CategoryClicks::Ticks {
            return;
        }
        let n = self.category_axis.get_category_count();
        let edges = self.category_axis.get_axis_edges().copied();
        if let (Some(ticks), Some([e0, e1])) = (&self.config.category_ticks, edges) {
            let (sk, ek) = (ticks.start_step, ticks.end_step);
            if self.placed.has(sk) && self.placed.has(ek) && self.category_axis.get_convention() == TickConvention::Centered && n >= 2 {
                let k = 1.0 / (2.0 * n as f64);
                let a = self.placed.get_mut(sk).expect("present");
                a.px = e0.x + (e1.x - e0.x) * k;
                a.py = e0.y + (e1.y - e0.y) * k;
                let b = self.placed.get_mut(ek).expect("present");
                b.px = e1.x - (e1.x - e0.x) * k;
                b.py = e1.y - (e1.y - e0.y) * k;
            }
        }
        self.category_axis.set_clicked(CategoryClicks::Ticks);
    }

    pub fn set_category_tick_convention(&mut self, convention: TickConvention) -> bool {
        if !self.supports_category_ticks() || !self.category_axis.set_convention(convention) {
            return false;
        }
        self.apply_calibrated_category_axis();
        true
    }

    pub fn move_category_tick(&mut self, index: f64, point: CategoryAxisPoint) -> bool {
        if !self.supports_category_ticks() {
            return false;
        }
        self.category_axis.move_tick(index, point)
    }

    /// Moves the ticks onto MEASURED positions; a set that does not fit the convention and count is refused
    /// before the model is touched, so ticks the user dragged are never silently regenerated.
    pub fn apply_detected_category_ticks(&mut self, positions: &[f64]) -> bool {
        if !self.supports_category_ticks() {
            return false;
        }
        let expected = plottracer_core::model::banded_axis::tick_count_for(
            self.category_axis.get_convention(),
            self.category_axis.get_category_count() as f64,
        );
        if positions.len() != expected {
            return false;
        }
        self.category_axis.restore_tick_params(positions, true)
    }

    // ------------------------------------------------------------------ layers

    pub fn get_heatmap_layer(&self) -> Option<&HeatmapLayer> {
        self.heatmap_layer.as_ref()
    }

    pub fn set_heatmap_layer(&mut self, layer: Option<HeatmapLayer>) {
        self.heatmap_layer = layer;
    }

    pub fn get_not_data_regions(&self) -> Vec<NotDataRegion> {
        self.not_data_regions.clone()
    }

    /// Only real rectangles, the rule the file reader applies.
    pub fn set_not_data_regions(&mut self, regions: &[NotDataRegion]) {
        self.not_data_regions = regions
            .iter()
            .filter(|r| [r.x, r.y, r.width, r.height].iter().all(|v| v.is_finite()) && r.width > 0.0 && r.height > 0.0)
            .copied()
            .collect();
    }

    pub fn get_legend_region(&self) -> Option<DataArea> {
        self.not_data_regions.iter().find(|n| n.legend).map(|r| DataArea { x: r.x, y: r.y, width: r.width, height: r.height })
    }

    /// Marks the legend, replacing any legend before it; it is masked by itself.
    pub fn set_legend_region(&mut self, rect: DataArea) {
        let mut next: Vec<NotDataRegion> = self.not_data_regions.iter().filter(|n| !n.legend).copied().collect();
        next.push(NotDataRegion { x: rect.x, y: rect.y, width: rect.width, height: rect.height, legend: true });
        self.set_not_data_regions(&next);
    }

    /// Moves one corner of a masked area; refused, nothing changed, when no area would be left.
    pub fn move_not_data_region_corner(&mut self, index: usize, corner: Corner, x: f64, y: f64) -> bool {
        let Some(r) = self.not_data_regions.get(index) else { return false };
        let area = DataArea { x: r.x, y: r.y, width: r.width, height: r.height };
        let Some(m) = with_corner_moved(&area, corner, x, y) else { return false };
        let legend = r.legend;
        self.not_data_regions[index] = NotDataRegion { x: m.x, y: m.y, width: m.width, height: m.height, legend };
        true
    }

    pub fn get_data_area(&self) -> Option<DataArea> {
        self.data_area
    }

    /// Marks the data area (where the tools search, not the scale, so the figure stays calibrated).
    pub fn set_data_area(&mut self, rect: DataArea) -> bool {
        let ok = [rect.x, rect.y, rect.width, rect.height].iter().all(|v| v.is_finite()) && rect.width > 0.0 && rect.height > 0.0;
        if !ok {
            return false;
        }
        self.data_area = Some(rect);
        true
    }

    pub fn move_data_area_corner(&mut self, corner: Corner, x: f64, y: f64) -> bool {
        let Some(a) = self.data_area else { return false };
        let Some(m) = with_corner_moved(&a, corner, x, y) else { return false };
        self.data_area = Some(m);
        true
    }

    // ------------------------------------------------------------------ series management

    fn switch_active_dataset(&mut self, index: usize) {
        // Re-clicking the current series must not cancel a capture in progress on it.
        if index == self.active_dataset_index {
            return;
        }
        self.active_dataset_index = index;
        self.clear_exploded();
    }

    fn clear_exploded(&mut self) {
        self.exploded_apex_pending = false;
        self.pending_exploded_tuple = None;
        self.pending_apex = None;
    }

    /// How many series carry at least one reading.
    pub fn series_with_readings(&self) -> usize {
        self.datasets.iter().filter(|d| d.get_count() > 0).count()
    }

    pub fn set_active_dataset(&mut self, index: i64) {
        if index < 0 || index as usize >= self.datasets.len() {
            return;
        }
        self.switch_active_dataset(index as usize);
    }

    /// Adds an empty series and makes it active; returns its index.
    pub fn add_dataset(&mut self, name: Option<&str>) -> usize {
        let name = self.free_dataset_name(name);
        let d = self.build_dataset(name, self.datasets.len());
        self.datasets.push(d);
        self.cursors.push(SlotCursor::FRESH);
        self.renumber_given_names();
        self.switch_active_dataset(self.datasets.len() - 1);
        self.active_dataset_index
    }

    /// A requested name is disambiguated (the load path passes names nobody typed); otherwise "Series N" for the
    /// place the series takes.
    fn free_dataset_name(&self, requested: Option<&str>) -> String {
        let existing: Vec<&str> = self.datasets.iter().map(|d| d.name.as_str()).collect();
        match requested {
            Some(r) => unique_dataset_name(r, &existing),
            None => free_series_number_name(self.datasets.len() + 1, &existing),
        }
    }

    fn has_given_name(&self, index: usize) -> bool {
        let Some(d) = self.datasets.get(index) else { return false };
        d.get_metadata().get(TYPED_NAME_KEY) != Some(&Value::Bool(true)) && is_given_name_text(js::trim(&d.name))
    }

    /// Every series with a given name takes the number of its place, so a removal closes the count up; a typed
    /// name is never touched.
    fn renumber_given_names(&mut self) {
        let given: Vec<bool> = (0..self.datasets.len()).map(|i| self.has_given_name(i)).collect();
        let mut taken: Vec<String> = self.datasets.iter().zip(&given).filter(|(_, g)| !**g).map(|(d, _)| d.name.clone()).collect();
        for i in 0..self.datasets.len() {
            if !given[i] {
                continue;
            }
            let want = free_series_number_name(i + 1, &taken);
            taken.push(want.clone());
            if self.datasets[i].name == want {
                continue;
            }
            let old = std::mem::replace(&mut self.datasets[i].name, want.clone());
            retarget_error_relations(&mut self.datasets, &old, &want);
        }
    }

    fn other_dataset_names(&self, index: usize) -> Vec<String> {
        self.datasets.iter().enumerate().filter(|(i, _)| *i != index).map(|(_, d)| d.name.clone()).collect()
    }

    /// Why the series at `index` cannot be called `name`, or None.
    pub fn dataset_name_error(&self, index: usize, name: &str) -> Option<String> {
        dataset_name_error(name, &self.other_dataset_names(index))
    }

    /// Removes a series, always keeping one.
    pub fn remove_dataset(&mut self, index: i64) {
        if self.datasets.len() <= 1 || index < 0 || index as usize >= self.datasets.len() {
            return;
        }
        let index = index as usize;
        let removing_active = index == self.active_dataset_index;
        let removed = self.datasets.remove(index);
        self.cursors.remove(index);
        clear_error_relations_to(&mut self.datasets, &removed.name);
        if self.active_dataset_index >= self.datasets.len() {
            self.active_dataset_index = self.datasets.len() - 1;
        } else if self.active_dataset_index > index {
            self.active_dataset_index -= 1;
        }
        if removing_active {
            self.clear_exploded();
        }
        self.renumber_given_names();
    }

    /// Renames a series, refusing a duplicate or blank name; stores it trimmed and marks it typed.
    pub fn rename_dataset(&mut self, index: usize, name: &str) -> Option<String> {
        if index >= self.datasets.len() {
            return None;
        }
        if let Some(e) = self.dataset_name_error(index, name) {
            return Some(e);
        }
        let old = std::mem::replace(&mut self.datasets[index].name, js::trim(name).to_string());
        let mut meta = self.datasets[index].get_metadata();
        meta.insert(TYPED_NAME_KEY.into(), Value::Bool(true));
        self.datasets[index].set_metadata(meta);
        let new = self.datasets[index].name.clone();
        retarget_error_relations(&mut self.datasets, &old, &new);
        None
    }

    /// Gives the series a name PlotTracer chooses again. `relations_stay`: error bars bound to the old name stay
    /// bound to it.
    pub fn give_back_name(&mut self, index: usize, relations_stay: bool) {
        if index >= self.datasets.len() {
            return;
        }
        let new = free_series_number_name(index + 1, &self.other_dataset_names(index));
        let old = std::mem::replace(&mut self.datasets[index].name, new.clone());
        let mut meta = self.datasets[index].get_metadata();
        meta.insert(TYPED_NAME_KEY.into(), Value::Bool(false));
        self.datasets[index].set_metadata(meta);
        if !relations_stay {
            retarget_error_relations(&mut self.datasets, &old, &new);
        }
        self.renumber_given_names();
    }

    pub fn set_dataset_color(&mut self, index: usize, rgb: [f64; 3]) {
        if let Some(d) = self.datasets.get_mut(index) {
            d.color_rgb = color_from(rgb);
        }
    }

    // ------------------------------------------------------------------ reading

    /// The active series' points, read through the axes once calibrated.
    pub fn get_data_points(&self) -> Vec<PointView> {
        self.get_dataset()
            .get_all_pixels()
            .iter()
            .map(|p| PointView { px: p.x, py: p.y, data: self.axes.as_ref().map(|a| a.axes.pixel_to_data(p.x, p.y)) })
            .collect()
    }

    // ------------------------------------------------------------------ reset, undo

    /// "Reset calibration": discards the walk and every series and point, and the layers that described the
    /// figure that went away. Globals go back to their DEFAULTS, the spoke count to its minimum.
    pub fn reset(&mut self) {
        self.placed = Placed::default();
        self.reused_step_keys.clear();
        self.step_index = 0;
        self.pending_pixel = None;
        self.axes = None;
        self.last_axes = None;
        self.calibration_error = None;
        self.global_values = StrMap::new();
        for gf in &self.config.global_fields {
            if let Some(d) = gf.default_value {
                self.global_values.insert(gf.key.to_string(), d.to_string());
            }
        }
        self.repeat_count = self.config.repeating_step.as_ref().map_or(0, |r| r.min);
        self.datasets.clear();
        self.cursors.clear();
        let first = self.build_dataset("Series 1".into(), 0);
        self.datasets.push(first);
        self.cursors.push(SlotCursor::FRESH);
        self.active_dataset_index = 0;
        self.clear_exploded();
        self.category_axis = CategoryAxis::new();
        self.heatmap_layer = None;
        self.not_data_regions.clear();
        self.data_area = None;
    }

    /// The project model this session's state serializes as: the axes (if calibrated), the category axis bound
    /// to every series, the layers, and every series bound to the axes.
    pub fn to_plot_data(&self) -> PlotData {
        let mut pd = PlotData::new();
        let axes_id = self.axes.as_ref().map(|a| pd.add_axes(a.clone()));
        let cat_id = pd.add_category_axis(self.category_axis.clone());
        pd.set_heatmap_layer(self.heatmap_layer.clone());
        pd.set_not_data_regions(&self.not_data_regions);
        pd.set_data_area(self.data_area.map(|a| Rect { x: a.x, y: a.y, width: a.width, height: a.height }));
        for d in &self.datasets {
            let id = pd.add_dataset(d.clone());
            if let Some(a) = axes_id {
                pd.set_axes_for_dataset(id, Some(a));
            }
            pd.set_category_axis_for_dataset(id, Some(cat_id));
        }
        pd
    }

    pub fn capture_state(&self) -> SessionSnapshot {
        SessionSnapshot {
            placed: self.placed.clone(),
            step_index: self.step_index,
            pending_pixel: self.pending_pixel,
            calibration_error: self.calibration_error.clone(),
            active_dataset_index: self.active_dataset_index,
            global_values: self.global_values.clone(),
            option_values: self.option_values.clone(),
            repeat_count: self.repeat_count,
            exploded_apex_pending: self.exploded_apex_pending,
            pending_exploded_tuple: self.pending_exploded_tuple,
            pending_apex: self.pending_apex,
            cursors: self.cursors.clone(),
            plot_data: self.to_plot_data().serialize(None).to_value(),
        }
    }

    /// Restores a snapshot (undo/redo): fresh datasets and axes from the plot data round-trip, cursors validated
    /// against the rebuilt datasets, the spoke count before anything read against the step list.
    pub fn restore_state(&mut self, snapshot: &SessionSnapshot) {
        let mut pd = PlotData::new();
        pd.deserialize(&snapshot.plot_data, &self.clock());
        self.axes = pd.get_axes_coll().first().map(|(_, a)| a.clone());
        self.last_axes = None;
        self.category_axis = pd.get_category_axis_coll().first().map(|(_, c)| c.clone()).unwrap_or_default();
        self.heatmap_layer = pd.get_heatmap_layer().cloned();
        self.not_data_regions = pd.get_not_data_regions();
        self.data_area = pd.get_data_area().map(|r| DataArea { x: r.x, y: r.y, width: r.width, height: r.height });
        self.repeat_count = match &self.config.repeating_step {
            Some(r) => r.min.max(snapshot.repeat_count),
            None => 0,
        };
        self.datasets = pd.get_datasets().iter().map(|(_, d)| d.clone()).collect();
        self.cursors = self.datasets.iter().enumerate().map(|(i, d)| valid_cursor_for(d, snapshot.cursors.get(i))).collect();
        self.placed = snapshot.placed.clone();
        self.reused_step_keys.clear();
        self.step_index = snapshot.step_index;
        self.pending_pixel = snapshot.pending_pixel;
        self.calibration_error = snapshot.calibration_error.clone();
        self.active_dataset_index = snapshot.active_dataset_index.min(self.datasets.len().saturating_sub(1));
        self.global_values = snapshot.global_values.clone();
        self.option_values = snapshot.option_values.clone();
        self.exploded_apex_pending = snapshot.exploded_apex_pending;
        self.pending_exploded_tuple = snapshot.pending_exploded_tuple;
        self.pending_apex = snapshot.pending_apex;
    }
}

/// Trims the typed values; a required field left blank refuses (None), an optional one takes its blank value.
fn fill_values(step: &CalibStepInfo, values: &[String]) -> Option<Vec<String>> {
    let trimmed: Vec<String> = values.iter().map(|v| js::trim(v).to_string()).collect();
    if step.value_fields.iter().zip(&trimmed).any(|(f, v)| !f.optional && v.is_empty()) {
        return None;
    }
    Some(
        trimmed
            .into_iter()
            .zip(&step.value_fields)
            .map(|(v, f)| if v.is_empty() && f.optional { f.blank_value.clone().unwrap_or_else(|| "0".into()) } else { v })
            .collect(),
    )
}

/// A placed point's values by slot: dx and dy default to "0", the third slot (a NAME for its only user) to empty.
/// `lenient` reads a missing value as empty (a half-finished walk); otherwise the counts were checked.
fn slot_values(st: &CalibStepInfo, p: &PlacedCalibPoint, lenient: bool) -> (String, String, String) {
    let (mut dx, mut dy, mut dz) = ("0".to_string(), "0".to_string(), String::new());
    for (i, f) in st.value_fields.iter().enumerate() {
        let v = if lenient { p.values.get(i).cloned().unwrap_or_default() } else { p.values[i].clone() };
        match f.field {
            ValueSlot::Dx => dx = v,
            ValueSlot::Dy => dy = v,
            ValueSlot::Dz => dz = v,
        }
    }
    (dx, dy, dz)
}

/// How many DATA POINTS a series holds: its pixels minus the error caps (a cap is part of a point).
pub fn datum_count(dataset: &Dataset) -> usize {
    let slots = dataset.get_slot_names();
    if !has_error_slots(slots) {
        return dataset.get_count();
    }
    let groups = error_group_count(slots);
    let mut caps = 0;
    for tuple in dataset.get_all_tuples().iter().flatten() {
        for value_index in 0..groups {
            for role in ERROR_ROLES {
                let s = slot_for_role(role, slots, value_index);
                if tuple.get(s).copied().flatten().is_some() {
                    caps += 1;
                }
            }
        }
    }
    dataset.get_count() - caps
}
