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
//!
//! Holes: a TypeScript tuple that gained error slots after it was made has HOLES in its error tail, where the core's
//! tuples hold None. Since v2.9.1 every slot walk reads own slots only, so the two never differ.

use plottracer_core::algorithms::color_bar::{strip_from_corners, Point2D};
use plottracer_core::algorithms::error_bar::ERROR_ROLES;
use plottracer_core::algorithms::error_extent::{error_group_count, has_error_slots, slot_for_role};
use plottracer_core::algorithms::color_scale::ColorScale;
use plottracer_core::model::angle_text::parse_degrees;
use plottracer_core::model::banded_axis::edges_from_clicks;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::category_axis::{CategoryAxis, CategoryAxisPoint, CategoryClicks, TickConvention};
use plottracer_core::model::color::Color;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::{Clock, TimeZone, Utc};
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data::PlotData;
use plottracer_core::model::plot_data_axes::{AnyAxes, PlotAxes};
use plottracer_core::model::plot_data_format::{HeatmapLayer, KeyBubble, NotDataRegion, Rect};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

use crate::axes_type_configs::{
    check_guards, default_option_values, must_differ, AxesTypeConfig, BuildAxesContext, CalibStepInfo, CalibValueField,
    RepeatingStepInfo, StrMap, ValueSlot,
};
pub use crate::canvas_overlays::{CapHandle, DragLine, PlacedCalibPoint, PointRole};
use crate::graphs::{of_value_axis, shared_steps, SharedAxes, BREAKS};
use crate::histogram_glyph::Point2D as P2;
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

/// What a graph's axes are made from.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    placed: Placed,
    options: StrMap,
    categories: CategoryAxis,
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
    if t < 0 || t as usize >= dataset.tuples_snapshot().len() {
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
    size_key: Vec<KeyBubble>,
    /// A bubble chart's names along X and along Y, from the first.
    axis_names: [Vec<String>; 2],
    /// The color key as it is on the picture; never saved, the app samples it again.
    color_key: Option<std::sync::Arc<ColorScale>>,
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
            size_key: Vec::new(),
            axis_names: Default::default(),
            color_key: None,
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

    /// Begin on axes of another graph of the same figure: the shared ones are placed with their values, their options
    /// and their categories, and the walk asks for the rest. With both shared the graph is calibrated at once. False
    /// where the two have no axis in common, or the other one is not calibrated.
    pub fn start_on_axes_of(&mut self, from: &CalibrationSession, shared: SharedAxes) -> bool {
        let Some(steps) = shared_steps(&from.config, &self.config, shared).filter(|_| from.is_calibrated()) else { return false };
        let taken: Option<Vec<_>> = steps.iter().map(|&(theirs, ours)| Some((ours.to_string(), from.placed.get(theirs)?.clone()))).collect();
        let Some(taken) = taken else { return false };
        self.placed = Placed(taken);
        for (k, v) in &from.option_values {
            let ours = self.config.options.iter().flatten().any(|o| o.key == k.as_str());
            // a value axis of its own has a scale of its own
            let not_shared = shared == SharedAxes::Along && of_value_axis(k);
            if ours && !not_shared {
                self.option_values.insert(k.clone(), v.clone());
            }
        }
        for (option, keys, _) in BREAKS {
            if crate::axes_type_configs::option_bool(&self.option_values, option) {
                for k in keys {
                    if let Some(p) = from.placed.get(k) {
                        self.placed.set(k, p.clone());
                    }
                }
            }
        }
        if self.supports_category_ticks() && from.supports_category_ticks() {
            self.category_axis = from.category_axis.clone();
        }
        self.step_index = self.get_steps().iter().position(|s| !self.placed.has(&s.key)).unwrap_or(self.get_steps().len());
        shared != SharedAxes::Both || self.run_calibration()
    }

    /// The axes this graph stands on, to be compared once they have changed.
    pub fn standing(&self) -> Standing {
        Standing { placed: self.placed.clone(), options: self.option_values.clone(), categories: self.category_axis.clone() }
    }

    /// Another graph of the figure, which stood on `was`, is on other axes now: where this one stood on the same X axis
    /// or the same Y axis it goes with it. True when something changed.
    pub fn follow_axes(&mut self, was: &Standing, now: &CalibrationSession) -> bool {
        let Some(steps) = shared_steps(&now.config, &self.config, SharedAxes::Both) else { return false };
        let (values, along) = steps.split_at(2);
        let mut changed = false;
        let mut stood_along = false;
        for (axis, is_values) in [(values, true), (along, false)] {
            let same = axis.iter().all(|(theirs, ours)| was.placed.has(theirs) && was.placed.get(theirs) == self.placed.get(ours));
            if !same {
                continue;
            }
            stood_along |= !is_values;
            for (theirs, ours) in axis {
                if let Some(p) = now.placed.get(theirs).filter(|p| Some(*p) != self.placed.get(ours)) {
                    self.placed.set(ours, p.clone());
                    changed = true;
                }
            }
            for o in self.config.options.iter().flatten().filter(|o| of_value_axis(o.key) == is_values) {
                let (before, after) = (was.options.get(&*o.key), now.option_values.get(&*o.key));
                if before != after && self.option_values.get(&*o.key) == before {
                    if let Some(v) = after {
                        self.option_values.insert(o.key.to_string(), v.clone());
                        changed = true;
                    }
                }
            }
            for (option, keys, _) in BREAKS.iter().filter(|b| b.2 == is_values) {
                if !crate::axes_type_configs::option_bool(&self.option_values, option) {
                    continue;
                }
                for k in keys {
                    if let Some(p) = now.placed.get(k).filter(|p| Some(*p) != self.placed.get(k) && was.placed.get(k) == self.placed.get(k)) {
                        self.placed.set(k, p.clone());
                        changed = true;
                    }
                }
            }
        }
        if stood_along && self.supports_category_ticks() && now.supports_category_ticks() && self.category_axis == was.categories && self.category_axis != now.category_axis {
            self.category_axis = now.category_axis.clone();
            changed = true;
        }
        if changed && self.axes.is_some() {
            self.run_calibration();
        }
        changed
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

    /// Makes every stored curve fit again on the points as they now are. Why the active series no longer has one, if so.
    pub fn refresh_curve_fits(&mut self) -> Option<String> {
        let axes = &self.axes.as_ref()?.axes;
        let gone: Vec<Option<String>> = self.datasets.iter_mut().map(|d| crate::curve_fit_panel::refresh_curve_fit(d, axes)).collect();
        gone.into_iter().nth(self.active_dataset_index).flatten()
    }

    pub fn get_dataset_mut(&mut self) -> &mut Dataset {
        &mut self.datasets[self.active_dataset_index]
    }

    pub fn all_series(&self) -> &[Dataset] {
        &self.datasets
    }

    pub fn series_count(&self) -> usize {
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
        let Some(filled) = self.values_for(&step, values) else { return false };
        if let Some(why) = self.backwards_longitude(&step, px, values, &filled) {
            self.calibration_error = Some(why);
            return false;
        }
        let candidate = PlacedCalibPoint { px, py, values: filled };
        let completes = self.get_steps().iter().all(|st| st.key == step.key || self.placed.has(&st.key));
        // how many names an axis has is refused where it is typed, not steps later
        let problem = if completes || self.records_bubbles() { self.problem_with(&step.key, Some(candidate.clone())) } else { None };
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
        let named = self.names_on_picture();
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
                self.carry_names(named);
                self.apply_axes_derived_slots();
                if self.config.category_ticks.is_some() {
                    self.apply_calibrated_category_axis();
                }
                true
            }
        }
    }

    /// The names on each axis, with the place on the picture each stands at.
    fn names_on_picture(&self) -> [Vec<(f64, f64, String)>; 2] {
        let Some(any) = self.axes.as_ref().or(self.last_axes.as_ref()).map(|a| &a.axes) else { return Default::default() };
        let AnyAxes::XY(xy) = any else { return Default::default() };
        if self.axis_names.iter().all(Vec::is_empty) {
            return Default::default();
        }
        // any place along the other axis will do
        let Some(other) = self.placed.0.first().map(|(_, p)| any.as_axes().pixel_to_data(p.px, p.py)) else { return Default::default() };
        [0, 1].map(|axis| {
            let named = self.axis_names[axis].iter().enumerate().filter(|(_, n)| !n.is_empty());
            named
                .map(|(i, name)| {
                    let mut at = [other[0], other[1]];
                    at[axis] = i as f64 + 1.0;
                    let (x, y) = xy.data_to_pixel(at[0], at[1]);
                    (x, y, name.clone())
                })
                .collect()
        })
    }

    /// A name belongs to what stands at its place on the picture. Where the names are counted otherwise, or from the other
    /// end, each goes with its place; where those places have no whole number any more they were read for another axis,
    /// and are let go.
    fn carry_names(&mut self, named: [Vec<(f64, f64, String)>; 2]) {
        for (axis, named) in named.into_iter().enumerate() {
            self.axis_names[axis].clear();
            let (Some(n), Some(axes)) = (self.names_along(axis), self.axes.as_ref().map(|a| a.axes.clone())) else { continue };
            let place = |(x, y, name): (f64, f64, String)| {
                let v = axes.as_axes().pixel_to_data(x, y)[axis];
                ((v - v.round()).abs() < 0.2 && v.round() >= 1.0 && v.round() <= n as f64).then(|| (v.round() as usize - 1, name))
            };
            let Some(places) = named.into_iter().map(place).collect::<Option<Vec<_>>>() else { continue };
            for (i, name) in places {
                self.set_axis_name(axis, i, &name);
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
                    cal.set_click_values(calibration_index as i64, dx, dy, cal_str(name));
                }
            }
            sp.set_spoke_name(index, name);
        }
        if self.axes.is_some() {
            self.apply_axes_derived_slots();
        }
        true
    }

    /// The typed values as the axes take them. An angle in degrees on a polar figure in radians is turned into those;
    /// a radius has no degrees, and is left for the type's own rules to refuse.
    fn values_for(&self, step: &CalibStepInfo, values: &[String]) -> Option<Vec<String>> {
        let mut filled = fill_values(step, values)?;
        if self.config.id == "polar" {
            let radians = self.option_values.get("isDegrees").is_some_and(|v| v == "false");
            for ((v, f), typed) in filled.iter_mut().zip(&step.value_fields).zip(values) {
                match parse_degrees(typed) {
                    Some(_) if f.field == ValueSlot::Dx => *v = js::trim(typed).to_string(),
                    Some(d) if radians && f.field == ValueSlot::Dy => *v = js::number_to_string(d.to_radians()),
                    _ => {}
                }
            }
        }
        Some(filled)
    }

    /// Why 170° E at the left and 170° W at the right are not taken as they stand: read through 0, the middle of such a
    /// map would be half a world off.
    fn backwards_longitude(&self, step: &CalibStepInfo, px: f64, typed: &[String], filled: &[String]) -> Option<String> {
        let at = step.value_fields.iter().position(|f| f.field == ValueSlot::Dx).filter(|_| self.config.id == "xy")?;
        let text = typed.get(at)?;
        parse_degrees(text).filter(|_| text.contains(['E', 'W', 'w']))?;
        let mine: f64 = filled.get(at)?.parse().ok()?;
        let steps = self.get_steps();
        let (other_px, other) = steps.iter().filter(|s| s.key != step.key && s.key.starts_with('x')).find_map(|s| {
            let i = s.value_fields.iter().position(|f| f.field == ValueSlot::Dx)?;
            let p = self.placed.get(&s.key)?;
            Some((p.px, p.values.get(i)?.parse::<f64>().ok()?))
        })?;
        let (left, right) = if px < other_px { (mine, other) } else { (other, mine) };
        (left > 0.0 && right < 0.0 && (px - other_px).abs() > 1.0).then(|| {
            format!("West is to the right of east here, so the map goes over the 180th meridian. Type {} for {}\u{b0} W.", js::number_to_string(right + 360.0), js::number_to_string(-right))
        })
    }

    /// Corrects the VALUES of a placed calibration point, its pixel kept; the same guard as the walk.
    pub fn set_calibration_values(&mut self, key: &str, values: &[String]) -> bool {
        let Some(step) = self.get_steps().into_iter().find(|st| st.key == key) else { return false };
        let Some(point) = self.placed.get(key).cloned() else { return false };
        if values.len() != step.value_fields.len() {
            return false;
        }
        let Some(filled) = self.values_for(&step, values) else { return false };
        if let Some(why) = self.backwards_longitude(&step, point.px, values, &filled) {
            self.calibration_error = Some(why);
            return false;
        }
        let complete = self.get_steps().iter().all(|st| self.placed.has(&st.key));
        let problem = if complete { self.problem_with(key, Some(PlacedCalibPoint { px: point.px, py: point.py, values: filled.clone() })) } else { None };
        if problem.is_some() {
            self.calibration_error = problem;
            return false;
        }
        // opened and left as it was: no change, and the calibration stands
        if filled.iter().enumerate().all(|(i, v)| point.values.get(i) == Some(v)) {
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

    /// No legend is marked any more; other masked areas stay.
    pub fn clear_legend_region(&mut self) {
        let next: Vec<NotDataRegion> = self.not_data_regions.iter().filter(|n| !n.legend).copied().collect();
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
            self.outliers_follow(&old, &want);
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
        self.outliers_follow(&old, &new);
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
            .all_points()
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
        self.size_key.clear();
        self.axis_names = Default::default();
        self.color_key = None;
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
        pd.size_key = self.size_key.clone();
        pd.axis_names = self.axis_names.clone();
        for d in &self.datasets {
            let id = pd.add_dataset(d.clone());
            if let Some(a) = axes_id {
                pd.assign_series_axes(id, Some(a));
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
        self.axes = pd.axes_list().first().map(|(_, a)| a.clone());
        self.last_axes = None;
        self.category_axis = pd.get_category_axis_coll().first().map(|(_, c)| c.clone()).unwrap_or_default();
        self.heatmap_layer = pd.get_heatmap_layer().cloned();
        self.not_data_regions = pd.get_not_data_regions();
        self.data_area = pd.get_data_area().map(|r| DataArea { x: r.x, y: r.y, width: r.width, height: r.height });
        self.size_key = pd.size_key.clone();
        self.axis_names = pd.axis_names.clone();
        self.repeat_count = match &self.config.repeating_step {
            Some(r) => r.min.max(snapshot.repeat_count),
            None => 0,
        };
        self.datasets = pd.all_series().iter().map(|(_, d)| d.clone()).collect();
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
            .map(|(v, f)| if v.is_empty() && f.optional { f.blank_value.clone().unwrap_or_else(|| "0".into()) } else { in_numbers(v, f) })
            .collect(),
    )
}

/// Degrees, minutes and seconds as the decimal degrees they are, so that every reader of the value finds a number.
/// The third slot holds a name.
fn in_numbers(v: String, f: &CalibValueField) -> String {
    match parse_degrees(&v) {
        Some(d) if f.field != ValueSlot::Dz => js::number_to_string((d * 1e10).round() / 1e10),
        _ => v,
    }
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
    for tuple in dataset.tuples_snapshot().iter().flatten() {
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

// ---------------------------------------------------------------------------------------------------------------
// Capture: points, slots and tuples
// ---------------------------------------------------------------------------------------------------------------

/// How close a cap drag's start must be to a datum, in image pixels, to count as having started ON it (the model's
/// own bound, so the guard does not depend on the UI having snapped).
pub const CAP_DATUM_MATCH_PX: f64 = 20.0;

/// A line removal given a found ring's closing repeat and no other point of that ring. The TypeScript reads past
/// the ring there and throws; the message is its TypeError's, so a replay can compare the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingClosingOnly;

impl std::fmt::Display for RingClosingOnly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cannot read properties of undefined (reading 'gone')")
    }
}

impl std::error::Error for RingClosingOnly {}

/// What a spider click would be captured as, when it sits nearer a different spoke than the one it fills.
#[derive(Debug, Clone, PartialEq)]
pub struct SpiderCapturePreview {
    pub captured_on_label: String,
    pub nearest_label: String,
    pub off_ray_px: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplodedStage {
    Off,
    Apex,
    Edges,
}

impl ExplodedStage {
    pub fn as_str(self) -> &'static str {
        match self {
            ExplodedStage::Off => "off",
            ExplodedStage::Apex => "apex",
            ExplodedStage::Edges => "edges",
        }
    }
}

/// An error cap found in a series' own tuples: its role, the datum pixel it hangs off, and its tuple.
pub(crate) struct CapInTuple {
    pub role: plottracer_core::algorithms::error_bar::ErrorRole,
    pub datum_pixel_index: i64,
    pub tuple: plottracer_core::model::dataset::Tuple,
}

/// `p.metadata?.[key]`.
pub(crate) fn meta_of<'a>(d: &'a Dataset, index: i64, key: &str) -> Option<&'a Value> {
    match &d.get_pixel(index)?.metadata {
        plottracer_core::model::dataset::PixelMetadata::Map(m) => m.get(key),
        _ => None,
    }
}

/// `p.metadata ?? {}` as a map to spread.
pub(crate) fn meta_map(d: &Dataset, index: i64) -> Map<String, Value> {
    match d.get_pixel(index).map(|p| &p.metadata) {
        Some(plottracer_core::model::dataset::PixelMetadata::Map(m)) => m.clone(),
        _ => Map::new(),
    }
}

fn role_is(d: &Dataset, index: i64, role: &str) -> bool {
    meta_of(d, index, "role").and_then(Value::as_str) == Some(role)
}

fn tuple_at(d: &Dataset, t: i64) -> Option<&plottracer_core::model::dataset::Tuple> {
    if t < 0 {
        return None;
    }
    d.tuples_snapshot().get(t as usize).and_then(|x| x.as_ref())
}

fn slot_of(t: &[Option<i64>], g: i64) -> Option<i64> {
    if g < 0 {
        return None;
    }
    t.get(g as usize).copied().flatten()
}

/// Adapts the core axes to the error-capture geometry.
pub(crate) struct Mapping<'a>(pub &'a AnyAxes);

impl plottracer_core::algorithms::error_capture::DataPixelMapping for Mapping<'_> {
    fn pixel_to_data(&self, x: f64, y: f64) -> Vec<f64> {
        self.0.pixel_to_data(x, y)
    }
    fn data_to_pixel(&self, x: f64, y: f64) -> plottracer_core::algorithms::error_capture::Point2D {
        use plottracer_core::model::export_precision::DataMappableAxes;
        let (px, py) = self.0.data_to_pixel(x, y);
        plottracer_core::algorithms::error_capture::Point2D { x: px, y: py }
    }
}

fn add_metadata_key(d: &mut Dataset, key: &str) {
    let keys = d.point_metadata_keys();
    if !keys.iter().any(|k| k == key) {
        let mut next = keys.to_vec();
        next.push(key.to_string());
        d.set_point_metadata_keys(next);
    }
}

impl CalibrationSession {
    fn axes_any(&self) -> Option<&AnyAxes> {
        self.axes.as_ref().map(|a| &a.axes)
    }

    fn bar_axes(&self) -> Option<&plottracer_core::model::axes::bar::BarAxes> {
        match self.axes_any() {
            Some(AnyAxes::Bar(b)) => Some(b),
            _ => None,
        }
    }

    pub fn is_rotated_bar(&self) -> bool {
        self.bar_axes().is_some_and(|b| b.is_rotated())
    }

    /// `pixelToData(...)[0]` on the live axes.
    fn read0(&self, x: f64, y: f64) -> Option<f64> {
        self.axes_any().and_then(|a| a.pixel_to_data(x, y).first().copied())
    }

    /// A bar axes' baseline value (the TypeScript casts every axes to BarAxes here; only stacked bars call it).
    fn baseline(&self) -> f64 {
        self.bar_axes().map_or(f64::NAN, |b| b.get_baseline_value())
    }

    /// The type's own slots on a dataset, any error tail removed: the SHAPE question.
    pub(crate) fn own_slots(dataset: &Dataset) -> Vec<String> {
        plottracer_core::algorithms::error_extent::own_slot_names(dataset.get_slot_names())
    }

    /// A tuple's OWN slots, an empty one as None. Whether a tuple is complete is a question about these only: an
    /// error slot is filled by the Error bars tool's drag, never by a click, so an empty one never leaves a tuple
    /// open (v2.9.1: a pie with error on one slice stopped chaining, because its full-length tuples carried empty
    /// error slots).
    fn own_slot_values(dataset: &Dataset, tuple: &[Option<i64>]) -> Vec<Option<i64>> {
        (0..Self::own_slots(dataset).len()).map(|g| slot_of(tuple, g as i64)).collect()
    }

    fn captured_as_corners(&self, dataset: &Dataset) -> bool {
        self.config.captures_as_box == Some(true) && Self::own_slots(dataset).len() == crate::axes_type_configs::OPPOSITE_CORNER_SLOTS.len()
    }

    fn uses_category_axis(&self, dataset: &Dataset) -> bool {
        self.config.axes_kind.as_str() == "bar" && !Self::own_slots(dataset).is_empty()
    }

    fn dataset_at(&self, index: Option<usize>) -> &Dataset {
        match index {
            None => self.get_dataset(),
            Some(i) => self.datasets.get(i).unwrap_or_else(|| self.get_dataset()),
        }
    }

    /// The type HAS a category axis but the walk has not finished placing it: only ever true for an import, and
    /// only once calibrated (mid-walk the step's own prompt owns the tips bar).
    pub fn category_axis_incomplete(&self) -> bool {
        if self.axes.is_none() {
            return false;
        }
        self.supports_category_ticks() && !(self.category_axis.has_geometry() && self.category_axis.has_declared_count())
    }

    pub fn category_index_of_band(&self, band_index: i64, reversed: bool) -> i64 {
        let last = self.category_axis.get_category_count() as i64 - 1;
        if reversed { last - band_index } else { band_index }
    }

    pub fn category_band_at(&self, px: f64, py: f64) -> Option<usize> {
        if !self.supports_category_ticks() {
            return None;
        }
        self.category_axis.band_index_at(CategoryAxisPoint { x: px, y: py })
    }

    /// A Place Point click: appends (or inserts in curve order) on a plain series; on a slotted one files the
    /// pixel into a tuple at the series' cursor, which then advances. Pie extras: an armed exploded slice's apex,
    /// the ring-closing click, and chaining a completed sector's far edge into the next one.
    ///
    /// `Err` where the TypeScript throws: a cursor naming a tuple that no longer exists (a point removed under
    /// it). The pixel has been appended by then, as in the TypeScript.
    pub fn add_data_point(&mut self, px: f64, py: f64) -> Result<DataPointClickResult, plottracer_core::model::dataset::DatasetError> {
        if self.axes.is_none() || self.category_axis_incomplete() {
            return Ok(DataPointClickResult::Ignored);
        }
        let ai = self.active_dataset_index;
        if self.datasets[ai].has_slots() {
            if self.exploded_apex_pending {
                self.exploded_apex_pending = false;
                // A pulled-out slice shares nothing: a pre-opened chained tuple goes, its copied pixel with it.
                if let Some(open) = self.cursors[ai].tuple_index {
                    let d = &self.datasets[ai];
                    if tuple_at(d, open).is_some_and(|t| Self::own_slot_values(d, t).iter().any(|v| v.is_none())) {
                        self.discard_tuple(open);
                    }
                }
                let t = self.datasets[ai].tuples_snapshot().len() as i64;
                self.datasets[ai].insert_blank_tuple(t);
                self.cursors[ai] = SlotCursor { tuple_index: Some(t), group_index: 0 };
                self.pending_exploded_tuple = Some(t);
                self.pending_apex = Some((px, py));
                return Ok(DataPointClickResult::PointAdded);
            }
            if let Some(closing) = self.ring_closing_pixel(px, py) {
                let first = self.datasets[ai].get_pixel(closing).expect("a pixel").clone();
                let copy = self.datasets[ai].add_pixel(first.x, first.y, Default::default()) as i64;
                let c = self.cursors[ai];
                self.datasets[ai].fill_tuple_slot(c.tuple_index.unwrap_or(-1), c.group_index, copy)?;
                self.next_slot();
                return Ok(DataPointClickResult::PointAdded);
            }
            let c = self.cursors[ai];
            let on_spoke = self.snap_to_spoke(px, py, c.group_index);
            let snapped = self.snap_to_rim(on_spoke.0, on_spoke.1);
            let index = self.datasets[ai].add_pixel(snapped.0, snapped.1, Default::default()) as i64;
            match c.tuple_index {
                None => {
                    let corners = self.captured_as_corners(&self.datasets[ai]);
                    let d = &mut self.datasets[ai];
                    let new_tuple = if self.config.tuple_members == Some(crate::axes_type_configs::TupleMembers::Independent) || corners {
                        let n = d.tuples_snapshot().len() as i64;
                        d.insert_blank_tuple(n);
                        let _ = d.fill_tuple_slot(n, c.group_index, index);
                        Some(n)
                    } else {
                        d.add_tuple(index).map(|n| n as i64)
                    };
                    self.cursors[ai].tuple_index = new_tuple;
                }
                Some(t) => {
                    self.datasets[ai].fill_tuple_slot(t, c.group_index, index)?;
                }
            }
            self.next_slot();
            if let (Some(t), Some(apex)) = (self.pending_exploded_tuple, self.pending_apex) {
                if tuple_at(&self.datasets[ai], t).and_then(|x| slot_of(x, 0)).is_some() {
                    self.set_sector_apex(t, apex.0, apex.1);
                }
                let d = &self.datasets[ai];
                if tuple_at(d, t).is_some_and(|x| Self::own_slot_values(d, x).iter().all(|v| v.is_some())) {
                    self.pending_exploded_tuple = None;
                    self.pending_apex = None;
                }
                return Ok(DataPointClickResult::PointAdded);
            }
            if self.config.chain_tuples == Some(true) {
                self.chain_to_next_tuple(index);
            }
            return Ok(DataPointClickResult::PointAdded);
        }
        // Insert-in-place: into the curve edge it least disturbs (a left-to-right trace still appends); an
        // interpolation series keeps its anchor-derived order.
        let d = &mut self.datasets[ai];
        let anchor_derived = (0..d.get_count() as i64).any(|i| role_is(d, i, "anchor") || role_is(d, i, "interpolated"));
        if anchor_derived {
            d.add_pixel(px, py, Default::default());
        } else {
            use plottracer_core::algorithms::segment_fill::{best_insertion_index, Point2D};
            let pts: Vec<Point2D> = d.all_points().iter().map(|p| Point2D { x: p.x, y: p.y }).collect();
            let at = best_insertion_index(&pts, Point2D { x: px, y: py });
            d.insert_point(at as i64, px, py, Default::default());
        }
        Ok(DataPointClickResult::PointAdded)
    }

    /// A Segment Fill trace's points, appended; never slot-aware. Returns how many were added.
    pub fn add_segment_fill_points(&mut self, points: &[(f64, f64)]) -> usize {
        if self.axes.is_none() || self.get_dataset().has_slots() {
            return 0;
        }
        let d = self.get_dataset_mut();
        for &(x, y) in points {
            d.add_pixel(x, y, Default::default());
        }
        points.len()
    }

    /// An interpolation-assist ANCHOR (a guide point the user judged by eye); the derived curve is rebuilt.
    pub fn add_anchor_point(&mut self, px: f64, py: f64) -> DataPointClickResult {
        if self.axes.is_none() || self.get_dataset().has_slots() {
            return DataPointClickResult::Ignored;
        }
        let mut m = Map::new();
        m.insert("role".into(), json!("anchor"));
        let d = self.get_dataset_mut();
        d.add_pixel(px, py, plottracer_core::model::dataset::PixelMetadata::Map(m));
        add_metadata_key(d, "role");
        self.rebuild_interpolation();
        DataPointClickResult::PointAdded
    }

    /// Regenerates the interpolated samples from the anchors, in curve order.
    fn rebuild_interpolation(&mut self) {
        use plottracer_core::algorithms::interpolate::{interpolate_curve_ordered, DEFAULT_SPACING};
        use plottracer_core::algorithms::segment_fill::Point2D as SP;
        let d = self.get_dataset_mut();
        let n = d.get_count() as i64;
        let anchors: Vec<SP> = (0..n).filter(|&i| role_is(d, i, "anchor")).map(|i| d.get_pixel(i).map(|p| SP { x: p.x, y: p.y }).expect("a pixel")).collect();
        for i in (0..n).rev() {
            if role_is(d, i, "anchor") || role_is(d, i, "interpolated") {
                d.remove_point_at(i);
            }
        }
        let tag = |role: &str| {
            let mut m = Map::new();
            m.insert("role".into(), json!(role));
            plottracer_core::model::dataset::PixelMetadata::Map(m)
        };
        if anchors.len() < 2 {
            for a in &anchors {
                d.add_pixel(a.x, a.y, tag("anchor"));
            }
            return;
        }
        for s in interpolate_curve_ordered(&anchors, DEFAULT_SPACING) {
            d.add_pixel(s.x, s.y, tag(if s.anchor { "anchor" } else { "interpolated" }));
        }
    }

    pub fn get_data_point_roles(&self) -> Vec<Option<PointRole>> {
        self.get_data_point_roles_for(self.active_dataset_index as i64)
    }

    pub fn get_data_point_roles_for(&self, dataset_index: i64) -> Vec<Option<PointRole>> {
        let Some(d) = usize::try_from(dataset_index).ok().and_then(|i| self.datasets.get(i)) else { return Vec::new() };
        (0..d.get_count() as i64).map(|i| meta_of(d, i, "role").and_then(Value::as_str).and_then(PointRole::parse)).collect()
    }

    /// The band a tuple stands in, under the declared category axis: the one its first placed pixel falls in. A bar no
    /// wider than a band stands in the one its middle is in, as the edges of bars that touch lie on the marks between two.
    fn category_index_of_tuple(&self, dataset: &Dataset, tuple_index: i64) -> Option<usize> {
        let t = tuple_at(dataset, tuple_index)?;
        let p = dataset.get_pixel(t.iter().flatten().next().copied()?)?;
        let at = |x: f64, y: f64| CategoryAxisPoint { x, y };
        if self.config.captures_as_box == Some(true) {
            if let Some(q) = slot_of(t, 0).zip(slot_of(t, 1)).and_then(|(_, b)| dataset.get_pixel(b)) {
                let ends = [p, q].map(|p| self.category_axis.band_coordinate_at(at(p.x, p.y)));
                if matches!(ends, [Some(a), Some(b)] if (a - b).abs() <= ONE_BAND) {
                    return self.category_axis.band_index_at(at((p.x + q.x) / 2.0, (p.y + q.y) / 2.0));
                }
            }
        }
        self.category_axis.band_index_at(at(p.x, p.y))
    }

    /// A tuple's category name: the band's name on a bar-family series, else the first `label` on its pixels.
    pub fn get_tuple_label(&self, tuple_index: i64, dataset_index: Option<usize>) -> String {
        let d = self.dataset_at(dataset_index);
        let Some(t) = tuple_at(d, tuple_index) else { return String::new() };
        if self.uses_category_axis(d) {
            return self
                .category_index_of_tuple(d, tuple_index)
                .and_then(|i| self.category_axis.get_categories().get(i).cloned())
                .unwrap_or_default();
        }
        for p in t.iter().flatten() {
            if let Some(Value::String(s)) = meta_of(d, *p, "label") {
                return s.clone();
            }
        }
        String::new()
    }

    /// Names a tuple: renames its band on a bar-family series, else stores the label on its first pixel only.
    pub fn set_tuple_label(&mut self, tuple_index: i64, label: &str) -> bool {
        let ai = self.active_dataset_index;
        let Some(t) = tuple_at(&self.datasets[ai], tuple_index).cloned() else { return false };
        let pixels: Vec<i64> = t.iter().flatten().copied().collect();
        let Some(&target) = pixels.first() else { return false };
        if self.uses_category_axis(&self.datasets[ai]) {
            return match self.category_index_of_tuple(&self.datasets[ai], tuple_index) {
                None => false,
                Some(band) => self.category_axis.rename_category(band as f64, label.to_string()),
            };
        }
        let d = &mut self.datasets[ai];
        for p in pixels {
            let mut existing = meta_map(d, p);
            if p == target {
                existing.insert("label".into(), json!(label));
                d.set_point_metadata(p, plottracer_core::model::dataset::PixelMetadata::Map(existing));
            } else if existing.contains_key("label") {
                existing.shift_remove("label");
                d.set_point_metadata(p, plottracer_core::model::dataset::PixelMetadata::Map(existing));
            }
        }
        add_metadata_key(d, "label");
        true
    }

    /// Each point's category name, read off the band it falls in.
    pub fn get_point_labels(&self, dataset_index: i64) -> Vec<String> {
        let Some(d) = usize::try_from(dataset_index).ok().and_then(|i| self.datasets.get(i)) else { return Vec::new() };
        d.all_points()
            .iter()
            .map(|p| {
                self.category_axis
                    .band_index_at(CategoryAxisPoint { x: p.x, y: p.y })
                    .and_then(|b| self.category_axis.get_categories().get(b).cloned())
                    .unwrap_or_default()
            })
            .collect()
    }

    pub fn set_point_label(&mut self, point_index: i64, label: &str) {
        let d = self.get_dataset();
        if point_index < 0 || point_index as usize >= d.get_count() {
            return;
        }
        let p = d.get_pixel(point_index).expect("a pixel").clone();
        if let Some(band) = self.category_axis.band_index_at(CategoryAxisPoint { x: p.x, y: p.y }) {
            self.category_axis.rename_category(band as f64, label.to_string());
        }
    }

    pub fn point_metadata_keys(&self) -> Vec<String> {
        self.get_dataset().point_metadata_keys().to_vec()
    }

    /// Whether the active series' TYPE is tuple-shaped (not the storage question: an XY point with error is
    /// filed into a tuple and is still an XY point).
    pub fn has_slots(&self) -> bool {
        !Self::own_slots(self.get_dataset()).is_empty()
    }

    pub fn get_slot_names(&self, index: Option<usize>) -> Vec<String> {
        Self::own_slots(self.dataset_at(index))
    }

    /// The series' error columns, under the name the user gave the error.
    pub fn get_error_slot_names(&self, index: Option<usize>) -> Vec<String> {
        let d = match index {
            None => Some(self.get_dataset()),
            Some(i) => self.datasets.get(i),
        };
        d.map(|d| plottracer_core::algorithms::error_extent::error_tail_names(d.get_slot_names())).unwrap_or_default()
    }

