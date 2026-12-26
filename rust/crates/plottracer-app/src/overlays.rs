//! What is drawn over the figure and who takes a gesture on it: how the rest of the app hooks into the canvas.
//! Everything is worked out from the `Workspace` each time it is needed. Nothing is registered, armed or put down, so
//! nothing can be left behind when a mode ends: keep your state in your own struct and answer from it.
//!
//! **To draw something**, write `fn(&Workspace, &mut Overlay)` in your file and add it to [`OVER`] (or [`UNDER`], for
//! what lies beneath every mark, such as a color mask). It runs every frame: push few marks, and keep anything that
//! costs time to work out (compare `w.session.revision()`). Places are image pixels, sizes are screen points.
//!
//! ```ignore
//! pub fn crop_layer(w: &Workspace, o: &mut Overlay) {
//!     if let Some(r) = w.image_editing.crop_rect { o.push(Mark::Line(LineMark::rect(r).dashed().color(theme::PRIMARY))); }
//! }
//! ```
//!
//! **To let it be dragged or clicked**, push a [`Grip`]: a `CanvasMarker` (its `kind` is its look, `drag_line` binds the
//! drag to a line on screen and in what it reports) with what a click, a move and a drop do. While it is dragged,
//! `w.canvas.drag` holds its id and place; [`Mark::Aid`] and [`Mark::Whisker`] follow their grip by themselves.
//!
//! **To take a gesture on the bare figure**, write `fn(&Workspace) -> Option<Gesture>` and add it to [`GESTURES`]: a box,
//! a drag from a datum, a color pick or a click. The first one that answers wins. The rubber band, the loupe and the
//! crosshair are drawn for you; a `hint` puts the teal banner with its Cancel at the bottom of the figure.
//! A gesture outranks the tool in hand; a grip under the press outranks a box, a loop or a click, unless the gesture
//! is `over_grips()` (a color pick always is). Panning (middle button, Ctrl or Space with the left button) outranks gestures.
//!
//! Also in `w.canvas`: `hover` (the image pixel under the pointer), `offered_names` (names to offer under the category
//! ticks), `menu` (a menu at the pointer: `Menu::new(at, items)`), and `Workspace::center_on` to bring a place into view.

use crate::canvas_ui::MenuItem;
use crate::theme;
use crate::workspace::Workspace;
use egui::{pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, TextureId, Vec2};
use plottracer_engine::calibration_session::WhiskerGlyph;
use plottracer_engine::canvas_overlays::{CanvasMarker, MarkerKind};
use plottracer_engine::canvas_view::{image_to_screen, screen_to_image, ViewState};
use plottracer_engine::category_tick_overlay::AidGlyph;
use plottracer_engine::data_area::DataArea;
use plottracer_engine::error_bar_glyph::compute_whisker_glyph;
use plottracer_engine::histogram_glyph::{GlyphSegment, Point2D};
use std::sync::Arc;

pub type Layer = fn(&Workspace, &mut Overlay);

/// Drawn beneath every mark, in this order.
pub const UNDER: &[Layer] = &[crate::extraction_card::preview_layer, crate::graphs::waiting_layer];
/// Drawn over the calibration, the points and their glyphs, in this order.
pub const OVER: &[Layer] = &[
    crate::calibration_marks::heatmap_layer,
    crate::shapes::shape_layer,
    crate::bubbles::bubble_layer,
    crate::analysis::fit_layer,
    crate::analysis::geometry_layer,
    crate::challenge::reveal_layer,
    crate::measure_card::measure_layer,
    crate::image_edit_card::crop_layer,
    crate::extraction_card::held_back_layer,
];
/// Asked in this order; the tool in hand answers after all of them.
pub const GESTURES: &[fn(&Workspace) -> Option<Gesture>] = &[
    crate::calibration_marks::label_box_gesture,
    crate::calibration_marks::data_area_gesture,
    crate::calibration_marks::key_corners_gesture,
    crate::calibration_marks::cells_gesture,
    crate::extraction_card::pick_gesture,
    crate::legend_card::legend_gesture,
    crate::error_bars_card::link_gesture,
    crate::grid_removal::pick_gesture, crate::image_edit_card::crop_gesture];

