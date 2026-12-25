//! Rust port of `engine/heatmapRun.ts`: the heatmap capture run, everything the UI needs, kept out of the UI.
//!
//! Three things the Heatmap card asks for: build the color key from the four clicks that describe it, propose a
//! grid from the ink, and read the matrix into rows a table can render; plus the grid's store and its edits. Every
//! refusal here comes back as a SENTENCE, because this is the layer that faces the user: the modules underneath
//! return codes, and each sentence names the requirement as well as the fault. The sentences are kept character
//! for character (the TypeScript's own spelling, "colour", included).
//!
//! Seams: the session's placed calibration points are `canvas_overlays::PlacedCalibPoint` (a map by step key); the
//! axes come in through `heatmap_read::PixelProjector` (detection and drawing) or [`DataProjector`] (the grid's
//! parameter frame); the axes' own calibration and metadata through [`HeatmapFrameCarrier`].

use std::collections::HashMap;

use plottracer_core::algorithms::axis_ticks::Point2D;
use plottracer_core::algorithms::color_bands::{band_at, band_holding, band_of_color, bands_of, edges_of, middle_of};
use plottracer_core::algorithms::color_bar::{
    check_strip_samples, color_at_position, position_on_strip, sample_any_color_bar, sample_color_bar, strip_from_corners, ColorBarRefusal, ColorBarStrip,
};
use plottracer_core::algorithms::color_scale::{
    check_color_scale, position_at_value, value_at_param, value_at_position, ColorScale, ColorScaleRefusal, ColorScaleTick,
};
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::grid_detect::{
    detect_dividers, propose_all_dividers, propose_dividers, reconcile_with_count, DetectDividersOptions, PlotBox, ScanAxis,
};
use plottracer_core::algorithms::heatmap_read::{read_heatmap, HeatmapCellReading, PixelProjector, ReadHeatmapOptions};
use plottracer_core::model::banded_axis::{param_at_point, point_at_param, CategoryAxisPoint};
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::heatmap_grid::{
    check_dividers, dividers_from_params, equal_dividers, grid_params_from, insert_divider, is_position_on_key, move_divider,
    remove_divider, SpanMap,
};
use plottracer_core::model::heatmap_labels::{label_at, reindex_labels};
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_format::{AxisStamp, AxisStampKey, PixelPair};

use crate::canvas_overlays::PlacedCalibPoint;
use crate::category_tick_overlay::CategoryOverlayInput;
use crate::heatmap_refusals::strip_refusal_sentence;

type Rgb = [f64; 3];
pub type Placed = HashMap<String, PlacedCalibPoint>;

/// The image, as the canvas hands it over (RGBA).
pub struct SourceImage<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
}

/// The grid: divider coordinates on each axis, in DATA space, ascending.
#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapState {
    pub x_dividers: Vec<f64>,
    pub y_dividers: Vec<f64>,
}

const KEY_STEPS: [&str; 4] = ["k1", "k2", "kv1", "kv2"];

fn pt(x: f64, y: f64) -> Point2D {
    Point2D { x, y }
}

/// `Number(values[0])`: NaN when there is no first value.
fn first_value(p: &PlacedCalibPoint) -> f64 {
    p.values.first().map_or(f64::NAN, |s| js::string_to_number(s))
}

/// Sample the key described by the calibration's last four clicks, and calibrate it from the two labelled ticks.
///
/// Sampled from the image every time, never stored: a project keeps the four clicks (what the user did) and the
/// image, so the load path goes through the same refusals as the click path.
pub fn build_color_scale(placed: &Placed, image: &SourceImage, is_log: bool) -> Result<ColorScale, String> {
    scale_from(placed, image, is_log, sample_color_bar)
}

/// The key of a heatmap, a ramp or drawn in bands. `typed` are the values typed for band edges, with their places.
pub fn build_color_key(placed: &Placed, image: &SourceImage, is_log: bool, typed: &KeyEdges) -> Result<ColorScale, String> {
    let mut scale = scale_from(placed, image, is_log, sample_any_color_bar)?;
    if let Some(bands) = bands_of(&scale.strip.samples) {
        // typed values that no longer agree with a moved key are not used
        let edges = edges_of(&scale, &bands, typed).or_else(|| edges_of(&scale, &bands, &[]));
        scale.edges = Some(edges.ok_or("The color key\u{2019}s bands could not be given values - check its two labeled ticks.")?);
        return Ok(scale);
    }
    match check_strip_samples(&scale.strip.samples) {
        Some(r) => Err(strip_refusal_sentence(r).into()),
        None => Ok(scale),
    }
}

/// Values typed for the edges of a banded key's bands: (where along the key, the value).
pub type KeyEdges = Vec<(f64, f64)>;

/// Take what was typed for an edge of a band. Empty gives the edge back to the key's two labeled ticks.
pub fn type_key_edge(scale: &ColorScale, typed: &KeyEdges, index: usize, text: &str) -> Result<KeyEdges, String> {
    let (Some(edges), Some(bands)) = (&scale.edges, bands_of(&scale.strip.samples)) else { return Err("The color key is not drawn in bands.".into()) };
    let Some(edge) = edges.get(index) else { return Err("The color key has no such edge.".into()) };
    let nearest = |t: f64| (0..edges.len()).min_by(|&i, &j| (edges[i].t - t).abs().total_cmp(&(edges[j].t - t).abs()));
    let mut out: KeyEdges = typed.iter().copied().filter(|(t, _)| nearest(*t) != Some(index)).collect();
    if js::trim(text).is_empty() {
        return Ok(out);
    }
    let v = js::string_to_number(text);
    if !v.is_finite() {
        return Err("An edge\u{2019}s value has to be a number.".into());
    }
    if scale.log && v <= 0.0 {
        return Err("A log color key has no zero and no negative side - enter a positive number.".into());
    }
    out.push((edge.t, v));
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    if edges_of(scale, &bands, &out).is_some() {
        return Ok(out);
    }
    let said = |e: Option<&plottracer_core::algorithms::color_bands::KeyEdge>| e.map(|e| e.value);
    let before = said(edges[..index].iter().rev().find(|e| e.typed));
    let after = said(edges[index + 1..].iter().find(|e| e.typed));
    Err(match (before, after) {
        (Some(a), Some(b)) => format!("The bands\u{2019} edges run in order: this one is between {} and {}.", js::number_to_string(a.min(b)), js::number_to_string(a.max(b))),
        (Some(a), None) | (None, Some(a)) => format!("The bands\u{2019} edges run in order: {} does not fit beside {}.", js::number_to_string(v), js::number_to_string(a)),
        (None, None) => "The bands\u{2019} edges run in order, and this value does not fit between the others.".into(),
    })
}

type Sampler = fn(&[u8], usize, usize, Point2D, Point2D, Option<f64>) -> Result<ColorBarStrip, ColorBarRefusal>;