    /// Configures named slots on the active series; declines once a tuple holds real clicks.
    pub fn set_slot_names(&mut self, names: Vec<String>) -> bool {
        let ai = self.active_dataset_index;
        let d = &mut self.datasets[ai];
        if d.has_slots() && d.tuple_count() > 0 {
            return false;
        }
        d.set_slot_names(names);
        self.cursors[ai] = SlotCursor::FRESH;
        true
    }

    pub fn apply_box_plot_groups(&mut self) -> bool {
        self.set_slot_names(crate::axes_type_configs::BOX_PLOT_SLOTS.iter().map(|s| s.to_string()).collect())
    }

    pub fn get_current_slot_index(&self) -> i64 {
        self.cursors[self.active_dataset_index].group_index
    }

    pub fn get_current_tuple_index(&self) -> Option<i64> {
        self.cursors[self.active_dataset_index].tuple_index
    }

    pub fn get_cursor(&self, index: usize) -> Option<SlotCursor> {
        self.cursors.get(index).copied()
    }

    /// The first pixel a tuple actually holds (a half-captured bar may have only its second corner).
    pub fn first_pixel_of_tuple(&self, tuple_index: i64, index: Option<i64>) -> Option<i64> {
        self.pixels_of_tuple(tuple_index, index).first().copied()
    }

    /// Every pixel a tuple holds, in slot order.
    pub fn pixels_of_tuple(&self, tuple_index: i64, index: Option<i64>) -> Vec<i64> {
        let i = index.unwrap_or(self.active_dataset_index as i64);
        let Some(d) = usize::try_from(i).ok().and_then(|i| self.datasets.get(i)) else { return Vec::new() };
        tuple_at(d, tuple_index).map(|t| t.iter().flatten().copied().collect()).unwrap_or_default()
    }

    /// Which tuple a pixel belongs to, or None.
    pub fn tuple_index_of_pixel(&self, pixel_index: Option<i64>, index: Option<i64>) -> Option<i64> {
        let pixel = pixel_index?;
        let i = index.unwrap_or(self.active_dataset_index as i64);
        let d = usize::try_from(i).ok().and_then(|i| self.datasets.get(i))?;
        d.tuples_snapshot().iter().position(|t| t.as_ref().is_some_and(|t| t.contains(&Some(pixel)))).map(|t| t as i64)
    }

    /// Aims the capture cursor at one EMPTY slot (independent slots, or a bar's two corners); refuses a filled one.
    pub fn set_slot_cursor(&mut self, tuple_index: Option<i64>, group_index: i64) -> bool {
        let ai = self.active_dataset_index;
        let d = &self.datasets[ai];
        if !d.has_slots() {
            return false;
        }
        if self.config.tuple_members != Some(crate::axes_type_configs::TupleMembers::Independent) && !self.captured_as_corners(d) {
            return false;
        }
        if group_index < 0 || group_index as usize >= Self::own_slots(d).len() {
            return false;
        }
        if let Some(t) = tuple_index {
            let Some(tuple) = tuple_at(d, t) else { return false };
            if slot_of(tuple, group_index).is_some() {
                return false;
            }
        }
        self.cursors[ai] = SlotCursor { tuple_index, group_index };
        true
    }

    /// The group the next click fills: the type's capture label, the slot name, else WPD's "Primary group" /
    /// "Group N".
    pub fn get_current_slot_label(&self) -> String {
        let d = self.get_dataset();
        let index = self.cursors[self.active_dataset_index].group_index;
        let own = Self::own_slots(d);
        if let Some(capture) = &self.config.capture_labels {
            if capture.len() == own.len() {
                if let Some(l) = usize::try_from(index).ok().and_then(|i| capture.get(i)) {
                    if !l.is_empty() {
                        return l.to_string();
                    }
                }
            }
        }
        if let Some(n) = usize::try_from(index).ok().and_then(|i| d.get_slot_names().get(i)) {
            if !n.is_empty() {
                return n.clone();
            }
        }
        if index == 0 { "Primary group".into() } else { format!("Group {index}") }
    }

    /// Seeds the next tuple's first slot with a COPY of the pixel that just completed one (a pie's shared
    /// boundary, stored once per sector so the file can represent it).
    fn chain_to_next_tuple(&mut self, pixel_index: i64) {
        let ai = self.active_dataset_index;
        let d = &mut self.datasets[ai];
        let tuples = d.tuples_snapshot();
        let Some(owning) = tuples.iter().position(|t| t.as_ref().is_some_and(|t| t.contains(&Some(pixel_index)))) else { return };
        if Self::own_slot_values(d, tuples[owning].as_ref().expect("a tuple")).iter().any(|v| v.is_none()) {
            return;
        }
        let shared = d.get_pixel(pixel_index).expect("a pixel").clone();
        let copy = d.add_pixel(shared.x, shared.y, Default::default()) as i64;
        let next = d.tuples_snapshot().len() as i64;
        d.insert_blank_tuple(next);
        let _ = d.fill_tuple_slot(next, 0, copy);
        self.cursors[ai] = SlotCursor { tuple_index: Some(next), group_index: 1 };
    }

    /// Arms (or disarms) ONE sector as exploded.
    pub fn set_next_sector_exploded(&mut self, on: bool) {
        self.exploded_apex_pending = on;
    }

    pub fn is_awaiting_exploded_apex(&self) -> bool {
        self.exploded_apex_pending
    }

    pub fn get_exploded_stage(&self) -> ExplodedStage {
        if self.exploded_apex_pending {
            ExplodedStage::Apex
        } else if self.pending_exploded_tuple.is_some() {
            ExplodedStage::Edges
        } else {
            ExplodedStage::Off
        }
    }

    /// Abandons the exploded slice in progress, its edges with it (read about the shared centre they would be
    /// wrong).
    pub fn cancel_exploded_sector(&mut self) {
        self.exploded_apex_pending = false;
        let t = self.pending_exploded_tuple.take();
        self.pending_apex = None;
        if let Some(t) = t {
            self.discard_tuple(t);
        }
    }

    /// Drops the slice in hand of a chain, which only holds the edge it shares with the last: the ring is read, and no
    /// click is to come.
    pub fn end_chain(&mut self) {
        let Some(open) = self.cursors[self.active_dataset_index].tuple_index else { return };
        let d = self.get_dataset();
        if self.config.chain_tuples == Some(true) && tuple_at(d, open).is_some_and(|t| Self::own_slot_values(d, t).iter().any(|v| v.is_none())) {
            self.discard_tuple(open);
        }
    }

    /// Removes a tuple AND the pixels only it held, the other tuples keeping their pixels.
    fn discard_tuple(&mut self, tuple_index: i64) {
        let ai = self.active_dataset_index;
        let d = &mut self.datasets[ai];
        let Some(t) = tuple_at(d, tuple_index).cloned() else { return };
        let mut pixels: Vec<i64> = t.iter().flatten().copied().collect();
        pixels.sort_unstable_by(|a, b| b.cmp(a));
        pixels.dedup();
        for i in pixels {
            d.remove_point_at(i);
            d.forget_point_in_tuples(i);
        }
        d.drop_tuple(tuple_index);
        if self.cursors[ai].tuple_index.is_some_and(|c| c >= tuple_index) {
            self.cursors[ai] = SlotCursor::FRESH;
        }
        self.fix_pending_exploded_after_tuple_removal(tuple_index);
    }

    fn fix_pending_exploded_after_tuple_removal(&mut self, removed: i64) {
        let Some(p) = self.pending_exploded_tuple else { return };
        if p == removed {
            self.clear_exploded();
        } else if p > removed {
            self.pending_exploded_tuple = Some(p - 1);
        }
    }

    pub fn get_exploded_edges_placed(&self) -> usize {
        let Some(t) = self.pending_exploded_tuple else { return 0 };
        tuple_at(self.get_dataset(), t).map_or(0, |t| t.iter().filter(|v| v.is_some()).count())
    }

    /// The apex a sector was measured about, or None for an ordinary slice.
    pub fn get_sector_apex(&self, tuple_index: i64, dataset_index: Option<usize>) -> Option<(f64, f64)> {
        let d = self.dataset_at(dataset_index);
        let primary = tuple_at(d, tuple_index).and_then(|t| slot_of(t, 0))?;
        let num = |k: &str| match meta_of(d, primary, k) {
            None => f64::NAN,
            Some(v) => js_number_of(v),
        };
        let (x, y) = (num("apexX"), num("apexY"));
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }

    /// A slice's value as the figure prints it or a person typed it, kept as its share of the whole: with another Total it
    /// is as large a part of that. It stands until an edge of the slice is moved. False where the slice has no two edges.
    pub fn set_slice_value(&mut self, tuple_index: i64, value: f64) -> bool {
        let Some(AnyAxes::Pie(pie)) = self.axes_any() else { return false };
        let whole = pie.get_default_total();
        let d = self.get_dataset_mut();
        let Some(t) = tuple_at(d, tuple_index).cloned() else { return false };
        let (Some(first), Some(_)) = (slot_of(&t, 0), slot_of(&t, 1)) else { return false };
        if !value.is_finite() || value <= 0.0 || value > whole {
            return false;
        }
        let mut m = meta_map(d, first);
        m.insert("printed".into(), json!(value));
        m.insert("printedOf".into(), json!(whole));
        d.set_point_metadata(first, plottracer_core::model::dataset::PixelMetadata::Map(m));
        add_metadata_key(d, "printed");
        add_metadata_key(d, "printedOf");
        true
    }

    /// The number printed on a bar of a series is its value. It stands until an edge of the bar is moved. False where the
    /// bar has no two corners, or what is measured is not one length.
    pub fn set_bar_value(&mut self, series: usize, tuple_index: i64, value: f64) -> bool {
        if self.bar_axes().is_none() || self.config.interval_slots.is_some() || self.config.derived_tuple_value.is_none() || !value.is_finite() {
            return false;
        }
        let Some(d) = self.datasets.get_mut(series) else { return false };
        let Some(t) = tuple_at(d, tuple_index).cloned() else { return false };
        let (Some(first), Some(_)) = (slot_of(&t, 0), slot_of(&t, 1)) else { return false };
        let mut m = meta_map(d, first);
        m.insert("printed".into(), json!(value));
        d.set_point_metadata(first, plottracer_core::model::dataset::PixelMetadata::Map(m));
        add_metadata_key(d, "printed");
        true
    }

    /// The category a bar of a series stands in, from 0.
    pub fn category_of_tuple(&self, series: usize, tuple_index: i64) -> Option<usize> {
        self.category_index_of_tuple(self.datasets.get(series)?, tuple_index)
    }

    /// The value printed on a slice or a bar, where it is what is drawn.
    fn printed_value(&self, d: &Dataset, t: &[Option<i64>]) -> Option<f64> {
        let (first, _) = (slot_of(t, 0)?, slot_of(t, 1)?);
        let pie = match self.axes_any()? {
            AnyAxes::Pie(pie) => pie,
            AnyAxes::Bar(_) => return meta_of(d, first, "printed").map(js_number_of).filter(|v| v.is_finite()),
            _ => return None,
        };
        let num = |k| meta_of(d, first, k).map(js_number_of).filter(|v| v.is_finite() && *v > 0.0);
        let (value, of) = (num("printed")?, num("printedOf")?);
        let whole = pie.get_default_total();
        Some(if of == whole { value } else { value / of * whole })
    }

    /// An edge moved: what the slice was printed as no longer is what it measures.
    fn drop_printed_value(&mut self, dataset: usize, index: i64) {
        let d = &mut self.datasets[dataset];
        let firsts: Vec<i64> = d.tuples_snapshot().iter().flatten().filter(|t| t.contains(&Some(index))).filter_map(|t| slot_of(t, 0)).collect();
        for p in firsts {
            let mut m = meta_map(d, p);
            if m.shift_remove("printed").is_some() {
                m.shift_remove("printedOf");
                d.set_point_metadata(p, plottracer_core::model::dataset::PixelMetadata::Map(m));
            }
        }
    }

    /// What the whole pie stands for, the calibration otherwise as it is.
    pub fn set_pie_total(&mut self, total: f64) -> bool {
        self.set_global_field_value("total", &plottracer_core::model::math_functions::js::number_to_string(total));
        self.run_calibration()
    }

    /// The number of each slice, as its row in the table has it, and where its outline is in its middle; the pie's middle,
    /// or the slice's own where it is pulled out.
    pub fn slice_numbers(&self) -> Vec<(usize, (f64, f64), (f64, f64))> {
        let Some(AnyAxes::Pie(pie)) = self.axes_any() else { return Vec::new() };
        let turn = |a: f64| a.rem_euclid(std::f64::consts::TAU);
        self.get_tuple_rows(None)
            .iter()
            .filter_map(|r| {
                let (Some(a), Some(b)) = (r.points.first()?.as_ref(), r.points.get(1)?.as_ref()) else { return None };
                let apex = self.get_sector_apex(r.tuple_index as i64, None);
                let c = apex.unwrap_or_else(|| pie.get_meeting());
                let (from, wide) = (pie.angle_at(a.px, a.py, apex), turn(pie.angle_at(b.px, b.py, apex) - pie.angle_at(a.px, a.py, apex)));
                // the place on the outline whose angle halves the slice, sought between its edges
                let (start, whole) = ((a.py - c.1).atan2(a.px - c.0), turn((b.py - c.1).atan2(b.px - c.0) - (a.py - c.1).atan2(a.px - c.0)));
                let at = |k: f64| pie.snap_to_rim(c.0 + 10.0 * (start + k * whole).cos(), c.1 + 10.0 * (start + k * whole).sin(), apex);
                let (mut low, mut high) = (0.0, 1.0);
                for _ in 0..30 {
                    let k = (low + high) / 2.0;
                    let p = at(k);
                    if turn(pie.angle_at(p.0, p.1, apex) - from) < wide / 2.0 { low = k } else { high = k }
                }
                Some((r.tuple_index + 1, at(low), c))
            })
            .collect()
    }

    fn set_sector_apex(&mut self, tuple_index: i64, x: f64, y: f64) {
        let d = self.get_dataset_mut();
        let Some(primary) = tuple_at(d, tuple_index).and_then(|t| slot_of(t, 0)) else { return };
        let mut m = meta_map(d, primary);
        m.insert("apexX".into(), json!(x));
        m.insert("apexY".into(), json!(y));
        d.set_point_metadata(primary, plottracer_core::model::dataset::PixelMetadata::Map(m));
        add_metadata_key(d, "apexX");
        add_metadata_key(d, "apexY");
    }

    /// Puts a complete tuple's marks in ascending VALUE order (a type declaring `slotsOrderedByValue`).
    fn order_tuple_slots_by_value(&mut self, dataset_index: usize, tuple_index: i64) {
        if self.config.slots_ordered_by_value != Some(true) || self.axes.is_none() {
            return;
        }
        let Some(d) = self.datasets.get(dataset_index) else { return };
        let width = Self::own_slots(d).len();
        if width < 2 {
            return;
        }
        let Some(t) = tuple_at(d, tuple_index) else { return };
        if (0..width).any(|g| slot_of(t, g as i64).is_none()) {
            return;
        }
        let value_at = |s: &Self, pixel: i64| -> f64 {
            let p = s.datasets[dataset_index].get_pixel(pixel).expect("a pixel");
            s.read0(p.x, p.y).unwrap_or(0.0)
        };
        for i in 0..width - 1 {
            let mut smallest = i;
            for j in i + 1..width {
                let t = tuple_at(&self.datasets[dataset_index], tuple_index).expect("a tuple");
                let (current, best) = (slot_of(t, j as i64), slot_of(t, smallest as i64));
                let (Some(c), Some(b)) = (current, best) else { continue };
                if value_at(self, c) < value_at(self, b) {
                    smallest = j;
                }
            }
            if smallest != i {
                self.datasets[dataset_index].swap_tuple_slots(tuple_index, i as i64, smallest as i64);
            }
        }
    }

    /// Advances the cursor to the next open slot of the type's own (docs/cleanroom/spec/engine/
    /// calibrationSession.slotCursor.md).
    pub fn next_slot(&mut self) {
        let ai = self.active_dataset_index;
        let Some(start) = self.cursors[ai].tuple_index else { return };
        self.order_tuple_slots_by_value(ai, start);
        let d = &self.datasets[ai];
        let own = Self::own_slots(d).len() as i64;
        let tuples = d.tuples_snapshot();
        let mut from = self.cursors[ai].group_index + 1;
        let mut t = start;
        while t >= 0 && (t as usize) < tuples.len() {
            let tuple = tuples[t as usize].as_ref().map(|x| x.as_slice()).unwrap_or(&[]);
            let end = own.min(tuple.len() as i64);
            let mut g = from;
            while g < end {
                if g >= 0 && tuple[g as usize].is_none() {
                    self.cursors[ai] = SlotCursor { tuple_index: Some(t), group_index: g };
                    return;
                }
                g += 1;
            }
            t += 1;
            from = 0;
        }
        self.cursors[ai] = SlotCursor::FRESH;
    }

    /// Walks the cursor back to the previous open slot.
    pub fn previous_slot(&mut self) {
        let ai = self.active_dataset_index;
        let c = self.cursors[ai];
        if c.tuple_index == Some(0) && c.group_index == 0 {
            return;
        }
        // OWN slots only, as next_slot walks (v2.9.1): an empty error slot is never a destination, since no click
        // can fill it.
        let own = Self::own_slots(&self.datasets[ai]).len() as i64;
        let tuples = self.datasets[ai].tuples_snapshot();
        let in_tuple = c.tuple_index.is_some();
        let start = c.tuple_index.unwrap_or(tuples.len() as i64 - 1);
        let mut t = start;
        while t >= 0 {
            let Some(Some(tuple)) = tuples.get(t as usize) else {
                self.cursors[ai] = SlotCursor::FRESH;
                return;
            };
            let last = own.min(tuple.len() as i64) - 1;
            let from = if in_tuple && t == start { (c.group_index - 1).min(last) } else { last };
            let mut g = from;
            while g >= 0 {
                if (g as usize) < tuple.len() && tuple[g as usize].is_none() {
                    self.cursors[ai] = SlotCursor { tuple_index: Some(t), group_index: g };
                    return;
                }
                g -= 1;
            }
            t -= 1;
        }
    }

    /// The pixel index of the boundary this click would CLOSE THE RING on (a pie with a sector open and at least
    /// two recorded), or None. Public so the canvas can draw the target before it is used.
    pub fn ring_closing_pixel(&self, px: f64, py: f64) -> Option<i64> {
        if self.config.axes_kind.as_str() != "pie" {
            return None;
        }
        let Some(AnyAxes::Pie(pie)) = self.axes_any() else { return None };
        let d = self.get_dataset();
        let c = self.cursors[self.active_dataset_index];
        let open = c.tuple_index?;
        if open < 2 {
            return None;
        }
        if tuple_at(d, open).and_then(|t| slot_of(t, c.group_index)).is_some() {
            return None;
        }
        if self.pending_exploded_tuple.is_some() {
            return None;
        }
        let first_index = tuple_at(d, 0).and_then(|t| slot_of(t, 0))?;
        let radius = pie.get_radius();
        if !(radius > 0.0) {
            return None;
        }
        let first = d.get_pixel(first_index)?;
        let within = radius * crate::axes_type_configs::PIE_RIM_SNAP_FRACTION;
        (js::hypot(px - first.x, py - first.y) <= within).then_some(first_index)
    }

    /// Tidies a boundary click onto the pie's rim, only when it was aiming at it (the angle cannot change).
    fn snap_to_rim(&self, px: f64, py: f64) -> (f64, f64) {
        if self.config.axes_kind.as_str() != "pie" {
            return (px, py);
        }
        let Some(AnyAxes::Pie(pie)) = self.axes_any() else { return (px, py) };
        let apex = self.pending_apex;
        let target = pie.snap_to_rim(px, py, apex);
        let origin = apex.unwrap_or_else(|| pie.get_meeting());
        let radius = pie.get_radius();
        if !(radius > 0.0) {
            return (px, py);
        }
        let clicked = js::hypot(px - origin.0, py - origin.1);
        let rim = js::hypot(target.0 - origin.0, target.1 - origin.1);
        if (clicked - rim).abs() > radius * crate::axes_type_configs::PIE_RIM_SNAP_FRACTION {
            return (px, py);
        }
        target
    }

    fn snap_to_spoke(&self, px: f64, py: f64, group_index: i64) -> (f64, f64) {
        if self.config.axes_kind.as_str() != "spider" {
            return (px, py);
        }
        let Some(AnyAxes::Spider(sp)) = self.axes_any() else { return (px, py) };
        let Ok(g) = usize::try_from(group_index) else { return (px, py) };
        let Some(pr) = sp.project_on_spoke(g, px, py) else { return (px, py) };
        let o = sp.get_origin();
        let spoke = &sp.get_spokes()[g];
        (o.0 + pr.along_px * spoke.ux, o.1 + pr.along_px * spoke.uy)
    }

    /// What a spider click would be captured as, when it sits nearer a different spoke; asked before the click
    /// is recorded, because the snap destroys the evidence.
    pub fn preview_spider_capture(&self, px: f64, py: f64) -> Option<SpiderCapturePreview> {
        if self.config.axes_kind.as_str() != "spider" {
            return None;
        }
        let Some(AnyAxes::Spider(sp)) = self.axes_any() else { return None };
        if !self.get_dataset().has_slots() {
            return None;
        }
        let g = self.cursors[self.active_dataset_index].group_index;
        let own = sp.project_on_spoke(usize::try_from(g).ok()?, px, py)?;
        let nearest = sp.nearest_spoke(px, py)?;
        if nearest.index as i64 == g {
            return None;
        }
        Some(SpiderCapturePreview { captured_on_label: sp.get_spoke_label(g as usize), nearest_label: sp.get_spoke_label(nearest.index), off_ray_px: own.off_ray_px })
    }

    pub fn get_spoke_index_of_point(&self, point_index: i64) -> i64 {
        self.spoke_index_of_point(point_index)
    }

    fn spoke_index_of_point(&self, point_index: i64) -> i64 {
        for t in self.get_dataset().tuples_snapshot().iter().flatten() {
            if let Some(g) = t.iter().position(|v| *v == Some(point_index)) {
                return g as i64;
            }
        }
        -1
    }

    // ------------------------------------------------------------------ removing

    /// Removes the most recent point (never a whole tuple); its tuple goes once empty, the cursor walks back.
    pub fn remove_last_point(&mut self) {
        let n = self.get_dataset().get_count() as i64;
        if n == 0 {
            return;
        }
        self.remove_point_inner(n - 1, true);
    }

    pub fn remove_data_point_at(&mut self, index: i64) {
        if index < 0 || index >= self.get_dataset().get_count() as i64 {
            return;
        }
        self.remove_point_inner(index, false);
    }

    fn remove_point_inner(&mut self, index: i64, walk_back: bool) {
        let ai = self.active_dataset_index;
        let was_anchor = role_is(&self.datasets[ai], index, "anchor");
        if self.datasets[ai].has_slots() {
            let d = &mut self.datasets[ai];
            let tuple_index = d.tuple_holding(index).unwrap_or(-1);
            d.remove_point_at(index);
            d.forget_point_in_tuples(index);
            if tuple_index > -1 && d.tuple_is_blank(tuple_index).unwrap_or(false) {
                d.drop_tuple(tuple_index);
                self.fix_pending_exploded_after_tuple_removal(tuple_index);
            }
            if walk_back {
                self.previous_slot();
            }
        } else {
            self.datasets[ai].remove_point_at(index);
        }
        if was_anchor {
            self.rebuild_interpolation();
        }
    }

    fn data_of(&self, x: f64, y: f64) -> plottracer_core::algorithms::error_bar::ErrorBarCorner {
        let v = self.axes_any().map(|a| a.pixel_to_data(x, y)).unwrap_or_default();
        plottracer_core::algorithms::error_bar::ErrorBarCorner { x: v.first().copied().unwrap_or(f64::NAN), y: v.get(1).copied().unwrap_or(f64::NAN) }
    }

    fn data_values_of(&self, d: &Dataset) -> Vec<plottracer_core::algorithms::error_bar::ErrorBarCorner> {
        d.all_points().iter().map(|p| self.data_of(p.x, p.y)).collect()
    }

    /// Removes a selection. On an error series a cap's removal takes its datum's whole error bar; on a series
    /// carrying error its caps follow; slotted series remove whole tuples (independent slots: the points).
    pub fn remove_data_points(&mut self, indices: &[i64]) {
        use crate::error_relation::{get_error_relation, has_error_series};
        use plottracer_core::algorithms::error_bar::match_cap_to_datum;
        use plottracer_core::algorithms::error_capture::{error_series_base, error_series_name, opposite_role};
        let ai = self.active_dataset_index;
        let relation = if self.axes.is_some() { get_error_relation(&self.datasets[ai]) } else { None };
        if let Some(rel) = relation {
            if let Some(pi) = self.datasets.iter().position(|d| d.name == rel.of) {
                let parent_data = self.data_values_of(&self.datasets[pi]);
                let me = &self.datasets[ai];
                let base = error_series_base(&me.name, rel.role);
                let pair = [js::trim(&me.name).to_string(), error_series_name(&base, opposite_role(rel.role))];
                let mut datums: Vec<usize> = Vec::new();
                for &i in indices {
                    let Some(cap) = me.get_pixel(i) else { continue };
                    if let Some(di) = match_cap_to_datum(&parent_data, &self.data_of(cap.x, cap.y), rel.role) {
                        if !datums.contains(&di) {
                            datums.push(di);
                        }
                    }
                }
                let parent_name = self.datasets[pi].name.clone();
                for di in datums {
                    self.remove_error_caps_for_datum(&parent_name, &parent_data, di, Some(&pair));
                }
                return;
            }
        }
        let count = self.datasets[ai].get_count() as i64;
        let uniq = || -> Vec<i64> {
            let mut u: Vec<i64> = Vec::new();
            for &i in indices {
                if !u.contains(&i) {
                    u.push(i);
                }
            }
            u.into_iter().filter(|&i| i >= 0 && i < count).collect()
        };
        if self.axes.is_some() && has_error_series(&self.datasets, &self.datasets[ai].name) {
            let parent_data = self.data_values_of(&self.datasets[ai]);
            let name = self.datasets[ai].name.clone();
            let u = uniq();
            for &di in &u {
                self.remove_error_caps_for_datum(&name, &parent_data, di as usize, None);
            }
            let mut desc = u.clone();
            desc.sort_unstable_by(|a, b| b.cmp(a));
            for i in desc {
                self.remove_data_point_at(i);
            }
            return;
        }
        if self.datasets[ai].has_slots() {
            if self.config.tuple_members == Some(crate::axes_type_configs::TupleMembers::Independent) {
                let mut u = uniq();
                u.sort_unstable_by(|a, b| b.cmp(a));
                for i in u {
                    self.remove_data_point_at(i);
                }
                self.cursors[ai] = self.compute_slot_cursor_for(&self.datasets[ai]);
                return;
            }
            if has_error_slots(self.datasets[ai].get_slot_names()) {
                let u = uniq();
                let mut caps: Vec<i64> = u.iter().copied().filter(|&i| self.cap_role_in_tuples(&self.datasets[ai], i).is_some()).collect();
                let mut datum_tuples: Vec<i64> = Vec::new();
                for &i in &u {
                    if self.cap_role_in_tuples(&self.datasets[ai], i).is_some() {
                        continue;
                    }
                    let t = self.datasets[ai].tuple_holding(i).unwrap_or(-1);
                    if t > -1 && !datum_tuples.contains(&t) {
                        datum_tuples.push(t);
                    }
                }
                caps.sort_unstable_by(|a, b| b.cmp(a));
                for i in caps {
                    self.remove_data_point_at(i);
                }
                datum_tuples.sort_unstable_by(|a, b| b.cmp(a));
                for t in datum_tuples {
                    self.drop_tuple(t);
                }
                return;
            }
            let mut tuples: Vec<i64> = Vec::new();
            for &i in indices {
                let t = self.datasets[ai].tuple_holding(i).unwrap_or(-1);
                if t > -1 && !tuples.contains(&t) {
                    tuples.push(t);
                }
            }
            tuples.sort_unstable_by(|a, b| b.cmp(a));
            for t in tuples {
                self.drop_tuple(t);
            }
            return;
        }
        let mut desc: Vec<i64> = Vec::new();
        for &i in indices {
            if !desc.contains(&i) {
                desc.push(i);
            }
        }
        desc.sort_unstable_by(|a, b| b.cmp(a));
        for i in desc {
            self.remove_data_point_at(i);
        }
    }

    pub fn active_has_error_series(&self) -> bool {
        crate::error_relation::has_error_series(&self.datasets, &self.get_dataset().name)
    }

    fn remove_error_caps_for_datum(
        &mut self,
        parent_name: &str,
        parent_data: &[plottracer_core::algorithms::error_bar::ErrorBarCorner],
        datum: usize,
        only: Option<&[String; 2]>,
    ) {
        use plottracer_core::algorithms::error_bar::match_cap_to_datum;
        for (di, role) in crate::error_relation::error_series_for(&self.datasets, parent_name) {
            if only.is_some_and(|o| !o.iter().any(|n| n == js::trim(&self.datasets[di].name))) {
                continue;
            }
            let mut drop: Vec<i64> = Vec::new();
            for (ci, cap) in self.datasets[di].all_points().iter().enumerate() {
                if match_cap_to_datum(parent_data, &self.data_of(cap.x, cap.y), role) == Some(datum) {
                    drop.push(ci as i64);
                }
            }
            drop.sort_unstable_by(|a, b| b.cmp(a));
            for ci in drop {
                self.datasets[di].remove_point_at(ci);
            }
        }
    }

    /// Removes a whole tuple and its pixels.
    pub fn drop_tuple(&mut self, tuple_index: i64) {
        let ai = self.active_dataset_index;
        let d = &mut self.datasets[ai];
        if !d.has_slots() || tuple_index < 0 || tuple_index as usize >= d.tuple_count() {
            return;
        }
        let mut pixels: Vec<i64> = d.tuple_points(tuple_index).map(|t| t.iter().flatten().copied().collect()).unwrap_or_default();
        pixels.sort_unstable_by(|a, b| b.cmp(a));
        for i in pixels {
            d.remove_point_at(i);
            d.forget_point_in_tuples(i);
        }
        d.drop_tuple(tuple_index);
        self.cursors[ai] = self.compute_slot_cursor_for(&self.datasets[ai]);
        self.fix_pending_exploded_after_tuple_removal(tuple_index);
    }

    /// The first open slot of the type's own (error slots are filled by dragging, never by the click walk).
    pub(crate) fn compute_slot_cursor_for(&self, d: &Dataset) -> SlotCursor {
        if !d.has_slots() {
            return SlotCursor::FRESH;
        }
        let own = Self::own_slots(d).len();
        for (ti, t) in d.tuples_snapshot().iter().enumerate() {
            let Some(t) = t else { continue };
            if let Some(g) = t.iter().take(own).position(|v| v.is_none()) {
                return SlotCursor { tuple_index: Some(ti as i64), group_index: g as i64 };
            }
        }
        SlotCursor::FRESH
    }

    pub fn can_sort_by_nearest_neighbour(&self) -> bool {
        let d = self.get_dataset();
        if d.has_slots() || d.get_count() < 3 {
            return false;
        }
        !(0..d.get_count() as i64).any(|i| role_is(d, i, "anchor") || role_is(d, i, "interpolated"))
    }

    pub fn sort_by_nearest_neighbour(&mut self) {
        if !self.can_sort_by_nearest_neighbour() {
            return;
        }
        use plottracer_core::algorithms::segment_fill::{nearest_neighbour_order, Point2D};
        let d = self.get_dataset_mut();
        let pts: Vec<Point2D> = d.all_points().iter().map(|p| Point2D { x: p.x, y: p.y }).collect();
        let order: Vec<i64> = nearest_neighbour_order(&pts).into_iter().map(|i| i as i64).collect();
        d.reorder_pixels(&order);
    }

    /// The error carrier slots: which own slots a reading's error hangs off.
    fn error_carrier_slots(&self) -> Vec<usize> {
        self.config.error_value_slots.clone().unwrap_or_else(|| vec![0])
    }

    /// A cap among a series' own tuples.
    pub(crate) fn cap_role_in_tuples(&self, d: &Dataset, pixel_index: i64) -> Option<CapInTuple> {
        let slots = d.get_slot_names();
        if !has_error_slots(slots) {
            return None;
        }
        let carriers = self.error_carrier_slots();
        for t in d.tuples_snapshot().iter().flatten() {
            for (value_index, &carrier) in carriers.iter().enumerate() {
                let Some(datum) = slot_of(t, carrier as i64) else { continue };
                for role in ERROR_ROLES {
                    if slot_of(t, slot_for_role(role, slots, value_index) as i64) == Some(pixel_index) {
                        return Some(CapInTuple { role, datum_pixel_index: datum, tuple: t.clone() });
                    }
                }
            }
        }
        None
    }

    /// Where a whisker STARTS: a bar's centre across the categories at the end nearer the cap; anything else,
    /// the datum itself.
    fn error_anchor_for(&self, d: &Dataset, tuple: &[Option<i64>], cap: (f64, f64)) -> Option<(f64, f64)> {
        let a = slot_of(tuple, 0).and_then(|i| d.get_pixel(i))?;
        let b = slot_of(tuple, 1).and_then(|i| d.get_pixel(i));
        let rotated = self.is_rotated_bar();
        let Some(b) = b.filter(|_| self.captured_as_corners(d)) else { return Some((a.x, a.y)) };
        let mid = if rotated { (a.y + b.y) / 2.0 } else { (a.x + b.x) / 2.0 };
        let ends = if rotated { [a.x, b.x] } else { [a.y, b.y] };
        let along = if rotated { cap.0 } else { cap.1 };
        let near = if (ends[0] - along).abs() <= (ends[1] - along).abs() { ends[0] } else { ends[1] };
        Some(if rotated { (near, mid) } else { (mid, near) })
    }

