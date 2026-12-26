//! Rust port of `engine/categoryTickOverlay.ts`: the geometry that DRAWS a marked category axis, and the lines the
//! categorical stage of the calibration card says.
//!
//! Ticks are an AID: nothing here decides a measured value (a bar reads its value from the calibrated value
//! axis). These functions decide what is drawn and what is said.
//!
//! A mark is ONE object: its segments and its grip are described together ([`AidGlyph`]), so the renderer moves
//! both with a live drag. It used to be two (a segment plus a separate square 14px away), and the two drifted
//! apart while the record stayed correct.

use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::model::banded_axis::{CategoryAxisPoint, TickConvention};
use plottracer_core::model::math_functions::js;

use crate::canvas_overlays::{CanvasMarker, DragLine, MarkerKind};
use crate::histogram_glyph::{GlyphSegment, Point2D};

/// How far a tick mark stands off the axis, in image pixels: long enough to read as a tick, short enough not to
/// bury the bar above it.
const TICK_LENGTH: f64 = 14.0;

/// The structure violet: every mark the user placed on the figure's frame (category ticks, heatmap dividers, the
/// bar drag-box, the picked highlight). Deliberately not the calibration amber: the first category edge sits on
/// P1's pixel. Import it rather than copying the literal.
pub const CATEGORY_TICK_COLOR: &str = "#7c3aed";

/// The unit vector perpendicular to the axis, pointing away from the plot (down for an upright chart, rotating
/// with the axis otherwise). None for a degenerate axis.
pub fn outward_normal(edges: &[CategoryAxisPoint; 2]) -> Option<Point2D> {
    let dx = edges[1].x - edges[0].x;
    let dy = edges[1].y - edges[0].y;
    let len = v8::hypot2(dx, dy);
    if !len.is_finite() || len == 0.0 {
        return None;
    }
    // (-dy, dx) sends a left-to-right axis to (0, +1): DOWN in image coordinates, where a chart prints its ticks.
    Some(Point2D { x: -dy / len, y: dx / len })
}

/// What the overlay draws from. The axis ends are calibration steps now (`Cat 1`, `Cat n`), so the walk draws
/// their handles and nothing here marks them.
pub struct CategoryOverlayInput<'a> {
    pub edges: Option<[CategoryAxisPoint; 2]>,
    pub tick_points: &'a [CategoryAxisPoint],
    /// Identity for tick `i`; defaults to `categoryTick<i>` (a heatmap brings `hmx:3`).
    pub tick_id: Option<&'a dyn Fn(usize) -> String>,
    /// Overrides the violet, for a caller whose marks mean something else.
    pub color: Option<&'a str>,
    /// Names offered for the categories, drawn under each tick until used or withdrawn; None for a category with
    /// no name read.
    pub offered_names: Option<&'a [Option<String>]>,
}

impl CategoryOverlayInput<'_> {
    fn id(&self, i: usize) -> String {
        match self.tick_id {
            Some(f) => f(i),
            None => format!("categoryTick{i}"),
        }
    }
    fn color(&self) -> String {
        self.color.unwrap_or(CATEGORY_TICK_COLOR).to_string()
    }
}

/// One drawn thing per mark, with the identity of the handle it IS, so the renderer can follow its drag live.
#[derive(Debug, Clone, PartialEq)]
pub struct AidGlyph {
    /// The marker this mark is; None for a mark nobody can drag (the axis line).
    pub marker_id: Option<String>,
    pub segments: Vec<GlyphSegment>,
    /// Where the square grip is drawn, or None for a mark that is not a handle.
    pub grip: Option<Point2D>,
    /// Half-width of the grip in screen pixels; the picked one is drawn bigger.
    pub grip_radius: Option<f64>,
    /// Draw the picked ring.
    pub selected: Option<bool>,
    pub color: String,
}

fn seg(fx: f64, fy: f64, tx: f64, ty: f64) -> GlyphSegment {
    GlyphSegment { from: Point2D { x: fx, y: fy }, to: Point2D { x: tx, y: ty } }
}

/// The axis line and one mark per tick, each mark with its grip at its outer end. Empty when no axis is marked:
/// an unmarked session draws nothing.
pub fn category_aid_glyphs(input: &CategoryOverlayInput) -> Vec<AidGlyph> {
    let Some(edges) = input.edges else { return Vec::new() };
    let Some(n) = outward_normal(&edges) else { return Vec::new() };
    let color = input.color();
    let mut out = vec![AidGlyph {
        marker_id: None,
        grip: None,
        color: color.clone(),
        segments: vec![seg(edges[0].x, edges[0].y, edges[1].x, edges[1].y)],
        grip_radius: None,
        selected: None,
    }];
    for (i, p) in input.tick_points.iter().enumerate() {
        let tip = Point2D { x: p.x + n.x * TICK_LENGTH, y: p.y + n.y * TICK_LENGTH };
        out.push(AidGlyph {
            marker_id: Some(input.id(i)),
            grip: Some(tip),
            color: color.clone(),
            segments: vec![seg(p.x, p.y, tip.x, tip.y)],
            grip_radius: None,
            selected: None,
        });
    }
    out
}