fn scale_from(placed: &Placed, image: &SourceImage, is_log: bool, sample: Sampler) -> Result<ColorScale, String> {
    if KEY_STEPS.iter().any(|k| !placed.contains_key(*k)) {
        return Err("The color key is not calibrated yet - place its two ends and two labeled ticks.".into());
    }
    let (k1, k2, kv1, kv2) = (&placed["k1"], &placed["k2"], &placed["kv1"], &placed["kv2"]);
    let Some((from, to, thickness)) = strip_from_corners(pt(k1.px, k1.py), pt(k2.px, k2.py)) else {
        return Err(strip_refusal_sentence(plottracer_core::algorithms::color_bar::ColorBarRefusal::NotALine).into());
    };
    let strip = sample(image.data, image.width, image.height, from, to, Some(thickness)).map_err(|r| strip_refusal_sentence(r).to_string())?;
    let scale = ColorScale {
        strip,
        ticks: [ColorScaleTick { point: pt(kv1.px, kv1.py), value: first_value(kv1) }, ColorScaleTick { point: pt(kv2.px, kv2.py), value: first_value(kv2) }],
        log: is_log,
        edges: None,
    };
    match check_color_scale(&scale) {
        Some(ColorScaleRefusal::TickNotANumber) => Err("The color key’s two labeled values must both be numbers.".into()),
        Some(ColorScaleRefusal::TicksEqualValue) => {
            Err("The color key’s two labeled ticks have the same value - they must differ, or every cell reads the same number.".into())
        }
        Some(ColorScaleRefusal::TicksCoincide) => {
            Err("The color key’s two labeled ticks are at the same place along the strip - click two different positions on it.".into())
        }
        Some(ColorScaleRefusal::LogNeedsPositive) => {
            Err("A log color scale cannot pass through zero or go negative - enter positive values (e.g. 1 and 100).".into())
        }
        None => Ok(scale),
    }
}

/// Every cell the Select tool's marquee caught: the same rule the point marquee uses, each CELL's center pixel
/// tested against the dragged box (the thing itself must be inside, not merely overlap it).
pub fn cell_keys_in_rect(rows: &[HeatmapRow], rect: (f64, f64, f64, f64), to_pixel: &dyn Fn(f64, f64) -> Option<Point2D>) -> Vec<String> {
    let (x, y, w, h) = rect;
    let (x0, x1) = (v8::min(x, x + w), v8::max(x, x + w));
    let (y0, y1) = (v8::min(y, y + h), v8::max(y, y + h));
    let mut keys = Vec::new();
    for row in rows {
        let Some(p) = to_pixel(row.x_centre, row.y_centre) else { continue };
        if !p.x.is_finite() || !p.y.is_finite() {
            continue;
        }
        if p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1 {
            keys.push(cell_key(row.col, row.row));
        }
    }
    keys
}

/// The line the key's caliper rides and its thickness: the SAME centerline the sampler reads (`k1` and `k2` are
/// opposite corners, so the line between them is the diagonal, which is not it), and a thickness measured from the
/// corner clicks. In image space.
pub fn key_cursor_strip(k1: (f64, f64), k2: (f64, f64)) -> Option<(Point2D, Point2D, f64)> {
    strip_from_corners(pt(k1.0, k1.1), pt(k2.0, k2.1))
}

/// What the color key reads at its two ends, from the four key clicks alone (no image: the extent is geometry), so
/// it can be on screen before the cells are read.
#[derive(Debug, Clone, PartialEq)]
pub struct KeySpan {
    pub from: f64,
    pub to: f64,
    /// The smallest increment the key can resolve: half a pixel's worth of value along the strip, in data units.
    /// Reported, not applied; the formatting is the UI's.
    pub half_step: f64,
    pub strip: (Point2D, Point2D, f64),
}

/// None when the corners describe no strip, a tick value is not a number, the ticks coincide along the strip, or a
/// log key's labels are not both positive.
pub fn key_span_from_clicks(k1: &PlacedCalibPoint, k2: &PlacedCalibPoint, kv1: &PlacedCalibPoint, kv2: &PlacedCalibPoint, log: bool) -> Option<KeySpan> {
    let strip = key_cursor_strip((k1.px, k1.py), (k2.px, k2.py))?;
    let (from_pt, to_pt, _) = strip;
    let ta = position_on_strip(from_pt, to_pt, pt(kv1.px, kv1.py))?;
    let tb = position_on_strip(from_pt, to_pt, pt(kv2.px, kv2.py))?;
    let (va, vb) = (first_value(kv1), first_value(kv2));
    if !va.is_finite() || !vb.is_finite() {
        return None;
    }
    let from = value_at_param(0.0, ta, tb, va, vb, log)?;
    let to = value_at_param(1.0, ta, tb, va, vb, log)?;
    let length_px = v8::hypot(&[to_pt.x - from_pt.x, to_pt.y - from_pt.y]);
    let half_step = if length_px > 0.0 { (to - from).abs() / (2.0 * length_px) } else { f64::NAN };
    Some(KeySpan { from, to, half_step, strip })
}

/// The metadata keys the heatmap frame reads off its axes (`heatmapXKind`, `heatmapYKind`, `heatmapXTicks`,
/// `heatmapYTicks`); None for a key the axes do not carry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeatmapMeta {
    pub x_kind: Option<String>,
    pub y_kind: Option<String>,
    pub x_ticks: Option<String>,
    pub y_ticks: Option<String>,
}

/// What reading a heatmap's frame back needs of its axes: their calibration (None before one exists) and metadata.
pub struct HeatmapFrameCarrier<'a> {
    pub calibration: Option<&'a Calibration>,
    pub meta: &'a HeatmapMeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisKind {
    Category,
    Value,
}

impl AxisKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AxisKind::Category => "category",
            AxisKind::Value => "value",
        }
    }
}

/// Whether each axis is an ordinal or a measured scale, as the calibration recorded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeatmapAxisKinds {
    pub x: AxisKind,
    pub y: AxisKind,
}

fn kind_of(v: &Option<String>) -> AxisKind {
    if v.as_deref() == Some("category") {
        AxisKind::Category
    } else {
        AxisKind::Value
    }
}

pub fn heatmap_axis_kinds(axes: &HeatmapFrameCarrier) -> HeatmapAxisKinds {
    HeatmapAxisKinds { x: kind_of(&axes.meta.x_kind), y: kind_of(&axes.meta.y_kind) }
}

/// `Number(v ?? NaN)` of a calibration value.
fn cal_number(v: &Option<CalValue>) -> f64 {
    match v {
        None => f64::NAN,
        Some(CalValue::Num(n)) => *n,
        Some(CalValue::Str(s)) => js::string_to_number(s),
    }
}