    /// The line a cap's drag is confined to (its own tuple's datum, or its error series' datum), or None.
    pub fn error_cap_drag_line(&self, dataset_index: usize, point_index: i64) -> Option<DragLine> {
        use plottracer_core::algorithms::error_capture::{cap_free_direction, Point2D};
        let d = self.datasets.get(dataset_index)?;
        let axes = self.axes_any()?;
        let line = |origin: (f64, f64), role| {
            cap_free_direction(&Mapping(axes), Point2D { x: origin.0, y: origin.1 }, role)
                .map(|dir| DragLine { origin: P2 { x: origin.0, y: origin.1 }, direction: P2 { x: dir.x, y: dir.y } })
        };
        if let Some(own) = self.cap_role_in_tuples(d, point_index) {
            let datum = d.get_pixel(own.datum_pixel_index)?;
            let origin = d
                .get_pixel(point_index)
                .and_then(|cap| self.error_anchor_for(d, &own.tuple, (cap.x, cap.y)))
                .unwrap_or((datum.x, datum.y));
            return line(origin, own.role);
        }
        let rel = crate::error_relation::get_error_relation(d)?;
        let cap = d.get_pixel(point_index)?;
        let target = self.datasets.iter().find(|e| e.name == rel.of)?;
        let target_data = self.data_values_of(target);
        let di = plottracer_core::algorithms::error_bar::match_cap_to_datum(&target_data, &self.data_of(cap.x, cap.y), rel.role)?;
        let datum = target.get_pixel(di as i64)?;
        line((datum.x, datum.y), rel.role)
    }

    // ------------------------------------------------------------------ editing points

    /// Repositions a point (drag, nudge, value edit): an interpolated sample is not editable; a cap stays on its
    /// line; a spider point stays on its spoke; a stacked segment's far corner carries the segments above it; a
    /// typed value's provenance is cleared; an anchor rebuilds its curve.
    pub fn update_data_point_pixel(&mut self, index: i64, px: f64, py: f64) {
        let ai = self.active_dataset_index;
        let role = meta_of(&self.datasets[ai], index, "role").and_then(Value::as_str).map(str::to_string);
        if role.as_deref() == Some("interpolated") {
            return;
        }
        let on_bar = match self.error_cap_drag_line(ai, index) {
            Some(l) => {
                use plottracer_core::algorithms::error_capture::{constrain_cap, Point2D};
                let p = constrain_cap(Point2D { x: l.origin.x, y: l.origin.y }, Point2D { x: px, y: py }, Some(Point2D { x: l.direction.x, y: l.direction.y }));
                (p.x, p.y)
            }
            None => (px, py),
        };
        self.drop_printed_value(ai, index);
        let snapped = self.snap_to_spoke(on_bar.0, on_bar.1, self.spoke_index_of_point(index));
        let ride = self.stacked_ride_context(index);
        self.datasets[ai].move_point_to(index, snapped.0, snapped.1);
        if let Some((tuple_index, was_top)) = ride {
            if let Some(now) = self.stacked_top_of(tuple_index, ai) {
                if let Some(b) = self.bar_axes() {
                    let from = b.data_to_pixel(was_top);
                    let to = b.data_to_pixel(now);
                    self.ride_stack_above(tuple_index, ai, was_top, to.0 - from.0, to.1 - from.1);
                }
            }
        }
        self.set_supplied_dims(ai, index, &[]);
        if role.as_deref() == Some("anchor") {
            self.rebuild_interpolation();
        }
    }

    /// Moves every point of a selection that spans several series, as Delete takes them all. The active series stays.
    pub fn nudge_selection(&mut self, selection: &[(usize, i64)], dx: f64, dy: f64) {
        let active = self.active_dataset_index;
        for &(index, point) in selection {
            let Some((x, y)) = self.datasets.get(index).and_then(|d| d.get_pixel(point)).map(|p| (p.x, p.y)) else { continue };
            self.active_dataset_index = index;
            self.update_data_point_pixel(point, x + dx, y + dy);
        }
        self.active_dataset_index = active;
    }

    /// Edits one coordinate of a point by moving it THROUGH THE MODEL (the datum moves; the number is not
    /// overwritten), and records that the coordinate was supplied.
    pub fn set_data_point_value(&mut self, index: i64, dim: i64, value: f64) -> bool {
        let ai = self.active_dataset_index;
        let Some(point) = self.datasets[ai].get_pixel(index).cloned() else { return false };
        let Some(axes) = self.axes_any() else { return false };
        if !value.is_finite() || role_is(&self.datasets[ai], index, "interpolated") {
            return false;
        }
        let pixel = match (self.config.axes_kind.as_str(), axes) {
            ("spider", AnyAxes::Spider(sp)) => {
                let spoke = self.spoke_index_of_point(index);
                if spoke < 0 || dim != 0 {
                    return false;
                }
                sp.data_to_pixel(spoke as usize, value)
            }
            ("xy", _) => {
                use plottracer_core::model::export_precision::DataMappableAxes;
                let data = axes.pixel_to_data(point.x, point.y);
                if dim < 0 || dim as usize >= data.len() {
                    return false;
                }
                let mut next = data.clone();
                next[dim as usize] = value;
                axes.data_to_pixel(next[0], next.get(1).copied().unwrap_or(f64::NAN))
            }
            ("bar", AnyAxes::Bar(b)) => {
                let current = axes.pixel_to_data(point.x, point.y).first().copied();
                let Some(current) = current.filter(|c| c.is_finite()) else { return false };
                if dim != 0 {
                    return false;
                }
                let from = b.data_to_pixel(current);
                let to = b.data_to_pixel(value);
                if !from.0.is_finite() || !from.1.is_finite() {
                    return false;
                }
                (point.x + (to.0 - from.0), point.y + (to.1 - from.1))
            }
            _ => return false,
        };
        if !pixel.0.is_finite() || !pixel.1.is_finite() {
            return false;
        }
        let mut dims = self.supplied_dims_at(ai, index);
        self.update_data_point_pixel(index, pixel.0, pixel.1);
        if !dims.contains(&dim) {
            dims.push(dim);
        }
        dims.sort_unstable();
        self.set_supplied_dims(ai, index, &dims);
        true
    }

    /// Per point, the coordinates a person typed rather than placed.
    pub fn get_supplied_dims_for(&self, dataset_index: i64) -> Vec<Vec<i64>> {
        let Some(i) = usize::try_from(dataset_index).ok().filter(|i| *i < self.datasets.len()) else { return Vec::new() };
        (0..self.datasets[i].get_count() as i64).map(|p| self.supplied_dims_at(i, p)).collect()
    }

    fn supplied_dims_at(&self, di: usize, index: i64) -> Vec<i64> {
        let Some(Value::Array(raw)) = meta_of(&self.datasets[di], index, "supplied") else { return Vec::new() };
        raw.iter()
            .filter_map(|v| v.as_f64())
            .filter(|d| d.is_finite() && d.trunc() == *d && *d >= 0.0 && *d < self.config.data_dim as f64)
            .map(|d| d as i64)
            .collect()
    }

    fn set_supplied_dims(&mut self, di: usize, index: i64, dims: &[i64]) {
        use plottracer_core::model::dataset::PixelMetadata;
        let d = &mut self.datasets[di];
        let Some(p) = d.get_pixel(index) else { return };
        let existing = p.metadata.clone();
        if dims.is_empty() {
            let PixelMetadata::Map(mut m) = existing else { return };
            if !m.contains_key("supplied") {
                return;
            }
            m.shift_remove("supplied");
            d.set_point_metadata(index, if m.is_empty() { PixelMetadata::Null } else { PixelMetadata::Map(m) });
            return;
        }
        let mut m = match existing {
            PixelMetadata::Map(m) => m,
            _ => Map::new(),
        };
        m.insert("supplied".into(), json!(dims));
        d.set_point_metadata(index, PixelMetadata::Map(m));
    }

    // ------------------------------------------------------------------ stacked bars

    fn stacked_reads(&self, tuple_index: i64, di: usize) -> Option<Vec<(i64, f64)>> {
        let d = self.datasets.get(di)?;
        self.axes.as_ref()?;
        let t = tuple_at(d, tuple_index)?;
        Some(
            t.iter()
                .flatten()
                .filter_map(|&pi| {
                    let p = d.get_pixel(pi)?;
                    let r = self.read0(p.x, p.y)?;
                    r.is_finite().then_some((pi, r))
                })
                .collect(),
        )
    }

    /// The segment's reading farthest from the baseline.
    fn stacked_top_of(&self, tuple_index: i64, di: usize) -> Option<f64> {
        let base = self.baseline();
        let mut top: Option<f64> = None;
        for (_, r) in self.stacked_reads(tuple_index, di)? {
            if top.is_none_or(|t| (r - base).abs() > (t - base).abs()) {
                top = Some(r);
            }
        }
        top
    }

    fn stacked_near_of(&self, tuple_index: i64, di: usize) -> Option<f64> {
        let base = self.baseline();
        let mut near: Option<f64> = None;
        for (_, r) in self.stacked_reads(tuple_index, di)? {
            if near.is_none_or(|n| (r - base).abs() < (n - base).abs()) {
                near = Some(r);
            }
        }
        near
    }

    fn stacked_far_corner_of(&self, tuple_index: i64, di: usize) -> Option<i64> {
        let base = self.baseline();
        let mut far: Option<i64> = None;
        let mut far_dist = f64::NEG_INFINITY;
        for (pi, r) in self.stacked_reads(tuple_index, di)? {
            let dd = (r - base).abs();
            if dd > far_dist {
                far_dist = dd;
                far = Some(pi);
            }
        }
        far
    }

    /// The segment's base: the top of the nearest segment below it on the same side, else its own near end.
    fn stack_base_for(&self, tuple_index: i64, di: usize) -> f64 {
        let baseline = if self.axes.is_some() { self.baseline() } else { 0.0 };
        let Some(mine) = self.stacked_top_of(tuple_index, di) else { return baseline };
        let own_near = self.stacked_near_of(tuple_index, di);
        let side = js::sign(mine - baseline);
        let mut base = baseline;
        let mut found = false;
        for i in 0..self.datasets.len() {
            if i == di {
                continue;
            }
            let Some(other) = self.stack_mate_of(tuple_index, di, i).and_then(|t| self.stacked_top_of(t, i)) else { continue };
            if js::sign(other - baseline) != side || (other - baseline).abs() >= (mine - baseline).abs() {
                continue;
            }
            if (other - baseline).abs() > (base - baseline).abs() {
                base = other;
            }
            found = true;
        }
        if found { base } else { own_near.unwrap_or(baseline) }
    }

    /// The tuple of series `other` that stands in the same CATEGORY as this one, or None where that series drew nothing
    /// there. Never the same row number: a series missing a segment, or captured in another order, is one row off from
    /// there on, and took its base from the category next door.
    fn stack_mate_of(&self, tuple_index: i64, di: usize, other: usize) -> Option<i64> {
        let theirs = self.datasets.get(other)?;
        let category = self.category_index_of_tuple(self.datasets.get(di)?, tuple_index)?;
        (0..theirs.tuples_snapshot().len() as i64).find(|&t| self.category_index_of_tuple(theirs, t) == Some(category))
    }

    /// Sets a stacked segment's HEIGHT by moving its far corner; the segments above it ride along.
    pub fn set_stacked_height(&mut self, dataset_index: usize, tuple_index: i64, height: f64) -> bool {
        if self.config.id != "stacked" || self.axes.is_none() || !height.is_finite() {
            return false;
        }
        let Some(d) = self.datasets.get(dataset_index) else { return false };
        if tuple_at(d, tuple_index).is_none() {
            return false;
        }
        let base = self.stack_base_for(tuple_index, dataset_index);
        let Some(top) = self.stacked_top_of(tuple_index, dataset_index) else { return false };
        let Some(far) = self.stacked_far_corner_of(tuple_index, dataset_index) else { return false };
        let point = self.datasets[dataset_index].get_pixel(far).expect("a pixel").clone();
        let Some(b) = self.bar_axes() else { return false };
        let from = b.data_to_pixel(top);
        let to = b.data_to_pixel(base + height);
        if !from.0.is_finite() || !from.1.is_finite() {
            return false;
        }
        let moved = (point.x + (to.0 - from.0), point.y + (to.1 - from.1));
        if !moved.0.is_finite() || !moved.1.is_finite() {
            return false;
        }
        self.drop_printed_value(dataset_index, far);
        self.datasets[dataset_index].move_point_to(far, moved.0, moved.1);
        let mut dims = self.supplied_dims_at(dataset_index, far);
        if !dims.contains(&0) {
            dims.push(0);
        }
        dims.sort_unstable();
        self.set_supplied_dims(dataset_index, far, &dims);
        self.ride_stack_above(tuple_index, dataset_index, top, moved.0 - point.x, moved.1 - point.y);
        true
    }

    /// A drag of a stacked segment's far corner: its tuple and its top before the move.
    fn stacked_ride_context(&self, index: i64) -> Option<(i64, f64)> {
        if self.config.id != "stacked" || self.axes.is_none() {
            return None;
        }
        let ai = self.active_dataset_index;
        let t = self.datasets[ai].tuples_snapshot().iter().position(|t| t.as_ref().is_some_and(|t| t.contains(&Some(index))))? as i64;
        if self.stacked_far_corner_of(t, ai) != Some(index) {
            return None;
        }
        Some((t, self.stacked_top_of(t, ai)?))
    }