/// An image pixel.
pub type Px = (f64, f64);

#[derive(Clone, Copy)]
pub enum GestureKind {
    /// Drag a rectangle. `solid` is a box that records at once (violet); otherwise it is dashed teal, a question.
    Box { solid: bool, done: fn(&mut Workspace, BoxDrag) },
    /// Drag a line from what `snap` answers for the press. No answer leaves the press to the marks and the tool.
    Link { snap: fn(&Workspace, f64, f64) -> Option<Px>, done: fn(&mut Workspace, Px, Px) },
    /// One click that samples the picture. It takes the click even on a mark.
    Pick { done: fn(&mut Workspace, f64, f64) },
    /// Draw a freehand loop; an empty one for a mere click.
    Lasso { done: fn(&mut Workspace, Vec<Px>) },
    /// Clicks on the bare figure. A mark under the pointer keeps its own click.
    Click { done: fn(&mut Workspace, f64, f64) },
}

pub struct Gesture {
    pub kind: GestureKind,
    /// The banner on the figure, and what its Cancel does.
    pub hint: Option<(String, fn(&mut Workspace))>,
    /// It takes the press even on a grip, and the data area's grips are put away while it is armed.
    pub over_grips: bool,
}

impl Gesture {
    pub fn new(kind: GestureKind) -> Self {
        Gesture { kind, hint: None, over_grips: matches!(kind, GestureKind::Pick { .. }) }
    }

    pub fn over_grips(mut self) -> Self {
        self.over_grips = true;
        self
    }

    pub fn hint(mut self, text: impl Into<String>, cancel: fn(&mut Workspace)) -> Self {
        self.hint = Some((text.into(), cancel));
        self
    }
}

/// A finished box, in image pixels, as it was dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxDrag {
    pub from: Px,
    pub to: Px,
    /// The pointer hardly moved: a click, not a box.
    pub click: bool,
}

impl BoxDrag {
    /// The rectangle, or None for a click.
    pub fn rect(&self) -> Option<DataArea> {
        (!self.click).then(|| DataArea {
            x: self.from.0.min(self.to.0),
            y: self.from.1.min(self.to.1),
            width: (self.to.0 - self.from.0).abs(),
            height: (self.to.1 - self.from.1).abs(),
        })
    }
}

/// The grip under a drag, and where it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveDrag {
    pub id: String,
    pub at: Px,
}

#[derive(Clone)]
pub struct LineMark {
    pub points: Vec<Px>,
    pub color: Color32,
    pub width: f32,
    pub dash: Option<(f32, f32)>,
    pub closed: bool,
    pub fill: Option<Color32>,
    /// Clicking within 6 points of the line does this. For a line that must not take clicks from the points under it,
    /// answer only in the modes where they take none.
    pub clicked: Option<fn(&mut Workspace)>,
}

impl LineMark {
    pub fn new(points: Vec<Px>) -> Self {
        LineMark { points, color: theme::OVERLAY_STROKE, width: 1.5, dash: None, closed: false, fill: None, clicked: None }
    }