/// The span the grid lives in, from the axes' OWN calibration (a category axis has no typed coordinate: its frame
/// 0..N exists only on the axes). A category axis spans its bands, half a band further out each side when its ticks
/// mark band CENTERS; a value axis takes its clicks as the extent exactly as typed (a tick on a continuous axis
/// belongs to no band).
pub fn heatmap_bounds(axes: &HeatmapFrameCarrier) -> Option<(f64, f64, f64, f64)> {
    let cal = axes.calibration?;
    let at = |index: i64, x: bool| cal.get_point(index).map_or(f64::NAN, |p| cal_number(if x { &p.dx } else { &p.dy }));
    let values = [at(0, true), at(1, true), at(2, false), at(3, false)];
    if values.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let [x1, x2, y1, y2] = values;
    let span_of = |lo: f64, hi: f64, kind: &Option<String>, ticks: &Option<String>| -> (f64, f64) {
        let category = kind.as_deref() == Some("category");
        let centred = category && ticks.as_deref() == Some("centred");
        if category {
            let width = (hi - lo).abs();
            let bands = if centred { v8::round(width) + 1.0 } else { v8::round(width) };
            return (0.0, v8::max(1.0, bands));
        }
        (v8::min(lo, hi), v8::max(lo, hi))
    };
    let (x_min, x_max) = span_of(x1, x2, &axes.meta.x_kind, &axes.meta.x_ticks);
    let (y_min, y_max) = span_of(y1, y2, &axes.meta.y_kind, &axes.meta.y_ticks);
    Some((x_min, x_max, y_min, y_max))
}

/// How many bands each axis DECLARES: the count lives in `dz` of each axis's second point, whatever the axis kind.
/// NaN where nothing is declared.
pub fn heatmap_band_counts(axes: &HeatmapFrameCarrier) -> (f64, f64) {
    let at = |index: i64| -> f64 {
        match axes.calibration.and_then(|c| c.get_point(index)).and_then(|p| p.dz) {
            None => f64::NAN,
            Some(CalValue::Num(n)) => js::parse_float(&js::number_to_string(n)),
            Some(CalValue::Str(s)) => js::parse_float(&s),
        }
    };
    (at(1), at(3))
}

/// The grid a fresh heatmap starts with: every declared band on BOTH axes (the axis kind decides what indexes the
/// columns, never whether there are columns). The count is a starting point: the result is an ordinary, adjustable
/// divider list; an axis with no usable count gets its two outer edges.
pub fn initial_grid_for(bounds: (f64, f64, f64, f64), counts: (f64, f64)) -> HeatmapState {
    let (x_min, x_max, y_min, y_max) = bounds;
    let bands = |lo: f64, hi: f64, count: f64| equal_dividers(lo, hi, count).unwrap_or_else(|| vec![lo, hi]);
    HeatmapState { x_dividers: bands(x_min, x_max, counts.0), y_dividers: bands(y_min, y_max, counts.1) }
}

/// One cell spanning the calibration; its outer boundaries are ordinary dividers.
pub fn initial_grid(bounds: (f64, f64, f64, f64)) -> HeatmapState {
    let (x_min, x_max, y_min, y_max) = bounds;
    HeatmapState { x_dividers: vec![x_min, x_max], y_dividers: vec![y_min, y_max] }
}

/// The grid's store: a parameter per divider per axis (deliberately not named like the resolved dividers), and where
/// the axes sat when it was recorded (used only to say "the axis has moved since").
#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapGridParams {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub axis_at: Option<AxisStamp>,
}

/// What the grid's parameter frame needs of the axes: what a POSITION is worth (asked of the axes, not read from
/// what the user typed, which a category axis does not have), and the way back onto the figure when the axes have
/// one. An entry `pixel_to_data` cannot give is NaN.
pub trait DataProjector {
    fn pixel_to_data(&self, px: f64, py: f64) -> Vec<f64>;
    fn data_to_pixel(&self, _x: f64, _y: f64) -> Option<Point2D> {
        None
    }
}

/// What `axis_position_map` needs: both directions, each optional (detection's projector and the frame's each
/// promise one of them).
pub trait AxisProjector {
    fn project(&self, x: f64, y: f64) -> Option<Point2D>;
    fn invert(&self, px: f64, py: f64) -> Option<Vec<f64>>;
    fn can_project(&self) -> bool;
    fn can_invert(&self) -> bool;
}

/// Detection's projector as an `AxisProjector`.
pub struct FromPixelProjector<'a>(pub &'a dyn PixelProjector);
impl AxisProjector for FromPixelProjector<'_> {
    fn project(&self, x: f64, y: f64) -> Option<Point2D> {
        Some(self.0.data_to_pixel(x, y))
    }
    fn invert(&self, px: f64, py: f64) -> Option<Vec<f64>> {
        self.0.pixel_to_data(px, py)
    }
    fn can_project(&self) -> bool {
        true
    }
    fn can_invert(&self) -> bool {
        self.0.pixel_to_data(0.0, 0.0).is_some()
    }
}

/// The frame's projector as an `AxisProjector`.
pub struct FromDataProjector<'a>(pub &'a dyn DataProjector);
impl AxisProjector for FromDataProjector<'_> {
    fn project(&self, x: f64, y: f64) -> Option<Point2D> {
        self.0.data_to_pixel(x, y)
    }
    fn invert(&self, px: f64, py: f64) -> Option<Vec<f64>> {
        Some(self.0.pixel_to_data(px, py))
    }
    fn can_project(&self) -> bool {
        self.0.data_to_pixel(0.0, 0.0).is_some()
    }
    fn can_invert(&self) -> bool {
        true
    }
}

/// One conversion between a position along an axis (0 at `lo`, 1 at `hi`, measured on the ink) and a data
/// coordinate. Both ends are projected at the same `other` coordinate, so the segment is an iso-line and the
/// conversion is exact both ways for any axis the projector can express, rotated or logarithmic.
pub struct PositionMap<'a> {
    axes: &'a dyn AxisProjector,
    x_axis: bool,
    other: f64,
    edges: [CategoryAxisPoint; 2],
}

impl PositionMap<'_> {
    fn at(&self, v: f64) -> CategoryAxisPoint {
        let p = if self.x_axis { self.axes.project(v, self.other) } else { self.axes.project(self.other, v) };
        let p = p.unwrap_or(pt(f64::NAN, f64::NAN));
        CategoryAxisPoint { x: p.x, y: p.y }
    }
}

impl SpanMap for PositionMap<'_> {
    fn to_param(&self, v: f64) -> f64 {
        param_at_point(&self.edges, self.at(v))
    }
    fn to_value(&self, t: f64) -> f64 {
        let p = point_at_param(&self.edges, t);
        let dim = if self.x_axis { 0 } else { 1 };
        self.axes.invert(p.x, p.y).and_then(|d| d.get(dim).copied()).unwrap_or(f64::NAN)
    }
}

