//! Rust port of `engine/axesTypeConfigs.ts`: what a graph type IS, as data. How many clicks it asks for, what
//! values those clicks carry, which refusals the values must pass, and how its axes are built. The calibration
//! session walks a declaration; nothing here depends on the session, so the dependency runs one way.
//!
//! Every prompt, step name, slot name and caption is the text the user reads, and matches the TypeScript
//! character for character (the golden replay compares the whole declaration).
//!
//! The TypeScript declares behavior as function-valued fields on each config object. Here the data is a plain
//! struct and each function-valued field is a method on [`AxesTypeConfig`] that dispatches on [`GraphType`];
//! `has_*` and `Option` returns say whether the type declares the function at all, which is a question the
//! session asks (a type without `stepsForOptions` keeps its fixed steps).
//!
//! Seams: `buildAxes` returns the core crate's [`AnyAxes`]. Functions that take an axes (`derivedTupleValue`,
//! `extractOptions`, ...) are typed to one axes class in the TypeScript; given the wrong class here they answer
//! as if the function were absent (`None`). The calibration session (ported separately) unrolls a repeating
//! step group and passes the unrolled steps to [`check_guards`].

use std::collections::BTreeMap;

use plottracer_core::algorithms::color_bar::check_strip_geometry;
use plottracer_core::algorithms::color_scale::{check_color_scale_values, ColorScaleRefusal};
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::histogram::{bin_from_corners, BinCorner};
use plottracer_core::algorithms::color_bar::Point2D;
use plottracer_core::model::axes::bar::BarAxes;
use plottracer_core::model::axes::circular_chart_recorder::{CircularChartRecorderAxes, RotationDirection, RotationTime};
use plottracer_core::model::axes::map::MapAxes;
use plottracer_core::model::axes::pie::{meeting_from_text, PieAxes};
use plottracer_core::model::axes::polar::PolarAxes;
use plottracer_core::model::axes::spider::SpiderAxes;
use plottracer_core::model::axes::ternary::TernaryAxes;
use plottracer_core::model::axes::types::{Axes, AxesMetadata};
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::bar_interval::{bar_seating, near_end_is_first, BarEnd};
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::date_conversion::Clock;
use plottracer_core::model::export_precision::{half_pixel_resolution, round_to_resolution};
use plottracer_core::model::input_parser::{InputParser, Parsed};
use plottracer_core::model::math_functions::{circle_through, js, sine_between, MIN_READABLE_SINE};
use plottracer_core::model::plot_data_axes::AnyAxes;
use serde_json::{json, Map, Value};

use crate::category_tick_overlay::CONVENTION_LABELS;
use crate::heatmap_refusals::{DECLARED_CATEGORY_KEY_REFUSAL, STRIP_NOT_A_LINE_REFUSAL};

/// Options and global values: string to string, as the TypeScript's `Record<string, string>` (a checkbox is
/// `'true'`/`'false'`).
pub type StrMap = BTreeMap<String, String>;

// ---------------------------------------------------------------------------------------------------------------
// The declaration's shape
// ---------------------------------------------------------------------------------------------------------------

/// Which Calibration slot a typed value fills. `Dz` is a slot, not a Z axis: spider and ternary keep a NAME
/// there, the bar and heatmap walks a COUNT.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueSlot {
    Dx,
    Dy,
    Dz,
}