    pub fn rect(r: DataArea) -> Self {
        let (x, y, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
        LineMark::new(vec![(x, y), (x1, y), (x1, y1), (x, y1)]).closed()
    }

    pub fn color(mut self, c: Color32) -> Self {
        self.color = c;
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }

    pub fn dashed(self) -> Self {
        self.dash(6.0, 4.0)
    }

    pub fn dash(mut self, on: f32, off: f32) -> Self {
        self.dash = Some((on, off));
        self
    }

    pub fn closed(mut self) -> Self {
        self.closed = true;
        self
    }

    /// A filled shape must be convex.
    pub fn fill(mut self, c: Color32) -> Self {
        self.fill = Some(c);
        self
    }
}

#[derive(Clone)]
pub struct TextMark {
    pub at: Px,
    /// From the place to the text's anchor, in screen points.
    pub offset: Vec2,
    pub align: Align2,
    pub text: String,
    pub color: Color32,
    pub bold: bool,
}

/// Radius of a circle, in the unit it belongs to.
#[derive(Clone, Copy)]
pub enum Radius {
    Screen(f32),
    Image(f64),
}

#[derive(Clone)]
pub enum Mark {
    Line(LineMark),
    Circle { at: Px, radius: Radius, stroke: Stroke, dashed: bool, fill: Option<Color32> },
    Text(TextMark),
    /// A picture laid over a part of the figure, `[x, y, width, height]`.
    Image { texture: TextureId, area: [f64; 4] },
    /// A tick or divider with its square grip, as the category ticks are drawn.
    Aid(AidGlyph),
    Whisker { glyph: WhiskerGlyph, selected: bool },
    Grip(Grip),
    /// Anything else: shapes at screen places. The loupe shows them too.
    Draw(Arc<dyn Fn(&Place) -> Vec<Shape>>),
}

/// A mark that takes the pointer.
#[derive(Clone)]
pub struct Grip {
    /// Drawn by its `kind`; `draggable` says whether it can be dragged.
    pub marker: CanvasMarker,
    /// It takes a click though it cannot be dragged.
    pub clickable: bool,
    /// How far along `drag_line`'s direction it may go, in image pixels from the line's origin.
    pub limits: Option<(f64, f64)>,
    /// How near the pointer must be; None is the size its kind has.
    pub reach: Option<f32>,
    pub on: GripActions,
}

#[derive(Clone, Copy)]
pub struct GripActions {
    /// The id, and whether Shift was held.
    pub clicked: fn(&mut Workspace, &str, bool),
    /// While it moves, for a preview. The record changes only when it is dropped.
    pub moved: Option<fn(&mut Workspace, &str, f64, f64)>,
    pub dropped: fn(&mut Workspace, &str, f64, f64),
    /// Right click: the menu for this id; empty is no menu.
    pub menu: Option<fn(&Workspace, &str) -> Vec<MenuItem>>,
}

impl Grip {
    pub fn new(marker: CanvasMarker, dropped: fn(&mut Workspace, &str, f64, f64)) -> Self {
        Grip { marker, clickable: false, limits: None, reach: None, on: GripActions { clicked: |_, _, _| {}, moved: None, dropped, menu: None } }
    }

    pub fn clicked(mut self, f: fn(&mut Workspace, &str, bool)) -> Self {
        self.on.clicked = f;
        self.clickable = true;
        self
    }

    pub fn takes_pointer(&self) -> bool {
        self.clickable || self.marker.draggable == Some(true)
    }

    fn reach(&self) -> f32 {
        self.reach.unwrap_or(match self.marker.kind {
            Some(MarkerKind::Calibration) => 12.0,
            Some(MarkerKind::Aid | MarkerKind::Cap) => 11.0,
            // a data dot is taken by its own disc: a click beside it places another
            _ => self.marker.radius.unwrap_or(5.0) as f32 + 0.5,
        })
    }

    pub fn hit(&self, place: &Place, s: Pos2) -> bool {
        self.takes_pointer() && place.at((self.marker.x, self.marker.y)).distance(s) <= self.reach()
    }

    /// Where a drag to `to` lands: on its line, inside its limits.
    pub fn bound(&self, to: Px) -> Px {
        let Some(l) = self.marker.drag_line else { return to };
        let mut along = (to.0 - l.origin.x) * l.direction.x + (to.1 - l.origin.y) * l.direction.y;
        if let Some((a, b)) = self.limits {
            along = along.max(a).min(b);
        }
        (l.origin.x + l.direction.x * along, l.origin.y + l.direction.y * along)
    }
}

#[derive(Default)]
pub struct Overlay {
    pub marks: Vec<Mark>,
}

impl Overlay {
    pub fn push(&mut self, m: Mark) {
        self.marks.push(m);
    }