/// None when the axes cannot do the round trip; the callers then interpolate in data.
pub fn axis_position_map<'a>(axes: Option<&'a dyn AxisProjector>, x_axis: bool, lo: f64, hi: f64, other: f64) -> Option<PositionMap<'a>> {
    let axes = axes?;
    if !axes.can_project() || !axes.can_invert() {
        return None;
    }
    let mut map = PositionMap { axes, x_axis, other, edges: [CategoryAxisPoint { x: 0.0, y: 0.0 }; 2] };
    let edges = [map.at(lo), map.at(hi)];
    if !edges.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return None;
    }
    map.edges = edges;
    Some(map)
}

/// A calibration point may sit this far from where it was and still not have moved: sub-pixel is float noise.
const AXIS_MOVED_EPS: f64 = 0.01;

fn pp(p: &PlacedCalibPoint) -> PixelPair {
    PixelPair { px: p.px, py: p.py }
}

/// Where the axes were when a grid was recorded: the two spatial axes' calibration pixels, and the color key's
/// (the third axis is stamped like the other two, its typed values and Log included, since the key can move without
/// a pixel moving). None until all four spatial points are placed and finite; the key half only when all four key
/// points are.
pub fn heatmap_axis_stamp(placed: &Placed, options: Option<&HashMap<String, String>>) -> Option<AxisStamp> {
    let p = |k: &str| placed.get(k);
    let ok = |q: &PlacedCalibPoint| q.px.is_finite() && q.py.is_finite();
    let (x1, x2, y1, y2) = (p("x1")?, p("x2")?, p("y1")?, p("y2")?);
    if ![x1, x2, y1, y2].iter().all(|q| ok(q)) {
        return None;
    }
    let key_points = [p("k1"), p("k2"), p("kv1"), p("kv2")];
    let key = if key_points.iter().all(|q| q.is_some_and(ok)) {
        let value = |k: &str| p(k).and_then(|q| q.values.first().cloned()).unwrap_or_default();
        Some(AxisStampKey {
            at: key_points.iter().map(|q| pp(q.unwrap())).collect(),
            values: vec![value("kv1"), value("kv2")],
            log: options.and_then(|o| o.get("isLogValue")).is_some_and(|v| v == "true"),
        })
    } else {
        None
    };
    Some(AxisStamp { x: [pp(x1), pp(x2)], y: [pp(y1), pp(y2)], key })
}

/// Has the axis moved under the grid? A measured fact (did the calibration points move), never "does the grid still
/// fit the ink".
pub fn heatmap_axis_moved(stamp: Option<&AxisStamp>, placed: &Placed, options: Option<&HashMap<String, String>>) -> bool {
    heatmap_axis_moved_kind(stamp, placed, options).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisMovedKind {
    Spatial,
    Key,
    Both,
}

impl AxisMovedKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AxisMovedKind::Spatial => "spatial",
            AxisMovedKind::Key => "key",
            AxisMovedKind::Both => "both",
        }
    }
}

/// WHICH axis moved, because the remedy differs: the spatial axes carry the grid ("detect again"), the key changes
/// what every cell is worth ("read again"). A missing stamp, or a missing key half, means nothing to compare.
pub fn heatmap_axis_moved_kind(stamp: Option<&AxisStamp>, placed: &Placed, options: Option<&HashMap<String, String>>) -> Option<AxisMovedKind> {
    let stamp = stamp?;
    let now = heatmap_axis_stamp(placed, options)?;
    let far = |a: &PixelPair, b: &PixelPair| (a.px - b.px).abs() > AXIS_MOVED_EPS || (a.py - b.py).abs() > AXIS_MOVED_EPS;
    let spatial = far(&stamp.x[0], &now.x[0]) || far(&stamp.x[1], &now.x[1]) || far(&stamp.y[0], &now.y[0]) || far(&stamp.y[1], &now.y[1]);
    let key = match (&stamp.key, &now.key) {
        (Some(s), Some(n)) => {
            s.at.iter().enumerate().any(|(i, q)| far(q, n.at.get(i).unwrap_or(q)))
                || s.values.iter().enumerate().any(|(i, v)| Some(v) != n.values.get(i))
                || s.log != n.log
        }
        _ => false,
    };
    match (spatial, key) {
        (true, true) => Some(AxisMovedKind::Both),
        (true, false) => Some(AxisMovedKind::Spatial),
        (false, true) => Some(AxisMovedKind::Key),
        _ => None,
    }
}

/// The frame a parameter is measured in: the two calibration VALUES bounding each axis, and the axes whose metric
/// lies between them (on a log axis the middle of the data span is not the middle of the figure).
pub struct HeatmapAxisFrame<'a> {
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub axes: Option<&'a dyn DataProjector>,
}

/// The frame, read off the PLACED POINTS through the axes. None without axes, before all four spatial points are
/// placed, or for a degenerate or non-finite span.
pub fn heatmap_axis_spans<'a>(placed: &Placed, axes: Option<&'a dyn DataProjector>) -> Option<HeatmapAxisFrame<'a>> {
    let axes = axes?;
    let (x1, x2, y1, y2) = (placed.get("x1")?, placed.get("x2")?, placed.get("y1")?, placed.get("y2")?);
    let at = |q: &PlacedCalibPoint, dim: usize| axes.pixel_to_data(q.px, q.py).get(dim).copied().unwrap_or(f64::NAN);
    let x = [at(x1, 0), at(x2, 0)];
    let y = [at(y1, 1), at(y2, 1)];
    let ok = |s: &[f64; 2]| s[0].is_finite() && s[1].is_finite() && s[0] != s[1];
    if ok(&x) && ok(&y) {
        Some(HeatmapAxisFrame { x, y, axes: Some(axes) })
    } else {
        None
    }
}

/// The frame's metric on one axis; the other axis's first value is the iso-line.
fn with_frame_map<T>(frame: &HeatmapAxisFrame, x_axis: bool, f: impl FnOnce(Option<&dyn SpanMap>) -> T) -> T {
    let adapter = frame.axes.map(FromDataProjector);
    let [lo, hi] = if x_axis { frame.x } else { frame.y };
    let other = if x_axis { frame.y[0] } else { frame.x[0] };
    let map = axis_position_map(adapter.as_ref().map(|a| a as &dyn AxisProjector), x_axis, lo, hi, other);
    f(map.as_ref().map(|m| m as &dyn SpanMap))
}

/// Params to the data coordinates every geometry consumer takes; derived on each read, never stored.
pub fn resolve_heatmap_grid(params: &HeatmapGridParams, frame: &HeatmapAxisFrame) -> Option<HeatmapState> {
    let xs = with_frame_map(frame, true, |m| dividers_from_params(&params.x, frame.x[0], frame.x[1], m))?;
    let ys = with_frame_map(frame, false, |m| dividers_from_params(&params.y, frame.y[0], frame.y[1], m))?;
    let cx = check_dividers(&xs).ok()?;
    let cy = check_dividers(&ys).ok()?;
    Some(HeatmapState { x_dividers: cx, y_dividers: cy })
}