    fn ride_stack_above(&mut self, tuple_index: i64, di: usize, was_top: f64, dx: f64, dy: f64) {
        if self.axes.is_none() || !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
            return;
        }
        let baseline = self.baseline();
        let side = |v: f64| js::sign(v - baseline);
        let my_side = side(was_top);
        let my_dist = (was_top - baseline).abs();
        for i in 0..self.datasets.len() {
            if i == di {
                continue;
            }
            let Some(mate) = self.stack_mate_of(tuple_index, di, i) else { continue };
            let Some(t) = tuple_at(&self.datasets[i], mate).cloned() else { continue };
            let Some(other_top) = self.stacked_top_of(mate, i) else { continue };
            if side(other_top) != my_side || (other_top - baseline).abs() <= my_dist {
                continue;
            }
            let o = &mut self.datasets[i];
            for pi in t.iter().flatten() {
                let p = o.get_pixel(*pi).expect("a pixel").clone();
                o.move_point_to(*pi, p.x + dx, p.y + dy);
            }
        }
    }

    /// Empties the active series, keeping its name and color, and its type's capture shape (default slots, or
    /// the slots derived from the axes).
    pub fn clear_points(&mut self) {
        let ai = self.active_dataset_index;
        let mut fresh = Dataset::new(Some(self.config.data_dim));
        fresh.name = self.datasets[ai].name.clone();
        fresh.color_rgb = self.datasets[ai].color_rgb.clone();
        if let Some(slots) = &self.config.default_slots {
            fresh.set_slot_names(slots.iter().map(|s| s.to_string()).collect());
        }
        if let Some(derived) = self.derived_slots() {
            if !derived.is_empty() {
                fresh.set_slot_names(derived);
            }
        }
        if self.holds_outliers(ai) {
            fresh.set_slot_names(self.datasets[ai].get_slot_names().to_vec());
        }
        self.datasets[ai] = fresh;
        self.cursors[ai] = SlotCursor::FRESH;
        self.clear_exploded();
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Loading a calibrated project, image edits
// ---------------------------------------------------------------------------------------------------------------

/// `String(v)` of a calibration value as the TypeScript's `getPoint` hands it over: absent is `null`.
fn cal_value_string(v: &Option<CalValue>) -> String {
    match v {
        None => "null".into(),
        Some(CalValue::Str(s)) => s.clone(),
        Some(CalValue::Num(n)) => js::number_to_string(*n),
    }
}

impl CalibrationSession {
    /// Enters an already-calibrated state from a built axes and its datasets (the load half of the project file),
    /// bypassing the walk. `placed` is rebuilt from the axes' own calibration points in step order, so handles
    /// render and drag; options and global fields come back from the axes. Falls back to one fresh dataset when
    /// given none (a session always has one).
    ///
    /// Rules kept from the TypeScript, each a past defect:
    /// - A load is explicit: a layer, region list or data area the caller did not supply means the file had none.
    /// - The SHAPE comes from the file: a 9-spoke spider's repeat count is read off its calibration before the
    ///   step list is read, or reopening would walk the default 3 and re-save with six axes deleted.
    /// - Options before the `placed` rebuild (the step list depends on them), with the defaults underneath what the
    ///   axes reports, so an option the axes has no home for keeps its default rather than going blank.
    /// - The guards run here too (the model has more than one entrance), and so does the axes' own verdict; both
    ///   are SURFACED, not refused: the points still render, the reason is on screen, and a drag re-guards.
    /// - Clashing series names are de-duplicated (the first keeps its name, so error relations still resolve to
    ///   the series the file meant), and relations are deliberately not retargeted.
    /// - A point outside every tuple on a type whose tuples are the axes is not a datum and is dropped, AFTER the
    ///   slots are named from the axes.
    pub fn load_calibrated(
        &mut self,
        axes: PlotAxes,
        datasets: Vec<Dataset>,
        category_axis: Option<CategoryAxis>,
        heatmap_layer: Option<HeatmapLayer>,
        not_data_regions: &[NotDataRegion],
        data_area: Option<DataArea>,
    ) {
        self.category_axis = category_axis.unwrap_or_default();
        self.not_data_regions = not_data_regions.to_vec();
        self.data_area = data_area.filter(|a| {
            [a.x, a.y, a.width, a.height].iter().all(|n| n.is_finite()) && a.width > 0.0 && a.height > 0.0
        });
        self.heatmap_layer = heatmap_layer;
        self.placed = Placed::default();
        self.reused_step_keys.clear();
        self.global_values = self.config.extract_global_values(&axes.axes).unwrap_or_default();
        let mut options = default_option_values(&self.config);
        if let Some(extracted) = self.config.extract_options(&axes.axes) {
            for (k, v) in extracted {
                options.insert(k, v);
            }
        }
        self.option_values = options;
        let cal = axes.axes.as_axes().calibration().cloned();
        if let (Some(cal), Some(r)) = (&cal, &self.config.repeating_step) {
            let fixed = self.config.fixed_steps.len();
            self.repeat_count = r.min.max(cal.get_count().saturating_sub(fixed));
        }
        if let Some(cal) = &cal {
            for (i, step) in self.get_steps().iter().enumerate() {
                let Some(cp) = cal.get_point(i as i64) else { continue };
                let values = step
                    .value_fields
                    .iter()
                    .map(|vf| match vf.field {
                        ValueSlot::Dx => cal_value_string(&cp.dx),
                        ValueSlot::Dy => cal_value_string(&cp.dy),
                        ValueSlot::Dz => cp.dz.as_ref().map_or(String::new(), |v| cal_value_string(&Some(v.clone()))),
                    })
                    .collect();
                self.placed.set(&step.key, PlacedCalibPoint { px: cp.px, py: cp.py, values });
            }
        }
        // A file with no data area opens with the box round its calibration points (what the searches used before
        // the data area existed), only on XY and bar axes, whose points span the data.
        if self.data_area.is_none() && matches!(self.config.axes_kind.as_str(), "xy" | "bar") {
            let bubbles = self.records_bubbles();
            let on_axes = |k: &str| !bubbles || !matches!(k, "k1" | "k2" | "kv1" | "kv2");
            let pts: Vec<(f64, f64)> = self.placed.0.iter().filter(|(k, _)| on_axes(k)).map(|(_, p)| (p.px, p.py)).collect();
            self.data_area = crate::data_area::box_round_points(&pts);
        }
        self.step_index = self.get_steps().len();
        self.pending_pixel = None;
        // A file has no notion of an exploded slice mid-capture: a plain reset, or a stale tuple index would point
        // into a dataset that has nothing to do with it.
        self.clear_exploded();
        self.calibration_error = match &cal {
            Some(cal) => check_guards(&self.config, cal, &self.option_values, &self.global_values, &self.get_steps(), &self.clock()),
            None => None,
        };
        if self.calibration_error.is_none() && !axes.axes.as_axes().is_calibrated() {
            self.calibration_error = Some(
                "This project\u{2019}s calibration could not be read - check the calibration values, then press Calibrate to redo it.".into(),
            );
        }
        self.axes = Some(axes);
        self.last_axes = None;
        let mut datasets = datasets;
        if datasets.is_empty() {
            datasets.push(Dataset::new(Some(self.config.data_dim)));
        }
        let names: Vec<String> = datasets.iter().map(|d| d.name.clone()).collect();
        let settled = crate::series_names::dedupe_dataset_names(&names);
        for (d, n) in datasets.iter_mut().zip(settled) {
            d.name = n;
        }
        self.cursors = datasets.iter().map(|d| self.compute_slot_cursor_for(d)).collect();
        self.datasets = datasets;
        self.active_dataset_index = 0;
        self.apply_axes_derived_slots();
        self.drop_axisless_points();
    }

    /// Drops the points that belong to no tuple on a type whose tuples ARE the axes (`tupleMembers: independent`),
    /// returning how many went. No `has_slots` guard: a series with no slots has no tuples, so every one of its
    /// points is axis-less, which is exactly the case this is for.
    fn drop_axisless_points(&mut self) -> usize {
        if self.config.tuple_members != Some(crate::axes_type_configs::TupleMembers::Independent) {
            return 0;
        }
        let mut dropped = 0;
        for di in 0..self.datasets.len() {
            let d = &mut self.datasets[di];
            let owned: std::collections::HashSet<i64> = d.tuples_snapshot().iter().flatten().flat_map(|t| t.iter().flatten().copied()).collect();
            // highest first, so the earlier indices stay valid
            for i in (0..d.get_count() as i64).rev() {
                if owned.contains(&i) {
                    continue;
                }
                d.remove_point_at(i);
                d.forget_point_in_tuples(i);
                dropped += 1;
            }
            let c = self.compute_slot_cursor_for(&self.datasets[di]);
            self.cursors[di] = c;
        }
        dropped
    }

    /// Carries every stored pixel (calibration handles, the pending pixel, the category axis's two edges, the masked
    /// regions, the data area, every series' points) through a map of the picture (a rotate or flip), then
    /// re-calibrates, so the readings stay. The category ticks are parameters along the axis, so moving the edges
    /// carries them; the ticks the user dragged are kept rather than regenerated.
    pub fn transform_all_pixels(&mut self, map: impl Fn(f64, f64) -> (f64, f64)) {
        self.turn_places_on_the_key(&map);
        for (_, p) in self.placed.0.iter_mut() {
            let (x, y) = map(p.px, p.py);
            p.px = x;
            p.py = y;
        }
        if let Some((x, y)) = self.pending_pixel {
            self.pending_pixel = Some(map(x, y));
        }
        if let Some(edges) = self.category_axis.get_axis_edges().cloned() {
            let a = map(edges[0].x, edges[0].y);
            let b = map(edges[1].x, edges[1].y);
            let ticks = self.category_axis.get_tick_params().to_vec();
            let adjusted = self.category_axis.has_adjustments();
            if self.category_axis.set_axis_edges(CategoryAxisPoint { x: a.0, y: a.1 }, CategoryAxisPoint { x: b.0, y: b.1 }) {
                self.category_axis.restore_tick_params(&ticks, adjusted);
            }
        }
        self.not_data_regions = self
            .not_data_regions
            .iter()
            .map(|r| {
                let m = crate::data_area::mapped_rect(&DataArea { x: r.x, y: r.y, width: r.width, height: r.height }, &map);
                NotDataRegion { x: m.x, y: m.y, width: m.width, height: m.height, legend: r.legend }
            })
            .collect();
        if let Some(a) = self.data_area {
            self.data_area = Some(crate::data_area::mapped_rect(&a, &map));
        }
        // how wide a circle at this place becomes
        let across = |x: f64, y: f64, d: f64| {
            let ((ax, ay), (bx, by)) = (map(x - d / 2.0, y), map(x + d / 2.0, y));
            (bx - ax).hypot(by - ay)
        };
        for k in &mut self.size_key {
            let (x, y) = map(k.x, k.y);
            *k = KeyBubble { x, y, diameter: across(k.x, k.y, k.diameter), value: k.value };
        }
        self.pending_apex = self.pending_apex.map(|(x, y)| map(x, y));
        // where the slices of a tilted pie meet turns with the picture
        if let Some((right, down)) = self.global_values.get("meets").and_then(|t| plottracer_core::model::axes::pie::meeting_from_text(t.as_str())).filter(|t| *t != (0.0, 0.0)) {
            let ((x0, y0), (x1, y1)) = (map(0.0, 0.0), map(right * 100.0, down * 100.0));
            let (x, y) = (x1 - x0, y1 - y0);
            let share = right.abs().max(down.abs());
            let turned = if x.abs() > y.abs() { (share * x.signum(), 0.0) } else { (0.0, share * y.signum()) };
            self.global_values.insert("meets".into(), plottracer_core::model::axes::pie::meeting_text(turned));
        }
        for d in self.datasets.iter_mut() {
            let pts: Vec<(f64, f64)> = d.all_points().iter().map(|p| (p.x, p.y)).collect();
            for (i, (x, y)) in pts.into_iter().enumerate() {
                let (mx, my) = map(x, y);
                d.move_point_to(i as i64, mx, my);
                if let Some(m) = d.get_pixel(i as i64).map(|p| p.metadata.clone()) {
                    if let Some(w) = crate::bubbles::diameter_of(&m) {
                        d.set_point_metadata(i as i64, crate::bubbles::with_diameter(&m, Some(across(x, y, w))));
                    }
                }
                // the tip an exploded slice is measured about is a place on the figure too
                let at = |k: &str| meta_of(d, i as i64, k).map_or(f64::NAN, js_number_of);
                let (ax, ay) = (at("apexX"), at("apexY"));
                if ax.is_finite() && ay.is_finite() {
                    let tip = map(ax, ay);
                    let mut m = meta_map(d, i as i64);
                    m.insert("apexX".into(), json!(tip.0));
                    m.insert("apexY".into(), json!(tip.1));
                    d.set_point_metadata(i as i64, plottracer_core::model::dataset::PixelMetadata::Map(m));
                }
            }
        }
        if crate::image_edit::is_mirrored(&map) {
            self.turn_the_other_way();
        }
        if self.axes.is_some() {
            self.run_calibration();
        }
    }

    /// A place on a color key is counted from its left or its top. Where that is the other end after the picture was
    /// turned, what was typed for the key's bands and its cells is counted from there.
    fn turn_places_on_the_key(&mut self, map: impl Fn(f64, f64) -> (f64, f64)) {
        let (Some(layer), Some(a), Some(b)) = (&mut self.heatmap_layer, self.placed.get("k1"), self.placed.get("k2")) else { return };
        let strip = |a: (f64, f64), b: (f64, f64)| strip_from_corners(Point2D { x: a.0, y: a.1 }, Point2D { x: b.0, y: b.1 });
        let (a, b) = ((a.px, a.py), (b.px, b.py));
        let (Some(was), Some(now)) = (strip(a, b), strip(map(a.0, a.1), map(b.0, b.1))) else { return };
        let first = map(was.0.x, was.0.y);
        let away = |p: Point2D| (p.x - first.0).hypot(p.y - first.1);
        if away(now.0) <= away(now.1) {
            return;
        }
        for (t, _) in layer.key_edges.iter_mut().flatten() {
            *t = 1.0 - *t;
        }
        if let Some(e) = &mut layer.key_edges {
            e.reverse();
        }
        for (_, t) in layer.readings.iter_mut().flatten() {
            *t = 1.0 - *t;
        }
    }

    /// The picture was mirrored, so what ran clockwise runs anticlockwise. A slice runs from its start to its end, so its
    /// two edges change places (the POSITIONS do: the name and the tip stay on the first slot's pixel); a chart whose
    /// direction was chosen gets the other one.
    fn turn_the_other_way(&mut self) {
        let kind = self.config.axes_kind.as_str();
        if kind == "pie" {
            for d in self.datasets.iter_mut() {
                let mut whole: Vec<(i64, i64)> = Vec::new();
                let mut open: Option<i64> = None;
                for t in d.tuples_snapshot().iter().flatten() {
                    let Some(start) = slot_of(t, 0) else { continue };
                    match slot_of(t, 1) {
                        None => open = Some(start),
                        Some(end) => whole.push((start, end)),
                    }
                }
                let at = |d: &Dataset, i: i64| d.get_pixel(i).map(|p| (p.x, p.y));
                // the slice in hand began where the last one ended; the ring is now open at the chain's other end
                if let Some(open) = open {
                    let mut from = open;
                    for _ in 0..whole.len() {
                        let here = at(d, from);
                        let Some(&(start, _)) = whole.iter().find(|&&(_, end)| at(d, end) == here) else { break };
                        from = start;
                    }
                    if let Some((x, y)) = at(d, from) {
                        d.move_point_to(open, x, y);
                    }
                }
                for (start, end) in whole {
                    if let (Some(s), Some(e)) = (at(d, start), at(d, end)) {
                        d.move_point_to(start, e.0, e.1);
                        d.move_point_to(end, s.0, s.1);
                    }
                }
            }
        }
        if self.placed.0.is_empty() {
            return;
        }
        let is = |k: &str, v: &str| self.option_values.get(k).map(String::as_str) == Some(v);
        let (key, value) = match kind {
            "polar" => ("isClockwise", if is("isClockwise", "true") { "false" } else { "true" }),
            "ccr" => ("rotationDirection", if is("rotationDirection", "clockwise") { "anticlockwise" } else { "clockwise" }),
            _ => return,
        };
        self.option_values.insert(key.into(), value.into());
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Error capture and the error record's reads
// ---------------------------------------------------------------------------------------------------------------

use plottracer_core::algorithms::error_bar::{role_field, ErrorBarCorner, ErrorBarPoint, ErrorRole};
use plottracer_core::model::export_precision::PrecisionMode;

/// One reported error column: the role, which captured end it belongs to, and its heading ("SD upper").
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorColumn {
    pub role: ErrorRole,
    pub value_index: usize,
    pub label: String,
}

/// A side Find error bars looked for and did not find.
#[derive(Debug, Clone, PartialEq)]
pub struct AbsentEnd {
    pub at: (f64, f64),
    /// "upper" or "lower".
    pub side: &'static str,
    pub why: plottracer_core::algorithms::error_bar_find::AbsentWhy,
}

/// What Find error bars did on one series.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FindErrorBarsResult {
    pub refusal: Option<String>,
    pub found: usize,
    pub kept: usize,
    pub absent: Vec<AbsentEnd>,
    /// Whether the figure is one that carries error bars at all (some were found, kept, or already recorded).
    pub expected: bool,
    /// The series is a curve read point by point. Where it has no error bar is then no news, and is not told.
    pub curve: bool,
    /// The series has a shaded band around it, and it is the band's edges that were recorded.
    pub band: Option<BandFound>,
}

/// A band around a series: at how many of its points both edges were recorded, and the name of the series that hold a
/// wider band's, where there is one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BandFound {
    pub whole: usize,
    pub points: usize,
    pub outer: Option<String>,
}

/// One series' share of Find error bars on every series.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesErrorFind {
    pub index: usize,
    pub name: String,
    pub found: usize,
    pub kept: usize,
    pub absent: Vec<AbsentEnd>,
    pub refusal: Option<String>,
    pub band: Option<BandFound>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FindErrorBarsEveryResult {
    pub refusal: Option<String>,
    pub series: Vec<SeriesErrorFind>,
    pub expected: bool,
}

/// A whisker as drawn: its shape, its series' color and, on the active series, the cap's marker id.
#[derive(Debug, Clone, PartialEq)]
pub struct WhiskerGlyph {
    pub shape: crate::error_bar_glyph::WhiskerShape,
    pub color: [f64; 3],
    pub cap_marker_id: Option<String>,
    /// The end lies on the edge of a band: `get_band_edges` draws that edge.
    pub on_band: bool,
}

/// One edge of a band, or a stretch of it: the ends recorded along it, in the line's order.
#[derive(Debug, Clone, PartialEq)]
pub struct BandEdge {
    pub color: [f64; 3],
    pub through: Vec<(f64, f64)>,
}

/// An end this near the curve it was walked from, px, is on it: half a thick line.
const ON_CURVE: f64 = 6.0;

const PAST_THE_END: f64 = 15.0;
/// A line with a band around it is at least this long, px.
const SHORTEST_BAND: f64 = 40.0;

/// The pairs of neighboring points, and how much of the way from one to the other the figure has the series' own color.
fn ink_between(on: &[(f64, f64)], image: &plottracer_core::algorithms::error_bar_find::RasterImage, ink: [f64; 3]) -> Vec<((f64, f64), (f64, f64), f64)> {
    let mut at = on.to_vec();
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    let inked = |x: f64, y: f64| {
        (-3..=3).any(|o| {
            let (x, y) = (x.floor() as i64, (y + o as f64).floor() as i64);
            if x < 0 || y < 0 || x >= image.width as i64 || y >= image.height as i64 {
                return false;
            }
            let i = (y as usize * image.width + x as usize) * 4;
            (0..3).map(|c| (image.data[i + c] as f64 - ink[c]).powi(2)).sum::<f64>().sqrt() < 90.0
        })
    };
    at.windows(2).map(|p| {
        let n = (1..6).filter(|&k| {
            let f = k as f64 / 6.0;
            inked(p[0].0 + (p[1].0 - p[0].0) * f, p[0].1 + (p[1].1 - p[0].1) * f)
        }).count();
        (p[0], p[1], n as f64 / 5.0)
    }).collect()
}

fn from_segment(q: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((q.0 - a.0) * dx + (q.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
    (q.0 - a.0 - t * dx).hypot(q.1 - a.1 - t * dy)
}

fn p2(p: (f64, f64)) -> plottracer_core::algorithms::error_capture::Point2D {
    plottracer_core::algorithms::error_capture::Point2D { x: p.0, y: p.1 }
}

/// The tuples with holes made explicit, for the core's tuple readers.
fn dense_tuples(d: &Dataset) -> Vec<Vec<Option<usize>>> {
    d.tuples_snapshot().iter().map(|t| t.as_ref().map_or_else(Vec::new, |t| t.iter().map(|x| x.and_then(|v| usize::try_from(v).ok())).collect())).collect()
}

fn carries_error(b: &ErrorBarPoint) -> bool {
    b.y_upper.is_some() || b.y_lower.is_some() || b.x_left.is_some() || b.x_right.is_some()
}

impl CalibrationSession {
    fn entry_at(&self, index: i64) -> Option<&Dataset> {
        usize::try_from(index).ok().and_then(|i| self.datasets.get(i))
    }

    /// The pixel indices that are DATA POINTS, in the order the record pairs them with their extents (one table row
    /// each). Row index stopped being pixel index when caps became pixels of their series, and everything the table
    /// hands back is a pixel index. Tuple order, with the same skip as the error record, so this and
    /// `get_resolved_error_bars` are row-aligned by construction.
    pub fn get_datum_pixel_indices(&self, index: i64) -> Vec<i64> {
        let Some(d) = self.entry_at(index) else { return Vec::new() };
        let slots = d.get_slot_names();
        if !has_error_slots(slots) {
            return (0..d.get_count() as i64).collect();
        }
        let own = plottracer_core::algorithms::error_extent::own_slot_count(slots);
        let mut rows = Vec::new();
        for t in d.tuples_snapshot().iter().flatten() {
            for slot in 0..own {
                if let Some(p) = slot_of(t, slot as i64) {
                    rows.push(p);
                }
            }
        }
        rows
    }

    /// Which reported column each captured end fills, per tuple: a span's ends are reported SORTED (Min then Max),
    /// and sorting is per tuple, so corner 0 can be one span's Min and the next one's Max. Without this a Min column
    /// would carry one corner's value beside the other's uncertainty. Keyed (tuple, value index).
    fn end_column_order(&self, index: i64) -> HashMap<(usize, usize), usize> {
        let mut out = HashMap::new();
        if self.error_carrier_slots().len() < 2 || self.config.interval_slots.is_none() {
            return out;
        }
        let mut by_tuple: Vec<(usize, Vec<(usize, f64)>)> = Vec::new();
        for bar in self.get_resolved_error_bars(index) {
            let Some(t) = bar.tuple_index else { continue };
            let e = (bar.value_index.unwrap_or(0), bar.y.unwrap_or(0.0));
            match by_tuple.iter_mut().find(|(k, _)| *k == t) {
                Some((_, l)) => l.push(e),
                None => by_tuple.push((t, vec![e])),
            }
        }
        for (t, mut ends) in by_tuple {
            plottracer_core::algorithms::find_lines::geom::js::sort_by(&mut ends, |a, b| a.1 - b.1);
            for (position, end) in ends.iter().enumerate() {
                out.insert((t, end.0), position);
            }
        }
        out
    }

    fn reported_end(order: &HashMap<(usize, usize), usize>, bar: &ErrorBarPoint) -> usize {
        let vi = bar.value_index.unwrap_or(0);
        bar.tuple_index.and_then(|t| order.get(&(t, vi)).copied()).unwrap_or(vi)
    }

    /// The error columns a series actually records: one per role that was MEASURED (a vertical-error figure has
    /// nothing to say about left and right), under the user's own word for the error. One place, read by the panel
    /// and the exports alike, so a column cannot exist on screen and be missing from the file.
    pub fn get_error_columns(&self, index: i64) -> Vec<ErrorColumn> {
        let Some(d) = self.entry_at(index) else { return Vec::new() };
        let tail = self.get_error_slot_names(Some(index as usize));
        if tail.is_empty() {
            return Vec::new();
        }
        let bars = self.get_resolved_error_bars(index);
        let groups = tail.len() / ERROR_ROLES.len();
        let order = self.end_column_order(index);
        let reported = self.config.interval_slots.clone();
        let own = Self::own_slots(d);
        let carriers = self.error_carrier_slots();
        let mut columns = Vec::new();
        for value_index in 0..groups {
            for (i, role) in ERROR_ROLES.iter().enumerate() {
                let slot_name = tail.get(value_index * ERROR_ROLES.len() + i).cloned().unwrap_or_else(|| role.as_str().to_string());
                let measured = bars.iter().any(|b| {
                    let end = if reported.is_some() { Self::reported_end(&order, b) } else { b.value_index.unwrap_or(0) };
                    end == value_index && b.field(role_field(*role)).is_some()
                });
                if !measured {
                    continue;
                }
                let label = match &reported {
                    Some(r) => {
                        let head = [r.0, r.1].get(value_index).map_or_else(|| value_index.to_string(), |s| s.to_string());
                        let group = own.get(carriers.get(value_index).copied().unwrap_or(0)).cloned().unwrap_or_default();
                        let prefix = format!("{group} ");
                        let word = slot_name.strip_prefix(&prefix).unwrap_or(&slot_name);
                        format!("{head} {word}")
                    }
                    None => slot_name,
                };
                columns.push(ErrorColumn { role: *role, value_index, label });
            }
        }
        columns
    }

    /// Rounds an error reading to the precision of the datum it qualifies, read at the datum's PIXEL (a cap and its
    /// value are one measurement, so one precision; `data_to_pixel` is a stub on several axes classes). A 1-D axes
    /// reads every role on its one dimension.
    fn round_error_at(&self, pixel: Option<(f64, f64)>, role: ErrorRole, mode: PrecisionMode, v: Option<f64>) -> Option<f64> {
        let v = v?;
        let (Some(axes), Some(pixel)) = (self.axes_any(), pixel) else { return Some(v) };
        if mode == PrecisionMode::Full {
            return Some(v);
        }
        let res = plottracer_core::model::export_precision::half_pixel_resolution(axes, pixel.0, pixel.1);
        let dim = if res.len() <= 1 { 0 } else if matches!(role, ErrorRole::Upper | ErrorRole::Lower) { 1 } else { 0 };
        match res.get(dim) {
            None => Some(v),
            Some(&step) => Some(plottracer_core::model::export_precision::round_to_resolution(v, step)),
        }
    }

    fn datum_pixels(&self, index: i64) -> Vec<Option<(f64, f64)>> {
        let Some(d) = self.entry_at(index) else { return Vec::new() };
        self.get_datum_pixel_indices(index).iter().map(|&i| d.get_pixel(i).map(|p| (p.x, p.y))).collect()
    }

    fn error_rows_with(&self, index: i64, mode: PrecisionMode, delta: bool) -> Vec<Vec<Option<f64>>> {
        let columns = self.get_error_columns(index);
        if columns.is_empty() {
            return Vec::new();
        }
        let datum_pixels = self.datum_pixels(index);
        let order = self.end_column_order(index);
        self.get_resolved_error_bars(index)
            .iter()
            .enumerate()
            .map(|(row, bar)| {
                let src = if delta { deltas_bar(bar) } else { bar.clone() };
                columns
                    .iter()
                    .map(|c| {
                        if Self::reported_end(&order, bar) != c.value_index {
                            return None;
                        }
                        self.round_error_at(datum_pixels.get(row).copied().flatten(), c.role, mode, src.field(role_field(c.role)))
                    })
                    .collect()
            })
            .collect()
    }

    /// Per datum row, the series' error readings: ABSOLUTE positions on each role's axis, aligned with
    /// `get_error_columns`, None where a side was never captured (in the delta form "no bound" and "a bound of
    /// size zero" would be one number). Row-aligned with `get_datum_pixel_indices`.
    pub fn get_error_rows(&self, index: i64, mode: PrecisionMode) -> Vec<Vec<Option<f64>>> {
        self.error_rows_with(index, mode, false)
    }

    /// Which slot an error cell of the active series' table stands for, its cap where it has one, and the coordinate of
    /// the cap the cell shows: (slot, cap, dimension, the end of the datum it belongs to, its role).
    fn error_cell(&self, tuple: usize, column: usize) -> Option<(usize, Option<i64>, i64, usize, ErrorRole)> {
        let ai = self.active_dataset_index;
        let d = &self.datasets[ai];
        let c = self.get_error_columns(ai as i64).into_iter().nth(column)?;
        let order = self.end_column_order(ai as i64);
        // the ends of a span are reported by value, whichever was clicked first
        let end = order.iter().find(|((t, _), at)| *t == tuple && **at == c.value_index).map_or(c.value_index, |((_, end), _)| *end);
        let slot = plottracer_core::algorithms::error_extent::slot_for_role(c.role, d.get_slot_names(), end);
        let flat = self.config.axes_kind.as_str() != "xy";
        let dim = i64::from(!flat && matches!(c.role, ErrorRole::Upper | ErrorRole::Lower));
        Some((slot, slot_of(tuple_at(d, tuple as i64)?, slot as i64), dim, end, c.role))
    }

    /// An error cell's value as typed: its cap moves there on the figure, and one is made where there was none. The
    /// refusal, where it cannot stand there.
    pub fn set_error_value(&mut self, tuple: usize, column: usize, value: f64) -> Option<String> {
        let Some((slot, cap, dim, end, role)) = self.error_cell(tuple, column) else { return Some("There is no error to set here.".into()) };
        let ai = self.active_dataset_index;
        let own = tuple_at(&self.datasets[ai], tuple as i64).cloned().unwrap_or_default();
        let opposite = plottracer_core::algorithms::error_extent::slot_for_role(plottracer_core::algorithms::error_capture::opposite_role(role), self.datasets[ai].get_slot_names(), end);
        let carrier = self.error_carrier_slots().get(end).copied().unwrap_or(0);
        let pixel = |s: usize| slot_of(&own, s as i64).and_then(|i| self.datasets[ai].get_pixel(i)).map(|p| (p.x, p.y));
        let far = (self.captured_as_corners(&self.datasets[ai]) && self.error_carrier_slots().len() == 1)
            .then(|| self.value_point_index_for(tuple as i64, self.get_value_columns(None).len() as i64 - 1, None))
            .flatten()
            .and_then(|i| self.datasets[ai].get_pixel(i))
            .map(|p| (p.x, p.y));
        let datum = far.or_else(|| pixel(carrier));
        let Some(datum) = datum else { return Some("Its point is not placed yet.".into()) };
        let at = |p: (f64, f64)| self.axes_any().and_then(|a| a.pixel_to_data(p.0, p.1).get(dim as usize).copied());
        let beyond = match role {
            ErrorRole::Upper | ErrorRole::Right => at(datum).is_none_or(|d| value >= d),
            ErrorRole::Lower | ErrorRole::Left => at(datum).is_none_or(|d| value <= d),
        };
        if !beyond {
            let side = match role { ErrorRole::Upper => "above", ErrorRole::Lower => "below", ErrorRole::Right => "to the right of", ErrorRole::Left => "to the left of" };
            return Some(format!("The {} end of an error bar stands {side} its point. The value typed does not, so the end was left where it is.", role.as_str()));
        }
        let before = self.datasets[ai].clone();
        let cap = match cap {
            Some(c) => c,
            None => {
                let from = pixel(opposite).unwrap_or(datum);
                let i = self.datasets[ai].add_pixel(from.0, from.1, Default::default()) as i64;
                let _ = self.datasets[ai].fill_tuple_slot(tuple as i64, slot as i64, i);
                i
            }
        };
        if !self.set_data_point_value(cap, dim, value) {
            self.datasets[ai] = before;
            return Some("That value has no place on this axis.".into());
        }
        None
    }

    /// `get_error_rows` as signed offsets from the datum (the `yerr` form), a projection beside the record.
    pub fn get_error_delta_rows(&self, index: i64, mode: PrecisionMode) -> Vec<Vec<Option<f64>>> {
        self.error_rows_with(index, mode, true)
    }

    /// The same readings indexed BY TUPLE, gaps included, for every tuple table: its rows ARE the tuples, so the
    /// compacted datum-row list would put one tuple's error on another's row from the first gap on. A tuple that
    /// recorded nothing is None, not a row of blanks.
    pub fn get_error_rows_by_tuple(&self, index: i64, mode: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>> {
        self.error_rows_by_tuple(index, mode, false)
    }

    /// `get_error_delta_rows`, indexed by tuple.
    pub fn get_error_delta_rows_by_tuple(&self, index: i64, mode: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>> {
        self.error_rows_by_tuple(index, mode, true)
    }

    fn error_rows_by_tuple(&self, index: i64, mode: PrecisionMode, delta: bool) -> Vec<Option<Vec<Option<f64>>>> {
        let Some(d) = self.entry_at(index) else { return Vec::new() };
        let columns = self.get_error_columns(index);
        let tuples = d.tuples_snapshot();
        if columns.is_empty() || tuples.is_empty() {
            return Vec::new();
        }
        let own = Self::own_slots(d).len();
        let datum_pixel_of = |t: usize| -> Option<(f64, f64)> {
            let tuple = tuples.get(t)?.as_ref()?;
            for slot in 0..own {
                if let Some(pi) = slot_of(tuple, slot as i64) {
                    return d.get_pixel(pi).map(|p| (p.x, p.y));
                }
            }
            None
        };
        let order = self.end_column_order(index);
        let mut bar_for: HashMap<(usize, usize), ErrorBarPoint> = HashMap::new();
        for bar in self.get_resolved_error_bars(index) {
            let Some(t) = bar.tuple_index else { continue };
            bar_for.insert((t, Self::reported_end(&order, &bar)), bar);
        }
        let mut rows = vec![None; tuples.len()];
        for (t, row) in rows.iter_mut().enumerate() {
            let mine: Vec<Option<&ErrorBarPoint>> = columns.iter().map(|c| bar_for.get(&(t, c.value_index))).collect();
            if mine.iter().all(Option::is_none) {
                continue;
            }
            let pixel = datum_pixel_of(t);
            *row = Some(
                columns
                    .iter()
                    .zip(&mine)
                    .map(|(c, bar)| {
                        let bar = (*bar)?;
                        let src = if delta { deltas_bar(bar) } else { bar.clone() };
                        self.round_error_at(pixel, c.role, mode, src.field(role_field(c.role)))
                    })
                    .collect(),
            );
        }
        rows
    }

    /// Per pixel of a series, the cap it is (its role and drag line), None for a datum.
    pub fn get_cap_pixel_roles(&self, index: i64) -> Vec<Option<CapHandle>> {
        let Some(d) = self.entry_at(index) else { return Vec::new() };
        let slots = d.get_slot_names();
        let mut caps = vec![None; d.get_count()];
        if !has_error_slots(slots) {
            return caps;
        }
        let groups = error_group_count(slots);
        for t in d.tuples_snapshot().iter().flatten() {
            for value_index in 0..groups {
                for role in ERROR_ROLES {
                    let Some(pi) = slot_of(t, slot_for_role(role, slots, value_index) as i64) else { continue };
                    let line = self.error_cap_drag_line(index as usize, pi);
                    if let Some(slot) = usize::try_from(pi).ok().and_then(|i| caps.get_mut(i)) {
                        *slot = Some(CapHandle { role, line });
                    }
                }
            }
        }
        caps
    }

    pub fn get_contour_level(&self, index: i64) -> Option<crate::contour_level::ContourLevel> {
        self.entry_at(index).and_then(crate::contour_level::get_contour_level)
    }

    /// A typed level: blank clears, anything not a number is refused by name.
    pub fn set_contour_level_from_text(&mut self, index: i64, text: &str) -> Option<String> {
        use crate::contour_level::{parse_contour_level, ContourLevelSource, TypedLevel};
        match parse_contour_level(text) {
            TypedLevel::Error(e) => Some(e),
            TypedLevel::Clear => self.set_contour_level(index, None, ContourLevelSource::Typed),
            TypedLevel::Value(v) => self.set_contour_level(index, Some(v), ContourLevelSource::Typed),
        }
    }

    /// Sets (None clears) a series' contour level; a log level axis refuses a level at or below 0.
    pub fn set_contour_level(&mut self, index: i64, value: Option<f64>, source: crate::contour_level::ContourLevelSource) -> Option<String> {
        let log = self.option_values.get("isLogLevel").map(String::as_str) == Some("true");
        let d = usize::try_from(index).ok().and_then(|i| self.datasets.get_mut(i))?;
        if let Some(v) = value {
            if v <= 0.0 && log {
                return Some(format!(
                    "A log level axis cannot hold {} - only levels above 0. Untick Log level if this plot's levels are linear.",
                    js::number_to_string(v)
                ));
            }
        }
        crate::contour_level::set_contour_level(d, value.map(|value| crate::contour_level::ContourLevel { value, source })).map(str::to_string)
    }

    pub fn get_error_relation(&self, index: i64) -> Option<crate::error_relation::ErrorRelation> {
        self.entry_at(index).and_then(crate::error_relation::get_error_relation)
    }

    /// Declares (None clears) that a series carries error for another; refuses itself and a series that does not
    /// exist.
    pub fn set_error_relation(&mut self, index: i64, relation: Option<&crate::error_relation::ErrorRelation>) -> Option<String> {
        let i = usize::try_from(index).ok().filter(|&i| i < self.datasets.len())?;
        if let Some(r) = relation {
            if r.of == self.datasets[i].name {
                return Some("A series cannot carry error for itself.".into());
            }
            if !self.datasets.iter().any(|d| d.name == r.of) {
                return Some(format!("There is no series called \"{}\".", r.of));
            }
        }
        crate::error_relation::set_error_relation(&mut self.datasets[i], relation);
        None
    }

    /// A series' error bars in data space: from its own tuples when it carries error slots, otherwise from the
    /// separate error series that declare a relation to it.
    pub fn get_resolved_error_bars(&self, index: i64) -> Vec<ErrorBarPoint> {
        let (Some(d), Some(axes)) = (self.entry_at(index), self.axes_any()) else { return Vec::new() };
        let to_data = |d: &Dataset| -> Vec<ErrorBarCorner> {
            d.all_points()
                .iter()
                .map(|p| {
                    let v = axes.pixel_to_data(p.x, p.y);
                    let x = v.first().copied().unwrap_or(f64::NAN);
                    ErrorBarCorner { x, y: v.get(1).copied().unwrap_or(x) }
                })
                .collect()
        };
        let slots = d.get_slot_names();
        if has_error_slots(slots) {
            let points = to_data(d);
            let mut bars = plottracer_core::algorithms::error_extent::error_bars_from_tuples(&dense_tuples(d), |i| points.get(i).map(|p| (p.x, p.y)), slots);
            // a bar is one value, and it stands at its end away from the baseline, whichever corner was placed first
            if self.error_carrier_slots().len() == 1 && self.captured_as_corners(d) {
                for bar in &mut bars {
                    let Some(t) = bar.tuple_index else { continue };
                    let last = self.get_value_columns(Some(index as usize)).len() as i64 - 1;
                    if let Some(p) = self.value_point_index_for(t as i64, last, Some(index as usize)).and_then(|i| points.get(i as usize)) {
                        bar.y = Some(p.y);
                    }
                }
            }
            return bars;
        }
        let caps: Vec<plottracer_core::algorithms::error_bar::ErrorCapSeries> = crate::error_relation::error_series_for(&self.datasets, &d.name)
            .into_iter()
            .map(|(i, role)| plottracer_core::algorithms::error_bar::ErrorCapSeries { role, caps: to_data(&self.datasets[i]) })
            .collect();
        plottracer_core::algorithms::error_bar::resolve_error_bars(&to_data(d), &caps)
    }

    /// For an error series, each cap's signed offset from the datum it resolves to, None where it matches none.
    pub fn get_error_cap_deltas(&self, index: i64, mode: PrecisionMode) -> Vec<Option<f64>> {
        let (Some(d), Some(_)) = (self.entry_at(index), self.axes_any()) else { return Vec::new() };
        let Some(rel) = crate::error_relation::get_error_relation(d) else { return Vec::new() };
        let Some(parent) = self.datasets.iter().find(|e| e.name == rel.of) else { return Vec::new() };
        let parent_data = self.data_values_of(parent);
        let along = plottracer_core::algorithms::error_capture::free_axis_for(rel.role);
        d.all_points()
            .iter()
            .map(|p| {
                let cap = self.data_of(p.x, p.y);
                let di = plottracer_core::algorithms::error_bar::match_cap_to_datum(&parent_data, &cap, rel.role)?;
                let datum = parent_data.get(di)?;
                let delta = if along == 'y' { cap.y - datum.y } else { cap.x - datum.x };
                if !delta.is_finite() {
                    return None;
                }
                self.round_error_at(Some((p.x, p.y)), rel.role, mode, Some(delta))
            })
            .collect()
    }

    /// The nearest DATUM pixel of a series (caps skipped) within `max_distance`.
    pub fn nearest_datum_pixel(&self, index: i64, pixel: (f64, f64), max_distance: f64) -> Option<(usize, plottracer_core::model::dataset::PixelPoint)> {
        let d = self.entry_at(index)?;
        let caps = self.get_cap_pixel_roles(index);
        let pts: Vec<_> = d.all_points().iter().map(|p| p2((p.x, p.y))).collect();
        let skip = |i: usize| caps.get(i).is_some_and(Option::is_some);
        let (i, _) = plottracer_core::algorithms::error_capture::nearest_pixel(&pts, p2(pixel), max_distance, Some(&skip))?;
        Some((i, d.all_points()[i].clone()))
    }

    /// A cap dragged off a datum: placed, constrained to the value's axis, with its mirror on the other side
    /// when that side is empty. Returns the refusal, or None.
    pub fn capture_error_cap(&mut self, target_index: i64, datum_pixel: (f64, f64), cap_pixel: (f64, f64), base_name: &str) -> Option<String> {
        self.place_error_cap(target_index, datum_pixel, cap_pixel, base_name, true, false, None).0
    }

    /// Places one cap. Inside the series' own tuples when it has error slots of this name (or none yet); otherwise
    /// as separate error series. `keep_existing` leaves a side already recorded alone (Find error bars never
    /// overwrites a person's cap) and reports it kept. Returns (refusal, kept).
    #[allow(clippy::too_many_arguments)]
    fn place_error_cap(
        &mut self,
        target_index: i64,
        datum_pixel: (f64, f64),
        cap_pixel: (f64, f64),
        base_name: &str,
        mirror: bool,
        keep_existing: bool,
        role: Option<ErrorRole>,
    ) -> (Option<String>, bool) {
        use plottracer_core::algorithms::error_capture::{cap_free_direction, constrain_cap, mirror_cap, opposite_role, role_from_drag};
        use plottracer_core::algorithms::error_extent::error_slot_names;
        let refusal = |r: &str| (Some(r.to_string()), false);
        let Some(ti) = usize::try_from(target_index).ok().filter(|&i| i < self.datasets.len()) else {
            return refusal("That series no longer exists.");
        };
        let Some(axes) = self.axes_any() else { return refusal("Calibrate the chart first.") };
        let Some(role) = role.or_else(|| role_from_drag(p2(datum_pixel), p2(cap_pixel))) else {
            return refusal("Drag from a data point out to its error cap.");
        };
        // on a chart that lies down the value runs across: the end with the larger value is the upper one, as it is where
        // error bars are found
        let role = match role {
            ErrorRole::Left | ErrorRole::Right if self.is_rotated_bar() => {
                let value = |p: (f64, f64)| self.read0(p.0, p.1).unwrap_or(f64::NAN);
                if value(cap_pixel) < value(datum_pixel) { ErrorRole::Lower } else { ErrorRole::Upper }
            }
            r => r,
        };
        let base = js::trim(base_name).to_string();
        if base.is_empty() {
            return refusal("Name the error first, so its columns can carry that name (e.g. SD).");
        }
        let direction = cap_free_direction(&Mapping(axes), p2(datum_pixel), role);
        let mut cap = constrain_cap(p2(datum_pixel), p2(cap_pixel), direction);
        let mut mirror_about = p2(datum_pixel);
        let own_slots = self.datasets[ti].get_slot_names().to_vec();
        let carriers = self.error_carrier_slots();
        let group_labels: Vec<String> = if carriers.len() > 1 {
            carriers.iter().map(|&s| own_slots.get(s).cloned().unwrap_or_else(|| format!("Value {}", s + 1))).collect()
        } else {
            vec![String::new()]
        };
        let no_slots: [&str; 0] = [];
        let goes_in_tuple = !has_error_slots(&own_slots) || error_slot_names(&base, &no_slots, &group_labels).iter().all(|n| own_slots.contains(n));
        if !goes_in_tuple {
            let target_name = self.datasets[ti].name.clone();
            let placed = self.add_cap_to(&base, role, &target_name, (cap.x, cap.y));
            let m = if placed.is_some() || !mirror {
                None
            } else {
                let mc = mirror_cap(p2(datum_pixel), cap);
                self.add_cap_to(&base, opposite_role(role), &target_name, (mc.x, mc.y))
            };
            self.switch_active_dataset(ti);
            return (placed.or(m), false);
        }
        if !has_error_slots(&own_slots) {
            let own: Vec<String> = if self.datasets[ti].has_slots() { own_slots.clone() } else { vec!["Value".into()] };
            self.datasets[ti].adopt_slots(error_slot_names(&base, &own, &group_labels));
        }
        let slots = self.datasets[ti].get_slot_names().to_vec();
        let Some((tuple_index, value_index)) = self.tuple_index_at_datum(&self.datasets[ti], datum_pixel, &carriers) else {
            return refusal("Drag from one of this series' own data points out to its error cap.");
        };
        if self.captured_as_corners(&self.datasets[ti]) {
            let tuple = tuple_at(&self.datasets[ti], tuple_index as i64).cloned().unwrap_or_default();
            if let Some(anchor) = self.error_anchor_for(&self.datasets[ti], &tuple, (cap.x, cap.y)) {
                cap = constrain_cap(p2(anchor), p2(cap_pixel), direction);
                mirror_about = p2(anchor);
            }
        }
        let mut kept = false;
        let mut write = |s: &mut Self, r: ErrorRole, at: plottracer_core::algorithms::error_capture::Point2D| {
            let slot = slot_for_role(r, &slots, value_index) as i64;
            let d = &mut s.datasets[ti];
            let existing = tuple_at(d, tuple_index as i64).and_then(|t| slot_of(t, slot));
            match existing {
                Some(e) => {
                    if keep_existing {
                        kept = true;
                        return;
                    }
                    d.move_point_to(e, at.x, at.y);
                }
                None => {
                    let pi = d.add_pixel(at.x, at.y, Default::default()) as i64;
                    let _ = d.fill_tuple_slot(tuple_index as i64, slot, pi);
                }
            }
        };
        write(self, role, cap);
        let opposite = opposite_role(role);
        let opposite_empty = tuple_at(&self.datasets[ti], tuple_index as i64).and_then(|t| slot_of(t, slot_for_role(opposite, &slots, value_index) as i64)).is_none();
        if mirror && opposite_empty {
            write(self, opposite, mirror_cap(mirror_about, cap));
        }
        self.switch_active_dataset(ti);
        (None, kept)
    }

    /// The tuple (and which carrier) whose datum is nearest the drag's start, within `CAP_DATUM_MATCH_PX`; the
    /// later of two equally near wins, as in the TypeScript (`<=`).
    fn tuple_index_at_datum(&self, d: &Dataset, datum: (f64, f64), carriers: &[usize]) -> Option<(usize, usize)> {
        let mut best = None;
        let mut best_distance = CAP_DATUM_MATCH_PX;
        // a bar is one value, and either of its corners may be its top: it is dragged both ways
        let either: Vec<(usize, usize)> =
            if carriers.len() == 1 && self.captured_as_corners(d) { (0..Self::own_slots(d).len()).map(|s| (0, s)).collect() } else { carriers.iter().copied().enumerate().collect() };
        for (i, t) in d.tuples_snapshot().iter().enumerate() {
            let Some(t) = t else { continue };
            for &(value_index, slot) in &either {
                let Some(p) = slot_of(t, slot as i64).and_then(|pi| d.get_pixel(pi)) else { continue };
                let distance = plottracer_core::algorithms::find_lines::geom::js::hypot(&[p.x - datum.0, p.y - datum.1]);
                if distance <= best_distance {
                    best_distance = distance;
                    best = Some((i, value_index));
                }
            }
        }
        best
    }

    /// Adds a cap to the separate error series for (base, role) of `target_name`, creating it (with its relation)
    /// when absent. A same-named series that is not that relation refuses by name.
    fn add_cap_to(&mut self, base: &str, role: ErrorRole, target_name: &str, cap: (f64, f64)) -> Option<String> {
        use crate::error_relation::{get_error_relation, ErrorRelation};
        let name = plottracer_core::algorithms::error_capture::error_series_name(base, role);
        let found = self.datasets.iter().position(|d| js::trim(&d.name) == name);
        let Some(found) = found else {
            let created = self.add_dataset(Some(&name));
            if js::trim(&self.datasets[created].name) != name {
                self.remove_dataset(created as i64);
                return Some(format!("Could not create a series called \"{name}\"."));
            }
            if let Some(r) = self.set_error_relation(created as i64, Some(&ErrorRelation { role, of: target_name.to_string() })) {
                self.remove_dataset(created as i64);
                return Some(r);
            }
            self.datasets[created].add_pixel(cap.0, cap.1, Default::default());
            return None;
        };
        let Some(existing) = get_error_relation(&self.datasets[found]) else {
            return Some(format!("A series called \"{name}\" already exists. Use a different name."));
        };
        if existing.of != target_name || existing.role != role {
            return Some(format!("\"{name}\" already records {} error for \"{}\".", existing.role.as_str(), existing.of));
        }
        self.datasets[found].add_pixel(cap.0, cap.1, Default::default());
        None
    }

    /// Finds the error bars of one series in the image: from each datum (a box-captured bar's whisker anchor) along
    /// the value's axis both ways, and across on a 2-D axes. A found end is placed as a cap; a side already
    /// recorded is kept, never overwritten; an end not found is reported for the vertical pair.
    pub fn find_error_bars(&mut self, target_index: i64, base_name: &str, image: &plottracer_core::algorithms::error_bar_find::RasterImage) -> FindErrorBarsResult {
        use plottracer_core::algorithms::error_bar_find::{find_error_ends, ErrorEnd};
        use plottracer_core::algorithms::error_capture::cap_free_direction;
        use plottracer_core::algorithms::find_lines::geom::js as gjs;
        let none = |r: &str| FindErrorBarsResult { refusal: Some(r.to_string()), ..Default::default() };
        let Some(ti) = usize::try_from(target_index).ok().filter(|&i| i < self.datasets.len()) else {
            return none("That series no longer exists.");
        };
        let Some(axes) = self.axes_any() else { return none("Calibrate the chart first.") };
        if js::trim(base_name).is_empty() {
            return none("Name the error first, so its columns can carry that name (e.g. SD).");
        }
        let ds = &self.datasets[ti];
        let px = |i: Option<i64>| i.and_then(|i| ds.get_pixel(i)).map(|p| (p.x, p.y));
        let mut datums: Vec<((f64, f64), (f64, f64))> = Vec::new();
        if self.captured_as_corners(ds) {
            let carriers = self.error_carrier_slots();
            let value_of = |p: (f64, f64)| axes.pixel_to_data(p.0, p.1).first().copied().unwrap_or(0.0).abs();
            for t in ds.tuples_snapshot().iter().flatten() {
                let (Some(a), Some(b)) = (px(slot_of(t, 0)), px(slot_of(t, 1))) else { continue };
                if carriers.len() == 1 {
                    let far = if value_of(b) >= value_of(a) { b } else { a };
                    let from = self.error_anchor_for(ds, t, far);
                    let lookup = px(slot_of(t, carriers[0] as i64));
                    if let (Some(from), Some(lookup)) = (from, lookup) {
                        datums.push((lookup, from));
                    }
                } else {
                    for &slot in &carriers {
                        let Some(p) = px(slot_of(t, slot as i64)) else { continue };
                        if let Some(from) = self.error_anchor_for(ds, t, p) {
                            datums.push((p, from));
                        }
                    }
                }
            }
        } else {
            let caps = self.get_cap_pixel_roles(ti as i64);
            for (i, p) in ds.all_points().iter().enumerate() {
                if caps.get(i).is_none_or(Option::is_none) {
                    datums.push(((p.x, p.y), (p.x, p.y)));
                }
            }
        }
        if datums.is_empty() {
            return none("Place at least one point on this series first - an error bar hangs off a data point.");
        }
        let paper = plottracer_core::algorithms::line_style::paper_colour(image.data, image.width, image.height);
        let (w, h) = (image.width as f64, image.height as f64);
        // a walk from a curve's point can follow the curve itself: what it ends on is then no error bar
        let on: Vec<(f64, f64)> = datums.iter().map(|d| d.1).collect();
        let curve = !self.captured_as_corners(&self.datasets[ti]) && crate::series_line::run_coverage(&on).0;
        let mut joined: Vec<_> = if self.captured_as_corners(&self.datasets[ti]) { Vec::new() } else { ink_between(&on, image, rgb_of(&self.datasets[ti].color_rgb)) };
        joined.retain(|j| j.2 == 1.0);
        // the drawn curve goes a little past the first and the last point read off it
        if curve && joined.len() > 8 {
            for (a, b) in [(joined[8].0, joined[0].0), (joined[joined.len() - 9].1, joined[joined.len() - 1].1)] {
                let d = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
                joined.push((b, (b.0 + (b.0 - a.0) / d * PAST_THE_END, b.1 + (b.1 - a.1) / d * PAST_THE_END), 1.0));
            }
        }
        let on_curve = |q: (f64, f64), capped: bool| {
            // a capped bar lying along a level line is still one; the next marker on the line is no cap
            !(capped && on.iter().all(|p| (p.0 - q.0).hypot(p.1 - q.1) > 12.0)) && joined.iter().any(|s| from_segment(q, s.0, s.1) < ON_CURVE)
        };
        let reach = |p: (f64, f64), d: (f64, f64)| -> f64 {
            let mut t = f64::INFINITY;
            if d.0 > 1e-9 {
                t = gjs::min(t, (w - p.0) / d.0);
            }
            if d.0 < -1e-9 {
                t = gjs::min(t, (0.0 - p.0) / d.0);
            }
            if d.1 > 1e-9 {
                t = gjs::min(t, (h - p.1) / d.1);
            }
            if d.1 < -1e-9 {
                t = gjs::min(t, (0.0 - p.1) / d.1);
            }
            gjs::max(0.0, gjs::min(t, gjs::hypot(&[w, h])))
        };
        let first = datums[0].1;
        let two_d = axes.pixel_to_data(first.0, first.1).get(1).is_some_and(|v| v.is_finite());
        if two_d {
            if let Some(r) = self.find_band_around(ti, base_name, image) {
                return r;
            }
        }
        let Some(axes) = self.axes_any() else { return none("Calibrate the chart first.") };
        let mut plan: Vec<((f64, f64), (f64, f64), [ErrorRole; 2], bool, [ErrorEnd; 2])> = Vec::new();
        for &(lookup, from) in &datums {
            let mut pairs = vec![([ErrorRole::Upper, ErrorRole::Lower], true)];
            // a level stretch of a curve looks like a bar across, at every one of its points
            if two_d && !curve {
                pairs.push(([ErrorRole::Right, ErrorRole::Left], false));
            }
            for (roles, report) in pairs {
                let Some(along) = cap_free_direction(&Mapping(axes), p2(from), roles[0]) else { continue };
                let back = (-along.x, -along.y);
                let ends = find_error_ends(image, p2(from), along, paper, reach(from, (along.x, along.y)), reach(from, back));
                plan.push((lookup, from, roles, report, ends));
            }
        }
        // the walk reads only the image and the datums, which placing caps does not move, so it runs first
        let mut result = FindErrorBarsResult { curve, ..Default::default() };
        for (lookup, from, roles, report, ends) in plan {
            for k in 0..2 {
                match ends[k] {
                    ErrorEnd::Found { end, capped } if on_curve((end.x, end.y), capped) => {}
                    ErrorEnd::Absent { why } => {
                        if report && !curve {
                            result.absent.push(AbsentEnd { at: from, side: if k == 0 { "upper" } else { "lower" }, why });
                        }
                    }
                    ErrorEnd::Found { end, .. } => {
                        let (refusal, kept) = self.place_error_cap(target_index, lookup, (end.x, end.y), base_name, false, true, Some(roles[k]));
                        if let Some(r) = refusal {
                            result.refusal = Some(r);
                            return result;
                        }
                        if kept {
                            result.kept += 1;
                        } else {
                            result.found += 1;
                        }
                    }
                }
            }
        }
        self.switch_active_dataset(ti);
        result.expected = result.found + result.kept > 0 || (0..self.datasets.len()).any(|i| self.get_resolved_error_bars(i as i64).iter().any(carries_error));
        result
    }

    /// The shaded band the figure draws around a series, if any, and the series' points in the order of its line.
    pub fn band_around(&self, index: usize, image: &plottracer_core::algorithms::error_bar_find::RasterImage) -> Option<(Vec<(f64, f64)>, plottracer_core::algorithms::band_find::Band)> {
        use plottracer_core::algorithms::band_find::{find_band_among, OnLine};
        use plottracer_core::algorithms::error_capture::cap_free_direction;
        let axes = self.axes_any()?;
        let ds = self.datasets.get(index)?;
        if self.captured_as_corners(ds) || crate::error_relation::get_error_relation(ds).is_some() {
            return None;
        }
        let (w, h) = (image.width as f64, image.height as f64);
        // as far as the picture goes
        let reach = |p: (f64, f64), dx: f64, dy: f64| {
            let to = |at: f64, d: f64, size: f64| if d > 1e-9 { (size - at) / d } else if d < -1e-9 { -at / d } else { f64::INFINITY };
            to(p.0, dx, w).min(to(p.1, dy, h)).clamp(0.0, w.hypot(h))
        };
        let caps = self.get_cap_pixel_roles(index as i64);
        let mut line: Vec<((f64, f64), OnLine)> = ds.all_points().iter().enumerate().filter(|(i, _)| caps.get(*i).is_none_or(Option::is_none)).filter_map(|(_, p)| {
            let at = (p.x, p.y);
            axes.pixel_to_data(at.0, at.1).get(1).filter(|v| v.is_finite())?;
            let along = cap_free_direction(&Mapping(axes), p2(at), ErrorRole::Upper)?;
            Some((at, OnLine { at: p2(at), along, reach: [reach(at, along.x, along.y), reach(at, -along.x, -along.y)] }))
        }).collect();
        // a band goes along a line that is drawn, dashed perhaps, and for some way: a shaded ellipse round scattered
        // points is none
        let drawn = ink_between(&line.iter().map(|l| l.0).collect::<Vec<_>>(), image, rgb_of(&ds.color_rgb));
        let long = |j: &((f64, f64), (f64, f64), f64)| (j.1 .0 - j.0 .0).hypot(j.1 .1 - j.0 .1);
        let (inked, whole) = drawn.iter().fold((0.0, 0.0), |s, j| (s.0 + long(j) * j.2, s.1 + long(j)));
        if inked < 0.35 * whole || drawn.last()?.1 .0 - drawn.first()?.0 .0 < SHORTEST_BAND {
            return None;
        }
        // across the way its values grow
        let way = line.first()?.1.along;
        line.sort_by(|a, b| (a.0.1 * way.x - a.0.0 * way.y).total_cmp(&(b.0.1 * way.x - b.0.0 * way.y)));
        let on: Vec<OnLine> = line.iter().map(|l| l.1).collect();
        // the other lines on the figure, whose bands may lie over this one
        let others: Vec<_> = self.datasets.iter().enumerate().filter(|(i, d)| *i != index && d.get_count() > 1 && crate::error_relation::get_error_relation(d).is_none()).map(|(_, d)| rgb_of(&d.color_rgb)).collect();
        let band = find_band_among(image, &on, Some(rgb_of(&ds.color_rgb)), &others)?;
        Some((line.into_iter().map(|l| l.0).collect(), band))
    }

    /// The shaded band around a series, where the figure draws one (`docs/v3.4-bands-cases.md`): its edges are the same
    /// record as an error bar's ends. A band around that one is recorded in series of its own, named "outer".
    fn find_band_around(&mut self, ti: usize, base_name: &str, image: &plottracer_core::algorithms::error_bar_find::RasterImage) -> Option<FindErrorBarsResult> {
        use plottracer_core::algorithms::error_bar_find::ErrorEnd;
        let (line, band) = self.band_around(ti, image)?;
        let mut r = FindErrorBarsResult { expected: true, ..Default::default() };
        let mut whole = 0;
        let mut without: [Vec<AbsentEnd>; 2] = Default::default();
        for (at, ends) in line.iter().zip(&band.edges) {
            let mut here = 0;
            for (k, role) in [ErrorRole::Upper, ErrorRole::Lower].into_iter().enumerate() {
                match ends[k] {
                    ErrorEnd::Absent { why } => without[k].push(AbsentEnd { at: *at, side: role.as_str(), why }),
                    ErrorEnd::Found { end, .. } => {
                        // a stretch of the line without this edge is one place to look at, its middle
                        if !without[k].is_empty() {
                            let stretch = std::mem::take(&mut without[k]);
                            r.absent.push(stretch[stretch.len() / 2].clone());
                        }
                        let (refusal, kept) = self.place_error_cap(ti as i64, *at, (end.x, end.y), base_name, false, true, Some(role));
                        if refusal.is_some() {
                            return Some(FindErrorBarsResult { refusal, ..r });
                        }
                        here += 1;
                        if kept { r.kept += 1 } else { r.found += 1 }
                    }
                }
            }
            whole += usize::from(here == 2);
        }
        r.absent.extend(without.iter().filter(|s| !s.is_empty()).map(|s| s[s.len() / 2].clone()));
        crate::error_relation::set_band(&mut self.datasets[ti]);
        let mut outer = None;
        if let Some(wider) = &band.outer {
            let target = self.datasets[ti].name.clone();
            // on a figure with several such lines each has its own
            let name = if self.datasets.iter().filter(|d| crate::error_relation::get_error_relation(d).is_none() && d.get_count() > 0).count() > 1 {
                format!("{target} {} outer", js::trim(base_name))
            } else {
                format!("{} outer", js::trim(base_name))
            };
            if !crate::error_relation::has_error_series(&self.datasets, &target) {
                for ends in wider {
                    for (k, role) in [ErrorRole::Upper, ErrorRole::Lower].into_iter().enumerate() {
                        if let ErrorEnd::Found { end, .. } = ends[k] {
                            if let refusal @ Some(_) = self.add_cap_to(&name, role, &target, (end.x, end.y)) {
                                return Some(FindErrorBarsResult { refusal, ..r });
                            }
                        }
                    }
                }
                for (i, _) in crate::error_relation::error_series_for(&self.datasets, &target) {
                    crate::error_relation::set_band(&mut self.datasets[i]);
                    // drawn as what it is: another edge around the same line
                    let own = self.datasets[ti].color_rgb.clone();
                    self.datasets[i].color_rgb = own;
                }
            }
            outer = Some(name);
        }
        self.switch_active_dataset(ti);
        r.band = Some(BandFound { whole, points: line.len(), outer });
        Some(r)
    }

    /// Find error bars on every series that holds points; the active series stays active.
    pub fn find_error_bars_every_series(&mut self, base_name: &str, image: &plottracer_core::algorithms::error_bar_find::RasterImage) -> FindErrorBarsEveryResult {
        let none = |r: &str| FindErrorBarsEveryResult { refusal: Some(r.to_string()), ..Default::default() };
        if self.axes.is_none() {
            return none("Calibrate the chart first.");
        }
        if js::trim(base_name).is_empty() {
            return none("Name the error first, so its columns can carry that name (e.g. SD).");
        }
        let with_points: Vec<DatasetInfo> = self.get_dataset_infos().into_iter().filter(|d| d.point_count > 0).collect();
        if with_points.is_empty() {
            return none("Place at least one point first - an error bar hangs off a data point.");
        }
        let active = self.active_dataset_index;
        let series: Vec<SeriesErrorFind> = with_points
            .iter()
            .map(|d| {
                let r = self.find_error_bars(d.index as i64, base_name, image);
                SeriesErrorFind { index: d.index, name: d.name.clone(), found: r.found, kept: r.kept, absent: r.absent, refusal: r.refusal, band: r.band }
            })
            .collect();
        self.switch_active_dataset(active);
        let expected = series.iter().any(|x| x.found + x.kept > 0) || (0..self.datasets.len()).any(|i| self.get_resolved_error_bars(i as i64).iter().any(carries_error));
        FindErrorBarsEveryResult { refusal: None, series, expected }
    }

    /// The type's value columns for a series (the active one when None): the slot names, or the axes' names for a
    /// type that has them.
    pub fn get_value_columns(&self, index: Option<usize>) -> Vec<String> {
        crate::value_columns::value_column_names(&self.config, &self.get_slot_names(index), self.axes_any())
    }

    /// The names of the value columns error hangs off, on a type with more than one carrier (a span's two ends).
    pub fn get_error_carrier_names(&self, index: Option<usize>) -> Vec<String> {
        let carriers = self.error_carrier_slots();
        if carriers.len() < 2 {
            return Vec::new();
        }
        let names = self.get_value_columns(index);
        carriers.iter().map(|&s| names.get(s).cloned().unwrap_or_else(|| format!("Value {}", s + 1))).collect()
    }

    /// Every whisker on the figure: own-tuple caps from their anchor, separate error series' caps from the datum
    /// they resolve to in DATA space (the same match the record makes, so the glyph checks the record).
    pub fn get_error_whiskers(&self) -> Vec<WhiskerGlyph> {
        use crate::error_bar_glyph::compute_whisker_glyph;
        use crate::histogram_glyph::Point2D as G;
        let Some(axes) = self.axes_any() else { return Vec::new() };
        let to_data = |x: f64, y: f64| {
            let v = axes.pixel_to_data(x, y);
            match (v.first(), v.get(1)) {
                (Some(&x), Some(&y)) => Some(ErrorBarCorner { x, y }),
                _ => None,
            }
        };
        let mut out = Vec::new();
        for (ei, d) in self.datasets.iter().enumerate() {
            let color = rgb_of(&d.color_rgb);
            let on_band = crate::error_relation::is_band(d);
            let active = ei == self.active_dataset_index;
            let slots = d.get_slot_names();
            if has_error_slots(slots) {
                let carriers = self.error_carrier_slots();
                for t in d.tuples_snapshot().iter().flatten() {
                    for (value_index, &carrier) in carriers.iter().enumerate() {
                        let Some(datum) = slot_of(t, carrier as i64).and_then(|i| d.get_pixel(i)) else { continue };
                        for role in ERROR_ROLES {
                            let Some(ci) = slot_of(t, slot_for_role(role, slots, value_index) as i64) else { continue };
                            let Some(cap) = d.get_pixel(ci) else { continue };
                            let anchor = self.error_anchor_for(d, t, (cap.x, cap.y)).unwrap_or((datum.x, datum.y));
                            out.push(WhiskerGlyph {
                                shape: compute_whisker_glyph(G { x: anchor.0, y: anchor.1 }, G { x: cap.x, y: cap.y }),
                                color,
                                cap_marker_id: active.then(|| crate::canvas_overlays::data_point_marker_id(ci as usize)),
                                on_band,
                            });
                        }
                    }
                }
                continue;
            }
            let Some(rel) = crate::error_relation::get_error_relation(d) else { continue };
            let Some(target) = self.datasets.iter().find(|e| e.name == rel.of) else { continue };
            let mut values = Vec::new();
            let mut pixel_of = Vec::new();
            for p in target.all_points() {
                if let Some(v) = to_data(p.x, p.y) {
                    values.push(v);
                    pixel_of.push((p.x, p.y));
                }
            }
            if values.is_empty() {
                continue;
            }
            for (ci, cap) in d.all_points().iter().enumerate() {
                let Some(cd) = to_data(cap.x, cap.y) else { continue };
                let Some(i) = plottracer_core::algorithms::error_bar::match_cap_to_datum(&values, &cd, rel.role) else { continue };
                out.push(WhiskerGlyph {
                    shape: compute_whisker_glyph(G { x: pixel_of[i].0, y: pixel_of[i].1 }, G { x: cap.x, y: cap.y }),
                    color,
                    cap_marker_id: active.then(|| crate::canvas_overlays::data_point_marker_id(ci)),
                    on_band,
                });
            }
        }
        out
    }

    /// The edges of the bands on the figure, as lines through the ends recorded along them. A point with no end on that
    /// side breaks the line: nothing is drawn where nothing was recorded.
    pub fn get_band_edges(&self) -> Vec<BandEdge> {
        use plottracer_core::algorithms::error_capture::cap_free_direction;
        let Some(axes) = self.axes_any() else { return Vec::new() };
        let mut out: Vec<BandEdge> = Vec::new();
        for d in self.datasets.iter().filter(|d| crate::error_relation::is_band(d)) {
            let color = rgb_of(&d.color_rgb);
            // the points of the line, each with its ends
            let mut at: Vec<((f64, f64), Vec<Option<(f64, f64)>>)> = Vec::new();
            let place = |i: i64| d.get_pixel(i).map(|p| (p.x, p.y));
            let slots = d.get_slot_names();
            if let Some(rel) = crate::error_relation::get_error_relation(d) {
                let Some(target) = self.datasets.iter().find(|e| e.name == rel.of) else { continue };
                for t in target.tuples_snapshot().iter().flatten() {
                    let Some(p) = slot_of(t, 0).and_then(|i| target.get_pixel(i)) else { continue };
                    // the end across from this point: as far along the line, to a pixel
                    let Some(way) = cap_free_direction(&Mapping(axes), p2((p.x, p.y)), ErrorRole::Upper) else { continue };
                    let along = |q: (f64, f64)| (q.0 - p.x) * way.y - (q.1 - p.y) * way.x;
                    let end = d.all_points().iter().map(|q| (q.x, q.y)).find(|&q| along(q).abs() < 1.0);
                    at.push(((p.x, p.y), vec![end]));
                }
            } else if has_error_slots(slots) {
                for t in d.tuples_snapshot().iter().flatten() {
                    let Some(p) = slot_of(t, 0).and_then(place) else { continue };
                    at.push((p, [ErrorRole::Upper, ErrorRole::Lower].map(|r| slot_of(t, slot_for_role(r, slots, 0) as i64).and_then(place)).to_vec()));
                }
            }
            let Some(way) = at.first().and_then(|a| cap_free_direction(&Mapping(axes), p2(a.0), ErrorRole::Upper)) else { continue };
            let along = |q: (f64, f64)| q.1 * way.x - q.0 * way.y;
            at.sort_by(|a, b| along(a.0).total_cmp(&along(b.0)));
            for side in 0..at[0].1.len() {
                for run in at.split(|a| a.1[side].is_none()) {
                    let through: Vec<_> = run.iter().filter_map(|a| a.1[side]).collect();
                    if !through.is_empty() {
                        out.push(BandEdge { color, through });
                    }
                }
            }
        }
        out
    }

    /// Removes every cap of one tuple (its whole error bar), leaving the datum.
    pub fn remove_error_from_datum(&mut self, dataset_index: i64, tuple_index: i64) -> bool {
        let carriers = self.error_carrier_slots().len();
        let Some(d) = usize::try_from(dataset_index).ok().and_then(|i| self.datasets.get_mut(i)) else { return false };
        let slots = d.get_slot_names().to_vec();
        if !has_error_slots(&slots) {
            return false;
        }
        let Some(t) = tuple_at(d, tuple_index).cloned() else { return false };
        let mut caps: Vec<i64> = (0..carriers).flat_map(|vi| ERROR_ROLES.iter().map(move |&r| (r, vi))).filter_map(|(r, vi)| slot_of(&t, slot_for_role(r, &slots, vi) as i64)).collect();
        if caps.is_empty() {
            return false;
        }
        caps.sort_by(|a, b| b.cmp(a));
        for i in caps {
            d.remove_point_at(i);
            d.forget_point_in_tuples(i);
        }
        true
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Tables, exports, glyphs
// ---------------------------------------------------------------------------------------------------------------

use crate::axes_type_configs::DataPointView;
use plottracer_core::model::export_values::ExportValue;

/// One tuple as the tuple table shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TupleRow {
    pub tuple_index: usize,
    pub label: String,
    /// Per slot; None for an empty slot (a hole included).
    pub points: Vec<Option<DataPointView>>,
    /// The tuple's 1-based band on the category axis, or None.
    pub position: Option<usize>,
    /// Always "declared": positions come from the declared category axis.
    pub position_frame: &'static str,
    /// A box-captured tuple's extent across the bands, 1-based.
    pub position_span: Option<(f64, f64)>,
    /// Half a pixel along the category axis, in the same frame: what its extent can be told to.
    pub position_half_step: Option<f64>,
    pub cells: Vec<Option<f64>>,
    pub derived: Option<f64>,
    /// The value is the figure's own number, or was typed: it is shown with the digits it has.
    pub as_printed: bool,
    pub interval: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpiderColumn {
    pub series_index: usize,
    pub series_name: String,
    pub profile_index: usize,
    pub label: String,
    pub values: Vec<Option<f64>>,
    pub point_indices: Vec<Option<i64>>,
    pub supplied: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpiderTable {
    pub axis_names: Vec<String>,
    pub axis_raw_names: Vec<String>,
    pub columns: Vec<SpiderColumn>,
}

/// A bar this many bands wide or less is of one category, a pixel or two over its edges allowed for.
const ONE_BAND: f64 = 1.1;

#[derive(Debug, Clone, PartialEq)]
pub struct BarCategoryColumn {
    pub series_index: usize,
    pub series_name: String,
    pub value_columns: Vec<String>,
    pub derived_column_index: Option<usize>,
    pub cells: Vec<Vec<Option<f64>>>,
    pub supplied: Vec<Vec<bool>>,
    pub tuple_indices: Vec<Option<usize>>,
    /// The values in each category, lowest first, of a series that holds outliers; empty for any other.
    pub outliers: Vec<Vec<f64>>,
    /// Whether each category's value is the number the figure prints there.
    pub printed: Vec<bool>,
}

/// (series, category, tuple) of a tuple the table notes.
pub type TableMark = (usize, usize, usize);

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BarCategoryTable {
    pub category_names: Vec<String>,
    pub category_raw_names: Vec<String>,
    pub value_columns: Vec<String>,
    pub derived_column_index: Option<usize>,
    pub columns: Vec<BarCategoryColumn>,
    pub advisory: Vec<(TableMark, crate::axes_type_configs::TupleAdvisory)>,
    /// A second tuple in a category already taken: shown, never silently dropped.
    pub crowded: Vec<TableMark>,
}

/// One export row: the point's pixel, its cells, its role and which cells were typed rather than measured.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportRow {
    pub px: f64,
    pub py: f64,
    pub values: Vec<ExportValue>,
    pub role: Option<PointRole>,
    pub supplied: Option<Vec<i64>>,
}

/// One series' points for the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetPointsView {
    pub index: usize,
    pub color: [f64; 3],
    pub active: bool,
    pub points: Vec<PointView>,
    pub roles: Vec<Option<PointRole>>,
}

fn slots_are(names: &[String], expected: &[&str]) -> bool {
    names.len() == expected.len() && names.iter().zip(expected).all(|(a, b)| js::trim(a).to_lowercase() == b.to_lowercase())
}

impl CalibrationSession {
    fn view_of(&self, d: &Dataset, pixel_index: i64) -> Option<DataPointView> {
        let p = d.get_pixel(pixel_index)?;
        Some(DataPointView { px: p.x, py: p.y, data: self.axes_any().map(|a| a.pixel_to_data(p.x, p.y)) })
    }

    fn tuple_views(&self, d: &Dataset, t: &[Option<i64>]) -> Vec<Option<DataPointView>> {
        t.iter().map(|pi| pi.and_then(|pi| self.view_of(d, pi))).collect()
    }

    /// The tuple's 1-based band on the category axis, from its first filled slot.
    fn category_position_of_tuple(&self, d: &Dataset, tuple_index: i64) -> Option<usize> {
        self.category_index_of_tuple(d, tuple_index).map(|b| b + 1)
    }

    /// A box-captured tuple's extent across the bands (1-based), from every corner the axis can place.
    fn tuple_position_span(&self, d: &Dataset, t: &[Option<i64>]) -> Option<(f64, f64)> {
        if self.config.captures_as_box != Some(true) {
            return None;
        }
        let coords: Vec<f64> = t
            .iter()
            .flatten()
            .filter_map(|&pi| d.get_pixel(pi))
            .filter_map(|p| self.category_axis.band_coordinate_at(CategoryAxisPoint { x: p.x, y: p.y }))
            .collect();
        if coords.len() < 2 {
            return None;
        }
        Some((plottracer_core::algorithms::find_lines::geom::js::min_of(coords.iter().copied()) + 1.0, plottracer_core::algorithms::find_lines::geom::js::max_of(coords.iter().copied()) + 1.0))
    }

    /// Half a pixel, in the band frame a tuple's position is told in, at its first point.
    fn category_half_step(&self, d: &Dataset, t: &[Option<i64>]) -> Option<f64> {
        let p = d.get_pixel(t.iter().flatten().next().copied()?)?;
        let at = |x: f64, y: f64| self.category_axis.band_coordinate_at(CategoryAxisPoint { x, y });
        let here = at(p.x, p.y)?;
        let (dx, dy) = (at(p.x + 1.0, p.y)?, at(p.x, p.y + 1.0)?);
        Some(0.5 * plottracer_core::model::math_functions::js::hypot(dx - here, dy - here))
    }

    fn stack_base_opt(&self, tuple_index: usize, di: usize) -> Option<f64> {
        (self.config.id == "stacked").then(|| self.stack_base_for(tuple_index as i64, di))
    }

    /// Every tuple of a series (the active one when None) with its points, reading, derived value and interval.
    pub fn get_tuple_rows(&self, dataset_index: Option<usize>) -> Vec<TupleRow> {
        let d = self.dataset_at(dataset_index);
        let di = dataset_index.unwrap_or(self.active_dataset_index);
        let own = Self::own_slots(d);
        d.tuples_snapshot()
            .iter()
            .enumerate()
            .map(|(ti, t)| {
                let empty = Vec::new();
                let t = t.as_ref().unwrap_or(&empty);
                let points = self.tuple_views(d, t);
                let apex = self.get_sector_apex(ti as i64, dataset_index);
                let stack_base = self.stack_base_opt(ti, di);
                let (cells, derived, interval) = match self.axes_any() {
                    None => (Vec::new(), None, None),
                    Some(axes) => (
                        crate::value_columns::value_cells(&self.config, &points, axes, Some(&own), apex, stack_base),
                        self.config.derived_tuple_value.as_ref().and_then(|_| {
                            self.config.derived_compute(&points, axes, &crate::axes_type_configs::TupleContext { apex, stack_base })
                        }),
                        self.config.derived_interval(&points, axes).flatten(),
                    ),
                };
                let printed = self.printed_value(d, t);
                let mut cells = cells;
                if let (Some(cell), true) = (cells.last_mut(), printed.is_some()) {
                    *cell = printed;
                }
                let derived = printed.or(derived);
                TupleRow {
                    as_printed: printed.is_some(),
                    tuple_index: ti,
                    label: self.get_tuple_label(ti as i64, dataset_index),
                    points,
                    position: self.category_position_of_tuple(d, ti as i64),
                    position_frame: "declared",
                    position_span: self.tuple_position_span(d, t),
                    position_half_step: self.category_half_step(d, t),
                    cells,
                    derived,
                    interval,
                }
            })
            .collect()
    }

    /// The spider's table: one column per profile (tuple) of every series, one row per spoke, values projected on
    /// their spoke. A series with no tuples still has one (empty) column.
    pub fn get_spider_table(&self) -> SpiderTable {
        let Some(AnyAxes::Spider(spider)) = self.axes_any().filter(|_| self.config.axes_kind.as_str() == "spider") else {
            return SpiderTable::default();
        };
        let spokes = spider.get_spokes();
        let axis_names: Vec<String> = (0..spokes.len()).map(|i| spider.get_spoke_label(i)).collect();
        let axis_raw_names: Vec<String> = spokes.iter().map(|s| s.name.clone()).collect();
        let mut columns = Vec::new();
        for (si, d) in self.datasets.iter().enumerate() {
            let tuples: Vec<Vec<Option<i64>>> = d.tuples_snapshot().iter().map(|t| t.clone().unwrap_or_default()).collect();
            let profiles = if tuples.is_empty() { vec![Vec::new()] } else { tuples };
            let supplied_dims = self.get_supplied_dims_for(si as i64);
            for (pi, t) in profiles.iter().enumerate() {
                let point_indices: Vec<Option<i64>> = (0..axis_names.len()).map(|a| slot_of(t, a as i64)).collect();
                let values = point_indices
                    .iter()
                    .enumerate()
                    .map(|(a, ix)| {
                        let p = d.get_pixel((*ix)?)?;
                        spider.project_on_spoke(a, p.x, p.y).map(|pr| pr.value)
                    })
                    .collect();
                columns.push(SpiderColumn {
                    series_index: si,
                    series_name: d.name.clone(),
                    profile_index: pi,
                    label: if profiles.len() > 1 { format!("{} \u{b7} {}", d.name, pi + 1) } else { d.name.clone() },
                    values,
                    supplied: point_indices.iter().map(|ix| ix.is_some_and(|ix| supplied_dims.get(ix as usize).is_some_and(|s| !s.is_empty()))).collect(),
                    point_indices,
                });
            }
        }
        SpiderTable { axis_names, axis_raw_names, columns }
    }

    /// The notice for a file whose series have different shapes (layers), or None.
    pub fn get_layered_notice(&self) -> Option<&'static str> {
        // the outliers of a box plot are part of its boxes
        let shapes: Vec<crate::layered_series::SeriesShape> =
            self.datasets.iter().enumerate().filter(|(i, _)| self.config.id != "boxplot" || !self.holds_outliers(*i)).map(|(_, d)| crate::layered_series::SeriesShape { name: d.name.clone(), slots: d.get_slot_names().to_vec() }).collect();
        crate::layered_series::layered_notice(&shapes)
    }

    /// The bar family's table: one row per declared category, one column group per series, each category holding
    /// the tuple captured in its band.
    pub fn get_bar_category_table(&self) -> BarCategoryTable {
        let Some(axes) = self.axes_any().filter(|_| self.uses_category_axis(self.get_dataset())) else { return BarCategoryTable::default() };
        let categories = self.category_axis.get_categories().to_vec();
        let category_names: Vec<String> = categories.iter().enumerate().map(|(i, n)| if n.is_empty() { format!("Category {}", i + 1) } else { n.clone() }).collect();
        let derive = self.config.derived_tuple_value.as_ref();
        let mut crowded = Vec::new();
        let mut advisory = Vec::new();
        let mut columns = Vec::new();
        for (si, d) in self.datasets.iter().enumerate() {
            let own = Self::own_slots(d);
            let names = crate::value_columns::value_column_names(&self.config, &own, Some(axes));
            let derived_at = derive.and_then(|dv| names.iter().position(|n| n == dv.label));
            let tuples = d.tuples_snapshot();
            let mut tuple_for: HashMap<usize, usize> = HashMap::new();
            let outlying = self.holds_outliers(si);
            let mut outliers = vec![Vec::new(); if outlying { categories.len() } else { 0 }];
            for ti in 0..tuples.len() {
                let Some(idx) = self.category_index_of_tuple(d, ti as i64) else { continue };
                if outlying {
                    let p = tuples[ti].iter().flatten().flatten().next().and_then(|p| d.get_pixel(*p));
                    outliers[idx].extend(p.and_then(|p| self.read0(p.x, p.y)));
                }
                if tuple_for.contains_key(&idx) {
                    if outlying {
                        continue;
                    }
                    crowded.push((si, idx, ti));
                    continue;
                }
                tuple_for.insert(idx, ti);
            }
            let (mut cells, mut supplied, mut tuple_indices, mut printed) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for ci in 0..categories.len() {
                let Some(&ti) = tuple_for.get(&ci) else {
                    printed.push(false);
                    cells.push(vec![None; names.len()]);
                    supplied.push(vec![false; names.len()]);
                    tuple_indices.push(None);
                    continue;
                };
                let empty = Vec::new();
                let t = tuples[ti].as_ref().unwrap_or(&empty);
                let points = self.tuple_views(d, t);
                let mut row = crate::value_columns::value_cells(&self.config, &points, axes, Some(&own), self.get_sector_apex(ti as i64, Some(si)), self.stack_base_opt(ti, si));
                let as_printed = self.printed_value(d, t);
                if let (Some(cell), true) = (row.last_mut(), as_printed.is_some()) {
                    *cell = as_printed;
                }
                printed.push(as_printed.is_some());
                cells.push(row);
                supplied.push(
                    (0..names.len())
                        .map(|col| self.value_point_index_for(ti as i64, col as i64, Some(si)).is_some_and(|at| !self.supplied_dims_at(si, at).is_empty()))
                        .collect(),
                );
                tuple_indices.push(Some(ti));
                if let Some(Some(kind)) = self.config.derived_advisory(&points, axes) {
                    advisory.push(((si, ci, ti), kind));
                }
            }
            outliers.iter_mut().for_each(|o: &mut Vec<f64>| o.sort_by(f64::total_cmp));
            columns.push(BarCategoryColumn { outliers, printed, series_index: si, series_name: d.name.clone(), value_columns: names, derived_column_index: derived_at, cells, supplied, tuple_indices });
        }
        let active = columns.get(self.active_dataset_index).or(columns.first());
        BarCategoryTable {
            category_names,
            category_raw_names: categories,
            value_columns: active.map(|c| c.value_columns.clone()).unwrap_or_default(),
            derived_column_index: active.and_then(|c| c.derived_column_index),
            columns,
            advisory,
            crowded,
        }
    }

    /// Which pixel a tuple's value column reads: the slot itself on a reshaped or plain tuple; a span's Min/Max by
    /// value; a bar's near/far end by the baseline.
    pub fn value_point_index_for(&self, tuple_index: i64, column_index: i64, dataset_index: Option<usize>) -> Option<i64> {
        let di = dataset_index.unwrap_or(self.active_dataset_index);
        let d = self.datasets.get(di)?;
        let t = tuple_at(d, tuple_index)?;
        let axes = self.axes_any()?;
        let columns = self.get_value_columns(Some(di));
        if column_index < 0 || column_index as usize >= columns.len() {
            return None;
        }
        let indices: Vec<i64> = t.iter().flatten().copied().collect();
        if indices.is_empty() {
            return None;
        }
        if crate::value_columns::is_reshaped(&self.config, &Self::own_slots(d)) || (self.config.interval_slots.is_none() && self.config.derived_tuple_value.is_none()) {
            return slot_of(t, column_index);
        }
        if indices.len() < 2 {
            return None;
        }
        let value_of = |i: i64| d.get_pixel(i).and_then(|p| axes.pixel_to_data(p.x, p.y).first().copied()).unwrap_or(f64::NAN);
        let (a, b) = (indices[0], indices[1]);
        if self.config.interval_slots.is_some() {
            let (lo, hi) = if value_of(a) <= value_of(b) { (a, b) } else { (b, a) };
            return Some(if column_index == 0 { lo } else { hi });
        }
        let baseline = self.bar_axes().map_or(0.0, |b| b.get_baseline_value());
        let near_is_a = plottracer_core::model::bar_interval::near_end_is_first(value_of(a), value_of(b), baseline);
        let (near, far) = if near_is_a { (a, b) } else { (b, a) };
        Some(if columns.len() > 1 && column_index == 0 { near } else { far })
    }

    pub fn rename_category(&mut self, category_index: f64, name: &str) -> bool {
        self.category_axis.rename_category(category_index, name.to_string())
    }

    /// A histogram's bins from its corner tuples.
    pub fn get_histogram_bins(&self) -> Vec<Option<plottracer_core::algorithms::histogram::HistogramBin>> {
        if self.config.id != "histogram" || self.axes.is_none() {
            return Vec::new();
        }
        use plottracer_core::algorithms::histogram::{bins_from_corners, BinCorner};
        let corners: Vec<Vec<Option<BinCorner>>> = self
            .get_tuple_rows(None)
            .iter()
            .map(|r| {
                r.points
                    .iter()
                    .map(|p| p.as_ref().and_then(|p| p.data.as_ref()).map(|d| BinCorner { x: d.first().copied().unwrap_or(f64::NAN), y: d.get(1).copied().unwrap_or(f64::NAN) }))
                    .collect()
            })
            .collect();
        bins_from_corners(&corners)
    }

    /// Whether this type's points have a width that counts.
    pub fn records_bubbles(&self) -> bool {
        self.config.id == "bubble"
    }

    pub fn get_size_key(&self) -> &[KeyBubble] {
        &self.size_key
    }

    /// Only circles with a place and a width.
    pub fn set_size_key(&mut self, key: &[KeyBubble]) {
        self.size_key = key.iter().filter(|k| [k.x, k.y, k.diameter].iter().all(|v| v.is_finite()) && k.diameter > 0.0).copied().collect();
        self.size_key.sort_by(|a, b| a.diameter.total_cmp(&b.diameter));
    }

    /// What the size key makes of a diameter; None without a key.
    pub fn size_scale(&self) -> Option<crate::bubbles::SizeScale> {
        self.records_bubbles().then(|| crate::bubbles::size_scale(&self.size_key)).flatten()
    }

    /// How wide a point's bubble was measured, in pixels.
    pub fn bubble_diameter(&self, series: i64, point: i64) -> Option<f64> {
        crate::bubbles::diameter_of(&self.entry_at(series)?.get_pixel(point)?.metadata)
    }

    /// A bubble into the active series; without a diameter it is a point alone.
    pub fn add_bubble(&mut self, x: f64, y: f64, diameter: Option<f64>, color: Option<[f64; 3]>) -> DataPointClickResult {
        if self.axes.is_none() {
            return DataPointClickResult::Ignored;
        }
        let mut m = crate::bubbles::with_diameter(&Default::default(), diameter);
        if let Some(c) = color {
            m = crate::bubbles::with_color(&m, c);
        }
        self.datasets[self.active_dataset_index].add_pixel(x, y, m);
        DataPointClickResult::PointAdded
    }

    pub fn set_bubble_diameter(&mut self, point: i64, diameter: f64) -> bool {
        let d = &mut self.datasets[self.active_dataset_index];
        let Some(m) = d.get_pixel(point).map(|p| p.metadata.clone()).filter(|_| diameter.is_finite() && diameter > 0.0) else { return false };
        d.set_point_metadata(point, crate::bubbles::with_diameter(&m, Some(diameter)));
        true
    }

    /// A size typed for a bubble: it becomes as wide as the key says that size is drawn.
    pub fn set_bubble_size(&mut self, point: i64, size: f64) -> bool {
        self.size_scale().and_then(|s| s.diameter(size)).is_some_and(|d| self.set_bubble_diameter(point, d))
    }

    // ---------------------------------------------------------------- names on an axis, and color as a value

    /// How many names stand along X (0) or Y (1); None for an axis of numbers, and before Calibrate.
    pub fn names_along(&self, axis: usize) -> Option<usize> {
        let meta = self.axes_any().filter(|_| self.records_bubbles())?.as_axes().get_metadata();
        // a file can say anything: no more names than a picture has room for
        meta.get(["bubbleXNames", "bubbleYNames"][axis])?.as_str()?.parse().ok().filter(|n| (2..=20_000).contains(n))
    }

    /// Which name a place along an axis of names stands at, from 0; past the ends, the first or the last.
    pub fn name_place(&self, axis: usize, value: f64) -> Option<usize> {
        let n = self.names_along(axis)?;
        value.is_finite().then(|| (value.round().max(1.0) as usize).min(n) - 1)
    }

    pub fn axis_name(&self, axis: usize, index: usize) -> &str {
        self.axis_names[axis].get(index).map_or("", String::as_str)
    }

    /// False where the axis has no such place.
    pub fn set_axis_name(&mut self, axis: usize, index: usize, name: &str) -> bool {
        if self.names_along(axis).is_none_or(|n| index >= n) {
            return false;
        }
        let names = &mut self.axis_names[axis];
        if names.len() <= index {
            names.resize(index + 1, String::new());
        }
        names[index] = name.to_string();
        true
    }

    pub fn get_axis_names(&self) -> &[Vec<String>; 2] {
        &self.axis_names
    }

    pub fn set_axis_names(&mut self, names: &[Vec<String>; 2]) {
        self.axis_names = names.clone();
    }

    /// Whether a color stands for a value here, not for a series.
    pub fn color_is_value(&self) -> bool {
        self.records_bubbles() && crate::axes_type_configs::option_bool(&self.option_values, "hasColourKey")
    }

    pub fn color_key(&self) -> Option<&std::sync::Arc<ColorScale>> {
        self.color_key.as_ref()
    }

    pub fn set_color_key(&mut self, key: Option<std::sync::Arc<ColorScale>>) {
        self.color_key = key;
    }

    pub fn bubble_color(&self, series: i64, point: i64) -> Option<[f64; 3]> {
        crate::bubbles::color_of(&self.entry_at(series)?.get_pixel(point)?.metadata)
    }

    pub fn set_bubble_color(&mut self, series: i64, point: i64, color: [f64; 3]) -> bool {
        let Some(m) = self.entry_at(series).and_then(|d| d.get_pixel(point)).map(|p| p.metadata.clone()) else { return false };
        self.datasets[series as usize].set_point_metadata(point, crate::bubbles::with_color(&m, color));
        true
    }

    /// What the color key makes of a bubble's color; None where there is no key, or the color is not on it.
    pub fn bubble_value(&self, series: i64, point: i64) -> Option<crate::bubbles::OnKey> {
        crate::bubbles::value_on_key(self.color_key.as_deref().filter(|_| self.color_is_value())?, self.bubble_color(series, point)?)
    }

    /// A value typed for a bubble: it takes the color the key has there.
    pub fn set_bubble_value(&mut self, point: i64, value: f64) -> bool {
        let key = self.color_key.as_deref().filter(|_| self.color_is_value());
        let Some(c) = key.and_then(|k| crate::bubbles::color_on_key(k, value)) else { return false };
        self.set_bubble_color(self.active_dataset_index as i64, point, c)
    }

    /// The key is drawn in bands: a color on it is worth a range.
    pub fn color_key_has_bands(&self) -> bool {
        self.color_is_value() && self.color_key.as_ref().is_some_and(|k| k.edges.is_some())
    }

    /// The headings of what a bubble's color says.
    pub fn color_value_labels(&self) -> &'static [&'static str] {
        match (self.color_is_value(), self.color_key_has_bands()) {
            (false, _) => &[],
            (true, false) => &["Value"],
            (true, true) => &["Value from", "Value to"],
        }
    }

    /// A bubble as an export writes it: where it stands, its width, its size and its value, as far as each is known.
    pub fn bubble_row(&self, series: i64, point: i64) -> Vec<ExportValue> {
        let (Some(p), Some(axes)) = (self.entry_at(series).and_then(|d| d.get_pixel(point)), self.axes_any()) else { return Vec::new() };
        let mode = PrecisionMode::Auto;
        self.with_size(plottracer_core::model::export_values::value_at_pixel(axes, p, mode, &plottracer_core::model::date_conversion::MonthNames::ENGLISH), series, point, mode)
    }

    /// A row's values with what its width and its color say after them, and names where an axis has names.
    fn with_size(&self, mut values: Vec<ExportValue>, series: i64, point: i64, mode: PrecisionMode) -> Vec<ExportValue> {
        if self.records_bubbles() {
            let d = self.bubble_diameter(series, point);
            let (scale, full) = (self.size_scale(), mode == PrecisionMode::Full);
            values.push(d.map_or(ExportValue::Null, |d| ExportValue::Num(if full { d } else { (d * 10.0).round() / 10.0 })));
            if let Some(s) = scale {
                values.push(d.map_or(ExportValue::Null, |d| ExportValue::Num(if full { s.size(d) } else { s.shown(d) })));
            }
            for axis in 0..2 {
                let ExportValue::Num(v) = values[axis] else { continue };
                if let Some(i) = self.name_place(axis, v) {
                    let name = self.axis_name(axis, i);
                    values[axis] = if name.is_empty() { ExportValue::Num((i + 1) as f64) } else { ExportValue::Text(name.to_string()) };
                }
            }
            use crate::bubbles::OnKey;
            use plottracer_core::model::export_precision::round_to_resolution;
            let said = self.bubble_value(series, point);
            let labels = self.color_value_labels().len();
            values.extend(match said {
                Some(OnKey::Value(v, half)) if labels == 1 => vec![ExportValue::Num(if full { v } else { round_to_resolution(v, half) })],
                Some(OnKey::Band(low, high)) if labels == 2 => vec![ExportValue::Num(low), ExportValue::Num(high)],
                _ => vec![ExportValue::Null; labels],
            });
        }
        values
    }

    /// The whole tiles of every series of a mosaic, in the columns (or rows) they stand in.
    pub fn get_mosaic(&self) -> crate::mosaic::Mosaic {
        if self.config.id != "mosaic" || self.axes.is_none() {
            return Default::default();
        }
        let ordered = |a: f64, b: f64| if a <= b { (a, b) } else { (b, a) };
        let mut tiles = Vec::new();
        for (series, d) in self.datasets.iter().enumerate() {
            for (tuple, t) in d.tuples_snapshot().iter().enumerate() {
                let views = self.tuple_views(d, t.as_deref().unwrap_or(&[]));
                let (Some(Some(a)), Some(Some(b))) = (views.first(), views.get(1)) else { continue };
                let read = |v: &DataPointView, k: usize| v.data.as_ref().and_then(|d| d.get(k).copied()).unwrap_or(f64::NAN);
                let ((x0, x1), (y0, y1)) = (ordered(a.px, b.px), ordered(a.py, b.py));
                let name = t.iter().flatten().flatten().find_map(|&i| tile_name(&d.get_pixel(i)?.metadata));
                tiles.push(crate::mosaic::Tile { series, tuple, px: [x0, y0, x1, y1], x: ordered(read(a, 0), read(b, 0)), y: ordered(read(a, 1), read(b, 1)), name });
            }
        }
        crate::mosaic::arrange(&tiles)
    }

    /// Names a mosaic's column or row. The name is kept by its tiles, so it stays theirs when others are added or taken
    /// away.
    pub fn name_mosaic_strip(&mut self, index: usize, name: &str) {
        let Some(strip) = self.get_mosaic().strips.into_iter().nth(index) else { return };
        for t in strip.tiles {
            let d = &mut self.datasets[t.series];
            let corners: Vec<i64> = d.tuple_points(t.tuple as i64).into_iter().flatten().flatten().copied().collect();
            for i in corners {
                let mut m = match d.get_pixel(i).map(|p| p.metadata.clone()) {
                    Some(plottracer_core::model::dataset::PixelMetadata::Map(m)) => m,
                    _ => serde_json::Map::new(),
                };
                if name.is_empty() {
                    m.shift_remove(TILE_NAME_KEY);
                } else {
                    m.insert(TILE_NAME_KEY.into(), serde_json::Value::from(name));
                }
                d.set_point_metadata(i, if m.is_empty() { plottracer_core::model::dataset::PixelMetadata::default() } else { plottracer_core::model::dataset::PixelMetadata::Map(m) });
            }
        }
    }

    fn bar_orientation(&self) -> Option<crate::box_plot_glyph::BoxPlotOrientation> {
        use crate::box_plot_glyph::BoxPlotOrientation;
        use plottracer_core::model::axes::bar::OrientationAxes;
        let b = self.bar_axes()?;
        Some(if b.orientation_from_clicks().axes == OrientationAxes::Y { BoxPlotOrientation::Vertical } else { BoxPlotOrientation::Horizontal })
    }

    /// The active series' complete box plots as glyphs.
    pub fn get_box_plot_glyphs(&self) -> Vec<Vec<crate::box_plot_glyph::BoxPlotGlyphSegment>> {
        use crate::histogram_glyph::Point2D as G;
        if self.axes.is_none() || self.config.axes_kind.as_str() != "bar" {
            return Vec::new();
        }
        let d = self.get_dataset();
        if !slots_are(d.get_slot_names(), &crate::axes_type_configs::BOX_PLOT_SLOTS) {
            return Vec::new();
        }
        let Some(orientation) = self.bar_orientation() else { return Vec::new() };
        let at = |i: i64| d.get_pixel(i).map(|p| G { x: p.x, y: p.y });
        let mut out = Vec::new();
        for t in d.tuples_snapshot().iter().flatten() {
            let ps: Option<Vec<G>> = (0..5).map(|k| slot_of(t, k).and_then(at)).collect();
            let Some(ps) = ps.filter(|_| t.len() >= 5 && t.iter().all(Option::is_some)) else { continue };
            out.push(crate::box_plot_glyph::compute_box_plot_glyph(
                &crate::box_plot_glyph::BoxPlotPoints { min: ps[0], q1: ps[1], median: ps[2], q3: ps[3], max: ps[4] },
                orientation,
            ));
        }
        out
    }

    /// The active series' complete candles as glyphs.
    pub fn get_candlestick_glyphs(&self) -> Vec<crate::candlestick_glyph::CandlestickGlyph> {
        use crate::histogram_glyph::Point2D as G;
        if self.axes.is_none() || self.config.axes_kind.as_str() != "bar" {
            return Vec::new();
        }
        let d = self.get_dataset();
        if !slots_are(&Self::own_slots(d), &crate::axes_type_configs::CANDLESTICK_SLOTS) {
            return Vec::new();
        }
        let Some(orientation) = self.bar_orientation() else { return Vec::new() };
        let at = |i: i64| d.get_pixel(i).map(|p| G { x: p.x, y: p.y });
        let mut out = Vec::new();
        for t in d.tuples_snapshot().iter().flatten() {
            let (Some(low), Some(open), Some(close), Some(high)) = (slot_of(t, 0).and_then(at), slot_of(t, 1).and_then(at), slot_of(t, 2).and_then(at), slot_of(t, 3).and_then(at)) else {
                continue;
            };
            out.push(crate::candlestick_glyph::compute_candlestick_glyph(&crate::candlestick_glyph::CandlestickPoints { open, high, low, close }, orientation));
        }
        out
    }

    /// Sets which way a candle went by swapping its Open and Close; false when nothing changed.
    pub fn set_candle_rising(&mut self, tuple_index: i64, rising: bool) -> bool {
        if self.config.axes_kind.as_str() != "bar" {
            return false;
        }
        let d = self.get_dataset();
        if !slots_are(&Self::own_slots(d), &crate::axes_type_configs::CANDLESTICK_SLOTS) {
            return false;
        }
        let Some(t) = tuple_at(d, tuple_index) else { return false };
        let (Some(open), Some(close)) = (slot_of(t, 1), slot_of(t, 2)) else { return false };
        // one whose Open and Close are the same went neither way, and exchanging them would never settle
        if self.candle_rises(open, close).is_none_or(|r| r == rising) {
            return false;
        }
        self.get_dataset_mut().swap_tuple_slots(tuple_index, 1, 2);
        true
    }

    fn candle_rises(&self, open: i64, close: i64) -> Option<bool> {
        let d = self.get_dataset();
        let (o, c) = (d.get_pixel(open)?, d.get_pixel(close)?);
        let (ov, cv) = (self.read0(o.x, o.y)?, self.read0(c.x, c.y)?);
        (ov.is_finite() && cv.is_finite() && cv != ov).then_some(cv > ov)
    }

    pub fn set_candles_flipped(&mut self, flipped: bool) -> bool {
        match self.axes.as_mut().map(|a| &mut a.axes) {
            Some(AnyAxes::Bar(b)) => {
                b.set_candles_flipped(flipped);
                true
            }
            _ => false,
        }
    }

    pub fn candles_flipped(&self) -> bool {
        self.bar_axes().is_some_and(|b| b.candles_flipped())
    }

    /// Every series' points for the canvas, read through the axes when calibrated.
    pub fn get_all_datasets_data(&self) -> Vec<DatasetPointsView> {
        self.datasets
            .iter()
            .enumerate()
            .map(|(i, d)| DatasetPointsView {
                index: i,
                color: rgb_of(&d.color_rgb),
                active: i == self.active_dataset_index,
                points: d.all_points().iter().map(|p| PointView { px: p.x, py: p.y, data: self.axes_any().map(|a| a.pixel_to_data(p.x, p.y)) }).collect(),
                roles: self.get_data_point_roles_for(i as i64),
            })
            .collect()
    }

    fn any_point_labels(&self) -> bool {
        (0..self.datasets.len()).any(|i| self.get_point_labels(i as i64).iter().any(|l| !l.is_empty()))
    }

    /// The export's column headings.
    pub fn get_export_fields(&self) -> Vec<String> {
        if self.config.marks_categories() {
            return if self.any_point_labels() { vec!["Position".into(), "Category".into(), "Value".into()] } else { vec!["Position".into(), "Value".into()] };
        }
        if self.config.axes_kind.as_str() == "spider" {
            return vec!["Axis".into(), "Name".into(), "Value".into()];
        }
        match self.axes_any() {
            Some(a) => plottracer_core::model::export_values::export_labels_for(a),
            None => self.config.value_labels.iter().map(|s| s.to_string()).collect(),
        }
        .into_iter()
        .chain(self.records_bubbles().then(|| "Diameter (px)".to_string()))
        .chain(self.size_scale().map(|_| "Size".to_string()))
        .chain(self.color_value_labels().iter().map(|l| l.to_string()))
        .collect()
    }

    /// The table's value headings: the axes' last `data_dim` labels.
    pub fn get_table_value_labels(&self) -> Vec<String> {
        if self.config.marks_categories() {
            return vec!["Value".into()];
        }
        match self.axes_any() {
            None => self.config.value_labels.iter().map(|s| s.to_string()).collect(),
            Some(a) => {
                let l = plottracer_core::model::export_values::export_labels_for(a);
                l[l.len().saturating_sub(self.config.data_dim)..].to_vec()
            }
        }
    }

    /// Per value heading, the date format a date axis reads in, else None.
    pub fn get_table_date_formats(&self) -> Vec<Option<String>> {
        if self.config.marks_categories() {
            return vec![None];
        }
        let Some(a) = self.axes_any() else { return self.config.value_labels.iter().map(|_| None).collect() };
        let l = plottracer_core::model::export_values::export_labels_for(a);
        let all: Vec<Option<String>> = (0..l.len())
            .map(|i| match a {
                AnyAxes::XY(x) if x.is_date(i) => x.typed_date_format(i),
                AnyAxes::CircularChartRecorder(r) if r.is_date(i) => r.typed_date_format(i).map(str::to_string),
                _ => None,
            })
            .collect();
        all[all.len().saturating_sub(self.config.data_dim)..].to_vec()
    }

    pub fn get_export_shape(&self) -> crate::axes_type_configs::ExportShape {
        use crate::axes_type_configs::ExportShape;
        if let Some(s) = self.config.export_shape {
            return s;
        }
        if self.records_shapes() && self.datasets.iter().any(|d| crate::shapes::shape_of(d) != crate::shapes::ShapeKind::Points) {
            return ExportShape::Shapes;
        }
        if self.has_slots() && self.config.tuple_members != Some(crate::axes_type_configs::TupleMembers::Independent) {
            ExportShape::Tuples
        } else {
            ExportShape::Flat
        }
    }

    /// Whether the record is points (flat, contour or shapes) rather than tuples, bins or a grid.
    pub fn records_points(&self) -> bool {
        use crate::axes_type_configs::ExportShape;
        matches!(self.get_export_shape(), ExportShape::Flat | ExportShape::Contour | ExportShape::Shapes)
    }

    /// One row per DATUM of a series, its cells rounded to half a pixel (unless `Full`); the categorical type
    /// writes its band position (and the category when any is named), the spider its spoke, number and name.
    pub fn get_export_rows(&self, dataset_index: i64, mode: PrecisionMode) -> Vec<ExportRow> {
        use plottracer_core::model::export_precision::{half_pixel_resolution, round_to_resolution};
        let (Some(d), Some(axes)) = (self.entry_at(dataset_index), self.axes_any()) else { return Vec::new() };
        let di = dataset_index as usize;
        let role_at = |i: i64| meta_of(d, i, "role").and_then(Value::as_str).and_then(PointRole::parse);
        let supplied_at = |i: i64, to_field: &dyn Fn(i64) -> Option<i64>| {
            let f: Vec<i64> = self.supplied_dims_at(di, i).into_iter().filter_map(to_field).collect();
            (!f.is_empty()).then_some(f)
        };
        let rounded = |raw: Option<f64>, x: f64, y: f64| -> ExportValue {
            let res = if mode == PrecisionMode::Full { None } else { half_pixel_resolution(axes, x, y).first().copied() };
            match (raw, res) {
                (Some(v), Some(r)) => ExportValue::Num(round_to_resolution(v, r)),
                (Some(v), None) => ExportValue::Num(v),
                (None, _) => ExportValue::Null,
            }
        };
        let rows = self.get_datum_pixel_indices(dataset_index);
        if self.config.marks_categories() {
            let with_category = self.any_point_labels();
            let labels = self.get_point_labels(dataset_index);
            return rows
                .iter()
                .filter_map(|&i| {
                    let p = d.get_pixel(i)?;
                    let value = rounded(axes.pixel_to_data(p.x, p.y).first().copied(), p.x, p.y);
                    let label = labels.get(i as usize).cloned().unwrap_or_default();
                    let position = self.category_axis.band_index_at(CategoryAxisPoint { x: p.x, y: p.y }).map_or(ExportValue::Null, |b| ExportValue::Num((b + 1) as f64));
                    let values = if with_category { vec![position, ExportValue::Text(label), value] } else { vec![position, value] };
                    let last = values.len() as i64 - 1;
                    Some(ExportRow { px: p.x, py: p.y, values, role: role_at(i), supplied: supplied_at(i, &|dm| (dm == 0).then_some(last)) })
                })
                .collect();
        }
        if self.config.axes_kind.as_str() == "spider" {
            let AnyAxes::Spider(spider) = axes else { return Vec::new() };
            let mut spoke_of: HashMap<i64, usize> = HashMap::new();
            for t in d.tuples_snapshot().iter().flatten() {
                for (g, pi) in t.iter().enumerate() {
                    if let Some(pi) = pi {
                        spoke_of.insert(*pi, g);
                    }
                }
            }
            return rows
                .iter()
                .filter_map(|&i| {
                    let p = d.get_pixel(i)?;
                    let role = role_at(i);
                    let Some(&k) = spoke_of.get(&i) else {
                        return Some(ExportRow { px: p.x, py: p.y, values: vec![ExportValue::Null, ExportValue::Text(String::new()), ExportValue::Null], role, supplied: None });
                    };
                    let raw = spider.project_on_spoke(k, p.x, p.y).map(|pr| pr.value);
                    let values = vec![ExportValue::Num((k + 1) as f64), ExportValue::Text(spider.get_spoke_label(k)), rounded(raw, p.x, p.y)];
                    Some(ExportRow { px: p.x, py: p.y, values, role, supplied: supplied_at(i, &|dm| (dm == 0).then_some(2)) })
                })
                .collect();
        }
        let label_column = i64::from(matches!(axes, AnyAxes::Bar(_)));
        rows.iter()
            .filter_map(|&i| {
                let p = d.get_pixel(i)?;
                Some(ExportRow {
                    px: p.x,
                    py: p.y,
                    values: self.with_size(plottracer_core::model::export_values::value_at_pixel(axes, p, mode, &plottracer_core::model::date_conversion::MonthNames::ENGLISH), dataset_index, i, mode),
                    role: role_at(i),
                    supplied: supplied_at(i, &|dm| Some(dm + label_column)),
                })
            })
            .collect()
    }

    /// The lines and circles the calibration so far implies; a spider's live spoke emphasized.
    pub fn get_calibration_preview(&self, live_spoke_index: Option<i64>) -> crate::calibration_preview::CalibrationPreview {
        let steps: Vec<(String, String)> = self.get_steps().iter().map(|s| (s.key.clone(), s.color.to_string())).collect();
        let placed = |k: &str| self.placed.get(k).map(|p| (p.px, p.py));
        let emphasis = match live_spoke_index {
            Some(i) if i >= 0 => Some(format!("spoke{}", i + 1)),
            _ => self.live_spoke_step_key(),
        };
        let mut preview = crate::calibration_preview::calibration_preview(self.config.axes_kind, &steps, &placed, emphasis.as_deref());
        if self.config.axes_kind.as_str() == "pie" && crate::axes_type_configs::option_bool(self.get_options(), "isTilted") {
            let points: Vec<[f64; 2]> = steps.iter().filter_map(|(k, _)| placed(k)).map(|(x, y)| [x, y]).collect();
            let meets = self.global_values.get("meets").and_then(|t| plottracer_core::model::axes::pie::meeting_from_text(t)).unwrap_or_default();
            preview.circles = crate::calibration_preview::tilted_outline(&points, meets);
        }
        preview
    }

    fn live_spoke_step_key(&self) -> Option<String> {
        if self.config.axes_kind.as_str() != "spider" || self.axes.is_none() {
            return None;
        }
        if !self.get_dataset().has_slots() {
            return None;
        }
        Some(format!("spoke{}", self.cursors[self.active_dataset_index].group_index + 1))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Found lines: series Find lines traced, edited as lines
// ---------------------------------------------------------------------------------------------------------------

use crate::line_edits::{LinePoint, LinePointRole};

/// The refusal for cutting, joining or moving a line captured with guide points: its guide points are its record.
pub const GUIDE_LINE_REFUSAL: &str = "This line was captured with guide points - its guide points are its record and the line between them is drawn from them, so it is edited through its guide points (Data extraction \u{25b8} Follow guide points), not cut, joined or moved.";

/// What a piece split off a line inherits: what is true of every part (its level, that Find lines traced it), not
/// what was true of the whole line only (a curve fit, which error series it is, where its label sat).
fn piece_metadata(meta: &Map<String, Value>) -> Map<String, Value> {
    let mut m = meta.clone();
    for k in ["curveFit", "errorRelation", "contourLabelRead"] {
        m.remove(k);
    }
    m
}

fn inside(r: &DataArea, x: f64, y: f64) -> bool {
    x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height
}

/// Dataset identities across removals: each original index's current index, None once removed.
struct Slots(Vec<Option<usize>>);

impl Slots {
    fn removed(&mut self, at: usize) {
        for s in self.0.iter_mut() {
            match *s {
                Some(c) if c == at => *s = None,
                Some(c) if c > at => *s = Some(c - 1),
                _ => {}
            }
        }
    }
}

impl CalibrationSession {
    /// Adds the lines Find lines traced, one series each (the first may reuse an empty active series), marked as
    /// found with a fresh line id and a color no other series has. Returns the series indices.
    pub fn add_found_lines(&mut self, lines: &[Vec<LinePoint>]) -> Vec<usize> {
        if self.axes.is_none() {
            return Vec::new();
        }
        let mut next_id = 1.0
            + plottracer_core::algorithms::find_lines::geom::js::max_of(
                std::iter::once(0.0).chain(self.datasets.iter().map(|d| d.get_metadata().get(FOUND_LINE_ID_KEY).map_or(0.0, js_number_of))),
            );
        let mut created = Vec::new();
        for (k, pts) in lines.iter().enumerate() {
            let active = self.get_dataset();
            let reuse = k == 0 && active.get_count() == 0 && !active.has_slots();
            let idx = if reuse { self.active_dataset_index } else { self.add_dataset(None) };
            let d = &mut self.datasets[idx];
            let mut meta = d.get_metadata();
            meta.insert(FOUND_LINE_KEY.into(), Value::Bool(true));
            meta.insert(FOUND_LINE_ID_KEY.into(), json!(next_id));
            next_id += 1.0;
            d.set_metadata(meta);
            self.write_line_points(idx, pts);
            let others: Vec<[f64; 3]> = self.datasets.iter().enumerate().filter(|(i, _)| *i != idx).map(|(_, d)| rgb_of(&d.color_rgb)).collect();
            self.set_dataset_color(idx, free_series_colour(&others));
            created.push(idx);
        }
        if let Some(&first) = created.first() {
            self.switch_active_dataset(first);
        }
        created
    }

    /// A plain series' points as a line (None for a slotted series or no series).
    pub fn get_line_points(&self, index: i64) -> Option<Vec<LinePoint>> {
        let d = self.entry_at(index)?;
        if d.has_slots() {
            return None;
        }
        Some(
            d.all_points()
                .iter()
                .map(|p| {
                    let meta = match &p.metadata {
                        plottracer_core::model::dataset::PixelMetadata::Map(m) => Some(m.clone()),
                        _ => None,
                    };
                    let role = match meta.as_ref().and_then(|m| m.get("role")).and_then(Value::as_str) {
                        Some("bridged") => Some(LinePointRole::Bridged),
                        Some("shared") => Some(LinePointRole::Shared),
                        _ => None,
                    };
                    LinePoint { x: p.x, y: p.y, role, meta }
                })
                .collect(),
        )
    }

    /// A line captured with guide points (anchors and the samples drawn from them).
    pub fn is_guide_point_line(&self, index: i64) -> bool {
        self.entry_at(index).is_some_and(|d| (0..d.get_count() as i64).any(|i| role_is(d, i, "anchor") || role_is(d, i, "interpolated")))
    }

    pub fn found_line_id(&self, index: i64) -> Option<f64> {
        self.entry_at(index)?.get_metadata().get(FOUND_LINE_ID_KEY)?.as_f64()
    }

    pub fn series_names_for_line(&self, id: f64) -> Vec<String> {
        self.datasets.iter().filter(|d| d.get_metadata().get(FOUND_LINE_ID_KEY).and_then(Value::as_f64) == Some(id)).map(|d| d.name.clone()).collect()
    }

    fn is_found_line(&self, index: usize) -> bool {
        self.datasets.get(index).is_some_and(|d| d.get_metadata().get(FOUND_LINE_KEY) == Some(&Value::Bool(true)))
    }

    /// A line's points anew, as where it was followed past its ends.
    pub fn set_line_points(&mut self, index: usize, pts: &[LinePoint]) {
        if index < self.datasets.len() {
            self.write_line_points(index, pts);
        }
    }

    fn write_line_points(&mut self, index: usize, pts: &[LinePoint]) {
        let d = &mut self.datasets[index];
        let meta = d.get_metadata();
        d.clear_all();
        d.set_metadata(meta);
        for p in pts {
            let mut m = p.meta.clone().unwrap_or_default();
            if let Some(r) = p.role {
                m.insert("role".into(), json!(r.as_str()));
            }
            let md = if m.is_empty() { Default::default() } else { plottracer_core::model::dataset::PixelMetadata::Map(m) };
            d.add_pixel(p.x, p.y, md);
        }
    }

    /// A found line's points become the markers on it, each measured. New in the Rust app.
    pub fn set_line_markers(&mut self, index: usize, markers: &[[f64; 2]]) {
        if self.found_line_id(index as i64).is_none() || markers.is_empty() {
            return;
        }
        let points: Vec<LinePoint> = markers.iter().map(|m| LinePoint { x: m[0], y: m[1], role: None, meta: None }).collect();
        self.write_line_points(index, &points);
    }

    /// Closes a line of at least three points that is not closed yet.
    pub fn close_line(&mut self, index: i64) {
        let Some(pts) = self.get_line_points(index) else { return };
        if pts.len() < 3 || crate::line_edits::is_closed_line(&pts) || self.is_guide_point_line(index) {
            return;
        }
        let mut next = pts.clone();
        next.push(pts[0].clone());
        self.write_line_points(index as usize, &next);
    }

    fn piece_name(&self, index: usize) -> Option<String> {
        if self.has_given_name(index) {
            None
        } else {
            Some(self.datasets[index].name.clone())
        }
    }

    /// A new series for a piece of `src`: its color, its inheritable metadata, its points.
    fn add_piece(&mut self, src: usize, pts: &[LinePoint]) -> usize {
        let name = self.piece_name(src);
        let color = self.datasets[src].color_rgb.clone();
        let meta = piece_metadata(&self.datasets[src].get_metadata());
        let ni = self.add_dataset(name.as_deref());
        let rgb = rgb_of(&color);
        self.datasets[ni].color_rgb = color_from(rgb);
        self.datasets[ni].set_metadata(meta);
        self.write_line_points(ni, pts);
        ni
    }

    /// Cuts a line at a point: an open line in two (the second a new series), a closed one opened there.
    pub fn cut_line_at(&mut self, index: i64, point_index: i64) -> Option<String> {
        let Some(pts) = self.get_line_points(index) else { return Some("Only a line can be cut.".into()) };
        if self.is_guide_point_line(index) {
            return Some(GUIDE_LINE_REFUSAL.into());
        }
        let closed = crate::line_edits::is_closed_line(&pts);
        let parts = crate::line_edits::cut_line(&pts, point_index);
        if parts.len() == 1 && !closed {
            return Some("That is the end of the line - click where the line should be cut.".into());
        }
        let i = index as usize;
        self.write_line_points(i, &parts[0]);
        if parts.len() == 2 {
            let keep = self.active_dataset_index;
            self.add_piece(i, &parts[1]);
            self.switch_active_dataset(keep);
        }
        None
    }

    /// Joins two lines into the lower-indexed series; lines at different levels refuse. A given name gives way to
    /// the other line's typed name.
    pub fn join_lines(&mut self, index: i64, other: i64) -> Option<String> {
        self.join_lines_by(index, other, crate::line_edits::join_lines)
    }

    /// Two pieces of one line that is read along x, by [`crate::line_edits::join_along_x`]. New in the Rust app.
    pub fn join_pieces_along_x(&mut self, index: i64, other: i64) -> Option<String> {
        self.join_lines_by(index, other, crate::line_edits::join_along_x)
    }

    /// The same with the way between them that was followed in the ink.
    pub fn join_pieces_by_way(&mut self, index: i64, other: i64, way: &[[f64; 2]]) -> Option<String> {
        self.join_lines_by(index, other, |a, b| crate::line_edits::join_by_way(a, b, way))
    }

    fn join_lines_by(&mut self, index: i64, other: i64, join: impl Fn(&[LinePoint], &[LinePoint]) -> Vec<LinePoint>) -> Option<String> {
        if index == other {
            return Some("Pick a different line to join with.".into());
        }
        let (Some(a), Some(b)) = (self.get_line_points(index), self.get_line_points(other)) else { return Some("Only lines can be joined.".into()) };
        if self.is_guide_point_line(index) || self.is_guide_point_line(other) {
            return Some(GUIDE_LINE_REFUSAL.into());
        }
        let (la, lb) = (self.get_contour_level(index), self.get_contour_level(other));
        if let (Some(la), Some(lb)) = (la, lb) {
            if la.value != lb.value {
                return Some(format!(
                    "These lines have different levels ({} and {}), so they cannot be one line. Change one of the levels first if one is wrong.",
                    js::number_to_string(la.value),
                    js::number_to_string(lb.value)
                ));
            }
        }
        let (lo, hi) = (index.min(other) as usize, index.max(other) as usize);
        let level = la.or(lb);
        self.write_line_points(lo, &join(&a, &b));
        if let Some(l) = level {
            if self.get_contour_level(lo as i64).is_none() {
                self.set_contour_level(lo as i64, Some(l.value), l.source);
            }
        }
        let carry = (!self.has_given_name(hi) && self.has_given_name(lo)).then(|| self.datasets[hi].name.clone());
        let before = self.datasets.len();
        self.remove_dataset(hi as i64);
        // the kept series sits below the removed one, so its index stands (unless nothing was removed)
        let ni = lo;
        if self.datasets.len() < before || ni < self.datasets.len() {
            if let Some(carry) = carry {
                let old = std::mem::replace(&mut self.datasets[ni].name, carry.clone());
                let mut meta = self.datasets[ni].get_metadata();
                meta.insert(TYPED_NAME_KEY.into(), Value::Bool(true));
                self.datasets[ni].set_metadata(meta);
                retarget_error_relations(&mut self.datasets, &old, &carry);
            }
            self.switch_active_dataset(ni);
        }
        None
    }

    /// Moves points from one line to another, each inserted where it fits; returns how many moved.
    pub fn move_points_to_line(&mut self, from: i64, point_indices: &[i64], to: i64) -> usize {
        if from == to {
            return 0;
        }
        let (Some(src), Some(dst)) = (self.get_line_points(from), self.get_line_points(to)) else { return 0 };
        if self.is_guide_point_line(from) || self.is_guide_point_line(to) {
            return 0;
        }
        let pick: std::collections::HashSet<i64> = point_indices.iter().copied().filter(|&i| i >= 0 && (i as usize) < src.len()).collect();
        if pick.is_empty() {
            return 0;
        }
        let moving: Vec<LinePoint> = src.iter().enumerate().filter(|(i, _)| pick.contains(&(*i as i64))).map(|(_, p)| p.clone()).collect();
        let mut next = dst;
        for p in &moving {
            let at = crate::line_edits::insertion_index(&next, p.x, p.y);
            next.insert(at, p.clone());
        }
        let rest: Vec<LinePoint> = src.iter().enumerate().filter(|(i, _)| !pick.contains(&(*i as i64))).map(|(_, p)| p.clone()).collect();
        self.write_line_points(from as usize, &rest);
        self.write_line_points(to as usize, &next);
        moving.len()
    }

    /// The Eraser on lines: removes every line point inside the rectangle.
    pub fn erase_lines_in_rect(&mut self, rect: DataArea) -> usize {
        // a ring's closing repeat is its first point, so a rectangle takes both or neither: never the refusal
        self.remove_line_points_where(&|_, _, p| inside(&rect, p.x, p.y), None).unwrap_or(0)
    }

    /// The Eraser on everything: a slotted or error-linked series loses its points through the ordinary removal
    /// (whole tuples, caps with their datum); plain series lose their line points. Returns how many pixels went.
    pub fn erase_in_rect(&mut self, rect: DataArea) -> usize {
        let total = |s: &Self| s.datasets.iter().map(Dataset::get_count).sum::<usize>();
        let before = total(self);
        let linked = |s: &Self, d: &Dataset| {
            d.has_slots() || (s.axes.is_some() && (crate::error_relation::get_error_relation(d).is_some() || crate::error_relation::has_error_series(&s.datasets, &d.name)))
        };
        let keep = self.active_dataset_index;
        for index in 0..self.datasets.len() {
            if index >= self.datasets.len() || !linked(self, &self.datasets[index]) || self.is_guide_point_line(index as i64) {
                continue;
            }
            let hits: Vec<i64> = self.datasets[index].all_points().iter().enumerate().filter(|(_, p)| inside(&rect, p.x, p.y)).map(|(i, _)| i as i64).collect();
            if hits.is_empty() {
                continue;
            }
            self.switch_active_dataset(index);
            self.remove_data_points(&hits);
        }
        let ai = if keep < self.datasets.len() { keep } else { self.active_dataset_index.min(self.datasets.len() - 1) };
        self.switch_active_dataset(ai);
        let plain: Vec<bool> = self.datasets.iter().map(|d| !linked(self, d)).collect();
        // as in erase_lines_in_rect, a rectangle cannot take a ring's closing repeat alone
        let _ = self.remove_line_points_where(&|_, _, p| inside(&rect, p.x, p.y), Some(&plain));
        before - total(self)
    }

    /// Removes the selected line points, (series, point) pairs. Refused, like the TypeScript's throw, when the
    /// selection holds a found ring's closing repeat and no other point of that ring (series before it in the list
    /// have already been edited, as there).
    pub fn remove_line_points(&mut self, selection: &[(i64, i64)]) -> Result<usize, RingClosingOnly> {
        let pick: std::collections::HashSet<(i64, i64)> = selection.iter().copied().collect();
        self.remove_line_points_where(&|i, k, _| pick.contains(&(i as i64, k as i64)), None)
    }

    /// The one removal for line points. A found line splits where points went (each run a series of its own; a
    /// closed line opens at the first gap); any other line just loses them; a line left empty goes (unless it is
    /// the last series). `only`, by original index, limits which series are touched.
    fn remove_line_points_where(&mut self, remove: &dyn Fn(usize, usize, &LinePoint) -> bool, only: Option<&[bool]>) -> Result<usize, RingClosingOnly> {
        self.remove_line_points_tracked(remove, only).map(|r| r.0)
    }

    /// `remove_line_points_where`, also answering where each original series now is (None once removed).
    fn remove_line_points_tracked(
        &mut self,
        remove: &dyn Fn(usize, usize, &LinePoint) -> bool,
        only: Option<&[bool]>,
    ) -> Result<(usize, Vec<Option<usize>>), RingClosingOnly> {
        let mut removed = 0;
        let n0 = self.datasets.len();
        let mut slots = Slots((0..n0).map(Some).collect());
        let mut keep = Some(self.active_dataset_index);
        for orig in 0..n0 {
            let Some(index) = slots.0[orig] else { continue };
            if only.is_some_and(|o| !o.get(orig).copied().unwrap_or(false)) {
                continue;
            }
            if self.is_guide_point_line(index as i64) {
                continue;
            }
            let Some(pts) = self.get_line_points(index as i64) else { continue };
            let hit: Vec<bool> = pts.iter().enumerate().map(|(k, p)| remove(orig, k, p)).collect();
            let n = hit.iter().filter(|h| **h).count();
            if n == 0 {
                continue;
            }
            removed += n;
            let drop_series = |s: &mut Self, slots: &mut Slots, keep: &mut Option<usize>| {
                s.remove_dataset(index as i64);
                slots.removed(index);
                *keep = match *keep {
                    Some(k) if k == index => None,
                    Some(k) if k > index => Some(k - 1),
                    k => k,
                };
            };
            if !self.is_found_line(index) {
                let rest: Vec<LinePoint> = pts.iter().zip(&hit).filter(|(_, h)| !**h).map(|(p, _)| p.clone()).collect();
                self.write_line_points(index, &rest);
                if rest.is_empty() && self.datasets.len() > 1 {
                    drop_series(self, &mut slots, &mut keep);
                }
                continue;
            }
            let mut seq: Vec<(LinePoint, bool)> = pts.iter().cloned().zip(hit.iter().copied()).collect();
            if crate::line_edits::is_closed_line(&pts) {
                seq.pop();
                let first_gone = seq.iter().position(|q| q.1).map_or(-1, |i| i as i64);
                // only the closing repeat went: the TypeScript reads `seq[-1]` here and throws
                if first_gone < 0 && !seq.is_empty() {
                    return Err(RingClosingOnly);
                }
                let mut start = first_gone;
                while start >= 0 && (start as usize) < seq.len() && seq[start as usize].1 {
                    start += 1;
                }
                // `slice(-1)` of an empty ring
                let st = if start < 0 { seq.len().saturating_sub((-start) as usize) } else { (start as usize).min(seq.len()) };
                let mut rot = seq[st..].to_vec();
                rot.extend_from_slice(&seq[..st]);
                seq = rot;
            }
            let mut runs: Vec<Vec<LinePoint>> = Vec::new();
            let mut run = Vec::new();
            for (p, gone) in seq {
                if gone {
                    if !run.is_empty() {
                        runs.push(std::mem::take(&mut run));
                    }
                } else {
                    run.push(p);
                }
            }
            if !run.is_empty() {
                runs.push(run);
            }
            if runs.is_empty() {
                if self.datasets.len() > 1 {
                    drop_series(self, &mut slots, &mut keep);
                } else {
                    self.write_line_points(index, &[]);
                }
                continue;
            }
            self.write_line_points(index, &runs[0]);
            for part in &runs[1..] {
                self.add_piece(index, part);
            }
        }
        let ai = keep.unwrap_or_else(|| self.active_dataset_index.min(self.datasets.len() - 1));
        self.switch_active_dataset(ai);
        Ok((removed, slots.0))
    }

    /// The line nearest (x, y) within `radius`, by distance to its segments, or -1.
    pub fn line_nearest(&self, x: f64, y: f64, radius: f64) -> i64 {
        use plottracer_core::algorithms::find_lines::geom::js as g;
        let mut best = -1;
        let mut bd = radius;
        for i in 0..self.datasets.len() {
            let Some(pts) = self.get_line_points(i as i64) else { continue };
            for k in 0..pts.len() {
                let a = &pts[k];
                let b = pts.get(k + 1).unwrap_or(a);
                let (vx, vy) = (b.x - a.x, b.y - a.y);
                let l2 = vx * vx + vy * vy;
                let t = if l2 > 0.0 { g::max(0.0, g::min(1.0, ((x - a.x) * vx + (y - a.y) * vy) / l2)) } else { 0.0 };
                let d = g::hypot(&[a.x + t * vx - x, a.y + t * vy - y]);
                if d < bd {
                    bd = d;
                    best = i as i64;
                }
            }
        }
        best
    }

    /// Moves the selected points of other lines onto line `to`, each inserted where it fits.
    pub fn move_selection_to_line(&mut self, selection: &[(i64, i64)], to: i64) -> Result<usize, RingClosingOnly> {
        if self.entry_at(to).is_none() || self.get_line_points(to).is_none() || self.is_guide_point_line(to) {
            return Ok(0);
        }
        let from: Vec<(i64, i64)> = selection.iter().copied().filter(|&(i, _)| i != to && !self.is_guide_point_line(i)).collect();
        let moving: Vec<LinePoint> = from
            .iter()
            .filter_map(|&(i, k)| self.get_line_points(i).and_then(|p| usize::try_from(k).ok().and_then(|k| p.get(k).cloned())))
            .collect();
        if moving.is_empty() {
            return Ok(0);
        }
        let pick: std::collections::HashSet<(i64, i64)> = from.iter().copied().collect();
        let (_, now) = self.remove_line_points_tracked(&|i, k, _| pick.contains(&(i as i64, k as i64)), None)?;
        let Some(ti) = now.get(to as usize).copied().flatten() else { return Ok(moving.len()) };
        let mut next = self.get_line_points(ti as i64).unwrap_or_default();
        for p in &moving {
            let at = crate::line_edits::insertion_index(&next, p.x, p.y);
            next.insert(at, p.clone());
        }
        self.write_line_points(ti, &next);
        Ok(moving.len())
    }

    /// Found lines a new Find lines may replace: given names and no level a person typed or a label gave.
    pub fn replaceable_found_lines(&self) -> Vec<usize> {
        use crate::contour_level::ContourLevelSource;
        (0..self.datasets.len())
            .filter(|&i| {
                self.is_found_line(i)
                    && self.has_given_name(i)
                    && !self.get_contour_level(i as i64).is_some_and(|l| matches!(l.source, ContourLevelSource::Typed | ContourLevelSource::Label))
            })
            .collect()
    }

    pub fn get_label_read(&self, index: i64) -> Option<crate::contour_label::LabelRead> {
        self.entry_at(index).and_then(crate::contour_label::get_label_read)
    }

    pub fn set_label_read(&mut self, index: i64, read: Option<&crate::contour_label::LabelRead>) {
        if let Some(d) = usize::try_from(index).ok().and_then(|i| self.datasets.get_mut(i)) {
            crate::contour_label::set_label_read(d, read);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Automatic capture into the session: spider traces, detected bars; the category detectors' inputs
// ---------------------------------------------------------------------------------------------------------------

/// What the category-tick detector found along the marked axis.
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryTickDetection {
    /// Along the axis, 0 at the first clicked end and 1 at the second.
    pub positions: Vec<f64>,
    /// The largest departure from a constant pitch, reported and never a refusal (a log axis is uneven on purpose).
    pub evenness: Option<f64>,
    pub pitch: Option<f64>,
    /// How many marks the axis's convention and count require.
    pub expected: usize,
    pub fits: bool,
}

/// The declared category dividers, along the category axis, for the bar detector.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclaredDividers {
    pub dividers: Vec<f64>,
    /// 'x' or 'y'.
    pub category_axis: char,
    pub reversed: bool,
}

/// A pixel line the detector measures from, and how near counts as on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectLine {
    pub at_pixel: f64,
    pub tolerance_px: f64,
}

impl CalibrationSession {
    /// One traced spider profile into the active series: each point snapped onto its spoke and filed into the
    /// cursor's tuple (a new one when the cursor starts one), never over a slot already filled. Returns how many.
    pub fn add_spider_trace_points(&mut self, points: &[Option<(f64, f64)>]) -> usize {
        if self.axes.is_none() || self.config.axes_kind.as_str() != "spider" {
            return 0;
        }
        let ai = self.active_dataset_index;
        if !self.datasets[ai].has_slots() {
            return 0;
        }
        let mut tuple_index = self.cursors[ai].tuple_index;
        let mut added = 0;
        let slots = self.datasets[ai].get_slot_names().len();
        for (g, point) in points.iter().enumerate().take(slots) {
            let Some(point) = point else { continue };
            if let Some(t) = tuple_index {
                if tuple_at(&self.datasets[ai], t).and_then(|tp| slot_of(tp, g as i64)).is_some() {
                    continue;
                }
            }
            let snapped = self.snap_to_spoke(point.0, point.1, g as i64);
            let d = &mut self.datasets[ai];
            let pi = d.add_pixel(snapped.0, snapped.1, Default::default()) as i64;
            let t = match tuple_index {
                Some(t) => t,
                None => {
                    let t = d.tuples_snapshot().len() as i64;
                    d.insert_blank_tuple(t);
                    tuple_index = Some(t);
                    t
                }
            };
            let _ = d.fill_tuple_slot(t, g as i64, pi);
            added += 1;
        }
        let c = self.compute_slot_cursor_for(&self.datasets[ai]);
        self.cursors[ai] = c;
        added
    }

    /// Detected bars (or histogram bins) into the active series, in order along the category axis, each as its two
    /// corners through the ordinary capture. Returns how many boxes were given.
    pub fn add_bar_detect_boxes(&mut self, boxes: &[((f64, f64), (f64, f64))]) -> usize {
        if self.axes.is_none() || self.category_axis_incomplete() {
            return 0;
        }
        let d = self.get_dataset();
        let is_bar = self.captured_as_corners(d);
        let is_bin = self.config.id == "histogram" && Self::own_slots(d).len() == crate::axes_type_configs::HISTOGRAM_SLOTS.len();
        if !is_bar && !is_bin {
            return 0;
        }
        let rotated = self.is_rotated_bar();
        let mut sorted = boxes.to_vec();
        plottracer_core::algorithms::find_lines::geom::js::sort_by(&mut sorted, |a, b| {
            if rotated {
                a.0 .1 + a.1 .1 - (b.0 .1 + b.1 .1)
            } else {
                a.0 .0 + a.1 .0 - (b.0 .0 + b.1 .0)
            }
        });
        for (start, end) in sorted {
            // not through set_slot_cursor: it refuses a histogram, whose half-placed bin then took the first corner found
            let ai = self.active_dataset_index;
            self.cursors[ai] = SlotCursor::FRESH;
            let _ = self.add_data_point(start.0, start.1);
            let _ = self.add_data_point(end.0, if is_bin { start.1 } else { end.1 });
        }
        boxes.len()
    }

    /// The rows of a forest plot found on the picture: each marker a point, and the ends of its interval its error, under
    /// this name. How many were added, and how many of them have an end that is not drawn.
    pub fn add_found_rows(&mut self, rows: &[plottracer_core::algorithms::box_find::FoundBox], error: &str) -> (usize, usize) {
        let ai = self.active_dataset_index;
        if self.axes.is_none() || self.category_axis_incomplete() {
            return (0, 0);
        }
        let rotated = self.is_rotated_bar();
        let (mut added, mut open) = (0, 0);
        for r in rows {
            let across = (r.across.0 + r.across.1) / 2.0;
            let place = |m: f64| if rotated { (m, across) } else { (across, m) };
            let Some(at) = r.marks[2].map(place) else { continue };
            if self.datasets[ai].all_points().iter().any(|q| (q.x - at.0).hypot(q.y - at.1) < 1.5) {
                continue;
            }
            let _ = self.add_data_point(at.0, at.1);
            added += 1;
            let ends = [r.marks[0], r.marks[4]].map(|m| m.map(place));
            for end in ends.into_iter().flatten() {
                let value = |p: (f64, f64)| self.read0(p.0, p.1).unwrap_or(f64::NAN);
                let role = if value(end) >= value(at) { ErrorRole::Upper } else { ErrorRole::Lower };
                let _ = self.place_error_cap(ai as i64, at, end, error, false, true, Some(role));
            }
            open += usize::from(ends.contains(&None));
        }
        (added, open)
    }

    /// Boxes or candles found on the picture, each recorded by its marks; one that is recorded already is left alone.
    /// How many were added, and how many of them have an open mark.
    pub fn add_found_boxes(&mut self, boxes: &[plottracer_core::algorithms::box_find::FoundBox]) -> (usize, usize) {
        let ai = self.active_dataset_index;
        let slots = Self::own_slots(&self.datasets[ai]).len();
        let marks_of: &[usize] = match slots {
            5 => &[0, 1, 2, 3, 4],
            4 => &[0, 1, 3, 4],
            _ => return (0, 0),
        };
        if self.axes.is_none() || self.category_axis_incomplete() {
            return (0, 0);
        }
        let rotated = self.is_rotated_bar();
        let (mut added, mut open) = (0, 0);
        for b in boxes {
            let across = (b.across.0 + b.across.1) / 2.0;
            let place = |m: f64| if rotated { (m, across) } else { (across, m) };
            let mut marks: Vec<Option<(f64, f64)>> = marks_of.iter().map(|&k| b.marks[k].map(place)).collect();
            let there = |p: &(f64, f64)| self.datasets[ai].all_points().iter().any(|q| (q.x - p.0).hypot(q.y - p.1) < 1.5);
            if marks.iter().flatten().all(there) {
                continue;
            }
            // from the lowest value to the highest, whichever way the axis runs
            let value = |p: Option<(f64, f64)>| p.and_then(|p| self.read0(p.0, p.1));
            if let (Some(first), Some(last)) = (value(marks[0]), value(marks[slots - 1])) {
                if first > last {
                    marks.reverse();
                }
            }
            self.cursors[ai] = SlotCursor::FRESH;
            let mut tuple = None;
            for (g, p) in marks.iter().enumerate() {
                let Some(p) = p else { continue };
                self.cursors[ai] = SlotCursor { tuple_index: tuple, group_index: g as i64 };
                let _ = self.add_data_point(p.0, p.1);
                tuple = tuple.or(Some(self.datasets[ai].tuples_snapshot().len() as i64 - 1));
            }
            self.cursors[ai] = SlotCursor::FRESH;
            added += 1;
            open += usize::from(marks.contains(&None));
        }
        (added, open)
    }

    /// Whether a series holds the points beyond the whiskers of another's boxes.
    pub fn holds_outliers(&self, index: usize) -> bool {
        self.datasets.get(index).is_some_and(|d| slots_are(&Self::own_slots(d), &crate::axes_type_configs::OUTLIER_SLOTS))
    }

    /// The series the outliers of `boxes` go to: the one named for it, made where there is none. It becomes the active
    /// one. None for a type without outliers.
    pub fn outliers_of(&mut self, boxes: usize) -> Option<usize> {
        if self.config.id != "boxplot" || self.holds_outliers(boxes) {
            return None;
        }
        let (name, color) = (format!("{} outliers", self.datasets.get(boxes)?.name), self.datasets[boxes].color_rgb.clone());
        if let Some(i) = (0..self.datasets.len()).find(|&i| self.holds_outliers(i) && self.datasets[i].name == name) {
            self.set_active_dataset(i as i64);
            return Some(i);
        }
        let i = self.add_dataset(Some(&name));
        self.set_slot_names(crate::axes_type_configs::OUTLIER_SLOTS.map(String::from).to_vec());
        self.datasets[i].color_rgb = color;
        Some(i)
    }

    /// The outliers of a series take its new name with it.
    fn outliers_follow(&mut self, old: &str, new: &str) {
        let of = format!("{old} outliers");
        if let Some(i) = (0..self.datasets.len()).find(|&i| self.holds_outliers(i) && self.datasets[i].name == of) {
            let others: Vec<&str> = self.datasets.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, d)| d.name.as_str()).collect();
            self.datasets[i].name = unique_dataset_name(&format!("{new} outliers"), &others);
        }
    }

    /// The series that holds the outliers of these boxes, where there is one.
    pub fn outliers_series(&self, boxes: usize) -> Option<usize> {
        (0..self.datasets.len()).find(|&i| self.boxes_of(i) == Some(boxes))
    }

    /// The series whose boxes these outliers belong to.
    pub fn boxes_of(&self, outliers: usize) -> Option<usize> {
        let name = self.datasets.get(outliers).filter(|_| self.holds_outliers(outliers))?.name.strip_suffix(" outliers")?;
        self.datasets.iter().position(|d| d.name == name)
    }

    /// Records the points found beyond the whiskers of a series' boxes. That series stays the active one.
    pub fn add_found_outliers(&mut self, at: &[(f64, f64)]) -> usize {
        let boxes = self.active_dataset_index;
        if at.is_empty() || self.axes.is_none() || self.category_axis_incomplete() {
            return 0;
        }
        let Some(i) = self.outliers_of(boxes) else { return 0 };
        let mut added = 0;
        for p in at {
            if !self.datasets[i].all_points().iter().any(|q| (q.x - p.0).hypot(q.y - p.1) < 1.0) {
                self.cursors[i] = SlotCursor::FRESH;
                added += usize::from(self.add_data_point(p.0, p.1).is_ok());
            }
        }
        self.cursors[i] = SlotCursor::FRESH;
        self.set_active_dataset(boxes as i64);
        added
    }

    /// Looks for the figure's own tick marks along the marked category axis.
    pub fn detect_category_ticks(&self, image: &plottracer_core::algorithms::sample_pixel::PixelSource) -> Option<CategoryTickDetection> {
        use plottracer_core::algorithms::axis_ticks::{find_axis_ticks, DetectTicksOptions, Point2D as T};
        let edges = *self.category_axis.get_axis_edges()?;
        if !self.supports_category_ticks() {
            return None;
        }
        let out = crate::category_tick_overlay::outward_normal(&edges)?;
        let found = find_axis_ticks(image, T { x: edges[0].x, y: edges[0].y }, T { x: edges[1].x, y: edges[1].y }, T { x: out.x, y: out.y }, &DetectTicksOptions::default());
        let expected = plottracer_core::model::banded_axis::tick_count_for(self.category_axis.get_convention(), self.category_axis.get_category_count() as f64);
        Some(CategoryTickDetection {
            positions: found.result.candidates.iter().map(|c| c.position).collect(),
            evenness: found.result.evenness,
            pitch: found.result.pitch,
            expected,
            fits: found.result.candidates.len() == expected,
        })
    }

    /// The declared dividers along the category axis (sorted), which axis that is, and whether the categories run
    /// against it.
    pub fn category_dividers_for_detect(&self) -> Option<DeclaredDividers> {
        if !self.supports_category_ticks() {
            return None;
        }
        let edges = self.category_axis.get_axis_edges()?;
        let horizontal = (edges[1].x - edges[0].x).abs() >= (edges[1].y - edges[0].y).abs();
        let points = self.category_axis.get_divider_points();
        if points.len() < 2 {
            return None;
        }
        let along: Vec<f64> = points.iter().map(|p| if horizontal { p.x } else { p.y }).collect();
        let reversed = along[along.len() - 1] < along[0];
        let mut dividers = along;
        plottracer_core::algorithms::find_lines::geom::js::sort_numbers(&mut dividers);
        Some(DeclaredDividers { dividers, category_axis: if horizontal { 'x' } else { 'y' }, reversed })
    }

    /// The declared baseline's pixel line, for a type measured from the figure's origin.
    pub fn baseline_pixel_for_detect(&self) -> Option<DetectLine> {
        if self.config.measured_from_figure_origin != Some(true) {
            return None;
        }
        let b = self.bar_axes().filter(|b| b.has_declared_baseline())?;
        let point = b.data_to_pixel(b.get_baseline_value());
        self.detect_line_at(point)
    }

    /// Where the value axis leaves out a stretch: x on a chart whose bars lie, y on one whose bars stand.
    pub fn break_pixel_for_detect(&self) -> Option<f64> {
        let (at, lying) = match self.axes_any()? {
            AnyAxes::Bar(b) => (b.break_pixel()?, self.is_rotated_bar()),
            AnyAxes::XY(a) => (a.y_break_pixel()?, false),
            _ => return None,
        };
        Some(if lying { at.0 } else { at.1 })
    }

    /// The value-0 pixel line a span's bars are severed at.
    pub fn severing_rule_pixel_for_detect(&self) -> Option<DetectLine> {
        self.config.interval_slots?;
        let point = self.bar_axes()?.data_to_pixel(0.0);
        self.detect_line_at(point)
    }

    fn detect_line_at(&self, point: (f64, f64)) -> Option<DetectLine> {
        let declared = self.category_dividers_for_detect();
        let at = if declared.is_some_and(|d| d.category_axis == 'y') { point.0 } else { point.1 };
        at.is_finite().then_some(DetectLine { at_pixel: at, tolerance_px: plottracer_core::model::bar_interval::BASELINE_TOLERANCE_PX })
    }

    /// The active series' bins (histogram) or bars (bar, from the declared baseline) as glyphs.
    pub fn get_tuple_glyphs(&self) -> Vec<Vec<crate::histogram_glyph::GlyphSegment>> {
        use crate::histogram_glyph::Point2D as G;
        let bar = if self.config.id == "bar" && !self.bar_axes().is_some_and(|b| b.is_stacked()) { self.baseline_pixel_for_detect() } else { None };
        let rotated = self.is_rotated_bar();
        let mut out = Vec::new();
        for row in self.get_tuple_rows(None) {
            let (Some(Some(a)), Some(Some(b))) = (row.points.first(), row.points.get(1)) else { continue };
            if self.config.id == "histogram" {
                out.push(crate::histogram_glyph::compute_bin_glyph(G { x: a.px, y: a.py }, G { x: b.px, y: b.py }));
            } else if let Some(bar) = bar {
                out.push(crate::bar_glyph::compute_bar_glyph(G { x: a.px, y: a.py }, G { x: b.px, y: b.py }, bar.at_pixel, rotated));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The seams other modules left for the session
// ---------------------------------------------------------------------------------------------------------------

fn csv_role(r: PointRole) -> crate::csv_export::PointRole {
    use crate::csv_export::PointRole as C;
    match r {
        PointRole::Anchor => C::Anchor,
        PointRole::Interpolated => C::Interpolated,
        PointRole::Bridged => C::Bridged,
        PointRole::Shared => C::Shared,
    }
}

fn sheet_column(c: ErrorColumn) -> crate::spreadsheet_model::ErrorColumn {
    crate::spreadsheet_model::ErrorColumn { role: c.role, value_index: c.value_index, label: c.label }
}

const TILE_NAME_KEY: &str = "column";

fn tile_name(m: &plottracer_core::model::dataset::PixelMetadata) -> Option<String> {
    match m {
        plottracer_core::model::dataset::PixelMetadata::Map(m) => m.get(TILE_NAME_KEY).and_then(serde_json::Value::as_str).map(str::to_string),
        _ => None,
    }
}

impl CalibrationSession {
    /// Every series' points in the spreadsheet's own shape (a point without a reading reads as no values).
    pub fn spreadsheet_points(&self) -> Vec<crate::spreadsheet_model::DatasetPointsView> {
        self.get_all_datasets_data()
            .into_iter()
            .map(|d| crate::spreadsheet_model::DatasetPointsView {
                index: d.index,
                color: d.color,
                active: d.active,
                points: d.points.into_iter().map(|p| DataPointView { px: p.px, py: p.py, data: p.data }).collect(),
                roles: d.roles.into_iter().map(|r| r.map(csv_role)).collect(),
            })
            .collect()
    }

    /// The series list in the spreadsheet's and the export's shape.
    pub fn sheet_dataset_infos(&self) -> Vec<crate::spreadsheet_model::DatasetInfo> {
        self.get_dataset_infos()
            .into_iter()
            .map(|i| crate::spreadsheet_model::DatasetInfo { index: i.index, name: i.name, color: i.color, point_count: i.point_count, active: i.active })
            .collect()
    }
}

impl crate::project_file::ProjectSession for CalibrationSession {
    fn plot_axes(&self) -> Option<&PlotAxes> {
        self.axes.as_ref()
    }
    fn category_axis(&self) -> &CategoryAxis {
        &self.category_axis
    }
    fn heatmap_layer(&self) -> Option<&HeatmapLayer> {
        self.heatmap_layer.as_ref()
    }
    fn not_data_regions(&self) -> Vec<NotDataRegion> {
        self.not_data_regions.clone()
    }
    fn size_key(&self) -> Vec<KeyBubble> {
        self.size_key.clone()
    }
    fn axis_names(&self) -> [Vec<String>; 2] {
        self.axis_names.clone()
    }
    fn data_area(&self) -> Option<Rect> {
        self.data_area.map(|a| Rect { x: a.x, y: a.y, width: a.width, height: a.height })
    }
    fn datasets(&self) -> &[Dataset] {
        &self.datasets
    }
}

impl crate::spreadsheet_model::SpreadsheetSession for CalibrationSession {
    fn axes(&self) -> Option<&dyn plottracer_core::model::export_precision::DataMappableAxes> {
        self.axes_any().map(|a| a as &dyn plottracer_core::model::export_precision::DataMappableAxes)
    }
    fn datum_pixel_indices(&self, index: usize) -> Vec<usize> {
        self.get_datum_pixel_indices(index as i64).into_iter().map(|i| i as usize).collect()
    }
    fn error_columns(&self, index: usize) -> Vec<crate::spreadsheet_model::ErrorColumn> {
        self.get_error_columns(index as i64).into_iter().map(sheet_column).collect()
    }
    fn error_rows(&self, index: usize) -> Vec<Vec<Option<f64>>> {
        self.get_error_rows(index as i64, PrecisionMode::Auto)
    }
    fn data_point_roles_for(&self, index: usize) -> Vec<Option<crate::csv_export::PointRole>> {
        self.get_data_point_roles_for(index as i64).into_iter().map(|r| r.map(csv_role)).collect()
    }
    fn supplied_dims_for(&self, index: usize) -> Vec<Vec<usize>> {
        self.get_supplied_dims_for(index as i64).into_iter().map(|v| v.into_iter().map(|d| d as usize).collect()).collect()
    }
    fn point_labels(&self, index: usize) -> Vec<String> {
        self.get_point_labels(index as i64)
    }
    fn error_cap_deltas(&self, index: usize) -> Vec<Option<f64>> {
        self.get_error_cap_deltas(index as i64, PrecisionMode::Auto)
    }
}

impl crate::export_assembly::ExportSession for CalibrationSession {
    fn export_fields(&self) -> Vec<String> {
        self.get_export_fields()
    }
    fn export_rows(&self, index: usize, precision: PrecisionMode) -> Vec<crate::csv_export::ExportRow> {
        self.get_export_rows(index as i64, precision)
            .into_iter()
            .map(|r| crate::csv_export::ExportRow {
                px: r.px,
                py: r.py,
                values: r.values,
                role: r.role.map(csv_role),
                supplied: r.supplied.map(|v| v.into_iter().map(|d| d as usize).collect()),
            })
            .collect()
    }
    fn active_dataset_index(&self) -> usize {
        self.active_dataset_index
    }
    fn dataset_infos(&self) -> Vec<crate::spreadsheet_model::DatasetInfo> {
        self.sheet_dataset_infos()
    }
    fn datasets(&self) -> &[Dataset] {
        &self.datasets
    }
    fn error_relation(&self, index: usize) -> Option<crate::error_relation::ErrorRelation> {
        self.get_error_relation(index as i64)
    }
    fn error_cap_deltas(&self, index: usize, precision: PrecisionMode) -> Vec<Option<f64>> {
        self.get_error_cap_deltas(index as i64, precision)
    }
    fn export_shape(&self) -> crate::export_assembly::ExportShape {
        use crate::axes_type_configs::ExportShape as A;
        use crate::export_assembly::ExportShape as E;
        match self.get_export_shape() {
            A::Flat => E::Flat,
            A::Tuples => E::Tuples,
            A::Bins => E::Bins,
            A::Heatmap => E::Heatmap,
            A::Contour => E::Contour,
            A::Shapes => E::Shapes,
            A::Tiles => E::Tiles,
        }
    }
    fn histogram_bins(&self) -> Vec<Option<plottracer_core::algorithms::histogram::HistogramBin>> {
        self.get_histogram_bins()
    }
    fn tuple_rows(&self, index: Option<usize>) -> Vec<crate::csv_export::TupleRow> {
        self.get_tuple_rows(index)
            .into_iter()
            .map(|r| crate::csv_export::TupleRow {
                tuple_index: r.tuple_index,
                as_printed: r.as_printed,
                label: r.label,
                points: r.points,
                derived: r.derived,
                cells: r.cells,
                interval: r.interval,
                position: r.position.map(|p| p as f64),
                position_frame: crate::csv_export::PositionFrame::Declared,
                position_span: r.position_span,
                position_half_step: r.position_half_step,
            })
            .collect()
    }
    fn slot_names(&self, index: Option<usize>) -> Vec<String> {
        self.get_slot_names(index)
    }
    fn value_columns(&self, index: Option<usize>) -> Vec<String> {
        self.get_value_columns(index)
    }
    fn derived_tuple_label(&self) -> Option<String> {
        self.config.derived_tuple_value.as_ref().map(|d| d.label.to_string())
    }
    fn interval_slots(&self) -> Option<[String; 2]> {
        self.config.interval_slots.map(|(a, b)| [a.to_string(), b.to_string()])
    }
    fn measured_from_figure_origin(&self) -> bool {
        self.config.measured_from_figure_origin == Some(true)
    }
    fn error_columns(&self, index: usize) -> Vec<crate::spreadsheet_model::ErrorColumn> {
        self.get_error_columns(index as i64).into_iter().map(sheet_column).collect()
    }
    fn error_rows(&self, index: usize, precision: PrecisionMode) -> Vec<Vec<Option<f64>>> {
        self.get_error_rows(index as i64, precision)
    }
    fn error_delta_rows(&self, index: usize, precision: PrecisionMode) -> Vec<Vec<Option<f64>>> {
        self.get_error_delta_rows(index as i64, precision)
    }
    fn error_rows_by_tuple(&self, index: usize, precision: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>> {
        self.get_error_rows_by_tuple(index as i64, precision)
    }
    fn error_delta_rows_by_tuple(&self, index: usize, precision: PrecisionMode) -> Vec<Option<Vec<Option<f64>>>> {
        self.get_error_delta_rows_by_tuple(index as i64, precision)
    }
    fn contour_level(&self, index: usize) -> Option<crate::contour_level::ContourLevel> {
        self.get_contour_level(index as i64)
    }
    fn mosaic(&self) -> crate::mosaic::Mosaic {
        self.get_mosaic()
    }
    fn shape_measure(&self, index: usize) -> Option<crate::shapes::ShapeMeasure> {
        self.measure_shape(index as i64)
    }
    fn shape_units(&self) -> Option<String> {
        CalibrationSession::shape_units(self)
    }
}

/// A bar's deltas in the bar's own shape, so one field reader serves both forms.
fn deltas_bar(bar: &ErrorBarPoint) -> ErrorBarPoint {
    let d = plottracer_core::algorithms::error_extent::deltas_from_bar(bar);
    ErrorBarPoint { y_upper: d.y_upper, y_lower: d.y_lower, x_left: d.x_left, x_right: d.x_right, ..bar.clone() }
}

/// `Number(v)` for a metadata value.
fn js_number_of(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js::string_to_number(s),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// What the screen draws and says from the session's state: the seams the overlay, tool rail, progress, heatmap,
// tips bar and auto-extract modules take as plain data, filled from the session the way the Workspace fills them
// ---------------------------------------------------------------------------------------------------------------

/// The tool state the canvas markers depend on that the session does not hold (the Workspace's).
#[derive(Debug, Clone, Copy)]
pub struct OverlayUi<'a> {
    pub mode: &'a str,
    /// The calibration card is open: its handles can be selected and dragged only then.
    pub calibration_card_open: bool,
    pub active_handle_key: Option<&'a str>,
    pub active_point_index: Option<usize>,
    pub selected_point_indices: &'a [usize],
    /// The series error caps are being linked to.
    pub error_target_index: i64,
    pub pending_pixel_color: &'a str,
    /// The color when no series is active (never reached in practice).
    pub fallback_color: &'a str,
}

/// The tips bar's inputs that are the Workspace's state rather than the session's. Optional TypeScript booleans
/// are `false` when absent.
#[derive(Debug, Clone, Copy)]
pub struct GuidanceUi<'a> {
    pub canvas_has_image: bool,
    pub marks_hidden: bool,
    pub heatmap_has_grid: bool,
    pub heatmap_has_cells: bool,
    pub heatmap_cell_picked: bool,
    pub mode: crate::tool_mode::ToolMode,
    pub figure_captured: bool,
    pub eyedropper: Option<crate::guidance_tip::Eyedropper>,
    pub crop_mode: bool,
    pub has_crop_rect: bool,
    pub has_active_measure: bool,
    pub setting_scale: bool,
    pub pending_measure_count: usize,
    pub has_scale_draft: bool,
    pub measure_error: Option<&'a str>,
    pub measure_tool: Option<crate::guidance_tip::GuidanceMeasureTool>,
    pub has_colour_key: bool,
    pub measure_scale_unit: Option<&'a str>,
    pub pixel_reused_from: Option<&'a str>,
    pub selected_point_count: usize,
    pub active_point_index: Option<usize>,
    pub has_active_handle: bool,
}

/// What the tips bar reads of the session, owned, so a [`crate::guidance_tip::GuidanceTipInput`] can borrow it.
#[derive(Debug, Clone, PartialEq)]
pub struct GuidanceFacts {
    pub config: crate::guidance_tip::GuidanceConfig<'static>,
    pub is_calibrated: bool,
    pub has_pending_pixel: bool,
    /// The step in hand: its label, prompt and reused-pixel sentence.
    pub current_step: Option<(String, String, Option<String>)>,
    pub pending_value_field_count: usize,
    pub step_index: usize,
    pub step_count: usize,
    pub data_point_count: usize,
    pub roles: Vec<Option<PointRole>>,
    pub cap_roles: Vec<Option<CapHandle>>,
    pub has_slots: bool,
    pub current_group_label: String,
    pub current_tuple_index: Option<usize>,
    pub tuple_noun: String,
    pub capture_progress_text: Option<String>,
    pub category_axis_unplaced: bool,
}

impl GuidanceFacts {
    /// The tips bar's whole input: the session's facts with the Workspace's state. `is_calibrating` is exactly
    /// "a step is in hand", so the two can never disagree.
    pub fn tip_input<'a>(&'a self, ui: &GuidanceUi<'a>) -> crate::guidance_tip::GuidanceTipInput<'a> {
        crate::guidance_tip::GuidanceTipInput {
            canvas_has_image: ui.canvas_has_image,
            marks_hidden: ui.marks_hidden,
            category_axis_unplaced: self.category_axis_unplaced,
            heatmap_has_grid: ui.heatmap_has_grid,
            heatmap_has_cells: ui.heatmap_has_cells,
            heatmap_cell_picked: ui.heatmap_cell_picked,
            mode: ui.mode,
            figure_captured: ui.figure_captured,
            eyedropper: ui.eyedropper,
            crop_mode: ui.crop_mode,
            has_crop_rect: ui.has_crop_rect,
            has_active_measure: ui.has_active_measure,
            setting_scale: ui.setting_scale,
            pending_measure_count: ui.pending_measure_count,
            has_scale_draft: ui.has_scale_draft,
            measure_error: ui.measure_error,
            measure_tool: ui.measure_tool,
            has_colour_key: ui.has_colour_key,
            measure_scale_unit: ui.measure_scale_unit,
            is_calibrated: self.is_calibrated,
            config: self.config,
            is_calibrating: self.current_step.is_some(),
            has_pending_pixel: self.has_pending_pixel,
            current_step: self.current_step.as_ref().map(|(label, prompt, reused)| crate::guidance_tip::GuidanceStep {
                label,
                prompt,
                reused_prompt: reused.as_deref(),
            }),
            pixel_reused_from: ui.pixel_reused_from,
            pending_value_field_count: self.pending_value_field_count,
            step_index: self.step_index,
            step_count: self.step_count,
            selected_point_count: ui.selected_point_count,
            data_point_count: self.data_point_count,
            active_point_index: ui.active_point_index,
            cap_roles: Some(&self.cap_roles),
            active_point_is_anchor: ui
                .active_point_index
                .is_some_and(|i| self.roles.get(i).copied().flatten() == Some(PointRole::Anchor)),
            has_active_handle: ui.has_active_handle,
            has_slots: self.has_slots,
            current_group_label: &self.current_group_label,
            current_tuple_index: self.current_tuple_index,
            tuple_noun: &self.tuple_noun,
            capture_progress_text: self.capture_progress_text.as_deref(),
        }
    }
}

/// The session's axes as the heatmap frame's projector. Every TypeScript axes class has a `dataToPixel` (the
/// polar, ternary, map, pie and chart recorder ones are stubs answering (0, 0)), so this always offers the way
/// back, as the TypeScript's always does: the frame then measures along the iso-line through whatever it answers.
pub struct AxesProjector<'a>(pub &'a AnyAxes);

impl crate::heatmap_run::DataProjector for AxesProjector<'_> {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64> {
        self.0.pixel_to_data(px, py)
    }
    fn data_to_pixel(&self, x: f64, y: f64) -> Option<plottracer_core::algorithms::axis_ticks::Point2D> {
        let (px, py) = self.0.as_mappable().data_to_pixel(x, y);
        Some(plottracer_core::algorithms::axis_ticks::Point2D { x: px, y: py })
    }
}

/// `rgb(...)`'s channel as a byte, as the canvas's color strings are built from them.
fn byte(v: f64) -> u8 {
    v as u8
}

impl CalibrationSession {
    /// Every series as the overlay reads it (identity, color, pixels, roles) and the series list's colors.
    fn overlay_series(&self) -> (Vec<crate::canvas_overlays::OverlaySeries>, Vec<crate::canvas_overlays::OverlaySeriesInfo>) {
        use crate::canvas_overlays::{OverlaySeries, OverlaySeriesInfo};
        let rgb = |c: [f64; 3]| [byte(c[0]), byte(c[1]), byte(c[2])];
        let all = self
            .get_all_datasets_data()
            .into_iter()
            .map(|mut d| {
                // the edges of a band are drawn as lines of their own (`get_band_edges`), not as points
                if !d.active && crate::error_relation::is_band(&self.datasets[d.index]) {
                    let whole = crate::error_relation::get_error_relation(&self.datasets[d.index]).is_some();
                    let caps = self.get_cap_pixel_roles(d.index as i64);
                    let keep = |i: usize| !whole && caps.get(i).is_none_or(Option::is_none);
                    d.points = d.points.into_iter().enumerate().filter(|(i, _)| keep(*i)).map(|(_, p)| p).collect();
                    d.roles = d.roles.into_iter().enumerate().filter(|(i, _)| keep(*i)).map(|(_, r)| r).collect();
                }
                d
            })
            .map(|d| OverlaySeries {
                index: d.index,
                color: rgb(d.color),
                active: d.active,
                points: d.points.iter().map(|p| (p.px, p.py)).collect(),
                roles: Some(d.roles.iter().map(|r| r.map(|r| r.as_str().to_string())).collect()),
            })
            .collect();
        let infos = self.get_dataset_infos().into_iter().map(|i| OverlaySeriesInfo { active: i.active, color: rgb(i.color) }).collect();
        (all, infos)
    }

    /// The pie ring's closing dot: the first boundary while a click on it would close the ring, so the dot says
    /// so on the figure and is left out of the hit graph.
    pub fn ring_closing_index(&self) -> Option<usize> {
        if self.config.axes_kind.as_str() != "pie" || self.axes.is_none() {
            return None;
        }
        let first = self.get_data_points().into_iter().next()?;
        (self.ring_closing_pixel(first.px, first.py) == Some(0)).then_some(0)
    }

    /// The canvas markers for this state: calibration handles, the pending pixel, other series' dots, the active
    /// series' dots and caps.
    pub fn canvas_markers(&self, ui: &OverlayUi) -> Vec<crate::canvas_overlays::CanvasMarker> {
        let steps = self.get_steps();
        let placed: HashMap<String, PlacedCalibPoint> = self.get_placed_points().0.iter().cloned().collect();
        let points: Vec<(f64, f64)> = self.get_data_points().iter().map(|p| (p.px, p.py)).collect();
        let roles = self.get_data_point_roles();
        let caps = self.get_cap_pixel_roles(self.active_dataset_index as i64);
        let (all, infos) = self.overlay_series();
        let kind = self.config.axes_kind.as_str();
        crate::canvas_overlays::build_canvas_markers(&crate::canvas_overlays::CanvasMarkerInput {
            on_band: crate::error_relation::is_band(self.get_dataset()),
            steps: &steps,
            placed_points: &placed,
            pending_pixel: self.get_pending_pixel(),
            pending_pixel_color: ui.pending_pixel_color,
            data_points: &points,
            data_point_roles: &roles,
            cap_roles: Some(&caps),
            all_datasets_data: &all,
            dataset_infos: &infos,
            fallback_color: ui.fallback_color,
            axes_kind: kind,
            is_calibrated: self.axes.is_some(),
            calibration_card_open: ui.calibration_card_open,
            label_away: crate::canvas_overlays::radial_label_centre(kind, self.axes_any()),
            ring_closing_index: self.ring_closing_index(),
            mode: ui.mode,
            active_handle_key: ui.active_handle_key,
            active_point_index: ui.active_point_index,
            selected_point_indices: ui.selected_point_indices,
            active_dataset_index: self.active_dataset_index as i64,
            error_target_index: ui.error_target_index,
        })
    }

    /// The same markers with one number to a slice, in the slice: two slices share each edge, and the numbers of their
    /// edges would lie on one another.
    pub fn number_slices_once(&self, markers: &mut [crate::canvas_overlays::CanvasMarker]) {
        if self.config.axes_kind.as_str() != "pie" {
            return;
        }
        let ring = self.ring_closing_index();
        let whole: Vec<i64> = self.get_dataset().tuples_snapshot().iter().flatten().filter(|t| t.iter().flatten().count() > 1).flatten().flatten().copied().collect();
        for i in whole.into_iter().filter(|i| usize::try_from(*i).ok() != ring) {
            let id = crate::canvas_overlays::data_point_marker_id(i as usize);
            markers.iter_mut().filter(|m| m.id == id).for_each(|m| m.label.clear());
        }
    }

    /// The connecting lines drawn under the markers (none for a tuple type).
    pub fn series_lines(&self, fallback_color: &str) -> Vec<crate::canvas_overlays::SeriesLine> {
        // a curve with error ends is still a curve: its ends are not on it
        let caps = self.get_cap_pixel_roles(self.active_dataset_index as i64);
        let points: Vec<(f64, f64)> = self.get_data_points().iter().enumerate().filter(|(i, _)| caps.get(*i).is_none_or(Option::is_none)).map(|(_, p)| (p.px, p.py)).collect();
        let slots = self.get_dataset().get_slot_names();
        let curve = crate::error_relation::is_band(self.get_dataset()) && has_error_slots(slots) && plottracer_core::algorithms::error_extent::own_slot_count(slots) == 1;
        let (all, infos) = self.overlay_series();
        if self.get_export_shape() == crate::axes_type_configs::ExportShape::Shapes {
            return Vec::new();
        }
        crate::canvas_overlays::build_series_lines(&crate::canvas_overlays::SeriesLineInput {
            has_slots: self.has_slots() && !curve,
            all_datasets_data: &all,
            data_points: &points,
            dataset_infos: &infos,
            fallback_color,
        })
    }

    // ---------------------------------------------------------------- shapes (the Area type); new in the Rust app

    /// Whether this type records shapes: points, lines and areas.
    pub fn records_shapes(&self) -> bool {
        self.config.id == "map"
    }

    pub fn get_shape(&self, index: i64) -> crate::shapes::ShapeKind {
        if !self.records_shapes() {
            return Default::default();
        }
        self.entry_at(index).map(crate::shapes::shape_of).unwrap_or_default()
    }

    /// Say what a series' points are. The vertices stay. Whether anything changed.
    pub fn set_shape(&mut self, index: i64, kind: crate::shapes::ShapeKind) -> bool {
        if !self.records_shapes() || self.get_shape(index) == kind {
            return false;
        }
        let Some(d) = usize::try_from(index).ok().and_then(|i| self.datasets.get_mut(i)) else { return false };
        crate::shapes::set_shape(d, kind);
        true
    }

    /// Another series for the next shape, of the same kind as the active one.
    pub fn add_shape(&mut self) -> usize {
        let kind = self.get_shape(self.active_dataset_index as i64);
        let i = self.add_dataset(None);
        self.set_shape(i as i64, kind);
        i
    }

    /// A vertex of the active line or area: into the edge it was clicked on, where that is no farther than `near` pixels
    /// away, or else after the last one of the newest ring. `new_ring`: it begins one.
    pub fn add_shape_vertex(&mut self, px: f64, py: f64, new_ring: bool, near: f64) -> DataPointClickResult {
        if self.axes.is_none() || self.get_dataset().has_slots() {
            return DataPointClickResult::Ignored;
        }
        let kind = self.get_shape(self.active_dataset_index as i64);
        let closed = kind == crate::shapes::ShapeKind::Area;
        let d = &mut self.datasets[self.active_dataset_index];
        let rings = crate::shapes::ring_indices(d);
        let newest = rings.last().map_or(0, |r| r.0);
        if new_ring && !rings.is_empty() {
            d.add_pixel(px, py, crate::shapes::on_ring(newest + 1));
            return DataPointClickResult::PointAdded;
        }
        let p = d.all_points();
        let mut best: Option<(f64, usize, u64)> = None;
        // while a ring is begun it is that one's vertex: another's outline can run close by
        let begun = rings.last().is_some_and(|r| r.1.len() < kind.least());
        for (ring, at) in &rings[if begun { rings.len() - 1 } else { 0 }..] {
            let edges = at.windows(2).map(|w| (w[0], w[1], w[1])).chain((closed && at.len() > 2).then(|| (at[at.len() - 1], at[0], at[at.len() - 1] + 1)));
            for (a, b, into) in edges {
                let (a, b) = (&p[a], &p[b]);
                let (ux, uy) = (b.x - a.x, b.y - a.y);
                let along = ((px - a.x) * ux + (py - a.y) * uy) / (ux * ux + uy * uy);
                // past an edge's end it is the next vertex, not one between
                if along > 0.0 && along < 1.0 {
                    let off = (px - a.x - along * ux).hypot(py - a.y - along * uy);
                    if off <= near && best.is_none_or(|b| off < b.0) {
                        best = Some((off, into, *ring));
                    }
                }
            }
        }
        match best {
            Some((_, into, ring)) => d.insert_point(into as i64, px, py, crate::shapes::on_ring(ring)),
            None => {
                d.add_pixel(px, py, crate::shapes::on_ring(newest));
            }
        }
        DataPointClickResult::PointAdded
    }

    /// An outline read off the picture: a ring more of the active area, or the whole of one. Where the active series holds
    /// an outline already it is the next area's, in a series of its own.
    pub fn add_outline(&mut self, outline: &[plottracer_core::algorithms::geometry::Point2D], as_ring: bool) -> usize {
        if self.axes.is_none() || outline.len() < 3 {
            return self.active_dataset_index;
        }
        let begun = self.get_dataset().get_count() > 0;
        if begun && !as_ring {
            self.add_shape();
        }
        let i = self.active_dataset_index;
        let d = &mut self.datasets[i];
        let ring = crate::shapes::ring_indices(d).last().map_or(0, |r| r.0 + 1);
        for p in outline {
            d.add_pixel(p.x, p.y, crate::shapes::on_ring(ring));
        }
        i
    }

    /// The shape's rings in data coordinates.
    pub fn shape_rings(&self, index: i64) -> Vec<Vec<plottracer_core::algorithms::geometry::Point2D>> {
        use plottracer_core::algorithms::geometry::Point2D;
        let (Some(d), Some(axes)) = (self.entry_at(index), self.axes_any()) else { return Vec::new() };
        let read = |p: Point2D| {
            let v = axes.pixel_to_data(p.x, p.y);
            Point2D { x: v.first().copied().unwrap_or(f64::NAN), y: v.get(1).copied().unwrap_or(f64::NAN) }
        };
        crate::shapes::rings(d).into_iter().map(|r| r.into_iter().map(read).collect()).collect()
    }

    /// How long the line is, or how large the area and how long its outline.
    pub fn measure_shape(&self, index: i64) -> Option<crate::shapes::ShapeMeasure> {
        crate::shapes::measure(self.get_shape(index), &self.shape_rings(index))
    }

    /// The unit the figure's scale bar counts in.
    pub fn shape_units(&self) -> Option<String> {
        match self.axes_any()? {
            AnyAxes::Map(m) => m.get_units().map(|u| js::trim(u).to_string()).filter(|u| !u.is_empty()),
            _ => None,
        }
    }

    /// The category axis's line and tick marks, one glyph per mark with its grip.
    pub fn category_aid_glyphs(&self) -> Vec<crate::category_tick_overlay::AidGlyph> {
        let ticks = self.category_axis.get_tick_points();
        crate::category_tick_overlay::category_aid_glyphs(&self.category_overlay_input(&ticks, None))
    }

    /// The category ticks' drag handles, with the names offered for the categories (None for none read).
    pub fn category_tick_markers(&self, offered_names: Option<&[Option<String>]>) -> Vec<crate::canvas_overlays::CanvasMarker> {
        let ticks = self.category_axis.get_tick_points();
        crate::category_tick_overlay::category_tick_markers(&self.category_overlay_input(&ticks, offered_names))
    }

    fn category_overlay_input<'a>(
        &self,
        ticks: &'a [plottracer_core::model::category_axis::CategoryAxisPoint],
        offered_names: Option<&'a [Option<String>]>,
    ) -> crate::category_tick_overlay::CategoryOverlayInput<'a> {
        crate::category_tick_overlay::CategoryOverlayInput {
            edges: self.category_axis.get_axis_edges().copied(),
            tick_points: ticks,
            tick_id: None,
            color: None,
            offered_names,
        }
    }

    /// The graph type's fields the tool rail's decisions read.
    pub fn tool_mode_config(&self) -> crate::tool_mode::ToolModeConfig {
        crate::tool_mode::ToolModeConfig {
            id: self.config.id.to_string(),
            auto_extract_kind: self.config.auto_extract_kind.and_then(|k| crate::tool_mode::AutoExtractKind::parse(k.as_str())),
            auto_extract_refusal: self.config.auto_extract_refusal.map(str::to_string),
            tuple_noun: self.config.tuple_noun.map(str::to_string),
        }
    }

    /// The graph type's fields the auto-extract decisions read.
    pub fn auto_extract_config(&self) -> crate::auto_extract::AutoExtractConfig<'static> {
        crate::auto_extract::AutoExtractConfig {
            id: self.config.id,
            auto_extract_kind: self.config.auto_extract_kind.and_then(|k| crate::tool_mode::AutoExtractKind::parse(k.as_str())),
        }
    }

    /// The series as the auto-extract plan reads them.
    pub fn plan_series(&self) -> Vec<crate::auto_extract::PlanSeries> {
        self.get_dataset_infos()
            .into_iter()
            .filter(|i| !self.holds_outliers(i.index))
            .map(|i| crate::auto_extract::PlanSeries { index: i.index, name: i.name, point_count: i.point_count, color: Some(i.color.to_vec()) })
            .collect()
    }

    /// The graph type's fields the tips bar reads.
    pub fn guidance_config(&self) -> crate::guidance_tip::GuidanceConfig<'static> {
        crate::guidance_tip::GuidanceConfig::from_config(&self.config)
    }

    /// The word for one datum ("box" when the type names none).
    pub fn tuple_noun(&self) -> &'static str {
        self.config.tuple_noun.unwrap_or("box")
    }

    /// Where capture IS: the slot the next click fills, in which datum, and what was left incomplete.
    pub fn capture_progress(&self) -> crate::capture_progress::CaptureProgress {
        if self.holds_outliers(self.active_dataset_index) {
            // each is one click, and is whole at once
            return crate::capture_progress::CaptureProgress { text: Some("Next: an outlier - any number to a category".into()), filled: 0, slots: 1, incomplete_elsewhere: 0 };
        }
        crate::capture_progress::describe_capture_progress_of(
            &self.get_current_slot_label(),
            self.get_current_tuple_index(),
            self.tuple_noun(),
            self.get_dataset(),
        )
    }

    /// What the tips bar reads of the session.
    pub fn guidance_facts(&self) -> GuidanceFacts {
        let step = self.get_current_step();
        let data_points = self.get_data_points();
        GuidanceFacts {
            config: self.guidance_config(),
            is_calibrated: self.axes.is_some(),
            has_pending_pixel: self.get_pending_pixel().is_some(),
            pending_value_field_count: step.as_ref().map_or(0, |s| s.value_fields.len()),
            current_step: step.map(|s| (s.label, s.prompt, s.reused_prompt.filter(|p| !p.is_empty()))),
            step_index: self.get_step_index(),
            step_count: self.get_steps().len(),
            data_point_count: data_points.len(),
            roles: self.get_data_point_roles(),
            cap_roles: self.get_cap_pixel_roles(self.active_dataset_index as i64),
            has_slots: self.has_slots(),
            current_group_label: self.get_current_slot_label(),
            current_tuple_index: self.get_current_tuple_index().and_then(|t| usize::try_from(t).ok()),
            tuple_noun: if self.holds_outliers(self.active_dataset_index) { "outlier" } else { self.tuple_noun() }.to_string(),
            capture_progress_text: self.capture_progress().text,
            category_axis_unplaced: self.category_axis_incomplete(),
        }
    }

    /// The tips bar's sentence for this state and the Workspace's.
    pub fn guidance_tip(&self, ui: &GuidanceUi) -> String {
        let tip = crate::guidance_tip::guidance_tip(&self.guidance_facts().tip_input(ui));
        let kind = self.get_shape(self.active_dataset_index as i64);
        if kind == crate::shapes::ShapeKind::Points || self.axes.is_none() || ui.eyedropper.is_some() {
            return tip;
        }
        crate::shapes::shape_tip(kind, ui.mode, self.get_dataset().get_count()).map_or(tip, str::to_string)
    }

    /// The metadata the heatmap frame reads off the axes; None before calibration.
    pub fn heatmap_meta(&self) -> Option<crate::heatmap_run::HeatmapMeta> {
        let meta = self.axes_any()?.as_axes().get_metadata();
        let s = |k: &str| meta.get(k).and_then(Value::as_str).map(str::to_string);
        Some(crate::heatmap_run::HeatmapMeta {
            x_kind: s("heatmapXKind"),
            y_kind: s("heatmapYKind"),
            x_ticks: s("heatmapXTicks"),
            y_ticks: s("heatmapYTicks"),
        })
    }

    /// The axes' calibration and heatmap metadata, as the frame reads them back; None before calibration.
    pub fn heatmap_frame_carrier<'a>(&'a self, meta: &'a crate::heatmap_run::HeatmapMeta) -> Option<crate::heatmap_run::HeatmapFrameCarrier<'a>> {
        let axes = self.axes_any()?;
        Some(crate::heatmap_run::HeatmapFrameCarrier { calibration: axes.as_axes().calibration(), meta })
    }

    /// The axes as the heatmap grid's projector; None before calibration.
    pub fn data_projector(&self) -> Option<AxesProjector<'_>> {
        self.axes_any().map(AxesProjector)
    }

    /// The heatmap grid's frame, read off the placed points through the axes.
    pub fn heatmap_axis_frame<'a>(&self, projector: Option<&'a AxesProjector<'a>>) -> Option<crate::heatmap_run::HeatmapAxisFrame<'a>> {
        let placed: HashMap<String, PlacedCalibPoint> = self.get_placed_points().0.iter().cloned().collect();
        crate::heatmap_run::heatmap_axis_spans(&placed, projector.map(|p| p as &dyn crate::heatmap_run::DataProjector))
    }

    /// Read every candle's direction off the figure in one pass and return how many candles CHANGED (the UI runs
    /// this whenever capture moves and re-renders on work done, so a settled figure must report zero). Idempotent:
    /// each candle is set to what the figure says, never toggled. `flipped` defaults to the axes' own declaration.
    pub fn read_candle_directions(&mut self, src: &[u8], width: usize, height: usize, flipped: Option<bool>) -> usize {
        use crate::candle_direction::{candle_directions, sample_background, sample_candle_body};
        use crate::histogram_glyph::Point2D as G;
        let flipped = flipped.unwrap_or_else(|| self.candles_flipped());
        if self.config.axes_kind.as_str() != "bar" {
            return 0;
        }
        let d = self.get_dataset();
        if !slots_are(&Self::own_slots(d), &crate::axes_type_configs::CANDLESTICK_SLOTS) {
            return 0;
        }
        let body_at = |t: &[Option<i64>]| -> Option<(G, G)> {
            let (o, c) = (d.get_pixel(slot_of(t, 1)?)?, d.get_pixel(slot_of(t, 2)?)?);
            Some((G { x: o.x, y: o.y }, G { x: c.x, y: c.y }))
        };
        let window = candle_sample_width(d.tuples_snapshot().iter().flatten().filter_map(|t| body_at(t)).map(|(o, c)| (o.x + c.x) / 2.0).collect());
        let mut complete = Vec::new();
        let mut bodies = Vec::new();
        for (t, tuple) in d.tuples_snapshot().iter().enumerate() {
            let Some((o, c)) = tuple.as_deref().and_then(body_at) else { continue };
            let Some(rgb) = sample_candle_body(src, width, height, o, c, window) else { continue };
            complete.push(t as i64);
            bodies.push(rgb);
        }
        if complete.is_empty() {
            return 0;
        }
        let directions = candle_directions(&bodies, sample_background(src, width, height), flipped);
        let mut changed = 0;
        for (t, rising) in complete.into_iter().zip(directions) {
            if self.set_candle_rising(t, rising) {
                changed += 1;
            }
        }
        changed
    }
}