impl ValueSlot {
    pub fn as_str(self) -> &'static str {
        match self {
            ValueSlot::Dx => "dx",
            ValueSlot::Dy => "dy",
            ValueSlot::Dz => "dz",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibValueField {
    /// Stable identity within its step (input testid, React key).
    pub key: String,
    pub label: String,
    pub field: ValueSlot,
    /// May be left blank because the model has an answer for "not given" (a spoke or corner name).
    pub optional: bool,
    /// Prefilled when the step becomes active; the user walks past it and can change it, so it is not an
    /// invention.
    pub default_value: Option<String>,
    /// What a blank optional field is stored as (default "0"). Declared because "0" is a real answer in a slot
    /// that holds text: a blank name must stay blank so the axes class falls back to "Axis N".
    pub blank_value: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibStepInfo {
    pub key: String,
    pub label: String,
    /// Marker color of the placed handle.
    pub color: String,
    pub prompt: String,
    /// Values collected for this step's point, in entry order; empty for a point that needs none.
    pub value_fields: Vec<CalibValueField>,
    /// Hang the handle's label below the reticle: declared per step because only the config knows its own
    /// crowding (the heatmap's four key clicks along one strip).
    pub label_below: bool,
    /// What to say when this step's pixel arrived by `commonOrigin` reuse, because `prompt` is written for
    /// someone about to click.
    pub reused_prompt: Option<String>,
}

/// A step group repeated once per unit the FIGURE has (spider axes, pie outline points), appended after the
/// fixed steps. `min` is a floor on calibrating, not on adding.
#[derive(Debug, Clone, PartialEq)]
pub struct RepeatingStepInfo {
    /// Template for one repeat; its key and label gain the 1-based repeat number.
    pub step: CalibStepInfo,
    pub noun: &'static str,
    /// Declared, not derived: "axis" pluralizes to "axes".
    pub noun_plural: &'static str,
    pub hint: &'static str,
    pub min: usize,
}

/// A value collected once after every click, not tied to a click (the chart recorder's start time, the pie's
/// total).
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalFieldInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub default_value: Option<&'static str>,
    /// Asked for only while this option is ticked.
    pub only_when: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AxesOptionKind {
    Checkbox { default: bool },
    Choice { choices: Vec<(&'static str, &'static str)>, default: &'static str },
    Text { default: &'static str, placeholder: Option<&'static str> },
}

/// One calibration SETTING (log scale, orientation, units), as distinct from a measured global value.
#[derive(Debug, Clone, PartialEq)]
pub struct AxesOption {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: AxesOptionKind,
    /// Shown only while this other option is on: for a control meaningless in the other state.
    pub only_when: Option<&'static str>,
    /// Shown always, disabled unless this other option is on: the question still exists, this axis is just not
    /// asked it, and a vanished control would take its value with it unseen.
    pub active_when: Option<&'static str>,
    /// The row heading this option belongs under; which options belong together is a fact about the figure.
    pub group: Option<&'static str>,
    /// Start on a new line within its group (a statement about meaning, not width).
    pub new_row: bool,
}

/// "When `option` is on, these calibration values may not be zero or change sign": declared per config so a log
/// option cannot be added without deciding this.
#[derive(Debug, Clone, PartialEq)]
pub struct LogScaleGuard {
    pub option: &'static str,
    pub points: Vec<i64>,
    pub field: ValueSlot,
    pub label: &'static str,
    /// An option under which the axis is not a scale at all (a heatmap category axis), so there is nothing to
    /// check.
    pub unless: Option<&'static str>,
}

/// Two pixel-space directions that must not be parallel, or the 2x2 transform is singular and every value reads
/// NaN while calibrate() still succeeds.
#[derive(Debug, Clone, PartialEq)]
pub struct ParallelAxisGuard {
    pub v1: (&'static str, &'static str),
    pub v2: (&'static str, &'static str),
    pub label: &'static str,
    /// The whole refusal where the default sentence ("no scale") would be untrue (a bar's value scale survives).
    pub message: Option<&'static str>,
}

/// Where a radial guard measures from: a clicked step, or the center of the circle three steps fit (the chart
/// recorder derives its center).
#[derive(Debug, Clone, PartialEq)]
pub enum RadialOrigin {
    Step(&'static str),
    FitFrom([&'static str; 3]),
}

/// When the type's model does not depend on the two radii differing. The only rule today answers from the
/// options: polar read through its measured frame has no radial scale to be zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadialSkip {
    /// Skip unless the `isCircular` option is on.
    UnlessCircular,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RadialDistinctGuard {
    pub skip_when: Option<RadialSkip>,
    pub origin: RadialOrigin,
    pub p1: &'static str,
    pub p2: &'static str,
    pub label: &'static str,
}

impl RadialDistinctGuard {
    pub fn skips(&self, _cal: &Calibration, options: &StrMap) -> bool {
        match self.skip_when {
            Some(RadialSkip::UnlessCircular) => !option_bool(options, "isCircular"),
            None => false,
        }
    }
}

/// One shared-corner pairing: on arrival at `to`, reuse `from`'s pixel and prefill these values.
#[derive(Debug, Clone, PartialEq)]
pub struct CommonOriginPair {
    pub from: &'static str,
    pub to: &'static str,
    pub prefill: Option<Vec<&'static str>>,
}

/// The TypeScript accepts one pair or a list of pairs.
#[derive(Debug, Clone, PartialEq)]
pub enum CommonOrigin {
    One(CommonOriginPair),
    Many(Vec<CommonOriginPair>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CategoryTicks {
    pub start_step: &'static str,
    pub end_step: &'static str,
}

/// A stage after calibration that the card shows as its own heading (bar categories, the heatmap grid).
#[derive(Debug, Clone, PartialEq)]
pub struct SecondStage {
    pub label: &'static str,
    pub ending: &'static str,
    pub done: Option<&'static str>,
    pub precondition: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxesKind {
    Xy,
    Bar,
    Polar,
    Ternary,
    Map,
    Ccr,
    Spider,
    Pie,
}

impl AxesKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AxesKind::Xy => "xy",
            AxesKind::Bar => "bar",
            AxesKind::Polar => "polar",
            AxesKind::Ternary => "ternary",
            AxesKind::Map => "map",
            AxesKind::Ccr => "ccr",
            AxesKind::Spider => "spider",
            AxesKind::Pie => "pie",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoExtractKind {
    Curve,
    AlongAxes,
    BoundingBox,
    /// Boxes with whiskers, read by the marks they are drawn with.
    Boxes,
    None,
}

impl AutoExtractKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AutoExtractKind::Curve => "curve",
            AutoExtractKind::AlongAxes => "along-axes",
            AutoExtractKind::BoundingBox => "bounding-box",
            AutoExtractKind::Boxes => "boxes",
            AutoExtractKind::None => "none",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportShape {
    Flat,
    Tuples,
    Bins,
    Heatmap,
    Contour,
    /// An Area figure with a line or an area on it.
    Shapes,
    /// A mosaic's tiles, by their four edges.
    Tiles,
}

impl ExportShape {
    pub fn as_str(self) -> &'static str {
        match self {
            ExportShape::Flat => "flat",
            ExportShape::Tuples => "tuples",
            ExportShape::Bins => "bins",
            ExportShape::Heatmap => "heatmap",
            ExportShape::Contour => "contour",
            ExportShape::Shapes => "shapes",
            ExportShape::Tiles => "tiles",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputPanel {
    Heatmap,
    Bins,
    Spider,
    Bar,
    Tiles,
}

impl OutputPanel {
    pub fn as_str(self) -> &'static str {
        match self {
            OutputPanel::Heatmap => "heatmap",
            OutputPanel::Bins => "bins",
            OutputPanel::Spider => "spider",
            OutputPanel::Bar => "bar",
            OutputPanel::Tiles => "tiles",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TupleMembers {
    Object,
    Independent,
}

impl TupleMembers {
    pub fn as_str(self) -> &'static str {
        match self {
            TupleMembers::Object => "object",
            TupleMembers::Independent => "independent",
        }
    }
}

/// Something the panel should SAY about a tuple though its reading stands: a report, never a refusal. A bar's
/// value is measured from the figure's origin whatever its near end's y.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TupleAdvisory {
    OffBaseline,
}

impl TupleAdvisory {
    pub fn as_str(self) -> &'static str {
        "off-baseline"
    }
}

/// The graph type (the dropdown entry), which decides every function-valued field. Not the axes class:
/// Histogram is XY axes captured as bins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphType {
    Xy,
    Categorical,
    Forest,
    Histogram,
    Bar,
    Span,
    Stacked,
    BoxPlot,
    Candlestick,
    Pie,
    Heatmap,
    Mosaic,
    Bubble,
    Map,
    Spider,
    Polar,
    Ternary,
    Ccr,
    Contour,
}

/// The data half of `derivedTupleValue`; its functions are [`AxesTypeConfig`] methods.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedTupleValue {
    pub label: &'static str,
}

/// The plain view of one captured point a derived value reads: its pixel and its reading (None when the axes
/// gave none).
#[derive(Debug, Clone, PartialEq)]
pub struct DataPointView {
    pub px: f64,
    pub py: f64,
    pub data: Option<Vec<f64>>,
}

/// The context of a derived value: an exploded pie slice's own apex, and the base a stacked segment rests on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TupleContext {
    pub apex: Option<(f64, f64)>,
    pub stack_base: Option<f64>,
}

/// What `buildAxes` needs beyond the calibration. `clock` is what the TypeScript takes from the process: the zone
/// a date is read in, and "now" for a bare time.
pub struct BuildAxesContext<'a> {
    pub global_values: &'a StrMap,
    pub options: &'a StrMap,
    /// Natural height of the loaded image (only map axes use it, for a bottom-left origin); 0 with no image.
    pub image_height: f64,
    pub clock: &'a Clock<'a>,
}

/// Axes-metadata key recording which graph type built an axes instance, so the distinction survives a project
/// file without inventing an axes class name no other reader knows.
pub const GRAPH_TYPE_METADATA_KEY: &str = "graphType";

pub const HISTOGRAM_SLOTS: [&str; 2] = ["Bin start", "Bin end"];
pub const OPPOSITE_CORNER_SLOTS: [&str; 2] = ["Corner", "Opposite corner"];
/// The one mark of a series that holds the points beyond the whiskers of another's boxes: any number to a category.
pub const OUTLIER_SLOTS: [&str; 1] = ["Outlier"];
pub const BOX_PLOT_SLOTS: [&str; 5] = ["Whisker Lo", "Q1", "Median", "Q3", "Whisker Hi"];
pub const CANDLESTICK_SLOTS: [&str; 4] = ["Low", "Open", "Close", "High"];
pub const PIE_SECTOR_SLOTS: [&str; 2] = ["Sector start", "Sector end"];
/// How near the rim (as a fraction of the radius) a sector click snaps onto it.
pub const PIE_RIM_SNAP_FRACTION: f64 = 0.08;

/// Calibration indices of the heatmap's (and contour's) colour-key clicks.
pub struct HeatmapKeyPoints {
    pub strip_from: i64,
    pub strip_to: i64,
    pub tick_a: i64,
    pub tick_b: i64,
}
pub const HEATMAP_KEY_POINTS: HeatmapKeyPoints = HeatmapKeyPoints { strip_from: 4, strip_to: 5, tick_a: 6, tick_b: 7 };

#[derive(Debug, Clone, PartialEq)]
pub struct AxesTypeConfig {
    pub graph_type: GraphType,
    pub id: &'static str,
    pub label: &'static str,
    /// The FIXED steps; a type with a repeating group appends its repeats after these.
    pub fixed_steps: Vec<CalibStepInfo>,
    pub repeating_step: Option<RepeatingStepInfo>,
    pub calibration_dimensions: Option<usize>,
    pub data_dim: usize,
    pub value_labels: Vec<&'static str>,
    pub global_fields: Vec<GlobalFieldInfo>,
    pub tuple_noun: Option<&'static str>,
    pub tuple_members: Option<TupleMembers>,
    pub chain_tuples: Option<bool>,
    pub measured_from_figure_origin: Option<bool>,
    pub derived_tuple_value: Option<DerivedTupleValue>,
    pub auto_extract_kind: Option<AutoExtractKind>,
    pub auto_extract_refusal: Option<&'static str>,
    pub error_bars_refusal: Option<&'static str>,
    pub error_value_slots: Option<Vec<usize>>,
    pub export_shape: Option<ExportShape>,
    pub output_panel: Option<OutputPanel>,
    pub captures_as_box: Option<bool>,
    pub interval_slots: Option<(&'static str, &'static str)>,
    pub slots_ordered_by_value: Option<bool>,
    pub category_ticks: Option<CategoryTicks>,
    pub second_stage: Option<SecondStage>,
    pub common_origin: Option<CommonOrigin>,
    pub common_origin_always: Option<bool>,
    pub default_slots: Option<Vec<&'static str>>,
    pub capture_labels: Option<Vec<&'static str>>,
    pub options: Option<Vec<AxesOption>>,
    pub axes_kind: AxesKind,
    pub supports_curve_fit: Option<bool>,
    pub supports_geometry: Option<bool>,
    pub log_scale_guards: Option<Vec<LogScaleGuard>>,
    pub distinct_pixel_steps: Option<Vec<Vec<&'static str>>>,
    pub parallel_axis_guard: Option<ParallelAxisGuard>,
    pub radial_distinct_guard: Option<RadialDistinctGuard>,
}

// ---------------------------------------------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------------------------------------------

/// `String(v ?? '')` for a calibration slot.
fn cal_text(v: Option<&CalValue>) -> String {
    match v {
        None => String::new(),
        Some(CalValue::Num(n)) => js::number_to_string(*n),
        Some(CalValue::Str(s)) => s.clone(),
    }
}

fn slot_of(cal: &Calibration, index: i64, slot: ValueSlot) -> Option<CalValue> {
    let p = cal.get_point(index)?;
    match slot {
        ValueSlot::Dx => p.dx,
        ValueSlot::Dy => p.dy,
        ValueSlot::Dz => p.dz,
    }
}

/// `parseFloat(String(cal.getPoint(i)?.<slot> ?? ''))`.
fn slot_float(cal: &Calibration, index: i64, slot: ValueSlot) -> f64 {
    js::parse_float(&cal_text(slot_of(cal, index, slot).as_ref()))
}

fn is_integer(n: f64) -> bool {
    n.is_finite() && n.trunc() == n
}

fn step_index(steps: &[CalibStepInfo], key: &str) -> i64 {
    steps.iter().position(|s| s.key == key).map_or(-1, |i| i as i64)
}

fn vf(key: &str, label: &str, field: ValueSlot) -> CalibValueField {
    CalibValueField {
        key: key.to_string(),
        label: label.to_string(),
        field,
        optional: false,
        default_value: None,
        blank_value: None,
    }
}

impl CalibValueField {
    fn optional(mut self) -> Self {
        self.optional = true;
        self
    }
    fn default_value(mut self, v: &str) -> Self {
        self.default_value = Some(v.to_string());
        self
    }
    fn blank_value(mut self, v: &str) -> Self {
        self.blank_value = Some(v.to_string());
        self
    }
}

fn step(key: &str, label: &str, color: &str, prompt: &str, value_fields: Vec<CalibValueField>) -> CalibStepInfo {
    CalibStepInfo {
        key: key.to_string(),
        label: label.to_string(),
        color: color.to_string(),
        prompt: prompt.to_string(),
        value_fields,
        label_below: false,
        reused_prompt: None,
    }
}

impl CalibStepInfo {
    fn label_below(mut self) -> Self {
        self.label_below = true;
        self
    }
}

fn checkbox(key: &'static str, label: &'static str, default: bool) -> AxesOption {
    AxesOption { key, label, kind: AxesOptionKind::Checkbox { default }, only_when: None, active_when: None, group: None, new_row: false }
}

fn choice(key: &'static str, label: &'static str, default: &'static str, choices: &[(&'static str, &'static str)]) -> AxesOption {
    AxesOption {
        key,
        label,
        kind: AxesOptionKind::Choice { choices: choices.to_vec(), default },
        only_when: None,
        active_when: None,
        group: None,
        new_row: false,
    }
}

fn text(key: &'static str, label: &'static str, default: &'static str, placeholder: Option<&'static str>) -> AxesOption {
    AxesOption { key, label, kind: AxesOptionKind::Text { default, placeholder }, only_when: None, active_when: None, group: None, new_row: false }
}

impl AxesOption {
    fn only_when(mut self, k: &'static str) -> Self {
        self.only_when = Some(k);
        self
    }
    fn active_when(mut self, k: &'static str) -> Self {
        self.active_when = Some(k);
        self
    }
    fn group(mut self, g: &'static str) -> Self {
        self.group = Some(g);
        self
    }
    fn new_row(mut self) -> Self {
        self.new_row = true;
        self
    }
}

fn log_guard(option: &'static str, points: [i64; 2], field: ValueSlot, label: &'static str, unless: Option<&'static str>) -> LogScaleGuard {
    LogScaleGuard { option, points: points.to_vec(), field, label, unless }
}

fn metadata_with(axes: &dyn Axes, extra: &[(&str, &str)]) -> AxesMetadata {
    let mut meta = axes.get_metadata();
    for (k, v) in extra {
        meta.insert((*k).to_string(), Value::String((*v).to_string()));
    }
    meta
}

fn set_graph_type(axes: &mut dyn Axes, extra: &[(&str, &str)]) {
    let meta = metadata_with(axes, extra);
    axes.set_metadata(&meta);
}

fn bool_str(b: bool) -> String {
    if b { "true" } else { "false" }.to_string()
}

/// `String(meta[key] ?? fallback)` for metadata values, which a project file may hold as any JSON.
fn meta_string(meta: &AxesMetadata, key: &str, fallback: &str) -> String {
    match meta.get(key) {
        None | Some(Value::Null) => fallback.to_string(),
        Some(v) => js_string_of(v),
    }
}

/// JavaScript's `String(v)` for a JSON value.
fn js_string_of(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => bool_str(*b),
        Value::Number(n) => js::number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| if x.is_null() { String::new() } else { js_string_of(x) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

fn meta_is(meta: &AxesMetadata, key: &str, want: &str) -> bool {
    matches!(meta.get(key), Some(Value::String(s)) if s == want)
}

fn opts(pairs: &[(&str, String)]) -> StrMap {
    pairs.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}

const CALIBRATION_FAILED: &str = "Calibration failed - check the entered data values are valid numbers.";

// ---------------------------------------------------------------------------------------------------------------
// The free functions
// ---------------------------------------------------------------------------------------------------------------

/// Reads an option as a boolean, for a checkbox option.
pub fn option_bool(options: &StrMap, key: &str) -> bool {
    options.get(key).is_some_and(|v| v == "true")
}

/// Every option's default, as the string map `buildAxes` expects.
pub fn default_option_values(config: &AxesTypeConfig) -> StrMap {
    let mut values = StrMap::new();
    for opt in config.options.iter().flatten() {
        let v = match &opt.kind {
            AxesOptionKind::Checkbox { default } => bool_str(*default),
            AxesOptionKind::Choice { default, .. } => default.to_string(),
            AxesOptionKind::Text { default, .. } => default.to_string(),
        };
        values.insert(opt.key.to_string(), v);
    }
    values
}

/// True when two steps must never share a pixel, per the config's own declaration (filters the reuse-pixel
/// buttons; the calibration itself is guarded by [`check_guards`], which also covers drags).
pub fn must_differ(config: &AxesTypeConfig, a: &str, b: &str) -> bool {
    config.distinct_pixel_steps.iter().flatten().any(|g| g.contains(&a) && g.contains(&b))
}

/// Can a calibration from `a` be adopted by `b` unchanged: the same axes kind and the same ordered step KEYS
/// (whether the placed handles mean the same thing).
pub fn calibration_compatible(a: &AxesTypeConfig, b: &AxesTypeConfig) -> bool {
    if a.axes_kind != b.axes_kind {
        return false;
    }
    if a.fixed_steps.len() != b.fixed_steps.len() {
        return false;
    }
    a.fixed_steps.iter().zip(&b.fixed_steps).all(|(x, y)| x.key == y.key)
}

/// Every pairing a type declares, however it declared them.
pub fn common_origin_pairs(config: &AxesTypeConfig) -> Vec<CommonOriginPair> {
    match &config.common_origin {
        None => Vec::new(),
        Some(CommonOrigin::One(p)) => vec![p.clone()],
        Some(CommonOrigin::Many(v)) => v.clone(),
    }
}

/// What the walk should reuse on arrival at `next_step_key`: the donor step and the values to prefill, or None.
/// Reuse is an offer on arrival: it never overwrites a pixel already placed by hand. The prefill is trimmed to the
/// fields `to_step` actually has, because the walk can reshape them (a heatmap category edge takes no value).
pub fn common_origin_reuse(
    config: &AxesTypeConfig,
    enabled: bool,
    next_step_key: Option<&str>,
    placed: &dyn Fn(&str) -> bool,
    to_step: Option<&CalibStepInfo>,
) -> Option<(String, Vec<String>)> {
    if !enabled && config.common_origin_always != Some(true) {
        return None;
    }
    let shared = common_origin_pairs(config).into_iter().find(|p| Some(p.to) == next_step_key)?;
    if !placed(shared.from) || placed(shared.to) {
        return None;
    }
    let mut prefill: Vec<String> = shared.prefill.iter().flatten().map(|s| s.to_string()).collect();
    if let Some(step) = to_step {
        prefill.truncate(step.value_fields.len());
    }
    Some((shared.from.to_string(), prefill))
}

/// Pre-calibration refusals, run before any axes class sees the values: an axes class refuses at most with a
/// bare false, so the refusal that says WHY runs first. Returns the message, or None when usable.
///
/// `steps` are the steps the Calibration was built from, in order (the unrolled list for a repeating type);
/// required, because defaulting to the fixed steps is right for eight types and silently wrong for a spider.
pub fn check_guards(
    config: &AxesTypeConfig,
    cal: &Calibration,
    options: &StrMap,
    global_values: &StrMap,
    steps: &[CalibStepInfo],
    clock: &Clock,
) -> Option<String> {
    for g in config.log_scale_guards.iter().flatten() {
        if !option_bool(options, g.option) {
            continue;
        }
        if g.unless.is_some_and(|u| option_bool(options, u)) {
            continue;
        }
        let vals: Vec<f64> = g.points.iter().map(|&i| slot_float(cal, i, g.field)).collect();
        // A zero endpoint or a sign mix has no logarithm; NaN entries are left to the parser.
        let any_zero = vals.iter().any(|&v| v == 0.0);
        let mixed = vals.iter().any(|&v| v > 0.0) && vals.iter().any(|&v| v < 0.0);
        if any_zero || mixed {
            return Some(format!(
                "A log {} scale cannot pass through zero or change sign - enter non-zero values with the same sign (e.g. 1 and 100).",
                g.label
            ));
        }
    }
    // Two points of one axis on a single pixel: checked on the real invariant so every route in (drags too) is
    // caught.
    for group in config.distinct_pixel_steps.iter().flatten() {
        for i in 0..group.len() {
            for j in i + 1..group.len() {
                let ai = step_index(steps, group[i]);
                let bi = step_index(steps, group[j]);
                if let (Some(a), Some(b)) = (cal.get_point(ai), cal.get_point(bi)) {
                    if a.px == b.px && a.py == b.py {
                        let la = usize::try_from(ai).ok().and_then(|k| steps.get(k)).map_or(group[i], |s| s.label.as_str());
                        let lb = usize::try_from(bi).ok().and_then(|k| steps.get(k)).map_or(group[j], |s| s.label.as_str());
                        return Some(format!(
                            "{la} and {lb} are on the same pixel - they must be different points, or the calibration has no scale."
                        ));
                    }
                }
            }
        }
    }
    // Distinct but collinear, after the same-pixel check so that case keeps its own sentence. The threshold is an
    // ANGLE (|sin|), so it does not tighten as the figure is photographed larger.
    if let Some(pag) = &config.parallel_axis_guard {
        let dir_of = |pair: (&str, &str)| -> Option<(f64, f64)> {
            let a = cal.get_point(step_index(steps, pair.0))?;
            let b = cal.get_point(step_index(steps, pair.1))?;
            Some((a.px - b.px, a.py - b.py))
        };
        if let (Some(d1), Some(d2)) = (dir_of(pag.v1), dir_of(pag.v2)) {
            if sine_between(d1.0, d1.1, d2.0, d2.1) < MIN_READABLE_SINE {
                return Some(match pag.message {
                    Some(m) => m.to_string(),
                    None => format!(
                        "The {} calibration axes are parallel - they must point in different directions, or the calibration has no scale.",
                        pag.label
                    ),
                });
            }
        }
    }
    // Equal radii make the radial scale zero (polar), measured from a clicked origin or a fitted center.
    if let Some(rdg) = &config.radial_distinct_guard {
        let pixel_of = |key: &str| cal.get_point(step_index(steps, key)).map(|p| (p.px, p.py));
        let origin = match &rdg.origin {
            RadialOrigin::Step(k) => pixel_of(k),
            RadialOrigin::FitFrom(keys) => {
                let pts: Vec<Option<(f64, f64)>> = keys.iter().map(|k| pixel_of(k)).collect();
                if pts.iter().any(Option::is_none) {
                    None
                } else {
                    let p: Vec<(f64, f64)> = pts.into_iter().flatten().collect();
                    let c = circle_through([[p[0].0, p[0].1], [p[1].0, p[1].1], [p[2].0, p[2].1]]);
                    // Collinear clicks describe no circle: the axes class's own refusal, not a second sentence.
                    if c.x0.is_finite() && c.y0.is_finite() { Some((c.x0, c.y0)) } else { None }
                }
            }
        };
        let dist_to = |key: &str| -> Option<f64> {
            let o = origin?;
            let p = pixel_of(key)?;
            Some(v8::hypot2(p.0 - o.0, p.1 - o.1))
        };
        if let (Some(d1), Some(d2)) = (dist_to(rdg.p1), dist_to(rdg.p2)) {
            if (d2 - d1).abs() < 1e-6 && !rdg.skips(cal, options) {
                return Some(format!(
                    "The {} calibration points are the same distance from the origin - they must be at different radii, or the calibration has no radial scale.",
                    rdg.label
                ));
            }
        }
    }
    // The type's own check on the typed values, last because most specific; declared on the config so both doors
    // (the click path and a loaded file) run it.
    config.check_values(cal, options, global_values, clock)
}

// ---------------------------------------------------------------------------------------------------------------
// The sixteen declarations
// ---------------------------------------------------------------------------------------------------------------

fn base(graph_type: GraphType, id: &'static str, label: &'static str, axes_kind: AxesKind) -> AxesTypeConfig {
    AxesTypeConfig {
        graph_type,
        id,
        label,
        fixed_steps: Vec::new(),
        repeating_step: None,
        calibration_dimensions: None,
        data_dim: 2,
        value_labels: Vec::new(),
        global_fields: Vec::new(),
        tuple_noun: None,
        tuple_members: None,
        chain_tuples: None,
        measured_from_figure_origin: None,
        derived_tuple_value: None,
        auto_extract_kind: None,
        auto_extract_refusal: None,
        error_bars_refusal: None,
        error_value_slots: None,
        export_shape: None,
        output_panel: None,
        captures_as_box: None,
        interval_slots: None,
        slots_ordered_by_value: None,
        category_ticks: None,
        second_stage: None,
        common_origin: None,
        common_origin_always: None,
        default_slots: None,
        capture_labels: None,
        options: None,
        axes_kind,
        supports_curve_fit: None,
        supports_geometry: None,
        log_scale_guards: None,
        distinct_pixel_steps: None,
        parallel_axis_guard: None,
        radial_distinct_guard: None,
    }
}

fn xy_common_origin() -> CommonOrigin {
    CommonOrigin::One(CommonOriginPair { from: "x1", to: "y1", prefill: Some(vec!["0"]) })
}

fn xy_steps() -> Vec<CalibStepInfo> {
    vec![
        step("x1", "X1", "#e0a458", "Click a labeled tick mark on the X axis and enter the number printed there - with Common origin ticked, the corner labeled on both axes, which Y1 then shares", vec![vf("x1", "X", ValueSlot::Dx)]),
        step("x2", "X2", "#e0a458", "Click a second labeled tick mark on the X axis, with a different number, and enter it", vec![vf("x2", "X", ValueSlot::Dx)]),
        step("y1", "Y1", "#5fb4e0", "Click a labeled tick mark on the Y axis and enter the number printed there", vec![vf("y1", "Y", ValueSlot::Dy)]),
        step("y2", "Y2", "#5fb4e0", "Click a second labeled tick mark on the Y axis, with a different number, and enter it", vec![vf("y2", "Y", ValueSlot::Dy)]),
    ]
}

fn xy_log_guards() -> Vec<LogScaleGuard> {
    vec![log_guard("isLogX", [0, 1], ValueSlot::Dx, "X", None), log_guard("isLogY", [2, 3], ValueSlot::Dy, "Y", None)]
}

fn xy_parallel() -> ParallelAxisGuard {
    ParallelAxisGuard { v1: ("x1", "x2"), v2: ("y1", "y2"), label: "X and Y", message: None }
}

fn xy_options() -> Vec<AxesOption> {
    vec![checkbox("isLogX", "Log X", false), checkbox("isLogY", "Log Y", false), checkbox("skipRotation", "Skip rotation", false)]
}

/// The options of a figure whose axes may leave out a stretch.
fn xy_options_with_breaks() -> Vec<AxesOption> {
    let mut o = xy_options();
    o.extend([checkbox("isBrokenX", "Broken X", false), checkbox("isBrokenY", "Broken Y", false)]);
    o
}

/// The three points of a break: where it is, and two numbers past it.
fn break_steps(axis: &str, key: &str, slot: ValueSlot, color: &'static str) -> [CalibStepInfo; 3] {
    let label = |one: &str, of: &str| if key == "b" { one.to_string() } else { format!("{} {of}", key.to_uppercase()) };
    let (at, one, two) = (format!("{key}break"), format!("{key}past1"), format!("{key}past2"));
    [
        step(&at, &label("Break", "break"), color, &format!("Click the break: the middle of the mark where {axis} leaves out a stretch"), vec![]),
        step(&one, &label("Past 1", "past 1"), color, &format!("Click a labeled tick mark PAST the break on {axis} and enter the number printed there"), vec![vf(&one, "value", slot)]),
        step(&two, &label("Past 2", "past 2"), color, &format!("Click a second labeled tick mark PAST the break on {axis}, with a different number, and enter it"), vec![vf(&two, "value", slot)]),
    ]
}

/// The usual steps, and three more for each axis said to be broken; None where none is.
fn with_breaks(steps: &[CalibStepInfo], options: &StrMap) -> Option<Vec<CalibStepInfo>> {
    let mut out = steps.to_vec();
    for (option, axis, key, slot, color) in [("isBrokenX", "the X axis", "x", ValueSlot::Dx, "#c2703d"), ("isBrokenY", "the Y axis", "y", ValueSlot::Dy, "#2f7fae"), ("isBroken", "the value axis", "b", ValueSlot::Dy, "#c2703d")] {
        if option_bool(options, option) {
            out.extend(break_steps(axis, key, slot, color));
        }
    }
    (out.len() > steps.len()).then_some(out)
}

pub fn xy_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        supports_curve_fit: Some(true),
        supports_geometry: Some(true),
        data_dim: 2,
        value_labels: vec!["X", "Y"],
        common_origin: Some(xy_common_origin()),
        log_scale_guards: Some(xy_log_guards()),
        distinct_pixel_steps: Some(vec![vec!["x1", "x2"], vec!["y1", "y2"]]),
        parallel_axis_guard: Some(xy_parallel()),
        options: Some(xy_options_with_breaks()),
        fixed_steps: xy_steps(),
        ..base(GraphType::Xy, "xy", "XY", AxesKind::Xy)
    }
}

pub fn contour_axes_config() -> AxesTypeConfig {
    let mut options = xy_options();
    options.push(checkbox("isLogLevel", "Log level", false));
    options.push(checkbox("hasColourKey", "Color key", false));
    AxesTypeConfig {
        graph_type: GraphType::Contour,
        id: "contour",
        label: "Contour",
        supports_curve_fit: Some(false),
        supports_geometry: Some(false),
        export_shape: Some(ExportShape::Contour),
        options: Some(options),
        ..xy_axes_config()
    }
}

pub fn histogram_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        output_panel: Some(OutputPanel::Bins),
        export_shape: Some(ExportShape::Bins),
        auto_extract_kind: Some(AutoExtractKind::BoundingBox),
        data_dim: 2,
        value_labels: vec!["X", "Y"],
        common_origin: Some(xy_common_origin()),
        default_slots: Some(HISTOGRAM_SLOTS.to_vec()),
        tuple_noun: Some("bin"),
        fixed_steps: xy_steps(),
        log_scale_guards: Some(xy_log_guards()),
        distinct_pixel_steps: Some(vec![vec!["x1", "x2"], vec!["y1", "y2"]]),
        parallel_axis_guard: Some(xy_parallel()),
        options: Some(xy_options_with_breaks()),
        derived_tuple_value: Some(DerivedTupleValue { label: "Height" }),
        ..base(GraphType::Histogram, "histogram", "Histogram", AxesKind::Xy)
    }
}

const AXIS_KINDS: &[(&str, &str)] = &[("false", "Values"), ("true", "Categories")];

/// A bubble chart: points whose width counts too, one series for each color.
pub fn bubble_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        graph_type: GraphType::Bubble,
        id: "bubble",
        label: "Bubble",
        supports_curve_fit: Some(false),
        supports_geometry: Some(false),
        auto_extract_kind: Some(AutoExtractKind::BoundingBox),
        tuple_noun: Some("bubble"),
        // the third slot holds how many names an axis has
        calibration_dimensions: Some(3),
        options: Some(vec![
            choice("xIsCategory", "", "false", AXIS_KINDS).group("X axis"),
            checkbox("isLogX", "Log", false).group("X axis"),
            choice("yIsCategory", "", "false", AXIS_KINDS).group("Y axis"),
            checkbox("isLogY", "Log", false).group("Y axis"),
            checkbox("hasColourKey", "Color is a value, with a key", false).group("Color"),
            checkbox("isLogValue", "Log", false).active_when("hasColourKey").group("Color"),
            checkbox("skipRotation", "Skip rotation", false),
        ]),
        log_scale_guards: Some(vec![
            log_guard("isLogX", [0, 1], ValueSlot::Dx, "X", Some("xIsCategory")),
            log_guard("isLogY", [2, 3], ValueSlot::Dy, "Y", Some("yIsCategory")),
        ]),
        ..xy_axes_config()
    }
}

/// A mosaic (Marimekko) chart: tiles whose width and height both count, one series for each color.
pub fn mosaic_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        output_panel: Some(OutputPanel::Tiles),
        export_shape: Some(ExportShape::Tiles),
        auto_extract_kind: Some(AutoExtractKind::BoundingBox),
        captures_as_box: Some(true),
        default_slots: Some(OPPOSITE_CORNER_SLOTS.to_vec()),
        tuple_noun: Some("tile"),
        error_bars_refusal: Some("A mosaic's tiles have no error bars: a tile is measured by its four edges."),
        derived_tuple_value: None,
        fixed_steps: vec![
            step("x1", "X1", "#e0a458", "Click a point of known X: a tick on the X axis or, where none is printed, the left side of the first tile, with the value 0. With Common origin ticked, click the corner both axes start from", vec![vf("x1", "X", ValueSlot::Dx)]),
            step("x2", "X2", "#e0a458", "Click a second point of known X: another tick or, where none is printed, the right side of the last tile, with the value 100", vec![vf("x2", "X", ValueSlot::Dx)]),
            step("y1", "Y1", "#5fb4e0", "Click a point of known Y: a tick on the Y axis or, where none is printed, the foot of the tiles, with the value 0", vec![vf("y1", "Y", ValueSlot::Dy)]),
            step("y2", "Y2", "#5fb4e0", "Click a second point of known Y: another tick or, where none is printed, the top of the tiles, with the value 100", vec![vf("y2", "Y", ValueSlot::Dy)]),
        ],
        options: Some(vec![checkbox("skipRotation", "Skip rotation", false)]),
        log_scale_guards: None,
        ..AxesTypeConfig { graph_type: GraphType::Mosaic, id: "mosaic", label: "Mosaic", ..histogram_axes_config() }
    }
}

pub fn heatmap_axes_config() -> AxesTypeConfig {
    let kinds = AXIS_KINDS;
    let conventions: &[(&str, &str)] = &[("false", CONVENTION_LABELS.edge), ("true", CONVENTION_LABELS.centred)];
    AxesTypeConfig {
        output_panel: Some(OutputPanel::Heatmap),
        second_stage: Some(SecondStage { label: "Grid", ending: "Read cells", done: None, precondition: Some("It needs a rectangular grid of cells.") }),
        export_shape: Some(ExportShape::Heatmap),
        data_dim: 2,
        calibration_dimensions: Some(3),
        value_labels: vec!["X", "Y"],
        auto_extract_kind: Some(AutoExtractKind::None),
        auto_extract_refusal: Some("Auto-extract looks for a curve or a blob; a heatmap cell\u{2019}s value is its color. Detect or place the grid, then Read cells."),
        options: Some(vec![
            choice("xIsCategory", "", "false", kinds).group("X axis"),
            checkbox("isLogX", "Log", false).group("X axis"),
            choice("yIsCategory", "", "false", kinds).group("Y axis"),
            checkbox("isLogY", "Log", false).group("Y axis"),
            choice("xTicksCentred", "ticks at", "false", conventions).active_when("xIsCategory").group("X axis").new_row(),
            choice("yTicksCentred", "ticks at", "false", conventions).active_when("yIsCategory").group("Y axis").new_row(),
            choice("keyIsCategory", "", "false", kinds).group("Color key"),
            checkbox("isLogValue", "Log", false).group("Color key"),
            checkbox("skipRotation", "Skip rotation", false),
        ]),
        common_origin: Some(xy_common_origin()),
        common_origin_always: Some(true),
        log_scale_guards: Some(vec![
            log_guard("isLogX", [0, 1], ValueSlot::Dx, "X", Some("xIsCategory")),
            log_guard("isLogY", [2, 3], ValueSlot::Dy, "Y", Some("yIsCategory")),
        ]),
        distinct_pixel_steps: Some(vec![vec!["x1", "x2"], vec!["y1", "y2"], vec!["k1", "k2"]]),
        parallel_axis_guard: Some(xy_parallel()),
        fixed_steps: vec![
            step("x1", "C1 \u{d7} R1", "#e0a458", "Click where the FIRST column meets the FIRST row, and enter the X value there", vec![vf("x1", "X", ValueSlot::Dx)]),
            step("x2", "Cn \u{d7} R1", "#e0a458", "Click where the LAST column meets the FIRST row, then enter its X value and how many COLUMNS the figure has", vec![vf("x2", "X", ValueSlot::Dx), vf("x2n", "Columns", ValueSlot::Dz)]),
            step("y1", "C1 \u{d7} R1 (Y)", "#5fb4e0", "The same corner again - enter the Y value where the FIRST column meets the FIRST row", vec![vf("y1", "Y", ValueSlot::Dy)]),
            step("y2", "C1 \u{d7} Rn", "#5fb4e0", "Click where the FIRST column meets the LAST row, then enter its Y value and how many ROWS the figure has", vec![vf("y2", "Y", ValueSlot::Dy), vf("y2n", "Rows", ValueSlot::Dz)]),
            step("k1", "Key corner", "#a87fd4", "Drag across the color key from one corner to the opposite one - or click one corner now and the other next", vec![]).label_below(),
            step("k2", "Opposite corner", "#a87fd4", "Click the OPPOSITE corner of the color key", vec![]).label_below(),
            step("kv1", "Key value 1", "#d47fa8", "Click a labeled tick on the color key and enter the number printed there", vec![vf("kv1", "Value", ValueSlot::Dy)]),
            step("kv2", "Key value 2", "#d47fa8", "Click a second labeled tick on the color key and enter its number", vec![vf("kv2", "Value", ValueSlot::Dy)]),
        ],
        ..base(GraphType::Heatmap, "heatmap", "Heatmap", AxesKind::Xy)
    }
}

fn bar_steps() -> Vec<CalibStepInfo> {
    vec![
        step("p1", "P1", "#e0a458", "Click a labeled tick mark on the value axis and enter the number printed there", vec![vf("p1", "value", ValueSlot::Dy)]),
        step("p2", "P2", "#5fb4e0", "Click a second labeled tick mark on the value axis, with a different number, and enter it", vec![vf("p2", "value", ValueSlot::Dy)]),
        step("c1", "Cat 1", "#7c3aed", "Click where the FIRST category's tick mark meets the axis line", vec![]),
        step("c2", "Cat n", "#7c3aed", "Click where the LAST category's tick mark meets the axis line, then enter how many CATEGORIES the figure has", vec![vf("c2n", "Categories", ValueSlot::Dz)]),
    ]
}

fn bar_parallel() -> ParallelAxisGuard {
    ParallelAxisGuard {
        v1: ("p1", "p2"),
        v2: ("c1", "c2"),
        label: "value and category",
        message: Some("The category axis runs the same way as the value axis, so every bar would be filed by its value instead of its position. Click the two ends of the axis the CATEGORIES run along."),
    }
}

fn broken_axis() -> AxesOption {
    checkbox("isBroken", "Broken axis", false)
}

fn bar_options() -> Vec<AxesOption> {
    vec![checkbox("isLog", "Log scale", false), checkbox("isRotated", "Horizontal bars", false), broken_axis()]
}

fn categories_stage() -> SecondStage {
    SecondStage { label: "Categories", ending: "Mark categories", done: Some("Categories marked"), precondition: None }
}

/// The value-axis guards every bar-backed type borrows from the bar chart.
fn bar_family(graph_type: GraphType, id: &'static str, label: &'static str) -> AxesTypeConfig {
    AxesTypeConfig {
        data_dim: 1,
        value_labels: vec!["value"],
        log_scale_guards: Some(vec![log_guard("isLog", [0, 1], ValueSlot::Dy, "value", None)]),
        distinct_pixel_steps: Some(vec![vec!["p1", "p2"], vec!["c1", "c2"]]),
        parallel_axis_guard: Some(bar_parallel()),
        options: Some(bar_options()),
        fixed_steps: bar_steps(),
        calibration_dimensions: Some(3),
        category_ticks: Some(CategoryTicks { start_step: "c1", end_step: "c2" }),
        second_stage: Some(categories_stage()),
        ..base(graph_type, id, label, AxesKind::Bar)
    }
}

pub fn bar_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        output_panel: Some(OutputPanel::Bar),
        measured_from_figure_origin: Some(true),
        captures_as_box: Some(true),
        auto_extract_kind: Some(AutoExtractKind::BoundingBox),
        default_slots: Some(OPPOSITE_CORNER_SLOTS.to_vec()),
        tuple_noun: Some("bar"),
        tuple_members: Some(TupleMembers::Object),
        derived_tuple_value: Some(DerivedTupleValue { label: "Value" }),
        ..bar_family(GraphType::Bar, "bar", "Bar")
    }
}