/// The inverse, for the paths that produce data coordinates (detection, a dragged handle).
pub fn heatmap_grid_to_params(grid: &HeatmapState, frame: &HeatmapAxisFrame) -> Option<HeatmapGridParams> {
    let x = with_frame_map(frame, true, |m| grid_params_from(&grid.x_dividers, frame.x[0], frame.x[1], m))?;
    let y = with_frame_map(frame, false, |m| grid_params_from(&grid.y_dividers, frame.y[0], frame.y[1], m))?;
    Some(HeatmapGridParams { x, y, axis_at: None })
}

/// The names on the two axes, one list per axis, indexed by CELL. Empty lists are the norm (a value axis has
/// nothing to name).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HeatmapLabels {
    pub x: Vec<String>,
    pub y: Vec<String>,
}

/// How a cell is named everywhere: in the selection, the user's readings and the table's lookups.
pub fn cell_key(col: usize, row: usize) -> String {
    format!("{col},{row}")
}

/// The cells the USER read, as positions along the color key (0..1), keyed by `cell_key`, in the order they were
/// recorded. A position, not a number: an edited cell travels with the key as a data point travels with its axes.
pub type HeatmapCellReadings = Vec<(String, f64)>;

/// `{ ...readings, [key]: t }`: an existing key keeps its place.
fn with_reading(readings: &HeatmapCellReadings, key: String, t: f64) -> HeatmapCellReadings {
    let mut out = readings.clone();
    match out.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = t,
        None => out.push((key, t)),
    }
    out
}

/// `array[index]` for a JavaScript number index.
fn at_index(v: &[f64], index: f64) -> Option<f64> {
    if index >= 0.0 && index.fract() == 0.0 && index < v.len() as f64 {
        Some(v[index as usize])
    } else {
        None
    }
}

/// Carry a person's readings onto a grid that has been renumbered (an inserted, removed or re-detected boundary).
/// A reading belongs to a REGION of the figure, not an index: where the boundaries either side of its cell survive
/// (to within 1e-9 of the axis span), it travels to wherever that patch now sits; where the patch itself is gone (a
/// boundary dropped inside it), the reading is dropped and counted.
pub fn reindex_cell_readings(readings: &HeatmapCellReadings, before: &HeatmapState, after: &HeatmapState) -> (HeatmapCellReadings, usize) {
    if readings.is_empty() {
        return (readings.clone(), 0);
    }
    let index_of_edge = |dividers: &[f64], value: f64| -> i64 {
        let span = (dividers.last().copied().unwrap_or(0.0) - dividers.first().copied().unwrap_or(0.0)).abs();
        let tol = if span == 0.0 { 1e-9 } else { span * 1e-9 };
        let (mut best, mut best_gap) = (-1i64, f64::INFINITY);
        for (i, d) in dividers.iter().enumerate() {
            let gap = (d - value).abs();
            if gap <= tol && gap < best_gap {
                best = i as i64;
                best_gap = gap;
            }
        }
        best
    };
    let mut out: HeatmapCellReadings = Vec::new();
    let mut dropped = 0;
    for (key, value) in readings {
        let mut parts = key.split(',');
        let col = parts.next().map_or(f64::NAN, js::string_to_number);
        let row = parts.next().map_or(f64::NAN, js::string_to_number);
        let edges = (
            at_index(&before.x_dividers, col),
            at_index(&before.x_dividers, col + 1.0),
            at_index(&before.y_dividers, row),
            at_index(&before.y_dividers, row + 1.0),
        );
        let (Some(x_lo), Some(x_hi), Some(y_lo), Some(y_hi)) = edges else {
            dropped += 1;
            continue;
        };
        let new_col = index_of_edge(&after.x_dividers, x_lo);
        let new_row = index_of_edge(&after.y_dividers, y_lo);
        let col_end = index_of_edge(&after.x_dividers, x_hi);
        let row_end = index_of_edge(&after.y_dividers, y_hi);
        if new_col < 0 || new_row < 0 || col_end != new_col + 1 || row_end != new_row + 1 {
            dropped += 1;
            continue;
        }
        out = with_reading(&out, cell_key(new_col as usize, new_row as usize), *value);
    }
    (out, dropped)
}

/// Record what the user read in one cell, from what they typed. The refusal is the model's, at the gesture: the key's
/// inverse answers None for a value it cannot represent (a log key has no zero and no negative side).
pub fn set_cell_reading(readings: &HeatmapCellReadings, scale: &ColorScale, col: usize, row: usize, text: &str) -> Result<HeatmapCellReadings, String> {
    let parsed = js::string_to_number(text);
    if js::trim(text).is_empty() || !parsed.is_finite() {
        return Err("A cell’s value has to be a number.".into());
    }
    if let Some(edges) = &scale.edges {
        let (a, b) = (edges[0].value, edges[edges.len() - 1].value);
        let ends = (js::number_to_string(a.min(b)), js::number_to_string(a.max(b)));
        return match band_holding(edges, parsed) {
            Some(t) => Ok(with_reading(readings, cell_key(col, row), t)),
            None => Err(format!("The color key has no band that holds that value - its bands run from {} to {}.", ends.0, ends.1)),
        };
    }
    match position_at_value(scale, parsed) {
        Some(t) if !(0.0..=1.0).contains(&t) => Err(
            "The color key does not reach that value - it runs between the two corners you marked, and there is no ink beyond them to read a color from.".into(),
        ),
        None => Err(if scale.log {
            "A log color key has no zero and no negative side - enter a positive number."
        } else {
            "The color key cannot place that value."
        }
        .into()),
        Some(t) => Ok(with_reading(readings, cell_key(col, row), t)),
    }
}

/// Record what the user read in one cell, from a POSITION on the key (dragging the key's marker): the primitive of
/// the pair. A position past the labelled ticks is accepted (the labels are rarely at the ramp's ends); one past
/// the key's own ends is not.
pub fn set_cell_reading_at(readings: &HeatmapCellReadings, col: usize, row: usize, t: f64) -> Result<HeatmapCellReadings, String> {
    if !t.is_finite() {
        return Err("That is not a position on the color key.".into());
    }
    if !is_position_on_key(t) {
        return Err(
            "That is past the end of the color key - the key runs between the two corners you marked, and there is no ink beyond them to read a color from.".into(),
        );
    }
    Ok(with_reading(readings, cell_key(col, row), t))
}

/// Hand the cell back to the color key.
pub fn clear_cell_reading(readings: &HeatmapCellReadings, col: usize, row: usize) -> HeatmapCellReadings {
    let key = cell_key(col, row);
    readings.iter().filter(|(k, _)| *k != key).cloned().collect()
}