/// How wide a strip to sample for a candle's body: half the figure's own candle pitch (the median gap between
/// neighboring centers), never wider than the glyph's body, and at least a pixel. A single candle has no spacing,
/// so it takes the ceiling.
fn candle_sample_width(mut centres: Vec<f64>) -> f64 {
    let ceiling = crate::candlestick_glyph::CANDLE_BODY_HALF * 2.0;
    if centres.len() < 2 {
        return ceiling;
    }
    js_numeric_sort(&mut centres);
    let mut gaps: Vec<f64> = centres.windows(2).map(|w| w[1] - w[0]).filter(|g| *g > 0.0).collect();
    if gaps.is_empty() {
        return ceiling;
    }
    js_numeric_sort(&mut gaps);
    let mid = gaps.len() / 2;
    let pitch = if gaps.len() % 2 == 1 { gaps[mid] } else { (gaps[mid - 1] + gaps[mid]) / 2.0 };
    use plottracer_core::algorithms::find_lines::geom::js as v8;
    v8::max(1.0, v8::min(ceiling, pitch / 2.0))
}

/// `sort((a, b) => a - b)`: a NaN comparison counts as equal, and the sort is stable.
fn js_numeric_sort(v: &mut [f64]) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
}

/// The slot cursor spec's example tables (docs/cleanroom/spec/engine/calibrationSession.slotCursor.md), as
/// `engine/__tests__/slotCursor.test.ts` checks them on the TypeScript: three own slots, then error slots.
#[cfg(test)]
mod slot_cursor_spec {
    use super::*;
    use plottracer_core::algorithms::error_extent::error_slot_names;

