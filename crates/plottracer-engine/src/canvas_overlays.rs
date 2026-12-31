//! Rust port of `engine/canvasOverlays.ts`: WHAT the canvas draws (markers, handles, series lines), decided as
//! data; HOW it is drawn stays in the UI.
//!
//! These are the app's hit-testing rules: which markers may be dragged, which must leave the hit graph so a press
//! reaches the stage beneath. Every past defect here was a boolean on a marker (an error cap taken out of the hit
//! graph, a datum dragged by the press that recorded its cap, the pie ring's closing click swallowed by a
//! draggable marker), so they are pure functions over plain records.
//!
//! Seam: the session types this reads (`PlacedCalibPoint`, `PointRole`, `CapHandle`) are defined here as plain
//! data; the calibration session (ported separately) produces them.

use plottracer_core::algorithms::error_bar::ErrorRole;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_axes::AnyAxes;
use std::collections::HashMap;

use crate::axes_type_configs::{CalibStepInfo, ValueSlot};
use crate::histogram_glyph::Point2D;
use crate::series_line::{polyline_runs, run_coverage};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerKind {
    /// A calibration handle: a crosshair reticle, so an axis reference reads as precise, not as a data dot.
    Calibration,
    Data,
    /// Something dragged onto the figure by eye (a category tick, a grid divider), drawn apart from the
    /// calibration reticles whose authority it does not have.
    Aid,
    /// An error cap: draws nothing, its whole job is to be grabbable.
    Cap,
}

impl MarkerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MarkerKind::Calibration => "calibration",
            MarkerKind::Data => "data",
            MarkerKind::Aid => "aid",
            MarkerKind::Cap => "cap",
        }
    }
}

/// The line a drag is confined to, in image space, so the gesture is bound to its constraint on screen as well
/// as in the record.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragLine {
    pub origin: Point2D,
    pub direction: Point2D,
}

/// One marker on the canvas. Optional fields are absent unless set, as in the TypeScript.
#[derive(Debug, Clone, PartialEq)]
pub struct CanvasMarker {
    /// Stable identity passed back on drag end.
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub label: String,
    pub color: String,
    pub draggable: Option<bool>,
    /// The selected or active point, drawn with a highlight ring.
    pub selected: Option<bool>,
    pub kind: Option<MarkerKind>,
    pub click_through: Option<bool>,
    /// A point the label is aimed away from (a radial chart's center), so labels fan outward.
    pub label_away: Option<Point2D>,
    /// Hang the label below the reticle (presentational: moves text, never the marker).
    pub label_below: Option<bool>,
    /// Draw the label as something OFFERED, not recorded.
    pub label_muted: Option<bool>,
    pub label_color: Option<String>,
    /// Data-dot radius override (anchors big, interpolated samples small); defaults to 5.
    pub radius: Option<f64>,
    pub drag_line: Option<DragLine>,
}

impl CanvasMarker {
    pub fn new(id: String, x: f64, y: f64, label: String, color: String) -> Self {
        CanvasMarker {
            id,
            x,
            y,
            label,
            color,
            draggable: None,
            selected: None,
            kind: None,
            click_through: None,
            label_away: None,
            label_below: None,
            label_muted: None,
            label_color: None,
            radius: None,
            drag_line: None,
        }
    }
}

/// A series drawn as connected polylines under its markers, so a dense trace reads as a line, broken where
/// consecutive points are far apart. Image pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesLine {
    pub color: String,
    pub runs: Vec<Vec<Point2D>>,
}

/// What the overlay needs from a series: identity, color and PIXELS. Deliberately not the values: nothing drawn
/// depends on what a point means.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySeries {
    pub index: usize,
    pub color: [u8; 3],
    pub active: bool,
    pub points: Vec<(f64, f64)>,
    /// Each point's interpolation role, positionally.
    pub roles: Option<Vec<Option<String>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySeriesInfo {
    pub active: bool,
    pub color: [u8; 3],
}