/// Does cell-index order run OPPOSITE to the way the figure is read? Measured from the axes, never assumed: project
/// the grid's extremes and look where they land (screen y grows downward).
pub fn label_order_reversed(grid: &HeatmapState, axes: &dyn PixelProjector) -> (bool, bool) {
    let (Ok(xs), Ok(ys)) = (check_dividers(&grid.x_dividers), check_dividers(&grid.y_dividers)) else { return (false, false) };
    let (x_lo, x_hi, y_lo, y_hi) = (xs[0], xs[xs.len() - 1], ys[0], ys[ys.len() - 1]);
    let left = axes.data_to_pixel(x_lo, y_lo);
    let right = axes.data_to_pixel(x_hi, y_lo);
    let bottom = axes.data_to_pixel(x_lo, y_lo);
    let top = axes.data_to_pixel(x_lo, y_hi);
    (
        if left.x.is_finite() && right.x.is_finite() { left.x > right.x } else { false },
        if top.y.is_finite() && bottom.y.is_finite() { bottom.y > top.y } else { false },
    )
}

/// The line under the grid summary: what is MISSING from it, never what is already on screen. When the grid and the
/// declaration disagree it states the declaration; a count nobody has declared yet (NaN) is no disagreement.
pub fn heatmap_grid_line(grid: Option<(usize, usize)>, declared: (f64, f64)) -> Option<String> {
    let Some((columns, rows)) = grid else {
        return Some("Detect the grid, or overlay an even one, to have cells to read.".into());
    };
    let known = declared.0.is_finite() && declared.1.is_finite();
    let agrees = !known || (columns as f64 == declared.0 && rows as f64 == declared.1);
    if agrees {
        None
    } else {
        Some(format!("Calibration declares {} columns × {} rows", v8::num_to_string(declared.0), v8::num_to_string(declared.1)))
    }
}

/// What a count or convention change would cost, said only when there is a grid to lose.
pub fn heatmap_regenerate_warning(grid: Option<&HeatmapState>) -> Option<&'static str> {
    grid.map(|_| "Changing the number of columns or rows, or the tick convention, rebuilds this grid and discards the boundaries it has.")
}

/// What kind of claim the line under the grid makes: detection reports an EVENT (it retires when the cells are
/// read); the even-grid overlay states a standing fact about the grid's provenance (it does not).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridNoteKind {
    Detection,
    Provenance,
}

pub fn note_retires_on_read(kind: GridNoteKind) -> bool {
    kind == GridNoteKind::Detection
}

pub fn heatmap_grid_summary(grid: Option<&HeatmapState>) -> String {
    match grid {
        None => "No grid yet".into(),
        Some(g) => format!("{} × {} cells", g.x_dividers.len().saturating_sub(1), g.y_dividers.len().saturating_sub(1)),
    }
}

/// The typed lists lined up with the cells they name (padded, then flipped where the figure reads the other way):
/// one place, so every direction applies the same rule. None for a grid whose dividers are unusable (the TypeScript
/// throws there).
pub fn labels_for_cells(labels: &HeatmapLabels, grid: &HeatmapState, axes: &dyn PixelProjector) -> Option<HeatmapLabels> {
    let reversed = label_order_reversed(grid, axes);
    let columns = check_dividers(&grid.x_dividers).ok()?.len().saturating_sub(1);
    let rows = check_dividers(&grid.y_dividers).ok()?.len().saturating_sub(1);
    Some(HeatmapLabels { x: reindex_labels(&labels.x, columns as f64, reversed.0), y: reindex_labels(&labels.y, rows as f64, reversed.1) })
}

/// One axis of the grid as the category axis overlay draws it: its edges, a tick per divider, and the handle id
/// prefix (`hmx`, `hmy`); edges None and no ticks when nothing can be drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapAxisOverlay {
    pub edges: Option<[CategoryAxisPoint; 2]>,
    pub tick_points: Vec<CategoryAxisPoint>,
    pub prefix: Option<&'static str>,
}

impl HeatmapAxisOverlay {
    /// The handle id of tick `i`, as the overlay names it.
    pub fn tick_id(&self, i: usize) -> String {
        format!("{}:{i}", self.prefix.unwrap_or(""))
    }

    /// Hands this to `category_tick_overlay` (its glyphs and markers) as its input.
    pub fn with_input<T>(&self, f: impl FnOnce(&CategoryOverlayInput) -> T) -> T {
        let id = |i: usize| self.tick_id(i);
        let input = CategoryOverlayInput {
            edges: self.edges,
            tick_points: &self.tick_points,
            tick_id: if self.prefix.is_some() { Some(&id) } else { None },
            color: None,
            offered_names: None,
        };
        f(&input)
    }
}

/// Each axis of the grid as the SAME overlay a bar chart's category axis draws, so a boundary looks and behaves like
/// the tick it is. Every divider is a tick (the outer ones drag like the rest). Which way is OUT is computed: the
/// edges are ordered against a point known to be inside the figure, so a flipped or rotated figure keeps its marks
/// outside the plot.
pub fn heatmap_axis_overlays(grid: &HeatmapState, axes: &dyn PixelProjector) -> (HeatmapAxisOverlay, HeatmapAxisOverlay) {
    let empty = || HeatmapAxisOverlay { edges: None, tick_points: Vec::new(), prefix: None };
    let (Ok(xs), Ok(ys)) = (check_dividers(&grid.x_dividers), check_dividers(&grid.y_dividers)) else { return (empty(), empty()) };
    let (x_lo, y_lo, x_hi, y_hi) = (xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]);
    let finite = |p: &Point2D| p.x.is_finite() && p.y.is_finite();
    let orient = |a: Point2D, b: Point2D, inside: Point2D| -> [Point2D; 2] {
        let normal = pt(-(b.y - a.y), b.x - a.x);
        let towards_inside = normal.x * (inside.x - a.x) + normal.y * (inside.y - a.y);
        if towards_inside > 0.0 {
            [b, a]
        } else {
            [a, b]
        }
    };
    let inside_of_x = axes.data_to_pixel(x_lo, y_hi);
    let inside_of_y = axes.data_to_pixel(x_hi, y_lo);
    let x_edges = orient(axes.data_to_pixel(x_lo, y_lo), axes.data_to_pixel(x_hi, y_lo), inside_of_x);
    let y_edges = orient(axes.data_to_pixel(x_lo, y_lo), axes.data_to_pixel(x_lo, y_hi), inside_of_y);
    let cp = |p: &Point2D| CategoryAxisPoint { x: p.x, y: p.y };
    let build = |edges: [Point2D; 2], points: Vec<Point2D>, prefix: &'static str| {
        if edges.iter().all(finite) && points.iter().all(finite) {
            HeatmapAxisOverlay { edges: Some([cp(&edges[0]), cp(&edges[1])]), tick_points: points.iter().map(cp).collect(), prefix: Some(prefix) }
        } else {
            empty()
        }
    };
    (
        build(x_edges, xs.iter().map(|&x| axes.data_to_pixel(x, y_lo)).collect(), "hmx"),
        build(y_edges, ys.iter().map(|&y| axes.data_to_pixel(x_lo, y)).collect(), "hmy"),
    )
}