pub fn categorical_line_config() -> AxesTypeConfig {
    AxesTypeConfig {
        auto_extract_kind: Some(AutoExtractKind::None),
        auto_extract_refusal: Some("A line over categories is one value at each name, not a curve. Auto-extract all series reads the lines there; or place points by hand."),
        value_labels: vec!["Value"],
        distinct_pixel_steps: Some(vec![vec!["v1", "v2"], vec!["c1", "c2"]]),
        parallel_axis_guard: Some(ParallelAxisGuard {
            v1: ("v1", "v2"),
            v2: ("c1", "c2"),
            label: "value and category",
            message: Some("The category axis runs the same way as the value axis, so every reading would be filed by its value instead of its position. Click the two ends of the axis the CATEGORIES run along."),
        }),
        options: Some(vec![checkbox("isLog", "Log scale (value)", false), broken_axis()]),
        fixed_steps: vec![
            step("v1", "V1", "#e0a458", "Click a labeled tick mark on the Y axis and enter the number printed there", vec![vf("v1", "value", ValueSlot::Dy)]),
            step("v2", "V2", "#5fb4e0", "Click a second labeled tick mark on the Y axis, with a different number, and enter it", vec![vf("v2", "value", ValueSlot::Dy)]),
            step("c1", "Cat 1", "#7c3aed", "Click where the FIRST category's tick mark meets the axis line", vec![]),
            step("c2", "Cat n", "#7c3aed", "Click where the LAST category's tick mark meets the axis line, then enter how many CATEGORIES the figure has", vec![vf("c2n", "Categories", ValueSlot::Dz)]),
        ],
        ..bar_family(GraphType::Categorical, "categorical", "Line")
    }
}