    pub fn segments(&mut self, segments: &[GlyphSegment], color: Color32, width: f32) {
        for s in segments {
            self.push(Mark::Line(LineMark::new(vec![px(s.from), px(s.to)]).color(color).width(width)));
        }
    }
}

pub fn px(p: Point2D) -> Px {
    (p.x, p.y)
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8)
}

/// Where the figure is on screen now.
pub struct Place<'a> {
    pub view: ViewState,
    pub canvas: Rect,
    /// The figure is shown turned by this many degrees about the canvas's center while it is being straightened.
    pub turned: f64,
    pub painter: &'a Painter,
    pub drag: Option<&'a LiveDrag>,
}

impl Place<'_> {
    pub fn at(&self, p: Px) -> Pos2 {
        let (x, y) = image_to_screen(self.view, p.0, p.1);
        let at = self.canvas.min + vec2(x as f32, y as f32);
        if self.turned == 0.0 {
            return at;
        }
        let c = self.canvas.center();
        c + egui::emath::Rot2::from_angle(self.turned.to_radians() as f32) * (at - c)
    }

    pub fn image_at(&self, s: Pos2) -> Px {
        screen_to_image(self.view, (s.x - self.canvas.min.x) as f64, (s.y - self.canvas.min.y) as f64)
    }

    /// Where the grip of this id is, if it is the one being dragged.
    pub fn live(&self, id: &str) -> Option<Px> {
        self.drag.filter(|d| d.id == id).map(|d| d.at)
    }

    /// Image pixels as screen points.
    pub fn length(&self, image: f64) -> f32 {
        (image * self.view.scale) as f32
    }

    fn sees(&self, p: Pos2, margin: f32) -> bool {
        self.canvas.expand(margin).contains(p)
    }

    pub fn text(&self, out: &mut Vec<Shape>, at: Pos2, align: Align2, text: &str, bold: bool, color: Color32) {
        if text.is_empty() || !self.sees(at, 300.0) {
            return;
        }
        let font = if bold { theme::bold(12.0) } else { theme::font(12.0) };
        let g = self.painter.layout_no_wrap(text.to_string(), font, color);
        out.push(Shape::galley(align.anchor_size(at, g.size()).min, g, color));
    }
}

fn line(out: &mut Vec<Shape>, place: &Place, l: &LineMark) {
    let mut pts: Vec<Pos2> = l.points.iter().map(|&p| place.at(p)).collect();
    if pts.len() < 2 {
        return;
    }
    if let (Some(f), true) = (l.fill, l.closed) {
        out.push(Shape::convex_polygon(pts.clone(), f, Stroke::NONE));
    }
    let stroke = Stroke::new(l.width, l.color);
    match l.dash {
        Some((on, off)) => {
            if l.closed {
                pts.push(pts[0]);
            }
            // zoomed far in, a line can be millions of dashes long: only what is on screen is dashed
            for w in pts.windows(2) {
                if let Some([a, b]) = clip_segment(w[0], w[1], place.canvas.expand(20.0)) {
                    Shape::dashed_line_many(&[a, b], stroke, on, off, out);
                }
            }
        }
        None if l.closed => out.push(Shape::closed_line(pts, stroke)),
        None if pts.len() == 2 => out.push(Shape::line_segment([pts[0], pts[1]], stroke)),
        None => out.push(Shape::line(pts, stroke)),
    }
}