    const OWN: [&str; 3] = ["A", "B", "C"];
    const FRESH: (Option<i64>, i64) = (None, 0);

    fn session_with(tuples: &[&[Option<i64>]], cursor: (Option<i64>, i64)) -> CalibrationSession {
        let mut s = CalibrationSession::new(crate::axes_type_configs::xy_axes_config());
        let width = tuples.iter().map(|t| t.len()).max().unwrap_or(0);
        let names = if width <= OWN.len() { OWN.iter().map(|n| n.to_string()).collect() } else { error_slot_names("SD", &OWN, &[""]) };
        assert!(names.len() >= width);
        let ai = s.active_dataset_index;
        let d = &mut s.datasets[ai];
        d.set_slot_names(names);
        for (t, tuple) in tuples.iter().enumerate() {
            d.insert_blank_tuple(t as i64);
            for (g, v) in tuple.iter().enumerate() {
                if let Some(p) = v {
                    d.fill_tuple_slot(t as i64, g as i64, *p).unwrap();
                }
            }
        }
        // A tuple narrower than the slot names, as the spec's rows write them.
        for (t, tuple) in tuples.iter().enumerate() {
            assert_eq!(&d.tuples_snapshot()[t].as_ref().unwrap()[..tuple.len()], *tuple);
        }
        s.cursors[ai] = SlotCursor { tuple_index: cursor.0, group_index: cursor.1 };
        s
    }