/// A forest plot: the Line type lying down, a marker for each row and the ends of its interval as its error.
pub fn forest_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        graph_type: GraphType::Forest,
        id: "forest",
        label: "Forest plot",
        tuple_noun: Some("row"),
        auto_extract_kind: Some(AutoExtractKind::Boxes),
        auto_extract_refusal: None,
        parallel_axis_guard: Some(ParallelAxisGuard {
            v1: ("v1", "v2"),
            v2: ("c1", "c2"),
            label: "value and category",
            message: Some("The rows run the same way as the value axis, so every reading would be filed by its value instead of its row. Click two numbers on the axis along the bottom, then the first and the last row down the side."),
        }),
        options: Some(vec![checkbox("isLog", "Log scale (value)", false), broken_axis()]),
        fixed_steps: vec![
            step("v1", "V1", "#e0a458", "Click a labeled tick mark on the axis along the bottom and enter the number printed there", vec![vf("v1", "value", ValueSlot::Dy)]),
            step("v2", "V2", "#5fb4e0", "Click a second labeled tick mark on the axis along the bottom, with a different number, and enter it", vec![vf("v2", "value", ValueSlot::Dy)]),
            step("c1", "Row 1", "#7c3aed", "Click level with the FIRST row, the one at the top, at the left side of the plot", vec![]),
            step("c2", "Row n", "#7c3aed", "Click level with the LAST row at the left side of the plot, then enter how many ROWS the figure has", vec![vf("c2n", "Rows", ValueSlot::Dz)]),
        ],
        ..categorical_line_config()
    }
}

pub fn box_plot_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        export_shape: Some(ExportShape::Tuples),
        auto_extract_kind: Some(AutoExtractKind::Boxes),
        slots_ordered_by_value: Some(true),
        default_slots: Some(BOX_PLOT_SLOTS.to_vec()),
        error_bars_refusal: Some("A box plot already reports its own spread: it has five measured values (Whisker Lo, Q1, Median, Q3, Whisker Hi), so there is no single value for an error bar to be measured from."),
        output_panel: Some(OutputPanel::Bar),
        tuple_noun: Some("box"),
        ..bar_family(GraphType::BoxPlot, "boxplot", "Box Plot")
    }
}

pub fn candlestick_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        export_shape: Some(ExportShape::Tuples),
        auto_extract_kind: Some(AutoExtractKind::Boxes),
        slots_ordered_by_value: Some(true),
        default_slots: Some(CANDLESTICK_SLOTS.to_vec()),
        capture_labels: Some(vec!["the low", "the lower body edge", "the upper body edge", "the high"]),
        error_bars_refusal: Some("A candlestick already reports its own extent: it has four measured values (Open, High, Low, Close), so there is no single value for an error bar to be measured from. Its wicks are the highest and lowest readings the period reached, not uncertainty around one."),
        output_panel: Some(OutputPanel::Bar),
        tuple_noun: Some("candle"),
        ..bar_family(GraphType::Candlestick, "candlestick", "Candlestick")
    }
}

pub fn stacked_axes_config() -> AxesTypeConfig {
    AxesTypeConfig { graph_type: GraphType::Stacked, id: "stacked", label: "Stacked bar", tuple_noun: Some("segment"), ..bar_axes_config() }
}

pub fn span_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        export_shape: Some(ExportShape::Tuples),
        captures_as_box: Some(true),
        output_panel: Some(OutputPanel::Bar),
        auto_extract_kind: Some(AutoExtractKind::BoundingBox),
        default_slots: Some(OPPOSITE_CORNER_SLOTS.to_vec()),
        interval_slots: Some(("Min", "Max")),
        derived_tuple_value: Some(DerivedTupleValue { label: "Value" }),
        error_value_slots: Some(vec![0, 1]),
        tuple_noun: Some("span"),
        ..bar_family(GraphType::Span, "span", "Span chart")
    }
}

pub fn polar_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        data_dim: 2,
        value_labels: vec!["r", "\u{3b8}"],
        log_scale_guards: Some(vec![log_guard("isLogR", [1, 2], ValueSlot::Dx, "radial", None)]),
        distinct_pixel_steps: Some(vec![vec!["origin", "p1", "p2"]]),
        radial_distinct_guard: Some(RadialDistinctGuard {
            skip_when: Some(RadialSkip::UnlessCircular),
            origin: RadialOrigin::Step("origin"),
            p1: "p1",
            p2: "p2",
            label: "radial",
        }),
        options: Some(vec![
            choice("isDegrees", "Angle", "true", &[("true", "Degrees"), ("false", "Radians")]),
            choice("isCircular", "Shape", "true", &[("true", "Circular"), ("false", "Tilted or squashed")]),
            choice("isClockwise", "Direction", "false", &[("false", "Anticlockwise"), ("true", "Clockwise")]).only_when("isCircular"),
            checkbox("isLogR", "Log radial", false),
        ]),
        fixed_steps: vec![
            step("origin", "Origin", "#5fb47a", "Click the pixel position of the polar origin (r=0)", vec![]),
            step("p1", "P1", "#e0a458", "Click a point with known r and \u{3b8} values", vec![vf("r1", "r", ValueSlot::Dx), vf("theta1", "\u{3b8}", ValueSlot::Dy)]),
            step("p2", "P2", "#5fb4e0", "Click a second point with a known r value, at the same \u{3b8} as P1", vec![vf("r2", "r", ValueSlot::Dx)]),
        ],
        ..base(GraphType::Polar, "polar", "Polar", AxesKind::Polar)
    }
}

pub fn ternary_axes_config() -> AxesTypeConfig {
    let name = || vf("name", "Name (optional)", ValueSlot::Dz).optional().blank_value("");
    AxesTypeConfig {
        distinct_pixel_steps: Some(vec![vec!["a", "b", "c"]]),
        parallel_axis_guard: Some(ParallelAxisGuard {
            v1: ("b", "a"),
            v2: ("c", "a"),
            label: "ternary",
            message: Some("The three corners are on one line - a ternary diagram needs a triangle with area, or no pixel has a composition."),
        }),
        options: Some(vec![choice("isRange100", "Range", "true", &[("true", "0 to 100"), ("false", "0 to 1")])]),
        calibration_dimensions: Some(3),
        data_dim: 3,
        value_labels: vec!["A", "B", "C"],
        fixed_steps: vec![
            step("a", "1", "#e0a458", "Click a corner of the ternary diagram, and name it as the figure does", vec![name()]),
            step("b", "2", "#5fb4e0", "Click the next corner, going round the triangle", vec![name()]),
            step("c", "3", "#7fcf7f", "Click the third corner", vec![name()]),
        ],
        ..base(GraphType::Ternary, "ternary", "Ternary", AxesKind::Ternary)
    }
}

pub fn map_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        distinct_pixel_steps: Some(vec![vec!["p1", "p2"]]),
        options: Some(vec![
            choice("origin", "Origin", "bottom-left", &[("bottom-left", "Bottom left"), ("top-left", "Top left")]),
            text("units", "Units", "", Some("e.g. km")),
        ]),
        data_dim: 2,
        value_labels: vec!["X", "Y"],
        fixed_steps: vec![
            step("p1", "P1", "#e0a458", "Click one end of a reference line of known real-world length", vec![]),
            step("p2", "P2", "#5fb4e0", "Click the other end of the reference line", vec![vf("scaleLength", "length", ValueSlot::Dx)]),
        ],
        ..base(GraphType::Map, "map", "Area", AxesKind::Map)
    }
}

pub fn circular_chart_recorder_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        data_dim: 2,
        value_labels: vec!["t", "value"],
        global_fields: vec![GlobalFieldInfo { key: "startTime", label: "Chart Start Time", default_value: None, only_when: None }],
        distinct_pixel_steps: Some(vec![vec!["t0r0", "t0r1", "t0r2", "t1r2", "t2r2"]]),
        radial_distinct_guard: Some(RadialDistinctGuard {
            skip_when: None,
            origin: RadialOrigin::FitFrom(["t0r2", "t1r2", "t2r2"]),
            p1: "t0r0",
            p2: "t0r2",
            label: "radial",
        }),
        options: Some(vec![
            choice("rotationTime", "Rotation", "week", &[("week", "1 week (7 days)"), ("day", "1 day (24 hours)")]),
            choice("rotationDirection", "Direction", "anticlockwise", &[("anticlockwise", "Anticlockwise"), ("clockwise", "Clockwise")]),
        ]),
        fixed_steps: vec![
            step("t0r0", "(T0,R0)", "#e0a458", "Click a point on the pen\u{2019}s time axis at a known, low radial value", vec![vf("t0", "Time (T0)", ValueSlot::Dx), vf("r0", "Value (R0)", ValueSlot::Dy)]),
            step("t0r1", "(T0,R1)", "#e0a458", "Click a second point on the same time axis, at a different radial value", vec![]),
            step("t0r2", "(T0,R2)", "#e0a458", "Click a third point on the same time axis, at a known, high radial value", vec![vf("r2", "Value (R2)", ValueSlot::Dy)]),
            step("t1r2", "(T1,R2)", "#5fb4e0", "Click a point at the same radial value as (T0,R2), at a different time", vec![]),
            step("t2r2", "(T2,R2)", "#5fb4e0", "Click a third point at that same radial value, as far from the others as possible", vec![]),
        ],
        ..base(GraphType::Ccr, "ccr", "Circular Chart Recorder", AxesKind::Ccr)
    }
}

pub fn spider_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        output_panel: Some(OutputPanel::Spider),
        auto_extract_kind: Some(AutoExtractKind::AlongAxes),
        data_dim: 1,
        value_labels: vec!["Value"],
        calibration_dimensions: Some(3),
        tuple_noun: Some("profile"),
        tuple_members: Some(TupleMembers::Independent),
        options: Some(vec![checkbox("isLogRadial", "Log axes", false)]),
        fixed_steps: vec![step("origin", "Center", "#5fb47a", "Click the center of the spider chart, then enter the value every axis starts from", vec![vf("centre", "Value", ValueSlot::Dy).default_value("0")])],
        repeating_step: Some(RepeatingStepInfo {
            noun: "axis",
            noun_plural: "axes",
            hint: "add one for every axis the chart draws",
            min: 3,
            step: step(
                "spoke",
                "Axis #",
                "#e0a458",
                "Click a point of known value on axis # (going clockwise), then name the axis",
                vec![vf("value", "Value", ValueSlot::Dx), vf("name", "Name (optional)", ValueSlot::Dz).optional().blank_value("")],
            ),
        }),
        ..base(GraphType::Spider, "spider", "Spider / Radar", AxesKind::Spider)
    }
}