/// The part of a segment inside a rectangle.
fn clip_segment(a: Pos2, b: Pos2, r: Rect) -> Option<[Pos2; 2]> {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-d.x, a.x - r.left()), (d.x, r.right() - a.x), (-d.y, a.y - r.top()), (d.y, r.bottom() - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else if p < 0.0 {
            t0 = t0.max(q / p);
        } else {
            t1 = t1.min(q / p);
        }
    }
    (t0 <= t1).then(|| [a + d * t0, a + d * t1])
}

/// A circle whose line runs along its radius, as the web's canvas draws one: egui puts the line outside of it.
pub fn circle_line(at: Pos2, r: f32, stroke: Stroke) -> Shape {
    Shape::circle_stroke(at, r - stroke.width / 2.0, stroke)
}

fn dashed_circle(out: &mut Vec<Shape>, place: &Place, c: Pos2, r: f32, stroke: Stroke) {
    let n = ((r * 0.6) as usize).clamp(24, 720);
    let at = |i: usize| c + Vec2::angled(i as f32 / n as f32 * std::f32::consts::TAU) * r;
    let mut run = 0.0;
    for i in 0..n {
        let (a, b) = (at(i), at(i + 1));
        let len = a.distance(b);
        if place.sees(a, 20.0) || place.sees(b, 20.0) {
            Shape::dashed_line_many_with_offset(&[a, b], stroke, &[6.0], &[4.0], run % 10.0, out);
        }
        run += len;
    }
}

fn square(c: Pos2, half: f32) -> Rect {
    Rect::from_center_size(c, Vec2::splat(half * 2.0))
}

fn aid(out: &mut Vec<Shape>, place: &Place, g: &AidGlyph) {
    let color = theme::hex(&g.color);
    let grip = g.grip.map(|p| place.at(px(p)));
    let live = g.marker_id.as_deref().and_then(|id| place.live(id));
    let shift = match (live, grip) {
        (Some(at), Some(grip)) => place.at(at) - grip,
        _ => Vec2::ZERO,
    };
    for s in &g.segments {
        out.push(Shape::line_segment([place.at(px(s.from)) + shift, place.at(px(s.to)) + shift], Stroke::new(2.0, color)));
    }
    if let Some(c) = grip {
        let r = g.grip_radius.unwrap_or(4.0) as f32;
        if g.selected == Some(true) {
            out.push(Shape::rect_stroke(square(c + shift, r + 3.0), 0.0, Stroke::new(2.5, theme::PRIMARY), egui::StrokeKind::Middle));
        }
        out.push(Shape::rect_filled(square(c + shift, r), 0.0, color));
        out.push(Shape::rect_stroke(square(c + shift, r), 0.0, Stroke::new(1.0, theme::OVERLAY_STROKE), egui::StrokeKind::Middle));
    }
}

/// A thick stroke with round ends.
fn round_line(out: &mut Vec<Shape>, a: Pos2, b: Pos2, width: f32, color: Color32) {
    out.push(Shape::line_segment([a, b], Stroke::new(width, color)));
    out.push(Shape::circle_filled(a, width / 2.0, color));
    out.push(Shape::circle_filled(b, width / 2.0, color));
}

fn whisker(out: &mut Vec<Shape>, place: &Place, w: &WhiskerGlyph, selected: bool) {
    let live = w.cap_marker_id.as_deref().and_then(|id| place.live(id));
    let shape = live.map(|(x, y)| compute_whisker_glyph(w.shape.bar.from, Point2D { x, y }));
    let s = shape.as_ref().unwrap_or(&w.shape);
    let at = |p: Point2D| place.at(px(p));
    out.push(Shape::line_segment([at(s.bar.from), at(s.bar.to)], Stroke::new(2.0, theme::rgb(w.color))));
    let (a, b) = (at(s.cap.from), at(s.cap.to));
    if selected {
        round_line(out, a, b, 8.0, theme::PRIMARY);
    }
    round_line(out, a, b, 3.0, theme::CAP_STROKE);
}

