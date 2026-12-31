//! Rust port of `engine/calibrationPreview.ts`: the geometry a calibration IMPLIES, drawn while it is placed.
//!
//! A mis-clicked handle otherwise produces a wrong-but-plausible chart silently; a calibration is a claim about
//! the figure's geometry, and showing the claim is what lets a person refute it. Each pair draws as soon as its
//! own two points exist (progressive, not all-or-nothing), in its own step's color. Image-pixel space.

use plottracer_core::model::math_functions::{fit_circle, fit_ellipse, circle_through, Vec2};

use crate::axes_type_configs::AxesKind;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewPoint {
    pub x: f64,
    pub y: f64,
}

/// A line the calibration implies: an axis, a scale bar, a triangle edge.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewSegment {
    pub from: PreviewPoint,
    pub to: PreviewPoint,
    pub color: String,
    /// THE line being worked on (a spider's live spoke), so a user cannot drift out of step with the capture
    /// cursor. Absent otherwise.
    pub emphasis: Option<bool>,
}

/// A circle the calibration implies: a chart recorder's pen arc or chart circle, a pie's rim.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewCircle {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub color: String,
    /// A fixed-screen-size center MARKER rather than a measured circle.
    pub marker: Option<bool>,
    /// Of a tilted pie its outline is an ellipse: the two half axes, from the center.
    pub half_axes: Option<[(f64, f64); 2]>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CalibrationPreview {
    pub segments: Vec<PreviewSegment>,
    pub circles: Vec<PreviewCircle>,
}

/// The color of the live step, so the derived thing being placed reads as the thing being placed.
pub const LIVE_STEP_COLOR: &str = "#ff00c8";

/// Which steps a type joins with a line.
fn pairs(kind: AxesKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        AxesKind::Xy => &[("x1", "x2"), ("y1", "y2")],
        AxesKind::Bar => &[("p1", "p2")],
        AxesKind::Polar => &[("origin", "p1"), ("origin", "p2")],
        AxesKind::Ternary => &[("a", "b"), ("b", "c"), ("c", "a")],
        AxesKind::Map => &[("p1", "p2")],
        AxesKind::Pie | AxesKind::Ccr | AxesKind::Spider => &[],
    }
}

/// The chart recorder's two circles: the pen arc and the chart circle, each through three clicks.
fn circle_triples(kind: AxesKind) -> &'static [[&'static str; 3]] {
    match kind {
        AxesKind::Ccr => &[["t0r0", "t0r1", "t0r2"], ["t0r2", "t1r2", "t2r2"]],
        _ => &[],
    }
}

/// The preview for a type's steps (`(key, color)` in order) and the pixels placed so far. A spider joins its
/// center to every spoke; a pie fits a circle through its outline points once there are three.
pub fn calibration_preview(
    axes_kind: AxesKind,
    steps: &[(String, String)],
    placed: &dyn Fn(&str) -> Option<(f64, f64)>,
    emphasis_key: Option<&str>,
) -> CalibrationPreview {
    let at = |key: &str| placed(key).map(|(x, y)| PreviewPoint { x, y });
    let color_of = |key: &str| steps.iter().find(|(k, _)| k == key).map_or("#888888".to_string(), |(_, c)| c.clone());

    let pair_list: Vec<(String, String)> = if axes_kind == AxesKind::Spider {
        steps.iter().filter(|(k, _)| k != "origin").map(|(k, _)| ("origin".to_string(), k.clone())).collect()
    } else {
        pairs(axes_kind).iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    };
    let mut segments = Vec::new();
    for (a, b) in &pair_list {
        if let (Some(from), Some(to)) = (at(a), at(b)) {
            let emphasis = Some(b.as_str()) == emphasis_key;
            segments.push(PreviewSegment {
                from,
                to,
                color: if emphasis { LIVE_STEP_COLOR.to_string() } else { color_of(a) },
                emphasis: if emphasis { Some(true) } else { None },
            });
        }
    }

    let mut circles = Vec::new();
    if axes_kind == AxesKind::Pie {
        let pts: Vec<Vec2> = steps.iter().filter_map(|(k, _)| at(k)).map(|p| [p.x, p.y]).collect();
        let fitted = if pts.len() >= 3 { fit_circle(&pts) } else { None };
        if let Some(c) = fitted {
            if c.radius.is_finite() && c.radius > 0.0 && c.radius < 1e6 {
                circles.push(PreviewCircle { cx: c.x0, cy: c.y0, r: c.radius, color: LIVE_STEP_COLOR.to_string(), marker: None, half_axes: None });
                circles.push(PreviewCircle { cx: c.x0, cy: c.y0, r: 9.0, color: LIVE_STEP_COLOR.to_string(), marker: Some(true), half_axes: None });
            }
        }
    }
    for [a, b, c] in circle_triples(axes_kind) {
        let (Some(p1), Some(p2), Some(p3)) = (at(a), at(b), at(c)) else { continue };
        let circle = circle_through([[p1.x, p1.y], [p2.x, p2.y], [p3.x, p3.y]]);
        if !circle.x0.is_finite() || !circle.y0.is_finite() || !circle.radius.is_finite() {
            continue;
        }
        if circle.radius <= 0.0 || circle.radius > 1e6 {
            continue;
        }
        circles.push(PreviewCircle { cx: circle.x0, cy: circle.y0, r: circle.radius, color: color_of(c), marker: None, half_axes: None });
    }
    CalibrationPreview { segments, circles }
}

/// The outline of a tilted pie and the place its slices meet, `meets` right and down of its middle as shares of its half
/// width and half height. None below five points, which fix no ellipse.
pub fn tilted_outline(points: &[Vec2], (right, down): (f64, f64)) -> Vec<PreviewCircle> {
    let Some(e) = fit_ellipse(points) else { return Vec::new() };
    let circle = |cx: f64, cy: f64, r: f64, marker: Option<bool>, half_axes: Option<[(f64, f64); 2]>| PreviewCircle { cx, cy, r, color: LIVE_STEP_COLOR.to_string(), marker, half_axes };
    let (wide, high) = (e.ax.hypot(e.bx), e.ay.hypot(e.by));
    vec![
        circle(e.x0, e.y0, e.ax.hypot(e.ay), None, Some([(e.ax, e.ay), (e.bx, e.by)])),
        circle(e.x0 + right * wide, e.y0 + down * high, 9.0, Some(true), None),
    ]
}