pub fn pie_axes_config() -> AxesTypeConfig {
    AxesTypeConfig {
        auto_extract_kind: Some(AutoExtractKind::None),
        auto_extract_refusal: Some("Auto-extract finds a filled shape\u{2019}s middle; a slice is measured by its two edges. Auto-extract all slices finds them, or click each in turn."),
        data_dim: 1,
        value_labels: vec!["Value"],
        global_fields: vec![
            GlobalFieldInfo { key: "total", label: "Total", default_value: Some("100"), only_when: None },
            GlobalFieldInfo { key: "sweep", label: "Sweep (degrees)", default_value: Some("360"), only_when: None },
            GlobalFieldInfo { key: "meets", label: "Slices meet above the middle (%)", default_value: Some("0"), only_when: Some("isTilted") },
        ],
        default_slots: Some(PIE_SECTOR_SLOTS.to_vec()),
        tuple_noun: Some("sector"),
        chain_tuples: Some(true),
        derived_tuple_value: Some(DerivedTupleValue { label: "Value" }),
        tuple_members: Some(TupleMembers::Object),
        options: Some(vec![checkbox("isTilted", "Tilted / 3D pie", false)]),
        repeating_step: Some(RepeatingStepInfo {
            noun: "outline point",
            noun_plural: "outline points",
            hint: "three fit a circle, five an ellipse - more the merrier",
            min: 3,
            step: step("outline", "Outline #", "#e0a458", "Click a point on the outer edge of the pie - three or more, spread around it", vec![]),
        }),
        fixed_steps: Vec::new(),
        ..base(GraphType::Pie, "pie", "Pie / Donut", AxesKind::Pie)
    }
}

/// Every graph type, in the dropdown's order.
pub fn all_axes_type_configs() -> Vec<AxesTypeConfig> {
    vec![
        xy_axes_config(),
        bubble_axes_config(),
        categorical_line_config(),
        forest_axes_config(),
        histogram_axes_config(),
        bar_axes_config(),
        span_axes_config(),
        stacked_axes_config(),
        box_plot_axes_config(),
        candlestick_axes_config(),
        pie_axes_config(),
        heatmap_axes_config(),
        mosaic_axes_config(),
        map_axes_config(),
        spider_axes_config(),
        polar_axes_config(),
        ternary_axes_config(),
        circular_chart_recorder_axes_config(),
        contour_axes_config(),
    ]
}

/// The declaration with this `id`, if any.
pub fn config_by_id(id: &str) -> Option<AxesTypeConfig> {
    all_axes_type_configs().into_iter().find(|c| c.id == id)
}

// ---------------------------------------------------------------------------------------------------------------
// Behavior: the TypeScript's function-valued fields
// ---------------------------------------------------------------------------------------------------------------

/// Category axes replaced by their counted index frame (0..n, or 0.5..n-0.5 with ticks at band centres), so the
/// XY transform needs no special case. Refuses a count that is not a whole number of 1 or more.
fn heatmap_index_frame(cal: &Calibration, x_category: bool, y_category: bool, x_centred: bool, y_centred: bool) -> Result<Calibration, String> {
    let ends = |category: bool, index: i64, centred: bool, noun: &str| -> Result<Option<(f64, f64)>, String> {
        if !category {
            return Ok(None);
        }
        let n = slot_float(cal, index, ValueSlot::Dz);
        if !(is_integer(n) && n >= 1.0) {
            return Err(format!("Enter how many {noun} the figure has - a whole number, counted off the figure (the categories themselves are named later)."));
        }
        Ok(Some(if centred { (0.5, n - 0.5) } else { (0.0, n) }))
    };
    Ok(index_frame(cal, ends(x_category, 1, x_centred, "COLUMNS")?, ends(y_category, 3, y_centred, "ROWS")?))
}

/// The calibration with the values of an axis's two points replaced by the places counted along it.
fn index_frame(cal: &Calibration, x: Option<(f64, f64)>, y: Option<(f64, f64)>) -> Calibration {
    if x.is_none() && y.is_none() {
        return cal.clone();
    }
    let mut next = Calibration::new(Some(cal.value_count()));
    let empty = || Some(CalValue::Str(String::new()));
    let counted = |v: f64| Some(CalValue::Str(js::number_to_string(v)));
    for i in 0..cal.get_count() as i64 {
        let p = cal.get_point(i).expect("index in range");
        let (mut dx, mut dy) = (p.dx.or_else(empty), p.dy.or_else(empty));
        match (i, x, y) {
            (0, Some((lo, _)), _) => dx = counted(lo),
            (1, Some((_, hi)), _) => dx = counted(hi),
            (2, _, Some((lo, _))) => dy = counted(lo),
            (3, _, Some((_, hi))) => dy = counted(hi),
            _ => {}
        }
        next.add_point(p.px, p.py, dx, dy, p.dz.or_else(empty));
    }
    next
}

fn category_count_value_check(cal: &Calibration, index: i64) -> Option<String> {
    let raw = cal_text(slot_of(cal, index, ValueSlot::Dz).as_ref());
    if js::trim(&raw).is_empty() {
        return None;
    }
    let n = js::parse_float(&raw);
    if is_integer(n) && n >= 1.0 {
        bands_beyond_pixels(cal, index, &raw, "category", "categories")
    } else {
        Some("The number of categories must be a whole number, 1 or more - count them off the figure.".to_string())
    }
}

/// The refusal of a count the figure cannot hold: a band is at least one pixel wide, so there are no more of them than
/// pixels along the axis. `index` is the axis's second end, where the count is typed; its first end is the point before
/// it. Where the ends are the first and last band's centers, one band fewer lies between them, so that is what is
/// compared, whichever was clicked.
fn bands_beyond_pixels(cal: &Calibration, index: i64, raw: &str, one: &str, many: &str) -> Option<String> {
    let (a, b) = (cal.get_point(index - 1)?, cal.get_point(index)?);
    let pixels = v8::hypot2(b.px - a.px, b.py - a.py).floor();
    (js::parse_float(raw) - 1.0 > pixels).then(|| {
        format!("There are only {pixels} pixels between the first and last {one}, so there cannot be {} {many}. Check the number.", js::trim(raw))
    })
}

/// Index of the category count in a bar-family calibration (the `Cat n` step's slot three).
const CATEGORY_COUNT_POINT: i64 = 3;

fn bar_calibration_value_check(cal: &Calibration, options: &StrMap) -> Option<String> {
    if let Some(p) = category_count_value_check(cal, CATEGORY_COUNT_POINT) {
        return Some(p);
    }
    let p1 = slot_float(cal, 0, ValueSlot::Dy);
    let p2 = slot_float(cal, 1, ValueSlot::Dy);
    if p1.is_finite() && p2.is_finite() {
        if p1 == p2 {
            return Some("The two calibration points have the same value - they must be different, or the calibration has no scale.".to_string());
        }
        if option_bool(options, "isLog") && (!(p1 > 0.0) || !(p2 > 0.0)) {
            return Some("A log value scale cannot pass through zero or go negative - enter positive values (e.g. 1 and 100).".to_string());
        }
    }
    None
}

/// The value a number parsed to, when it is a plain number (`typeof x === 'number'`).
fn parsed_number(p: &Option<Parsed>) -> Option<f64> {
    match p {
        Some(Parsed::Number(n)) => Some(*n),
        _ => None,
    }
}

fn contour_check_values(cal: &Calibration, options: &StrMap) -> Option<String> {
    key_check_values(cal, options, "isLogLevel", "level", "every line")
}

/// The refusals of a color key that is there by choice. `noun`: what it gives; `each`: to what.
fn key_check_values(cal: &Calibration, options: &StrMap, log: &str, noun: &str, each: &str) -> Option<String> {
    if !option_bool(options, "hasColourKey") {
        return None;
    }
    let k = &HEATMAP_KEY_POINTS;
    if let (Some(k1), Some(k2)) = (cal.get_point(k.strip_from), cal.get_point(k.strip_to)) {
        if (k1.px - k2.px).abs() < 3.0 || (k1.py - k2.py).abs() < 3.0 {
            return Some("The color key\u{2019}s two corners must be OPPOSITE corners of the bar - click one corner, then the one diagonally across from it.".to_string());
        }
    }
    if let (Some(t1), Some(t2)) = (cal.get_point(k.tick_a), cal.get_point(k.tick_b)) {
        if v8::hypot2(t1.px - t2.px, t1.py - t2.py) < 3.0 {
            return Some("The color key\u{2019}s two labeled ticks are at the same place - click two different ticks on the key.".to_string());
        }
    }
    let a = slot_float(cal, k.tick_a, ValueSlot::Dy);
    let b = slot_float(cal, k.tick_b, ValueSlot::Dy);
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    if a == b {
        return Some(format!("The color key\u{2019}s two labeled ticks have the same {noun} - they must differ, or {each} reads the same {noun}."));
    }
    if option_bool(options, log) && (a <= 0.0 || b <= 0.0) {
        return Some(format!("A log {noun} axis cannot pass through zero or go negative - enter positive {noun}s on the key (e.g. 1 and 100)."));
    }
    None
}

fn heatmap_check_values(cal: &Calibration, options: &StrMap) -> Option<String> {
    let count_raw = |index: i64| cal_text(slot_of(cal, index, ValueSlot::Dz).as_ref());
    for (index, one, noun) in [(1, "column", "columns"), (3, "row", "rows")] {
        let raw = count_raw(index);
        if js::trim(&raw).is_empty() {
            continue; // still typing; the walk says what is missing
        }
        let n = js::parse_float(&raw);
        if !(is_integer(n) && n >= 1.0) {
            return Some(format!(
                "The number of {noun} must be a whole number, 1 or more - count them off the figure. Their names are typed later, in the Heatmap card."
            ));
        }
        if let Some(problem) = bands_beyond_pixels(cal, index, &raw, one, noun) {
            return Some(problem);
        }
    }
    for (index, noun, option, kind_option) in [(1, "columns", "xTicksCentred", "xIsCategory"), (3, "rows", "yTicksCentred", "yIsCategory")] {
        if !option_bool(options, kind_option) || !option_bool(options, option) {
            continue;
        }
        let raw = count_raw(index);
        if js::trim(&raw).is_empty() {
            continue;
        }
        let n = js::parse_float(&raw);
        if is_integer(n) && n < 2.0 {
            return Some(format!(
                "Ticks at band centers need at least two {noun} - with one, both clicks would be the same center. Click the outer edges instead, or say how many {noun} the figure really has."
            ));
        }
    }
    if option_bool(options, "keyIsCategory") {
        return Some(DECLARED_CATEGORY_KEY_REFUSAL.to_string());
    }
    let k = &HEATMAP_KEY_POINTS;
    if let (Some(from), Some(to)) = (cal.get_point(k.strip_from), cal.get_point(k.strip_to)) {
        if check_strip_geometry(Point2D { x: from.px, y: from.py }, Point2D { x: to.px, y: to.py }).is_some() {
            return Some(STRIP_NOT_A_LINE_REFUSAL.to_string());
        }
    }
    let a = slot_float(cal, k.tick_a, ValueSlot::Dy);
    let b = slot_float(cal, k.tick_b, ValueSlot::Dy);
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    match check_color_scale_values(a, b, option_bool(options, "isLogValue")) {
        Some(ColorScaleRefusal::TicksEqualValue) => Some("The color key\u{2019}s two labeled ticks have the same value - they must differ, or the key has no scale and every cell in the figure reads the same number.".to_string()),
        Some(ColorScaleRefusal::LogNeedsPositive) => Some("A log color scale cannot pass through zero or go negative - enter positive values (e.g. 1 and 100).".to_string()),
        _ => None,
    }
}

fn polar_check_values(cal: &Calibration, options: &StrMap, clock: &Clock) -> Option<String> {
    let mut ip = InputParser::new();
    let number = |v: Option<CalValue>, ip: &mut InputParser| -> Option<f64> {
        let p = ip.parse(v.as_ref(), clock);
        if !ip.is_valid || ip.is_date { None } else { parsed_number(&p) }
    };
    if number(slot_of(cal, 1, ValueSlot::Dx), &mut ip).is_none() {
        return Some("P1\u{2019}s r value must be a number.".to_string());
    }
    let Some(theta1) = number(slot_of(cal, 1, ValueSlot::Dy), &mut ip) else {
        return Some("P1\u{2019}s \u{3b8} value must be a number.".to_string());
    };
    if number(slot_of(cal, 2, ValueSlot::Dx), &mut ip).is_none() {
        return Some("P2\u{2019}s r value must be a number.".to_string());
    }
    if !option_bool(options, "isCircular") {
        let theta2_raw = js::trim(&cal_text(slot_of(cal, 2, ValueSlot::Dy).as_ref())).to_string();
        let theta2 = js::string_to_number(&theta2_raw);
        if theta2_raw.is_empty() || !theta2.is_finite() {
            return Some("P2\u{2019}s \u{3b8} must be a number - it is what measures the figure\u{2019}s shape.".to_string());
        }
        let to_rad = if option_bool(options, "isDegrees") { std::f64::consts::PI / 180.0 } else { 1.0 };
        let spread = v8::sin((theta2 - theta1) * to_rad).abs();
        if spread < MIN_READABLE_SINE {
            return Some("P1 and P2 are on the same line through the center - give P2 a different angle, or set Shape to Circular.".to_string());
        }
        let centre_raw = js::trim(&cal_text(slot_of(cal, 0, ValueSlot::Dx).as_ref())).to_string();
        if !centre_raw.is_empty() && !js::string_to_number(&centre_raw).is_finite() {
            return Some("The radial value at the center must be a number - it is usually 0.".to_string());
        }
        if option_bool(options, "isLogR") {
            let centre = if centre_raw.is_empty() { 0.0 } else { js::string_to_number(&centre_raw) };
            if !(centre > 0.0) {
                return Some("On a log radial axis the value at the center must be greater than zero - a log radial scale never reaches 0, so enter the value printed at the innermost ring.".to_string());
            }
        }
    }
    None
}

fn map_check_values(cal: &Calibration) -> Option<String> {
    let raw = js::trim(&cal_text(slot_of(cal, 1, ValueSlot::Dx).as_ref())).to_string();
    if raw.is_empty() {
        return None; // an unfilled field is the step's own business
    }
    let length = js::parse_float(&raw);
    if !length.is_finite() {
        return Some("The reference length must be a number - enter the real-world length of the line you drew.".to_string());
    }
    if length <= 0.0 {
        return Some("The reference length must be greater than zero - a scale of zero makes every measurement read 0.".to_string());
    }
    None
}