/// Where a marker's label goes: up and right of it, below it, or outward from a radial chart's center.
fn label_place(at: Pos2, gap: f32, away: Option<Pos2>, below: bool) -> (Pos2, Align2) {
    if below {
        return (at + vec2(gap, 8.0), Align2::LEFT_TOP);
    }
    let plain = (at + vec2(gap, -20.0), Align2::LEFT_TOP);
    let Some(away) = away else { return plain };
    let d = at - away;
    if d.length() < 1e-6 {
        return plain;
    }
    let u = d.normalized();
    (at + u * (gap + 6.0) - vec2(0.0, 7.0), if u.x < 0.0 { Align2::RIGHT_TOP } else { Align2::LEFT_TOP })
}

/// An offered name: in its mark's color, leaning, haloed in white so it reads over the figure's own ink.
fn offered(out: &mut Vec<Shape>, place: &Place, m: &CanvasMarker, at: Pos2) {
    let muted = m.label_muted == Some(true);
    let color = m.label_color.as_deref().map_or(if muted { theme::TEXT_LEGEND } else { theme::OVERLAY_STROKE }, theme::hex);
    let lay = |c: Color32| {
        let format = egui::TextFormat { font_id: theme::font(12.0), color: c, italics: muted, ..Default::default() };
        place.painter.layout_job(egui::text::LayoutJob::single_section(m.label.clone(), format))
    };
    let (halo, ink) = (lay(Color32::WHITE), lay(color));
    let min = at + vec2(-ink.size().x / 2.0, 9.0);
    for i in 0..8 {
        out.push(Shape::galley(min + Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * 1.5, halo.clone(), Color32::WHITE));
    }
    out.push(Shape::galley(min, ink, color));
}

fn grip(out: &mut Vec<Shape>, place: &Place, g: &Grip) {
    let m = &g.marker;
    let at = place.at(place.live(&m.id).unwrap_or((m.x, m.y)));
    if !place.sees(at, 60.0) {
        return;
    }
    let color = theme::hex(&m.color);
    let selected = m.selected == Some(true);
    let ring = Stroke::new(2.5, theme::PRIMARY);
    let gap = match m.kind {
        // drawn by the whisker it belongs to: here it is only a grip
        Some(MarkerKind::Cap) => return,
        // drawn by its `Mark::Aid`, with the name it offers here
        Some(MarkerKind::Aid) => {
            if !m.label.is_empty() {
                offered(out, place, m, at);
            }
            return;
        }
        Some(MarkerKind::Calibration) => {
            if selected {
                out.push(circle_line(at, 11.0, ring));
            }
            out.push(circle_line(at, 7.0, Stroke::new(2.0, color)));
            out.push(Shape::circle_filled(at, 1.6, color));
            for d in [vec2(1.0, 0.0), vec2(-1.0, 0.0), vec2(0.0, 1.0), vec2(0.0, -1.0)] {
                out.push(Shape::line_segment([at + d * 8.0, at + d * 12.0], Stroke::new(1.6, color)));
            }
            12.0
        }
        _ => {
            let r = m.radius.unwrap_or(5.0) as f32;
            if selected {
                out.push(circle_line(at, r + 4.0, ring));
            }
            let edge = if selected { Stroke::new(2.0, theme::PRIMARY) } else { Stroke::new(1.0, theme::OVERLAY_STROKE) };
            out.push(egui::epaint::CircleShape { center: at, radius: r - edge.width / 2.0, fill: color, stroke: edge }.into());
            8.0
        }
    };
    let away = m.label_away.map(|a| place.at(px(a)));
    let (q, align) = label_place(at, gap, away, m.label_below == Some(true));
    place.text(out, q, align, &m.label, false, theme::OVERLAY_STROKE);
}