/// A placed calibration handle: its pixel and the values typed for it, in field order.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedCalibPoint {
    pub px: f64,
    pub py: f64,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointRole {
    Anchor,
    Interpolated,
    Bridged,
    Shared,
}

impl PointRole {
    pub fn as_str(self) -> &'static str {
        match self {
            PointRole::Anchor => "anchor",
            PointRole::Interpolated => "interpolated",
            PointRole::Bridged => "bridged",
            PointRole::Shared => "shared",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "anchor" => Some(PointRole::Anchor),
            "interpolated" => Some(PointRole::Interpolated),
            "bridged" => Some(PointRole::Bridged),
            "shared" => Some(PointRole::Shared),
            _ => None,
        }
    }
}

/// An error cap pixel: which side of its datum it measures, and the line its drag is bound to (None where the
/// axes cannot say which way the value runs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CapHandle {
    pub role: ErrorRole,
    pub line: Option<DragLine>,
}

/// The radius a plain dense series' one visible (selected) dot is drawn at.
pub const SELECTED_DOT_RADIUS: f64 = 3.5;

/// Each pixel's READING number (1-based), or None where the pixel is an error cap. One datum, one number wherever
/// it is printed: a reading's number is its position minus the caps before it, so a pixel nobody described is a
/// reading (the safe direction).
pub fn reading_ordinals(cap_roles: Option<&[Option<CapHandle>]>) -> impl Fn(usize) -> Option<usize> + '_ {
    let caps = cap_roles.unwrap_or(&[]);
    let mut before = Vec::with_capacity(caps.len());
    let mut seen = 0usize;
    for c in caps {
        before.push(seen);
        if c.is_some() {
            seen += 1;
        }
    }
    move |index: usize| {
        if caps.get(index).is_some_and(Option::is_some) {
            return None;
        }
        Some(index + 1 - before.get(index).copied().unwrap_or(seen))
    }
}

/// A data dot's radius by its role: anchors big, interpolated samples small, a plain dense series' visible dot
/// small. None keeps the renderer's default.
pub fn dot_radius(role: Option<&str>, plain_dense: bool) -> Option<f64> {
    match role {
        Some("anchor") => Some(6.5),
        Some("interpolated") => Some(2.5),
        _ if plain_dense => Some(SELECTED_DOT_RADIUS),
        _ => None,
    }
}

/// A series' pixels as connecting-line runs (none for a scatter).
pub fn runs_for_points(pts: &[(f64, f64)]) -> Vec<Vec<Point2D>> {
    polyline_runs(pts).into_iter().map(|run| run.into_iter().map(|(x, y)| Point2D { x, y }).collect()).collect()
}

pub fn data_point_marker_id(pixel_index: usize) -> String {
    format!("point-{pixel_index}")
}

/// A handle's label: its step name and the coordinates typed for it. A COUNT or a NAME (slot three) is not a
/// coordinate. A spider spoke is labelled by its value alone.
fn marker_label(step: &CalibStepInfo, values: &[String], axes_kind: &str) -> String {
    if axes_kind == "spider" && !values.is_empty() {
        return values[0].clone();
    }
    let coordinates: Vec<&str> = values
        .iter()
        .enumerate()
        .filter(|(i, _)| step.value_fields.get(*i).map(|f| f.field) != Some(ValueSlot::Dz))
        .map(|(_, v)| v.as_str())
        .collect();
    if coordinates.is_empty() {
        step.label.clone()
    } else {
        format!("{}={}", step.label, coordinates.join(", "))
    }
}

fn rgb(c: [u8; 3]) -> String {
    format!("rgb({}, {}, {})", c[0], c[1], c[2])
}

/// The point labels fan away from on a radial chart: a pie's center, a spider's origin.
pub fn radial_label_centre(axes_kind: &str, axes: Option<&AnyAxes>) -> Option<Point2D> {
    let axes = axes?;
    let (x, y) = match (axes_kind, axes) {
        ("pie", AnyAxes::Pie(p)) => p.get_meeting(),
        ("spider", AnyAxes::Spider(s)) => s.get_origin(),
        _ => return None,
    };
    Some(Point2D { x, y })
}