/// `hm<x|y>:<digits>` as (is x, index as JavaScript's `Number` reads the digits).
fn parse_handle(id: &str) -> Option<(bool, f64)> {
    let rest = id.strip_prefix("hm")?;
    let mut chars = rest.chars();
    let axis = chars.next()?;
    if axis != 'x' && axis != 'y' {
        return None;
    }
    let digits = chars.as_str().strip_prefix(':')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((axis == 'x', js::string_to_number(digits)))
}

/// Is this a grid handle, as opposed to a data point or a calibration reticle?
pub fn is_divider_handle(id: &str) -> bool {
    parse_handle(id).is_some()
}

/// Move the divider a handle belongs to, to where it was dropped: only the coordinate of its own axis is read, so
/// the gesture is constrained without a special drag mode. None when the move is refused (a divider never crosses
/// its neighbor: re-sorting would file correct values under the wrong column).
pub fn drag_divider(grid: &HeatmapState, handle_id: &str, data: (f64, f64)) -> Option<HeatmapState> {
    let (x_axis, index) = parse_handle(handle_id)?;
    if x_axis {
        let next = move_divider(&grid.x_dividers, index, data.0)?;
        Some(HeatmapState { x_dividers: next, y_dividers: grid.y_dividers.clone() })
    } else {
        let next = move_divider(&grid.y_dividers, index, data.1)?;
        Some(HeatmapState { x_dividers: grid.x_dividers.clone(), y_dividers: next })
    }
}

/// Which divider a handle refers to and what it sits at, so the card can name it in the figure's own units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DividerInfo {
    pub x_axis: bool,
    pub index: usize,
    pub value: f64,
}

pub fn describe_divider(grid: &HeatmapState, handle_id: &str) -> Option<DividerInfo> {
    let (x_axis, index) = parse_handle(handle_id)?;
    let dividers = if x_axis { &grid.x_dividers } else { &grid.y_dividers };
    let value = at_index(dividers, index)?;
    Some(DividerInfo { x_axis, index: index as usize, value })
}

/// Add a boundary on one axis, in the middle of the widest cell (where a missing boundary almost always belongs: the
/// cell detection failed to split is twice its neighbors' width), and say which handle it became so the caller can
/// select it. A starting position, never a claim.
pub fn add_divider(grid: &HeatmapState, x_axis: bool) -> Option<(HeatmapState, String)> {
    let dividers = check_dividers(if x_axis { &grid.x_dividers } else { &grid.y_dividers }).ok()?;
    let mut widest = 0;
    for i in 1..dividers.len().saturating_sub(1) {
        if dividers[i + 1] - dividers[i] > dividers[widest + 1] - dividers[widest] {
            widest = i;
        }
    }
    let at = (dividers[widest] + dividers[widest + 1]) / 2.0;
    let next = insert_divider(&dividers, at)?;
    let index = next.iter().position(|&d| d == at)?;
    let handle = format!("hm{}:{index}", if x_axis { 'x' } else { 'y' });
    let grid = if x_axis {
        HeatmapState { x_dividers: next, y_dividers: grid.y_dividers.clone() }
    } else {
        HeatmapState { x_dividers: grid.x_dividers.clone(), y_dividers: next }
    };
    Some((grid, handle))
}

/// Remove the boundary a handle belongs to, merging the two cells; the model refuses to go below one cell.
pub fn remove_divider_handle(grid: &HeatmapState, handle_id: &str) -> Option<HeatmapState> {
    let found = describe_divider(grid, handle_id)?;
    let dividers = if found.x_axis { &grid.x_dividers } else { &grid.y_dividers };
    let next = remove_divider(dividers, found.index as f64)?;
    Some(if found.x_axis {
        HeatmapState { x_dividers: next, y_dividers: grid.y_dividers.clone() }
    } else {
        HeatmapState { x_dividers: grid.x_dividers.clone(), y_dividers: next }
    })
}

/// How many columns and rows the figure has, if the user has said: a CHECK on the answer, never a target.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DetectGridOptions {
    pub columns: Option<f64>,
    pub rows: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DetectGridResult {
    pub grid: Option<HeatmapState>,
    /// Agreement, a miss, or why nothing could be read.
    pub message: String,
    /// A declared count was given and the detector agreed with it.
    pub agrees: bool,
}

/// PROPOSE a grid from the figure's own ink, between the grid's current outer dividers; the user adjusts, and nothing
/// is recorded until the cells are read. A detected fraction of the plot box becomes data through the axes' position
/// map where they have one, else by interpolating in data.
pub fn detect_grid(image: &SourceImage, axes: &dyn PixelProjector, current: &HeatmapState, options: &DetectGridOptions) -> DetectGridResult {
    let (Ok(xs), Ok(ys)) = (check_dividers(&current.x_dividers), check_dividers(&current.y_dividers)) else {
        return DetectGridResult { grid: None, message: "The grid needs an outer boundary on each axis before it can be filled in.".into(), agrees: false };
    };
    let (x_min, x_max, y_min, y_max) = (xs[0], xs[xs.len() - 1], ys[0], ys[ys.len() - 1]);
    let plot_box: PlotBox = [axes.data_to_pixel(x_min, y_min), axes.data_to_pixel(x_max, y_min), axes.data_to_pixel(x_min, y_max), axes.data_to_pixel(x_max, y_max)];
    let opts = DetectDividersOptions::default();
    let found_x = detect_dividers(image.data, image.width, image.height, &plot_box, ScanAxis::X, &opts).candidates;
    let found_y = detect_dividers(image.data, image.width, image.height, &plot_box, ScanAxis::Y, &opts).candidates;
    let adapter = FromPixelProjector(axes);
    let to_data = |fractions: Vec<f64>, lo: f64, hi: f64, x_axis: bool| -> Vec<f64> {
        let map = axis_position_map(Some(&adapter), x_axis, lo, hi, if x_axis { y_min } else { x_min });
        fractions
            .iter()
            .map(|&f| match map.as_ref().map(|m| m.to_value(f)) {
                Some(v) if v.is_finite() => v,
                _ => lo + f * (hi - lo),
            })
            .collect()
    };
    let mut notes: Vec<String> = Vec::new();
    let mut axis_grid = |x_axis: bool, lo: f64, hi: f64, count: Option<f64>| -> Vec<f64> {
        let candidates = if x_axis { &found_x } else { &found_y };
        let label = if x_axis { "columns" } else { "rows" };
        let Some(count) = count else {
            notes.push(format!("{} {} boundaries found.", candidates.len(), if x_axis { "column" } else { "row" }));
            return to_data(propose_all_dividers(candidates), lo, hi, x_axis);
        };
        let report = reconcile_with_count(candidates, count);
        let c = v8::num_to_string(count);
        match propose_dividers(candidates, count) {
            None => {
                notes.push(format!(
                    "Found {} of the {} boundaries for {c} {label}; add the missing {} by hand.",
                    report.found, report.expected, report.missing
                ));
                to_data(propose_all_dividers(candidates), lo, hi, x_axis)
            }
            Some(proposed) => {
                notes.push(if report.agrees {
                    format!("{c} {label}, matching the {} boundaries found.", report.found)
                } else {
                    format!("{c} {label} taken from the {} boundaries found - check the extra ones.", report.found)
                });
                to_data(proposed, lo, hi, x_axis)
            }
        }
    };
    let x_grid = axis_grid(true, x_min, x_max, options.columns);
    let y_grid = axis_grid(false, y_min, y_max, options.rows);
    let agrees = options.columns.is_none_or(|c| reconcile_with_count(&found_x, c).agrees) && options.rows.is_none_or(|r| reconcile_with_count(&found_y, r).agrees);
    DetectGridResult { grid: Some(HeatmapState { x_dividers: x_grid, y_dividers: y_grid }), message: notes.join(" "), agrees }
}