/// The marks as shapes on screen, in the order given.
pub fn shapes<'m>(marks: impl Iterator<Item = &'m Mark>, place: &Place) -> Vec<Shape> {
    let mut out = Vec::new();
    for m in marks {
        match m {
            Mark::Line(l) => line(&mut out, place, l),
            Mark::Circle { at, radius, stroke, dashed, fill } => {
                let c = place.at(*at);
                let r = match *radius {
                    Radius::Screen(r) => r,
                    Radius::Image(r) => place.length(r),
                };
                if let Some(f) = fill {
                    out.push(Shape::circle_filled(c, r, *f));
                }
                if *dashed {
                    dashed_circle(&mut out, place, c, r, *stroke);
                } else {
                    out.push(circle_line(c, r, *stroke));
                }
            }
            Mark::Text(t) => place.text(&mut out, place.at(t.at) + t.offset, t.align, &t.text, t.bold, t.color),
            Mark::Image { texture, area: [x, y, w, h] } => {
                let r = Rect::from_min_max(place.at((*x, *y)), place.at((x + w, y + h)));
                out.push(Shape::image(*texture, r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE));
            }
            Mark::Aid(g) => aid(&mut out, place, g),
            Mark::Whisker { glyph, selected } => whisker(&mut out, place, glyph, *selected),
            Mark::Grip(g) => grip(&mut out, place, g),
            Mark::Draw(f) => out.extend(f(place)),
        }
    }
    out
}

/// How far a point is from a drawn line, in screen points.
pub fn distance_to_line(place: &Place, l: &LineMark, s: Pos2) -> f32 {
    let pts: Vec<Pos2> = l.points.iter().map(|&p| place.at(p)).collect();
    let ends = pts.windows(2).map(|w| (w[0], w[1])).chain((l.closed && pts.len() > 2).then(|| (pts[pts.len() - 1], pts[0])));
    ends.map(|(a, b)| {
        let d = b - a;
        let t = if d.length_sq() > 0.0 { ((s - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
        (a + d * t).distance(s)
    })
    .fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use plottracer_engine::canvas_overlays::DragLine;

    #[test]
    fn a_label_leans_away_from_the_center_it_flees() {
        let (q, a) = label_place(pos2(10.0, 50.0), 8.0, Some(pos2(50.0, 50.0)), false);
        assert!(q.x < 10.0 && a == Align2::RIGHT_TOP);
        let (q, a) = label_place(pos2(90.0, 50.0), 8.0, Some(pos2(50.0, 50.0)), false);
        assert!(q.x > 90.0 && a == Align2::LEFT_TOP);
    }

    #[test]
    fn a_bound_grip_stays_on_its_line_and_inside_its_limits() {
        let mut m = CanvasMarker::new("k".into(), 10.0, 5.0, String::new(), String::new());
        m.drag_line = Some(DragLine { origin: Point2D { x: 0.0, y: 5.0 }, direction: Point2D { x: 1.0, y: 0.0 } });
        let mut g = Grip::new(m, |_, _, _, _| {});
        assert_eq!(g.bound((30.0, 99.0)), (30.0, 5.0));
        g.limits = Some((0.0, 20.0));
        assert_eq!(g.bound((30.0, 99.0)), (20.0, 5.0));
        assert_eq!(g.bound((-3.0, 0.0)), (0.0, 5.0));
    }

    #[test]
    fn a_line_far_longer_than_the_window_is_cut_to_it() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0));
        assert_eq!(clip_segment(pos2(-1e6, 50.0), pos2(1e6, 50.0), r).map(|s| (s[0].x.round(), s[1].x.round())), Some((0.0, 100.0)));
        assert!(clip_segment(pos2(-10.0, -10.0), pos2(-10.0, 200.0), r).is_none());
    }

    #[test]
    fn a_box_reads_the_same_from_any_corner() {
        let b = BoxDrag { from: (9.0, 2.0), to: (4.0, 8.0), click: false };
        assert_eq!(b.rect(), Some(DataArea { x: 4.0, y: 2.0, width: 5.0, height: 6.0 }));
        assert_eq!(BoxDrag { click: true, ..b }.rect(), None);
    }
}