/// Everything [`build_canvas_markers`] reads, as plain state.
pub struct CanvasMarkerInput<'a> {
    /// The active series' errors are the edges of a band.
    pub on_band: bool,
    pub steps: &'a [CalibStepInfo],
    pub placed_points: &'a HashMap<String, PlacedCalibPoint>,
    pub pending_pixel: Option<(f64, f64)>,
    pub pending_pixel_color: &'a str,
    pub data_points: &'a [(f64, f64)],
    pub data_point_roles: &'a [Option<PointRole>],
    pub cap_roles: Option<&'a [Option<CapHandle>]>,
    pub all_datasets_data: &'a [OverlaySeries],
    pub dataset_infos: &'a [OverlaySeriesInfo],
    pub fallback_color: &'a str,
    pub axes_kind: &'a str,
    pub is_calibrated: bool,
    pub calibration_card_open: bool,
    pub label_away: Option<Point2D>,
    pub ring_closing_index: Option<usize>,
    pub mode: &'a str,
    pub active_handle_key: Option<&'a str>,
    pub active_point_index: Option<usize>,
    pub selected_point_indices: &'a [usize],
    pub active_dataset_index: i64,
    pub error_target_index: i64,
}

/// The key the TypeScript builds with `${px},${py}`.
fn pixel_key(px: f64, py: f64) -> String {
    format!("{},{}", js::number_to_string(px), js::number_to_string(py))
}