fn ccr_check_values(cal: &Calibration, global_values: &StrMap, clock: &Clock) -> Option<String> {
    let mut ip = InputParser::new();
    let t0 = ip.parse(slot_of(cal, 0, ValueSlot::Dx).as_ref(), clock);
    if !ip.is_valid || parsed_number(&t0).is_none() {
        return Some("The first point\u{2019}s Time value must be a number or a date.".to_string());
    }
    let start_text = CalValue::Str(global_values.get("startTime").cloned().unwrap_or_default());
    let start = ip.parse(Some(&start_text), clock);
    if !ip.is_valid || parsed_number(&start).is_none() {
        return Some("Chart Start Time must be a number or a date.".to_string());
    }
    let r0 = ip.parse(slot_of(cal, 0, ValueSlot::Dy).as_ref(), clock);
    if !ip.is_valid || ip.is_date || parsed_number(&r0).is_none() {
        return Some("The first point\u{2019}s Value (R0) must be a number.".to_string());
    }
    let r2 = ip.parse(slot_of(cal, 2, ValueSlot::Dy).as_ref(), clock);
    if !ip.is_valid || ip.is_date || parsed_number(&r2).is_none() {
        return Some("The third point\u{2019}s Value (R2) must be a number.".to_string());
    }
    None
}

fn pie_check_values(cal: &Calibration, options: &StrMap, global_values: &StrMap) -> Option<String> {
    if option_bool(options, "isTilted") && cal.get_count() < 5 {
        return Some("A tilted pie needs at least five outline points - an ellipse cannot be fixed by fewer.".to_string());
    }
    let total = js::parse_float(global_values.get("total").map_or("", String::as_str));
    let sweep = js::parse_float(global_values.get("sweep").map_or("", String::as_str));
    if !total.is_finite() || total <= 0.0 {
        return Some("The total must be a positive number (100 reads the slices as percentages).".to_string());
    }
    if !sweep.is_finite() || sweep <= 0.0 || sweep > 360.0 {
        return Some("The sweep must be between 0 and 360 degrees (360 for a whole circle, 180 for a half pie).".to_string());
    }
    if option_bool(options, "isTilted") && meeting_from_text(global_values.get("meets").map_or("0", String::as_str)).is_none() {
        return Some("Where the slices meet must be a number from -90 to 90: percent of the half height above the middle of the outline, 0 for a pie drawn without perspective.".to_string());
    }
    None
}

fn heatmap_steps_for_options(steps: &[CalibStepInfo], options: &StrMap) -> Vec<CalibStepInfo> {
    let is_x = |axis: char| axis == 'x';
    let clause = |axis: char, last: bool| -> String {
        let noun = if is_x(axis) { "column" } else { "row" };
        let which = if last { "LAST" } else { "FIRST" };
        let centred = option_bool(options, if is_x(axis) { "xTicksCentred" } else { "yTicksCentred" });
        if centred { format!("the CENTER of the {which} {noun}") } else { format!("the outer EDGE of the {which} {noun}") }
    };
    let categorical = |axis: char| option_bool(options, if is_x(axis) { "xIsCategory" } else { "yIsCategory" });
    let asks = |axis: char, last: bool| -> String {
        let count_noun = if is_x(axis) { "COLUMNS" } else { "ROWS" };
        let coord = if is_x(axis) { "X" } else { "Y" };
        if !last {
            return if categorical(axis) { String::new() } else { format!(", and enter the {coord} value there") };
        }
        if categorical(axis) {
            format!(", then enter how many {count_noun} the figure has")
        } else {
            format!(", then enter its {coord} value and how many {count_noun} the figure has")
        }
    };
    steps
        .iter()
        .map(|st| {
            let corner = match st.key.as_str() {
                "x1" => Some((false, false)),
                "x2" => Some((true, false)),
                "y1" => Some((false, false)),
                "y2" => Some((false, true)),
                _ => None,
            };
            if let Some((x_last, y_last)) = corner {
                let axis = if st.key.starts_with('x') { 'x' } else { 'y' };
                let end_last = st.key.ends_with('2');
                let mut out = st.clone();
                out.prompt = if st.key == "y1" {
                    format!("The same corner again - enter the Y value where {} meets {}", clause('x', false), clause('y', false))
                } else {
                    format!("Click where {} meets {}{}", clause('x', x_last), clause('y', y_last), asks(axis, end_last))
                };
                if st.key == "y1" {
                    out.reused_prompt = Some(format!("the same corner again, where {} meets {}", clause('x', false), clause('y', false)));
                }
                if categorical(axis) {
                    out.value_fields = if end_last {
                        vec![vf(&format!("{}n", st.key), if axis == 'x' { "Columns" } else { "Rows" }, ValueSlot::Dz)]
                    } else {
                        Vec::new()
                    };
                }
                return out;
            }
            if option_bool(options, "isLogValue") && (st.key == "kv1" || st.key == "kv2") {
                let mut out = st.clone();
                out.prompt = if st.key == "kv1" {
                    "Click a LABELED tick on the color key - e.g. 10\u{b9} - and enter the number printed there. A log key never reaches zero, so the strip\u{2019}s ends usually carry no usable number.".to_string()
                } else {
                    "Click a SECOND labeled tick on the color key and enter its number. Both must be positive: a log scale cannot pass through zero.".to_string()
                };
                return out;
            }
            st.clone()
        })
        .collect()
}

fn polar_steps_for_options(steps: &[CalibStepInfo], options: &StrMap) -> Vec<CalibStepInfo> {
    if option_bool(options, "isCircular") {
        return steps.to_vec();
    }
    steps
        .iter()
        .map(|st| {
            let mut out = st.clone();
            if st.key == "origin" {
                out.prompt = if option_bool(options, "isLogR") {
                    "Click the center of the plot, and enter the radial value there - on a log radial axis it must be greater than zero, so read the innermost ring".to_string()
                } else {
                    "Click the center of the plot, and enter the radial value there (usually 0)".to_string()
                };
                out.value_fields = vec![vf("r0", "r at center", ValueSlot::Dx)];
            } else if st.key == "p2" {
                out.prompt = "Click a second point with known r and \u{3b8}, at a DIFFERENT angle from P1 - the two angles are what measure the figure\u{2019}s shape".to_string();
                out.value_fields = vec![vf("r2", "r", ValueSlot::Dx), vf("theta2", "\u{3b8}", ValueSlot::Dy)];
            }
            out
        })
        .collect()
}

fn contour_steps_for_options(steps: &[CalibStepInfo], options: &StrMap) -> Vec<CalibStepInfo> {
    let mut out = steps.to_vec();
    if option_bool(options, "hasColourKey") {
        out.extend(key_steps("Level", "level"));
    }
    out
}

/// The four points of a color key.
fn key_steps(field: &str, noun: &str) -> [CalibStepInfo; 4] {
    [
        step("k1", "Key corner", "#a87fd4", "Click one corner of the color key", vec![]).label_below(),
        step("k2", "Opposite corner", "#a87fd4", "Click the OPPOSITE corner of the color key", vec![]).label_below(),
        step("kv1", "Key value 1", "#d47fa8", &format!("Click a labeled tick on the color key and enter the {noun} printed there"), vec![vf("kv1", field, ValueSlot::Dy)]),
        step("kv2", "Key value 2", "#d47fa8", &format!("Click a second labeled tick on the color key and enter its {noun}"), vec![vf("kv2", field, ValueSlot::Dy)]),
    ]
}

fn bubble_steps_for_options(steps: &[CalibStepInfo], options: &StrMap) -> Vec<CalibStepInfo> {
    let mut out = steps.to_vec();
    if ["xIsCategory", "yIsCategory"].iter().any(|o| option_bool(options, o)) {
        // no corner is shared with an axis of names
        out[0].prompt = "Click a labeled tick mark on the X axis and enter the number printed there".into();
    }
    for (axis, option, across) in [("X", "xIsCategory", "above"), ("Y", "yIsCategory", "level with")] {
        if !option_bool(options, option) {
            continue;
        }
        for st in out.iter_mut().filter(|s| s.key.starts_with(&axis.to_lowercase())) {
            if st.key.ends_with('1') {
                st.prompt = format!("Click {across} the FIRST name on the {axis} axis, where its bubbles stand: on its tick mark or its grid line");
                st.value_fields = Vec::new();
            } else {
                st.prompt = format!("Click {across} the LAST name on the {axis} axis, where its bubbles stand, then enter how many NAMES the axis has");
                st.value_fields = vec![vf(&format!("{}n", st.key), "Names", ValueSlot::Dz)];
            }
        }
    }
    if option_bool(options, "hasColourKey") {
        out.extend(key_steps("Value", "number"));
    }
    out
}

/// How many names stand along each axis; None for an axis of numbers.
fn bubble_names(cal: &Calibration, options: &StrMap) -> [Option<f64>; 2] {
    [("xIsCategory", 1), ("yIsCategory", 3)].map(|(option, at)| option_bool(options, option).then(|| slot_float(cal, at, ValueSlot::Dz)))
}

fn bubble_check_values(cal: &Calibration, options: &StrMap) -> Option<String> {
    for (axis, index, n) in [("X", 1, bubble_names(cal, options)[0]), ("Y", 3, bubble_names(cal, options)[1])] {
        let raw = cal_text(slot_of(cal, index, ValueSlot::Dz).as_ref());
        let Some(n) = n.filter(|_| !js::trim(&raw).is_empty()) else { continue };
        if !(is_integer(n) && n >= 2.0) {
            return Some(format!("The number of names on the {axis} axis must be a whole number, 2 or more - count them off the figure."));
        }
        if let Some(problem) = bands_beyond_pixels(cal, index, &raw, "name", "names") {
            return Some(problem);
        }
    }
    key_check_values(cal, options, "isLogValue", "value", "every bubble")
}

fn build_bubble(cal: &Calibration, ctx: &BuildAxesContext) -> Result<XYAxes, String> {
    let o = ctx.options;
    let names = bubble_names(cal, o);
    if names.iter().flatten().any(|n| !(is_integer(*n) && *n >= 2.0)) {
        return Err("Enter how many names the axis has - a whole number, 2 or more, counted off the figure.".into());
    }
    let mut axes = XYAxes::new();
    let log = |axis: usize, key: &str| names[axis].is_none() && option_bool(o, key);
    let [x, y] = names.map(|n| n.map(|n| (1.0, n)));
    if !axes.calibrate(&index_frame(cal, x, y), log(0, "isLogX"), log(1, "isLogY"), option_bool(o, "skipRotation"), ctx.clock) {
        return Err(CALIBRATION_FAILED.to_string());
    }
    let count = |n: Option<f64>| n.map_or(String::new(), js::number_to_string);
    set_graph_type(
        &mut axes,
        &[
            (GRAPH_TYPE_METADATA_KEY, "bubble"),
            ("bubbleXNames", &count(names[0])),
            ("bubbleYNames", &count(names[1])),
            ("bubbleColorKey", &bool_str(option_bool(o, "hasColourKey"))),
            ("bubbleLogValue", &bool_str(option_bool(o, "isLogValue"))),
        ],
    );
    Ok(axes)
}

fn build_xy(cal: &Calibration, ctx: &BuildAxesContext) -> Result<XYAxes, String> {
    let mut axes = XYAxes::new();
    axes.set_broken(option_bool(ctx.options, "isBrokenX"), option_bool(ctx.options, "isBrokenY"));
    let ok = axes.calibrate(
        cal,
        option_bool(ctx.options, "isLogX"),
        option_bool(ctx.options, "isLogY"),
        option_bool(ctx.options, "skipRotation"),
        ctx.clock,
    );
    if ok { Ok(axes) } else { Err(axes.break_fault().unwrap_or(CALIBRATION_FAILED).to_string()) }
}

fn build_heatmap(cal: &Calibration, ctx: &BuildAxesContext) -> Result<XYAxes, String> {
    for i in 0..4 {
        if cal.get_point(i).is_none() {
            return Err("Calibration is incomplete - place all four X and Y points.".to_string());
        }
    }
    let o = ctx.options;
    let x_category = option_bool(o, "xIsCategory");
    let y_category = option_bool(o, "yIsCategory");
    let x_centred = option_bool(o, "xTicksCentred");
    let y_centred = option_bool(o, "yTicksCentred");
    let frame = heatmap_index_frame(cal, x_category, y_category, x_centred, y_centred)?;
    let mut axes = XYAxes::new();
    let ok = axes.calibrate(
        &frame,
        !x_category && option_bool(o, "isLogX"),
        !y_category && option_bool(o, "isLogY"),
        option_bool(o, "skipRotation"),
        ctx.clock,
    );
    if !ok {
        return Err(CALIBRATION_FAILED.to_string());
    }
    let log_value = bool_str(option_bool(o, "isLogValue"));
    set_graph_type(
        &mut axes,
        &[
            (GRAPH_TYPE_METADATA_KEY, "heatmap"),
            ("heatmapLogValue", &log_value),
            ("heatmapXKind", if x_category { "category" } else { "value" }),
            ("heatmapYKind", if y_category { "category" } else { "value" }),
            ("heatmapXTicks", if x_centred { "centred" } else { "edge" }),
            ("heatmapYTicks", if y_centred { "centred" } else { "edge" }),
        ],
    );
    Ok(axes)
}

fn build_bar(cal: &Calibration, ctx: &BuildAxesContext, rotated: bool, failed: &str) -> Result<BarAxes, String> {
    let mut axes = BarAxes::new();
    axes.set_broken(option_bool(ctx.options, "isBroken"));
    let ok = axes.calibrate(cal, option_bool(ctx.options, "isLog"), rotated);
    if ok { Ok(axes) } else { Err(axes.break_fault().unwrap_or(failed).to_string()) }
}

/// The datum a derived value reads, when the tuple is the axes class the type expects.
fn as_bar(axes: &AnyAxes) -> Option<&BarAxes> {
    if let AnyAxes::Bar(a) = axes { Some(a) } else { None }
}

/// The two captured ends of a bar-like tuple, when both have readings.
fn two_ends(points: &[Option<DataPointView>]) -> Option<(&DataPointView, f64, &DataPointView, f64)> {
    let start = points.first()?.as_ref()?;
    let end = points.get(1)?.as_ref()?;
    let v1 = *start.data.as_ref()?.first()?;
    let v2 = *end.data.as_ref()?.first()?;
    Some((start, v1, end, v2))
}

fn seat(axes: &BarAxes, start: &DataPointView, v1: f64, end: &DataPointView, v2: f64) -> Option<plottracer_core::model::bar_interval::BarInterval> {
    bar_seating(
        BarEnd { value: v1, px: start.px, py: start.py },
        BarEnd { value: v2, px: end.px, py: end.py },
        axes.get_baseline_value(),
        axes,
    )
}