    fn cursor(s: &CalibrationSession) -> (Option<i64>, i64) {
        let c = s.cursors[s.active_dataset_index];
        (c.tuple_index, c.group_index)
    }

    const _N: Option<i64> = None;

    #[test]
    fn next_slot_examples() {
        let rows: &[(&str, &[&[Option<i64>]], (Option<i64>, i64), (Option<i64>, i64))] = &[
            ("moves to the next empty slot in the same tuple", &[&[Some(0), _N, Some(2)]], (Some(0), 0), (Some(0), 1)),
            ("moves to the first empty slot of a later tuple", &[&[Some(0), Some(1), Some(2)], &[_N, Some(4), Some(5)]], (Some(0), 2), (Some(1), 0)),
            ("does not look at an earlier empty slot in the same tuple", &[&[Some(0), _N, Some(2)]], (Some(0), 1), FRESH),
            ("never lands on an empty error slot", &[&[Some(0), Some(1), Some(2), _N, _N]], (Some(0), 2), FRESH),
            ("starts a new tuple when nothing later is empty", &[&[Some(0), Some(1), Some(2)], &[Some(3), Some(4), Some(5)]], (Some(1), 2), FRESH),
        ];
        for (name, tuples, from, to) in rows {
            let mut s = session_with(tuples, *from);
            s.next_slot();
            assert_eq!(cursor(&s), *to, "{name}");
        }
    }