/// The markers, in draw order: calibration handles, the pending pixel, other series' dots, the active series'
/// dots.
///
/// A committed calibration does not label its anchors (they would print across the data); handles sharing a
/// pixel share ONE label, joined, on the first of them. Calibration handles drag only while the card is open in
/// calibrate mode. A dense series draws as a line, so only its strays and its selected dot are markers. The ring's
/// closing dot is not draggable, so the closing click reaches the figure; nor is any data dot in pan or measure
/// mode, an interpolated sample, or a datum while error caps are being linked to its series.
pub fn build_canvas_markers(input: &CanvasMarkerInput) -> Vec<CanvasMarker> {
    let mut result = Vec::new();
    let labels_calibration = !input.is_calibrated || input.mode == "calibrate";

    let mut labels_at_pixel: HashMap<String, Vec<String>> = HashMap::new();
    if labels_calibration {
        for st in input.steps {
            let Some(point) = input.placed_points.get(&st.key) else { continue };
            let text = marker_label(st, &point.values, input.axes_kind);
            if text.is_empty() {
                continue;
            }
            labels_at_pixel.entry(pixel_key(point.px, point.py)).or_default().push(text);
        }
    }
    let mut take_label = |px: f64, py: f64| -> String { labels_at_pixel.remove(&pixel_key(px, py)).map_or(String::new(), |t| t.join(" \u{b7} ")) };

    for st in input.steps {
        if let Some(point) = input.placed_points.get(&st.key) {
            result.push(CanvasMarker {
                kind: Some(MarkerKind::Calibration),
                label_away: input.label_away,
                label_below: if st.label_below { Some(true) } else { None },
                selected: Some(input.active_handle_key == Some(st.key.as_str())),
                draggable: Some(input.calibration_card_open && input.mode == "calibrate"),
                ..CanvasMarker::new(st.key.clone(), point.px, point.py, take_label(point.px, point.py), st.color.clone())
            });
        }
    }

    if let Some((px, py)) = input.pending_pixel {
        result.push(CanvasMarker::new("pending".into(), px, py, "?".into(), input.pending_pixel_color.to_string()));
    }

    for ds in input.all_datasets_data {
        if ds.active {
            continue;
        }
        let (dense, strays) = run_coverage(&ds.points);
        let color = rgb(ds.color);
        for (i, &(px, py)) in ds.points.iter().enumerate() {
            if dense && !strays.contains(&i) {
                continue;
            }
            let role = ds.roles.as_ref().and_then(|r| r.get(i)).and_then(|r| r.as_deref());
            result.push(CanvasMarker {
                draggable: Some(false),
                radius: dot_radius(role, false),
                ..CanvasMarker::new(format!("inactive-point-{}-{i}", ds.index), px, py, String::new(), color.clone())
            });
        }
    }

    let active_color = input.dataset_infos.iter().find(|d| d.active).map_or_else(|| input.fallback_color.to_string(), |d| rgb(d.color));
    // the edges of a band are not on the curve in its middle
    let is_cap = |i: usize| input.on_band && input.cap_roles.is_some_and(|c| c.get(i).is_some_and(Option::is_some));
    let own: Vec<usize> = (0..input.data_points.len()).filter(|&i| !is_cap(i)).collect();
    let (active_dense, strays) = run_coverage(&own.iter().map(|&i| input.data_points[i]).collect::<Vec<_>>());
    let active_strays: Vec<usize> = strays.into_iter().map(|k| own[k]).collect();
    let is_error_link_anchor_series = input.mode == "error-bars" && input.active_dataset_index == input.error_target_index;
    let ordinal_of = reading_ordinals(input.cap_roles);
    for (i, &(px, py)) in input.data_points.iter().enumerate() {
        let cap_role = input.cap_roles.and_then(|c| c.get(i)).copied().flatten();
        let ordinal = ordinal_of(i);
        let role = input.data_point_roles.get(i).copied().flatten();
        let is_interp = role == Some(PointRole::Interpolated);
        let is_anchor = role == Some(PointRole::Anchor);
        let selected = if input.mode == "select" || input.mode == "eraser" {
            input.selected_point_indices.contains(&i)
        } else {
            Some(i) == input.active_point_index
        };
        let plain_dense = active_dense && !is_interp && !is_anchor && !is_cap(i) && !active_strays.contains(&i);
        if plain_dense && !selected {
            continue;
        }
        let label = match ordinal {
            _ if is_interp || cap_role.is_some() => String::new(),
            None => String::new(),
            Some(n) if Some(i) == input.ring_closing_index => format!("{n} - click to close the ring"),
            Some(n) => n.to_string(),
        };
        result.push(CanvasMarker {
            label_away: input.label_away,
            kind: cap_role.map(|_| MarkerKind::Cap),
            drag_line: cap_role.and_then(|c| c.line),
            draggable: Some(
                Some(i) != input.ring_closing_index
                    && input.mode != "pan"
                    && input.mode != "measure"
                    && (!is_error_link_anchor_series || cap_role.is_some())
                    && !is_interp,
            ),
            selected: Some(selected),
            radius: dot_radius(role.map(PointRole::as_str), plain_dense),
            ..CanvasMarker::new(data_point_marker_id(i), px, py, label, active_color.clone())
        });
    }
    result
}

/// Everything [`build_series_lines`] reads.
pub struct SeriesLineInput<'a> {
    /// A tuple type (box plot, bars) draws no connecting line: its points are not a curve.
    pub has_slots: bool,
    pub all_datasets_data: &'a [OverlaySeries],
    pub data_points: &'a [(f64, f64)],
    pub dataset_infos: &'a [OverlaySeriesInfo],
    pub fallback_color: &'a str,
}

/// Connecting lines for every dense series: the inactive ones first, the active one last (on top).
pub fn build_series_lines(input: &SeriesLineInput) -> Vec<SeriesLine> {
    if input.has_slots {
        return Vec::new();
    }
    let mut lines = Vec::new();
    for ds in input.all_datasets_data {
        if ds.active {
            continue;
        }
        let runs = runs_for_points(&ds.points);
        if !runs.is_empty() {
            lines.push(SeriesLine { color: rgb(ds.color), runs });
        }
    }
    let active_runs = runs_for_points(input.data_points);
    if !active_runs.is_empty() {
        let color = input.dataset_infos.iter().find(|d| d.active).map_or_else(|| input.fallback_color.to_string(), |d| rgb(d.color));
        lines.push(SeriesLine { color, runs: active_runs });
    }
    lines
}