fn bar_compute(points: &[Option<DataPointView>], axes: &BarAxes) -> Option<f64> {
    let (start, v1, end, v2) = two_ends(points)?; // a half-dragged bar has no value yet
    let baseline = axes.get_baseline_value();
    let bar = seat(axes, start, v1, end, v2)?;
    // Each end rounded at the resolution of its own pixel: a log axis's resolution differs between the two ends.
    let round_at = |value: f64, at: &DataPointView| -> f64 {
        match half_pixel_resolution(axes, at.px, at.py).first() {
            None => value,
            Some(&res) => round_to_resolution(value, res),
        }
    };
    let near_is_first = near_end_is_first(v1, v2, baseline);
    let (near, far) = if near_is_first { (start, end) } else { (end, start) };
    if axes.is_stacked() {
        let height = (round_at(bar.max, far) - round_at(bar.min, near)).abs();
        return Some(if bar.far < baseline { -height } else { height });
    }
    Some(round_at(bar.far, far))
}

fn stacked_compute(points: &[Option<DataPointView>], axes: &BarAxes, ctx: &TupleContext) -> Option<f64> {
    let (_, v1, _, v2) = two_ends(points)?;
    let base = ctx.stack_base.unwrap_or_else(|| axes.get_baseline_value());
    let top = if (v1 - base).abs() >= (v2 - base).abs() { v1 } else { v2 };
    let height = top - base;
    if height.is_finite() { Some(height) } else { None }
}

impl AxesTypeConfig {
    /// One marker to a category, upright (Line) or lying (Forest plot).
    pub fn marks_categories(&self) -> bool {
        matches!(self.graph_type, GraphType::Categorical | GraphType::Forest)
    }

    /// The steps the calibration is built from when the type has no repeating group.
    pub fn steps(&self) -> &[CalibStepInfo] {
        &self.fixed_steps
    }

    pub fn has_check_values(&self) -> bool {
        !matches!(self.graph_type, GraphType::Xy | GraphType::Histogram | GraphType::Mosaic | GraphType::Ternary | GraphType::Spider)
    }

    /// The type's own refusal of the typed VALUES (`checkValues`), or None when usable or undeclared. Runs inside
    /// [`check_guards`], so a loaded file meets it as well as a click.
    pub fn check_values(&self, cal: &Calibration, options: &StrMap, global_values: &StrMap, clock: &Clock) -> Option<String> {
        match self.graph_type {
            GraphType::Contour => contour_check_values(cal, options),
            GraphType::Heatmap => heatmap_check_values(cal, options),
            GraphType::Bubble => bubble_check_values(cal, options),
            GraphType::Bar | GraphType::Categorical | GraphType::Forest | GraphType::BoxPlot | GraphType::Candlestick | GraphType::Stacked | GraphType::Span => {
                bar_calibration_value_check(cal, options)
            }
            GraphType::Polar => polar_check_values(cal, options, clock),
            GraphType::Map => map_check_values(cal),
            GraphType::Ccr => ccr_check_values(cal, global_values, clock),
            GraphType::Pie => pie_check_values(cal, options, global_values),
            GraphType::Xy | GraphType::Histogram | GraphType::Mosaic | GraphType::Ternary | GraphType::Spider => None,
        }
    }

    /// The steps reshaped by the options (`stepsForOptions`), or None for a type that does not reshape.
    pub fn steps_for_options(&self, steps: &[CalibStepInfo], options: &StrMap) -> Option<Vec<CalibStepInfo>> {
        match self.graph_type {
            GraphType::Contour => Some(contour_steps_for_options(steps, options)),
            GraphType::Heatmap => Some(heatmap_steps_for_options(steps, options)),
            GraphType::Polar => Some(polar_steps_for_options(steps, options)),
            GraphType::Bubble => Some(bubble_steps_for_options(steps, options)),
            _ => with_breaks(steps, options),
        }
    }

    /// Builds the calibrated axes, or the sentence saying why not. Spider writes its centre value into every
    /// spoke's slot two first, so the calibration is changed in place, as in the TypeScript.
    pub fn build_axes(&self, cal: &mut Calibration, ctx: &BuildAxesContext) -> Result<AnyAxes, String> {
        let o = ctx.options;
        match self.graph_type {
            GraphType::Xy => build_xy(cal, ctx).map(AnyAxes::XY),
            GraphType::Contour => {
                let mut axes = build_xy(cal, ctx)?;
                let level = bool_str(option_bool(o, "isLogLevel"));
                let key = bool_str(option_bool(o, "hasColourKey"));
                set_graph_type(&mut axes, &[(GRAPH_TYPE_METADATA_KEY, "contour"), ("contourLogLevel", &level), ("contourColourKey", &key)]);
                Ok(AnyAxes::XY(axes))
            }
            GraphType::Bubble => build_bubble(cal, ctx).map(AnyAxes::XY),
            GraphType::Histogram | GraphType::Mosaic => {
                let mut axes = build_xy(cal, ctx)?;
                set_graph_type(&mut axes, &[(GRAPH_TYPE_METADATA_KEY, self.id)]);
                Ok(AnyAxes::XY(axes))
            }
            GraphType::Heatmap => build_heatmap(cal, ctx).map(AnyAxes::XY),
            GraphType::Bar | GraphType::Stacked => {
                let mut axes = build_bar(cal, ctx, option_bool(o, "isRotated"), CALIBRATION_FAILED)?;
                axes.set_baseline(true, 0.0);
                axes.set_stacked(false);
                if self.graph_type == GraphType::Stacked {
                    axes.set_stacked(true);
                    set_graph_type(&mut axes, &[(GRAPH_TYPE_METADATA_KEY, "stacked")]);
                }
                Ok(AnyAxes::Bar(axes))
            }
            GraphType::Categorical | GraphType::Forest => {
                let mut axes = build_bar(cal, ctx, self.graph_type == GraphType::Forest, "Calibration failed - check the entered values are valid numbers.")?;
                set_graph_type(&mut axes, &[(GRAPH_TYPE_METADATA_KEY, self.id)]);
                Ok(AnyAxes::Bar(axes))
            }
            GraphType::BoxPlot | GraphType::Candlestick | GraphType::Span => {
                let mut axes = build_bar(cal, ctx, option_bool(o, "isRotated"), CALIBRATION_FAILED)?;
                set_graph_type(&mut axes, &[(GRAPH_TYPE_METADATA_KEY, self.id)]);
                Ok(AnyAxes::Bar(axes))
            }
            GraphType::Polar => {
                let mut axes = PolarAxes::new();
                let ok = axes.calibrate(
                    cal,
                    option_bool(o, "isDegrees"),
                    option_bool(o, "isClockwise"),
                    option_bool(o, "isLogR"),
                    option_bool(o, "isCircular"),
                );
                if ok { Ok(AnyAxes::Polar(axes)) } else { Err(CALIBRATION_FAILED.to_string()) }
            }
            GraphType::Ternary => {
                let mut axes = TernaryAxes::new();
                if axes.calibrate(cal, option_bool(o, "isRange100")) {
                    Ok(AnyAxes::Ternary(axes))
                } else {
                    Err(CALIBRATION_FAILED.to_string())
                }
            }
            GraphType::Map => {
                let mut axes = MapAxes::new();
                // The session calls this with both clicks placed; the TypeScript dereferences point 1 unguarded.
                let scale_length = cal.get_point(1).and_then(|p| p.dx).unwrap_or_else(|| CalValue::Str("0".to_string()));
                let units = o.get("units").cloned().unwrap_or_default();
                let origin = o.get("origin").cloned().unwrap_or_else(|| "bottom-left".to_string());
                let ok = axes.calibrate(cal, &scale_length, Some(&units), Some(&origin), &CalValue::Num(ctx.image_height));
                if ok { Ok(AnyAxes::Map(axes)) } else { Err(CALIBRATION_FAILED.to_string()) }
            }
            GraphType::Ccr => {
                let mut axes = CircularChartRecorderAxes::new();
                let start = ctx.global_values.get("startTime").cloned().unwrap_or_default();
                let time = RotationTime::parse(o.get("rotationTime").map_or("week", String::as_str));
                let dir = match o.get("rotationDirection").map_or("anticlockwise", String::as_str) {
                    "clockwise" => RotationDirection::Clockwise,
                    _ => RotationDirection::Anticlockwise,
                };
                if axes.calibrate(cal, Some(&start), time, dir, ctx.clock) {
                    Ok(AnyAxes::CircularChartRecorder(axes))
                } else {
                    Err("Calibration failed - check the entered data values are valid.".to_string())
                }
            }
            GraphType::Spider => {
                let centre = cal_text(slot_of(cal, 0, ValueSlot::Dy).as_ref());
                for i in 1..cal.get_count() as i64 {
                    let p = cal.get_point(i).expect("index in range");
                    cal.set_click_values(i, p.dx, Some(CalValue::Str(centre.clone())), p.dz);
                }
                let log = option_bool(o, "isLogRadial");
                let mut axes = SpiderAxes::new();
                if !axes.calibrate(cal, log) {
                    return Err(if log {
                        "Calibration failed - on log axes every value, the center included, must be a positive number, and each axis needs a value different from the center."
                    } else {
                        "Calibration failed - check each axis has a numeric value different from the center value, and that no axis point sits on the center."
                    }
                    .to_string());
                }
                set_graph_type(&mut axes, &[(GRAPH_TYPE_METADATA_KEY, "spider")]);
                Ok(AnyAxes::Spider(axes))
            }
            GraphType::Pie => {
                let total_text = ctx.global_values.get("total").cloned().unwrap_or_default();
                let sweep_text = ctx.global_values.get("sweep").cloned().unwrap_or_default();
                let tilted = option_bool(o, "isTilted");
                let mut axes = PieAxes::new();
                if !axes.calibrate(cal, js::parse_float(&total_text), js::parse_float(&sweep_text), tilted) {
                    return Err(if tilted {
                        "Calibration failed - the outline points must lie on an ellipse. Trace the TOP FACE of a 3D pie, not its outer silhouette."
                    } else {
                        "Calibration failed - the outline points must lie on a circle; three collinear points describe none."
                    }
                    .to_string());
                }
                let tilted_text = bool_str(tilted);
                let mut kept = vec![(GRAPH_TYPE_METADATA_KEY, "pie"), ("pieTotal", total_text.as_str()), ("pieSweep", &sweep_text), ("pieTilted", &tilted_text)];
                let meets = ctx.global_values.get("meets").cloned().unwrap_or_default();
                if let Some(tip) = meeting_from_text(&meets).filter(|t| tilted && *t != (0.0, 0.0)) {
                    axes.set_meeting(tip);
                    kept.push(("pieMeets", &meets));
                }
                set_graph_type(&mut axes, &kept);
                Ok(AnyAxes::Pie(axes))
            }
        }
    }

    /// The options a built axes carries (`extractOptions`), for reopening a calibration. None when the axes is
    /// not the class this type builds.
    pub fn extract_options(&self, axes: &AnyAxes) -> Option<StrMap> {
        let xy_opts = |a: &XYAxes| {
            let mut m = opts(&[("isLogX", bool_str(a.is_log_x())), ("isLogY", bool_str(a.is_log_y())), ("skipRotation", bool_str(a.no_rotation()))]);
            for (k, broken) in ["isBrokenX", "isBrokenY"].into_iter().zip(a.is_broken()) {
                if broken {
                    m.insert(k.into(), "true".into());
                }
            }
            m
        };
        let bar_opts = |a: &BarAxes, mut m: StrMap| {
            if a.is_broken() {
                m.insert("isBroken".into(), "true".into());
            }
            Some(m)
        };
        match (self.graph_type, axes) {
            (GraphType::Xy | GraphType::Histogram | GraphType::Mosaic, AnyAxes::XY(a)) => Some(xy_opts(a)),
            (GraphType::Bubble, AnyAxes::XY(a)) => {
                let meta = a.get_metadata();
                let mut m = xy_opts(a);
                for (option, key) in [("xIsCategory", "bubbleXNames"), ("yIsCategory", "bubbleYNames")] {
                    m.insert(option.into(), bool_str(!meta_string(&meta, key, "").is_empty()));
                }
                m.insert("hasColourKey".into(), bool_str(meta_is(&meta, "bubbleColorKey", "true")));
                m.insert("isLogValue".into(), bool_str(meta_is(&meta, "bubbleLogValue", "true")));
                Some(m)
            }
            (GraphType::Contour, AnyAxes::XY(a)) => {
                let meta = a.get_metadata();
                let mut m = xy_opts(a);
                m.insert("isLogLevel".into(), bool_str(meta_is(&meta, "contourLogLevel", "true")));
                m.insert("hasColourKey".into(), bool_str(meta_is(&meta, "contourColourKey", "true")));
                Some(m)
            }
            (GraphType::Heatmap, AnyAxes::XY(a)) => {
                let meta = a.get_metadata();
                let mut m = xy_opts(a);
                let x_cat = meta_is(&meta, "heatmapXKind", "category");
                let y_cat = meta_is(&meta, "heatmapYKind", "category");
                m.insert("isLogValue".into(), meta_string(&meta, "heatmapLogValue", "false"));
                m.insert("xIsCategory".into(), bool_str(x_cat));
                m.insert("yIsCategory".into(), bool_str(y_cat));
                m.insert("xTicksCentred".into(), bool_str(x_cat && meta_is(&meta, "heatmapXTicks", "centred")));
                m.insert("yTicksCentred".into(), bool_str(y_cat && meta_is(&meta, "heatmapYTicks", "centred")));
                Some(m)
            }
            (GraphType::Categorical | GraphType::Forest, AnyAxes::Bar(a)) => bar_opts(a, opts(&[("isLog", bool_str(a.is_log()))])),
            (GraphType::Bar | GraphType::Stacked | GraphType::BoxPlot | GraphType::Candlestick | GraphType::Span, AnyAxes::Bar(a)) => {
                bar_opts(a, opts(&[("isLog", bool_str(a.is_log())), ("isRotated", bool_str(a.is_rotated()))]))
            }
            (GraphType::Polar, AnyAxes::Polar(a)) => Some(opts(&[
                ("isDegrees", bool_str(a.angles_in_degrees())),
                ("isClockwise", bool_str(a.angles_run_clockwise())),
                ("isLogR", bool_str(a.radius_is_log())),
                ("isCircular", bool_str(a.is_circular_plot())),
            ])),
            (GraphType::Ternary, AnyAxes::Ternary(a)) => Some(opts(&[("isRange100", bool_str(a.sums_to_hundred()))])),
            (GraphType::Map, AnyAxes::Map(a)) => Some(opts(&[
                ("units", a.get_units().unwrap_or("").to_string()),
                ("origin", a.origin_corner().as_str().to_string()),
            ])),
            (GraphType::Ccr, AnyAxes::CircularChartRecorder(a)) => Some(opts(&[
                ("rotationTime", a.turn_period().as_str().to_string()),
                (
                    "rotationDirection",
                    if a.turn_direction() == RotationDirection::Clockwise { "clockwise" } else { "anticlockwise" }.to_string(),
                ),
            ])),
            (GraphType::Spider, AnyAxes::Spider(a)) => Some(opts(&[("isLogRadial", bool_str(a.is_log()))])),
            (GraphType::Pie, AnyAxes::Pie(a)) => Some(opts(&[("isTilted", meta_string(&a.get_metadata(), "pieTilted", "false"))])),
            _ => None,
        }
    }