/// Drag handles for the ticks. The axis EDGES get none: every tick is a function of them, so dragging one would
/// rescale the lot and discard the ticks the user adjusted.
///
/// Each handle sits at the outer end of its tick, so it stays visibly bound to the axis, and an x and a y boundary
/// meeting at a heatmap's corner do not land on one pixel. The drag is bound to the axis on screen too
/// (`drag_line`), not only in the record. These are AIDS, not calibration reticles.
pub fn category_tick_markers(input: &CategoryOverlayInput) -> Vec<CanvasMarker> {
    let Some(edges) = input.edges else { return Vec::new() };
    let stand = outward_normal(&edges).unwrap_or(Point2D { x: 0.0, y: 0.0 });
    let axis_len = v8::hypot2(edges[1].x - edges[0].x, edges[1].y - edges[0].y);
    let along = if axis_len > 0.0 {
        Point2D { x: (edges[1].x - edges[0].x) / axis_len, y: (edges[1].y - edges[0].y) / axis_len }
    } else {
        Point2D { x: 1.0, y: 0.0 }
    };
    let color = input.color();
    input
        .tick_points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let at = Point2D { x: p.x + stand.x * TICK_LENGTH, y: p.y + stand.y * TICK_LENGTH };
            let offered = input.offered_names.and_then(|names| names.get(i)).and_then(|n| n.clone());
            // An offered name is drawn in the mark's own color: it belongs to the mark, and must read as ours.
            let has_name = offered.as_deref().is_some_and(|n| !n.is_empty());
            CanvasMarker {
                label_muted: if has_name { Some(true) } else { None },
                label_color: if has_name { Some(color.clone()) } else { None },
                draggable: Some(true),
                drag_line: Some(DragLine { origin: at, direction: along }),
                kind: Some(MarkerKind::Aid),
                radius: Some(4.0),
                ..CanvasMarker::new(input.id(i), at.x, at.y, offered.unwrap_or_default(), color.clone())
            }
        })
        .collect()
}

/// The tick index a marker id refers to, or None when the id is not `categoryTick<digits>`.
pub fn category_tick_index_from_id(id: &str) -> Option<f64> {
    let digits = id.strip_prefix("categoryTick")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(js::string_to_number(digits))
}

/// The stage's count for the calibration card's heading. It states what the calibration DECLARED; with nothing
/// declared it points at the walk rather than showing a count nobody typed.
pub fn category_stage_line(count: f64, declared: bool) -> String {
    if !declared {
        return "finish the calibration first".to_string();
    }
    if count == 1.0 {
        "1 category".to_string()
    } else {
        format!("{} categories", js::number_to_string(count))
    }
}

/// What re-generating would cost, or None when it would cost nothing. Not a standing warning: it travels with
/// the control that would actually rebuild.
pub fn category_regenerate_warning(has_adjustments: bool) -> Option<&'static str> {
    if has_adjustments {
        Some("Changing the tick convention rebuilds these ticks evenly and discards the ones you moved.")
    } else {
        None
    }
}

/// Shown once the ticks are up, because dragging them is otherwise invisible.
pub const CATEGORY_TICK_DRAG_HINT: &str =
    "Ticks not lining up? Drag any of them along the axis - the figure may not be evenly spaced.";

/// The words the user reads for a tick convention, in one place; the heatmap's choices are built from these.
pub struct ConventionLabels {
    pub centred: &'static str,
    pub edge: &'static str,
}

pub const CONVENTION_LABELS: ConventionLabels = ConventionLabels { centred: "Centers", edge: "Boundaries" };

impl ConventionLabels {
    pub fn of(&self, c: TickConvention) -> &'static str {
        match c {
            TickConvention::Centered => self.centred,
            TickConvention::Edge => self.edge,
        }
    }
}

/// What to say after looking for the marks a figure draws on its category axis: one function for every outcome,
/// so the count in the sentence and the count applied cannot disagree. A refusal carries its requirement.
pub fn category_tick_detection_message(found: f64, expected: f64, applied: bool) -> String {
    if found == 0.0 {
        return "No tick marks were found just outside the axis. If the figure draws none, drag the ticks onto the positions you want.".to_string();
    }
    let f = js::number_to_string(found);
    if applied {
        return if found == 1.0 {
            "Moved 1 tick onto the mark the figure draws.".to_string()
        } else {
            format!("Moved {f} ticks onto the marks the figure draws.")
        };
    }
    format!(
        "Found {f} {} just outside the axis, but this axis needs {}. Nothing was moved - check the number of categories in the calibration, and whether the figure prints its ticks at the category centers or at the boundaries between them.",
        if found == 1.0 { "mark" } else { "marks" },
        js::number_to_string(expected)
    )
}