    #[test]
    fn previous_slot_examples() {
        let rows: &[(&str, &[&[Option<i64>]], (Option<i64>, i64), (Option<i64>, i64))] = &[
            ("moves to an earlier empty slot in the same tuple", &[&[_N, Some(1), Some(2)]], (Some(0), 2), (Some(0), 0)),
            ("moves to an empty slot of an earlier tuple", &[&[Some(0), _N, Some(2)], &[Some(3), Some(4), Some(5)]], (Some(1), 1), (Some(0), 1)),
            ("from a null cursor searches the last tuple from its last slot", &[&[Some(0), Some(1), Some(2)], &[Some(3), Some(4), _N]], FRESH, (Some(1), 2)),
            ("stays put when nothing before it is empty", &[&[Some(0), Some(1), Some(2)]], (Some(0), 2), (Some(0), 2)),
            // v2.9.1: an error slot is never a destination, walking back as forward.
            ("never lands on an empty error slot", &[&[Some(0), Some(1), Some(2), _N]], FRESH, FRESH),
            ("a cursor past the end of the tuples becomes null", &[&[Some(0), Some(1)]], (Some(3), 0), FRESH),
            ("a null cursor with no tuples stays null", &[], FRESH, FRESH),
            ("the first slot of the first tuple does not move", &[&[_N, _N, _N]], (Some(0), 0), (Some(0), 0)),
        ];
        for (name, tuples, from, to) in rows {
            let mut s = session_with(tuples, *from);
            s.previous_slot();
            assert_eq!(cursor(&s), *to, "{name}");
        }
    }
}