    /// The global values a built axes carries (`extractGlobalValues`): the chart recorder's start time, the pie's
    /// total and sweep. None for a type that declares none.
    pub fn extract_global_values(&self, axes: &AnyAxes) -> Option<StrMap> {
        match (self.graph_type, axes) {
            (GraphType::Ccr, AnyAxes::CircularChartRecorder(a)) => Some(opts(&[("startTime", a.start_text().unwrap_or("").to_string())])),
            (GraphType::Pie, AnyAxes::Pie(a)) => {
                let meta = a.get_metadata();
                Some(opts(&[("total", meta_string(&meta, "pieTotal", "100")), ("sweep", meta_string(&meta, "pieSweep", "360")), ("meets", meta_string(&meta, "pieMeets", "0"))]))
            }
            _ => None,
        }
    }

    /// The tuple slot names the axes itself defines (`slotsFromAxes`): a spider's axis names.
    pub fn slots_from_axes(&self, axes: &AnyAxes) -> Option<Vec<String>> {
        match (self.graph_type, axes) {
            (GraphType::Spider, AnyAxes::Spider(a)) => Some((0..a.get_spokes().len()).map(|i| a.get_spoke_label(i)).collect()),
            _ => None,
        }
    }

    /// `derivedTupleValue.compute`: the one value a tuple stands for, or None (null) when it has none yet.
    pub fn derived_compute(&self, points: &[Option<DataPointView>], axes: &AnyAxes, ctx: &TupleContext) -> Option<f64> {
        match self.graph_type {
            GraphType::Histogram => {
                let a = points.first()?.as_ref()?.data.as_ref()?;
                let b = points.get(1)?.as_ref()?.data.as_ref()?;
                let (ax, ay, bx, by) = (*a.first()?, *a.get(1)?, *b.first()?, *b.get(1)?);
                Some(bin_from_corners(BinCorner { x: ax, y: ay }, BinCorner { x: bx, y: by }).value)
            }
            GraphType::Bar => bar_compute(points, as_bar(axes)?),
            GraphType::Stacked => stacked_compute(points, as_bar(axes)?, ctx),
            GraphType::Span => None,
            GraphType::Pie => {
                let AnyAxes::Pie(pie) = axes else { return None };
                let start = points.first()?.as_ref()?; // a half-captured sector has no value yet
                let end = points.get(1)?.as_ref()?;
                let total = pie.get_default_total();
                let value = pie.sector_value(pie.angle_at(start.px, start.py, ctx.apex), pie.angle_at(end.px, end.py, ctx.apex), total);
                let per_pixel = pie.value_per_pixel(total);
                if !(per_pixel > 0.0) {
                    return Some(value);
                }
                // Rounded to the figure's own resolution: never more digits than one pixel of arc can carry.
                let decimals = (-v8::log10(per_pixel)).ceil().clamp(0.0, 6.0);
                let f = 10f64.powi(decimals as i32);
                Some(v8::round(value * f) / f)
            }
            _ => None,
        }
    }

    /// `derivedTupleValue.interval`: outer None when undeclared (only the span chart declares it).
    pub fn derived_interval(&self, points: &[Option<DataPointView>], _axes: &AnyAxes) -> Option<Option<(f64, f64)>> {
        if self.graph_type != GraphType::Span {
            return None;
        }
        let read = || -> Option<(f64, f64)> {
            let a = *points.first()?.as_ref()?.data.as_ref()?.first()?;
            let b = *points.get(1)?.as_ref()?.data.as_ref()?.first()?;
            if !a.is_finite() || !b.is_finite() {
                return None;
            }
            Some((v8::min(a, b), v8::max(a, b)))
        };
        Some(read())
    }

    /// `derivedTupleValue.advisory`: outer None when undeclared (only the bar chart declares it).
    pub fn derived_advisory(&self, points: &[Option<DataPointView>], axes: &AnyAxes) -> Option<Option<TupleAdvisory>> {
        if self.graph_type != GraphType::Bar {
            return None;
        }
        let read = || -> Option<TupleAdvisory> {
            let bar_axes = as_bar(axes)?;
            let (start, v1, end, v2) = two_ends(points)?;
            if bar_axes.is_stacked() {
                return None;
            }
            let bar = seat(bar_axes, start, v1, end, v2)?;
            if bar.on_baseline { None } else { Some(TupleAdvisory::OffBaseline) }
        };
        Some(read())
    }

    /// `derivedTupleValue.namesFor`: the column names the derived value fills. None when undeclared.
    pub fn derived_names_for(&self, axes: &AnyAxes) -> Option<Vec<&'static str>> {
        match self.graph_type {
            GraphType::Bar => Some(if as_bar(axes)?.is_stacked() { vec!["Base", "Value"] } else { vec!["Value"] }),
            GraphType::Stacked => Some(vec!["Base", "Value"]),
            _ => None,
        }
    }

    /// `derivedTupleValue.cellsFor`: one cell per name. None when undeclared.
    pub fn derived_cells_for(&self, points: &[Option<DataPointView>], axes: &AnyAxes, ctx: Option<&TupleContext>) -> Option<Vec<Option<f64>>> {
        match self.graph_type {
            GraphType::Bar => {
                let bar_axes = as_bar(axes)?;
                let value = self.derived_compute(points, axes, &TupleContext::default());
                if !bar_axes.is_stacked() {
                    return Some(vec![value]);
                }
                let Some((start, v1, end, v2)) = two_ends(points) else { return Some(vec![None, value]) };
                Some(vec![seat(bar_axes, start, v1, end, v2).map(|b| b.near), value])
            }
            GraphType::Stacked => {
                let bar_axes = as_bar(axes)?;
                let ctx = ctx.copied().unwrap_or_default();
                let base = ctx.stack_base.unwrap_or_else(|| bar_axes.get_baseline_value());
                let height = self.derived_compute(points, axes, &ctx);
                Some(vec![if base.is_finite() { Some(base) } else { None }, height])
            }
            _ => None,
        }
    }

    /// The declaration as the TypeScript object reads with its functions left out, keys as the TypeScript names
    /// them (what the bridge hands the UI, and what the golden replay compares).
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        let mut put = |k: &str, v: Value| {
            m.insert(k.to_string(), v);
        };
        let strs = |v: &[&str]| Value::Array(v.iter().map(|s| json!(s)).collect());
        put("id", json!(self.id));
        put("label", json!(self.label));
        put("axesKind", json!(self.axes_kind.as_str()));
        put("fixedSteps", Value::Array(self.fixed_steps.iter().map(step_json).collect()));
        if let Some(r) = &self.repeating_step {
            put("repeatingStep", json!({"noun": r.noun, "nounPlural": r.noun_plural, "hint": r.hint, "min": r.min, "step": step_json(&r.step)}));
        }
        if let Some(d) = self.calibration_dimensions {
            put("calibrationDimensions", json!(d));
        }
        put("dataDim", json!(self.data_dim));
        put("valueLabels", strs(&self.value_labels));
        put(
            "globalFields",
            Value::Array(
                self.global_fields
                    .iter()
                    .map(|g| {
                        let mut o = json!({"key": g.key, "label": g.label});
                        if let Some(d) = g.default_value {
                            o["defaultValue"] = json!(d);
                        }
                        if let Some(k) = g.only_when {
                            o["onlyWhen"] = json!(k);
                        }
                        o
                    })
                    .collect(),
            ),
        );
        let opt_str = |m: &mut Map<String, Value>, k: &str, v: Option<&str>| {
            if let Some(v) = v {
                m.insert(k.to_string(), json!(v));
            }
        };
        let opt_bool = |m: &mut Map<String, Value>, k: &str, v: Option<bool>| {
            if let Some(v) = v {
                m.insert(k.to_string(), json!(v));
            }
        };
        opt_str(&mut m, "tupleNoun", self.tuple_noun);
        opt_str(&mut m, "tupleMembers", self.tuple_members.map(TupleMembers::as_str));
        opt_bool(&mut m, "chainTuples", self.chain_tuples);
        opt_bool(&mut m, "measuredFromFigureOrigin", self.measured_from_figure_origin);
        if let Some(d) = &self.derived_tuple_value {
            m.insert("derivedTupleValue".into(), json!({"label": d.label}));
        }
        opt_str(&mut m, "autoExtractKind", self.auto_extract_kind.map(AutoExtractKind::as_str));
        opt_str(&mut m, "autoExtractRefusal", self.auto_extract_refusal);
        opt_str(&mut m, "errorBarsRefusal", self.error_bars_refusal);
        if let Some(e) = &self.error_value_slots {
            m.insert("errorValueSlots".into(), json!(e));
        }
        opt_str(&mut m, "exportShape", self.export_shape.map(ExportShape::as_str));
        opt_str(&mut m, "outputPanel", self.output_panel.map(OutputPanel::as_str));
        opt_bool(&mut m, "capturesAsBox", self.captures_as_box);
        if let Some((a, b)) = self.interval_slots {
            m.insert("intervalSlots".into(), json!([a, b]));
        }
        opt_bool(&mut m, "slotsOrderedByValue", self.slots_ordered_by_value);
        if let Some(c) = &self.category_ticks {
            m.insert("categoryTicks".into(), json!({"startStep": c.start_step, "endStep": c.end_step}));
        }
        if let Some(s) = &self.second_stage {
            let mut o = json!({"label": s.label, "ending": s.ending});
            if let Some(d) = s.done {
                o["done"] = json!(d);
            }
            if let Some(p) = s.precondition {
                o["precondition"] = json!(p);
            }
            m.insert("secondStage".into(), o);
        }
        let pair_json = |p: &CommonOriginPair| {
            let mut o = json!({"from": p.from, "to": p.to});
            if let Some(pre) = &p.prefill {
                o["prefill"] = json!(pre);
            }
            o
        };
        match &self.common_origin {
            None => {}
            Some(CommonOrigin::One(p)) => {
                m.insert("commonOrigin".into(), pair_json(p));
            }
            Some(CommonOrigin::Many(v)) => {
                m.insert("commonOrigin".into(), Value::Array(v.iter().map(pair_json).collect()));
            }
        }
        opt_bool(&mut m, "commonOriginAlways", self.common_origin_always);
        if let Some(d) = &self.default_slots {
            m.insert("defaultSlots".into(), json!(d));
        }
        if let Some(d) = &self.capture_labels {
            m.insert("captureLabels".into(), json!(d));
        }
        if let Some(options) = &self.options {
            m.insert("options".into(), Value::Array(options.iter().map(option_json).collect()));
        }
        opt_bool(&mut m, "supportsCurveFit", self.supports_curve_fit);
        opt_bool(&mut m, "supportsGeometry", self.supports_geometry);
        if let Some(gs) = &self.log_scale_guards {
            let arr = gs
                .iter()
                .map(|g| {
                    let mut o = json!({"option": g.option, "points": g.points, "field": g.field.as_str(), "label": g.label});
                    if let Some(u) = g.unless {
                        o["unless"] = json!(u);
                    }
                    o
                })
                .collect();
            m.insert("logScaleGuards".into(), Value::Array(arr));
        }
        if let Some(d) = &self.distinct_pixel_steps {
            m.insert("distinctPixelSteps".into(), json!(d));
        }
        if let Some(p) = &self.parallel_axis_guard {
            let mut o = json!({"v1": [p.v1.0, p.v1.1], "v2": [p.v2.0, p.v2.1], "label": p.label});
            if let Some(msg) = p.message {
                o["message"] = json!(msg);
            }
            m.insert("parallelAxisGuard".into(), o);
        }
        if let Some(r) = &self.radial_distinct_guard {
            let origin = match &r.origin {
                RadialOrigin::Step(s) => json!(s),
                RadialOrigin::FitFrom(f) => json!({"fitFrom": f}),
            };
            m.insert("radialDistinctGuard".into(), json!({"origin": origin, "p1": r.p1, "p2": r.p2, "label": r.label}));
        }
        Value::Object(m)
    }
}

/// A step as the TypeScript object reads.
pub fn step_json(s: &CalibStepInfo) -> Value {
    let fields: Vec<Value> = s
        .value_fields
        .iter()
        .map(|f| {
            let mut o = json!({"key": f.key, "label": f.label, "field": f.field.as_str()});
            if f.optional {
                o["optional"] = json!(true);
            }
            if let Some(d) = &f.default_value {
                o["defaultValue"] = json!(d);
            }
            if let Some(b) = &f.blank_value {
                o["blankValue"] = json!(b);
            }
            o
        })
        .collect();
    let mut o = json!({"key": s.key, "label": s.label, "color": s.color, "prompt": s.prompt, "valueFields": fields});
    if s.label_below {
        o["labelBelow"] = json!(true);
    }
    if let Some(r) = &s.reused_prompt {
        o["reusedPrompt"] = json!(r);
    }
    o
}

fn option_json(o: &AxesOption) -> Value {
    let mut v = json!({"key": o.key, "label": o.label});
    match &o.kind {
        AxesOptionKind::Checkbox { default } => {
            v["kind"] = json!("checkbox");
            v["default"] = json!(default);
        }
        AxesOptionKind::Choice { choices, default } => {
            v["kind"] = json!("choice");
            v["choices"] = Value::Array(choices.iter().map(|(val, label)| json!({"value": val, "label": label})).collect());
            v["default"] = json!(default);
        }
        AxesOptionKind::Text { default, placeholder } => {
            v["kind"] = json!("text");
            v["default"] = json!(default);
            if let Some(p) = placeholder {
                v["placeholder"] = json!(p);
            }
        }
    }
    if let Some(w) = o.only_when {
        v["onlyWhen"] = json!(w);
    }
    if let Some(w) = o.active_when {
        v["activeWhen"] = json!(w);
    }
    if let Some(g) = o.group {
        v["group"] = json!(g);
    }
    if o.new_row {
        v["newRow"] = json!(true);
    }
    v
}