/// Which instrument read a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellSource {
    Colour,
    User,
    Ocr,
}

impl CellSource {
    pub fn as_str(self) -> &'static str {
        match self {
            CellSource::Colour => "colour",
            CellSource::User => "user",
            CellSource::Ocr => "ocr",
        }
    }
}

/// One row of the heatmap table.
#[derive(Debug, Clone, PartialEq)]
pub struct HeatmapRow {
    pub col: usize,
    pub row: usize,
    pub x_min: f64,
    pub x_max: f64,
    pub y_min: f64,
    pub y_max: f64,
    pub x_centre: f64,
    pub y_centre: f64,
    /// None when the cell could not be read at all: shown as a dash, never a 0.
    pub value: Option<f64>,
    /// The two values its color lies between, on a key drawn in bands; `value` is None then.
    pub range: Option<(f64, f64)>,
    /// The ink actually MEASURED (evidence), for a cell the color read; None for a cell a person read.
    pub rgb: Option<Rgb>,
    /// The ink the key gives this value (representation, the only color that may be drawn); None exactly when
    /// `key_position` is.
    pub key_rgb: Option<Rgb>,
    pub source: CellSource,
    /// The cell's position on the color key, its third coordinate; None when there is no reading to place.
    pub key_position: Option<f64>,
    /// What fraction of the sampled pixels were the color read: a statement about OUR sample.
    pub uniformity: f64,
    /// The one-line verdict the table shows; empty for a cell with nothing to report.
    pub warning: String,
    pub x_label: String,
    pub y_label: String,
    pub x_is_category: bool,
    pub y_is_category: bool,
}

/// Below this, something other than the cell's color is in it (a printed number, an asterisk, JPEG noise).
const UNIFORMITY_WORTH_REPORTING: f64 = 0.999;

/// What is worth saying about a cell. The off-the-ramp doubt belongs to INVERTING A COLOR and goes once a person has
/// read the cell (`mine`); uniformity belongs to the cell's ink and stays.
fn warning_for(cell: &HeatmapCellReading, mine: bool) -> String {
    if cell.samples == 0 {
        return "Not on the image".into();
    }
    let mut parts: Vec<String> = Vec::new();
    if !mine && cell.value.is_none() {
        parts.push("No value - this color is not on the calibrated range".into());
    }
    if cell.uniformity < UNIFORMITY_WORTH_REPORTING {
        parts.push(format!("{}% of the cell", v8::num_to_string(v8::round(cell.uniformity * 100.0))));
    }
    parts.join("; ")
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadHeatmapCellsResult {
    pub rows: Vec<HeatmapRow>,
    /// How many cells, and how many need a look.
    pub summary: String,
    pub error: Option<String>,
}

/// Read every cell, and say plainly how many of them can vouch for themselves (in a heatmap the color IS the value,
/// so a wrong cell has no other symptom). The user's readings are applied through the same inverse ours came out of.
/// The axis kinds are required: a default is how "a heatmap always has a numeric scale" would come back.
pub fn read_heatmap_cells(
    image: &SourceImage,
    axes: &dyn PixelProjector,
    grid: &HeatmapState,
    scale: &ColorScale,
    labels: &HeatmapLabels,
    kinds: HeatmapAxisKinds,
    readings: &HeatmapCellReadings,
) -> ReadHeatmapCellsResult {
    let Some(cells) = read_heatmap(image.data, image.width, image.height, axes, &grid.x_dividers, &grid.y_dividers, scale, &ReadHeatmapOptions::default()) else {
        return ReadHeatmapCellsResult { rows: Vec::new(), summary: String::new(), error: Some("The grid needs at least one boundary on each axis.".into()) };
    };
    let rows: Vec<HeatmapRow> = cells
        .iter()
        .map(|cell| {
            let key = cell_key(cell.col, cell.row);
            // on a key drawn in bands a color is a band's or none's, wherever on it the band is
            let own = scale.edges.as_ref().filter(|_| cell.samples > 0).map(|e| band_of_color(e, cell.rgb).map(|i| middle_of(e, i)));
            let in_band = own.map(|t| HeatmapCellReading { value: t.and_then(|t| value_at_position(scale, t)), ..cell.clone() });
            let cell = in_band.as_ref().unwrap_or(cell);
            let t = readings.iter().find(|(k, _)| *k == key).map(|(_, t)| *t);
            let mine_value = t.and_then(|t| value_at_position(scale, t));
            let mine = mine_value.is_some();
            let key_position = if mine { t } else { own.unwrap_or_else(|| cell.value.and_then(|v| position_at_value(scale, v))) };
            // on a key drawn in bands a place on it is its band
            let band = scale.edges.as_ref().zip(key_position).and_then(|(e, t)| band_at(e, t).map(|(i, range)| (middle_of(e, i), range)));
            let key_position = band.map_or(key_position, |b| Some(b.0));
            let key_rgb = key_position.and_then(|p| color_at_position(&scale.strip.samples, p));
            HeatmapRow {
                col: cell.col,
                row: cell.row,
                x_min: cell.x_min,
                x_max: cell.x_max,
                y_min: cell.y_min,
                y_max: cell.y_max,
                x_centre: cell.x_centre,
                y_centre: cell.y_centre,
                value: if band.is_some() { None } else if mine { mine_value } else { cell.value },
                range: band.map(|b| b.1),
                rgb: if mine { None } else { Some(cell.rgb) },
                key_rgb,
                source: if mine { CellSource::User } else { CellSource::Colour },
                key_position,
                uniformity: cell.uniformity,
                warning: warning_for(cell, mine),
                x_label: label_at(&labels.x, cell.col as f64),
                y_label: label_at(&labels.y, cell.row as f64),
                x_is_category: kinds.x == AxisKind::Category,
                y_is_category: kinds.y == AxisKind::Category,
            }
        })
        .collect();
    let flagged = rows.iter().filter(|r| !r.warning.is_empty()).count();
    let summary = if flagged == 0 {
        format!("{} cells read, all clean.", rows.len())
    } else {
        format!("{} cells read; {flagged} need a look.", rows.len())
    };
    ReadHeatmapCellsResult { rows, summary, error: None }
}
