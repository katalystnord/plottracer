//! The canvas: the figure, the marks over it, and the pointer. What is drawn comes from the engine and from the
//! layers in `overlays.rs`, which is also where another area adds its own marks, grips and gestures: read that file
//! first. Here is only how, as `ImageCanvas.tsx` does it.

use crate::loupe::Scene;
use crate::overlays::*;
use crate::select_tool::tool_gesture;
use crate::theme;
use crate::workspace::Workspace;
use egui::{pos2, vec2, Align2, Color32, CursorIcon, Event, Mesh, Modifiers, PointerButton, Pos2, Rect, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui};
use plottracer_core::algorithms::find_lines::closure::ink_closes_loop;
use plottracer_core::algorithms::sample_pixel::{sample_ink_rgb, PixelSource};
use plottracer_engine::calibration_session::{DataPointClickResult, OverlayUi};
use plottracer_engine::canvas_click_route::index_of_placed_point;
use plottracer_engine::canvas_overlays::MarkerKind;
use plottracer_engine::canvas_view::{fit_to_container, is_click, pan_by, zoom_at, zoom_by_factor, ViewState, CLICK_DRAG_THRESHOLD_PX, DEFAULT_VIEW_LIMITS};
use plottracer_engine::category_tick_overlay::category_tick_index_from_id;
use plottracer_engine::data_area::{Corner, DataArea};
use plottracer_engine::region_handles::{data_area_corner_from_id, data_area_corner_markers, region_corner_from_id, region_corner_markers, RegionColors, RegionCorner};
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

const LEGEND_COLOR: &str = "#167782";
const MASK_COLOR: &str = "#6b6b6b";
const DATA_AREA_COLOR: &str = "#2e7d32";

/// What the left or middle button is doing since it was pressed.
enum Press {
    Pan { start: Pos2, last: Pos2 },
    Grip { grip: Box<Grip>, start: Pos2, moved: bool },
    Shape { kind: GestureKind, start: Pos2, from: Px, path: Vec<Px> },
    Click { start: Pos2, done: Option<fn(&mut Workspace, f64, f64)> },
}

/// Everything the engine's own marks are worked out from.
#[derive(PartialEq)]
struct Inputs {
    revision: u64,
    mode: ToolMode,
    captured: bool,
    card_open: bool,
    handle: Option<String>,
    point: Option<usize>,
    picked: Option<usize>,
    selected: Vec<usize>,
    lines: Vec<(i64, i64)>,
    names: Option<Vec<Option<String>>>,
    error_target: i64,
    boxing: bool,
    over_grips: bool,
}

#[derive(Default)]
pub struct Canvas {
    texture: Option<(u64, Vec<Tile>)>,
    built: Option<(Inputs, Vec<Mark>)>,
    press: Option<Press>,
    pressed_in: Option<ToolMode>,
    menu_press: Option<Pos2>,
    /// A list or menu was open when the last frame ended: a press only closes it.
    popup_was_open: bool,
    /// Space went down for the figure: with a button or a text field holding the keyboard it is theirs, even after a
    /// press on the figure has taken the keyboard from them.
    space: bool,
    candles_read: Option<(u64, u64)>,
    scene: Option<Scene>,
    /// The view as it is shown, on whole pixels, and as it would be without that.
    exact: Option<(ViewState, ViewState)>,
}

impl Canvas {
    /// What was drawn last, for the loupe; None when nothing is to be magnified.
    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_ref()
    }

    fn follow_space(&mut self, ui: &Ui) {
        let (went_down, down) = ui.input(|i| {
            let press = |e: &egui::Event| matches!(e, egui::Event::Key { key: egui::Key::Space, pressed: true, repeat: false, .. });
            (i.events.iter().any(press), i.key_down(egui::Key::Space))
        });
        if went_down {
            self.space = ui.memory(|m| m.focused().is_none());
        }
        self.space &= down;
    }

    /// Move the view the part of a screen pixel that puts the figure's corner on a whole one. Halfway between two, the
    /// card would pick a side anew along every edge. Before the pointer is read, so that a click takes the pixel it shows.
    fn on_whole_pixels(&mut self, w: &mut Workspace, origin: Pos2, per_point: f32) {
        if self.exact.is_some_and(|(shown, _)| shown == w.view) {
            return;
        }
        let n = f64::from(per_point);
        let snap = |offset: f64, from: f32| ((f64::from(from) + offset) * n).round() / n - f64::from(from);
        let exact = w.view;
        w.view = ViewState { offset_x: snap(exact.offset_x, origin.x), offset_y: snap(exact.offset_y, origin.y), ..exact };
        self.exact = Some((w.view, exact));
    }

    pub fn show(&mut self, ui: &mut Ui, w: &mut Workspace, sharp: Option<(egui::TextureId, Rect)>) -> Rect {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.follow_space(ui);
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, theme::BG_CANVAS);
        let size = (rect.width() as f64, rect.height() as f64);
        let resized = size != w.canvas_size;
        w.canvas_size = size;
        self.scene = None;
        let Some(img) = w.image.clone() else {
            self.press = None;
            w.canvas.hover = None;
            return rect;
        };
        if w.fit_pending || (resized && !w.canvas.adjusted) {
            w.fit();
            w.fit_pending = false;
        }
        self.on_whole_pixels(w, rect.min, ui.ctx().pixels_per_point());
        w.follow_mode();
        // a candle's direction is read off the figure whenever its body may have moved
        if self.candles_read != Some((w.session.revision(), w.image_revision)) {
            w.read_candles();
            self.candles_read = Some((w.session.revision(), w.image_revision));
        }
        self.pointer(ui, &resp, rect, w);
        if self.press.is_none() || !w.canvas.dragging_shape {
            // from the exact view: the parts of a pixel would add up, and the point under the pointer drift
            if let Some((_, exact)) = self.exact.filter(|(shown, _)| *shown == w.view) {
                w.view = exact;
            }
            wheel(ui, &resp, rect, w);
        }
        self.on_whole_pixels(w, rect.min, ui.ctx().pixels_per_point());

        if self.texture.as_ref().is_none_or(|(rev, _)| *rev != w.image_revision) {
            self.texture = Some((w.image_revision, tiles(ui.ctx(), &img)));
        }
        let live = w.canvas.drag.clone();
        let place = self.place(&p, rect, w, live.as_ref());
        let figure: Vec<Mesh> = self.texture.iter().flat_map(|(_, t)| t).map(|t| t.mesh(&place)).collect();
        p.extend(figure.iter().cloned().map(Shape::mesh));
        crate::page_drawing::paint_sharp(&p, sharp, |at| place.at(at));

        let mut drawn = Vec::new();
        if !w.marks_hidden {
            let gesture = armed(w);
            self.refresh(w, gesture.as_ref());
            let (under, over) = layers(w);
            let own = self.built.as_ref().map(|b| b.1.as_slice()).unwrap_or_default();
            drawn = shapes(under.iter().chain(own).chain(&over), &place);
            self.rubber(&place, w, &mut drawn);
            p.extend(drawn.iter().cloned());
        }
        // over everything, also where PlotTracer's own marks are hidden: the agent is pointing them out
        let pointed = shapes(w.canvas.agent_marks.iter(), &place);
        p.extend(pointed.iter().cloned());
        drawn.extend(pointed);
        let panning = matches!(self.press, Some(Press::Pan { .. }));
        if let (Some(hover), false) = (w.canvas.hover, panning) {
            self.scene = Some(Scene { figure, shapes: drawn, at: place.at(hover), hover, canvas: rect });
        }
        self.cursor(ui, &resp, w);
        self.popup_was_open = egui::Popup::is_any_open(ui.ctx());
        rect
    }

    /// Everything drawn over the figure now, for a picture of it.
    pub(crate) fn marks(&mut self, w: &Workspace) -> Vec<Mark> {
        let gesture = armed(w);
        self.refresh(w, gesture.as_ref());
        let (mut all, over) = layers(w);
        all.extend(self.built.iter().flat_map(|b| b.1.iter().cloned()));
        all.extend(over);
        all
    }

    fn place<'a>(&self, painter: &'a egui::Painter, canvas: Rect, w: &Workspace, drag: Option<&'a LiveDrag>) -> Place<'a> {
        let turned = if w.mode == ToolMode::ImageEdit { w.image_editing.angle } else { 0.0 };
        Place { view: w.view, canvas, turned, painter, drag }
    }

    /// Work the engine's marks out again, if anything they come from has changed.
    fn refresh(&mut self, w: &Workspace, gesture: Option<&Gesture>) {
        let inputs = Inputs {
            revision: w.session.revision(),
            mode: w.mode,
            captured: w.figure_captured,
            card_open: w.calib_expanded && w.reading_labels().is_none(),
            handle: w.active_handle.clone(),
            point: w.active_point,
            picked: w.canvas.picked,
            selected: w.selected.clone(),
            lines: w.canvas.lines.clone(),
            names: w.canvas.offered_names.clone(),
            error_target: w.error_target() as i64,
            boxing: gesture.is_some_and(|g| matches!(g.kind, GestureKind::Box { .. })),
            over_grips: gesture.is_some_and(|g| g.over_grips && matches!(g.kind, GestureKind::Box { .. })),
        };
        if self.built.as_ref().is_none_or(|(was, _)| *was != inputs) {
            let marks = engine_marks(w, &inputs);
            self.built = Some((inputs, marks));
        }
    }

    // ---------------------------------------------------------------- the pointer

    fn pointer(&mut self, ui: &Ui, resp: &egui::Response, rect: Rect, w: &mut Workspace) {
        let ctx = ui.ctx();
        if self.press.is_some() && self.pressed_in != Some(w.mode) {
            self.let_go(w);
        }
        let on_canvas = |p: Pos2| rect.contains(p) && ctx.layer_id_at(p).is_none_or(|l| l == ui.layer_id());
        let events: Vec<Event> = ui.input(|i| i.events.iter().filter(|e| matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. })).cloned().collect());
        for e in events {
            match e {
                Event::PointerMoved(at) => self.moved(ui, rect, w, at),
                Event::PointerButton { pos, button, pressed: true, modifiers } => {
                    let closes = self.popup_was_open || egui::Popup::is_any_open(ctx) || (on_canvas(pos) && w.canvas.menu.take().is_some());
                    if on_canvas(pos) && !closes && self.press.is_none() {
                        self.pressed(ui, rect, w, pos, button, modifiers);
                    }
                }
                Event::PointerButton { pos, button, pressed: false, modifiers } => {
                    if button == PointerButton::Secondary {
                        if self.menu_press.take().is_some() {
                            self.open_menu(ui, rect, w, pos);
                        }
                    } else {
                        self.moved(ui, rect, w, pos);
                        self.released(ui, rect, w, pos, modifiers);
                    }
                }
                _ => {}
            }
        }
        // the release happened where it could not be seen
        if self.press.is_some() && !ui.input(|i| i.pointer.any_down()) {
            self.let_go(w);
        }
        w.canvas.hover = match (&w.canvas.drag, ui.input(|i| i.pointer.latest_pos())) {
            (Some(d), _) => Some(d.at),
            (None, Some(at)) if self.press.is_some() || (resp.contains_pointer() && on_canvas(at)) => {
                let painter = ui.painter_at(rect);
                Some(self.place(&painter, rect, w, None).image_at(at))
            }
            _ => None,
        };
    }

    fn let_go(&mut self, w: &mut Workspace) {
        self.press = None;
        w.canvas.drag = None;
        w.canvas.dragging_shape = false;
    }

    /// The grip under a place, the last drawn first.
    fn grip_at(&mut self, ui: &Ui, rect: Rect, w: &Workspace, gesture: Option<&Gesture>, at: Pos2) -> Option<Grip> {
        if w.marks_hidden {
            return None;
        }
        self.refresh(w, gesture);
        let (under, over) = layers(w);
        let painter = ui.painter_at(rect);
        let place = self.place(&painter, rect, w, None);
        let own = self.built.as_ref().map(|b| b.1.as_slice()).unwrap_or_default();
        over.iter().rev().chain(own.iter().rev()).chain(under.iter().rev()).find_map(|m| match m {
            Mark::Grip(g) if g.hit(&place, at) => Some(g.clone()),
            _ => None,
        })
    }

    fn pressed(&mut self, ui: &Ui, rect: Rect, w: &mut Workspace, at: Pos2, button: PointerButton, modifiers: Modifiers) {
        if button == PointerButton::Secondary {
            self.menu_press = Some(at);
            return;
        }
        let left = button == PointerButton::Primary;
        if !left && button != PointerButton::Middle {
            return;
        }
        self.pressed_in = Some(w.mode);
        let ctrl = modifiers.ctrl && !cfg!(target_os = "macos");
        if !left || ctrl || self.space || w.marks_hidden {
            self.press = Some(Press::Pan { start: at, last: at });
            return;
        }
        let from = {
            let painter = ui.painter_at(rect);
            self.place(&painter, rect, w, None).image_at(at)
        };
        let gesture = armed(w);
        if let Some(Gesture { kind: kind @ GestureKind::Link { snap, .. }, .. }) = gesture {
            if let Some(datum) = snap(w, from.0, from.1) {
                self.begin_shape(w, kind, at, datum);
                return;
            }
        }
        if !gesture.as_ref().is_some_and(|g| g.over_grips) {
            if let Some(grip) = self.grip_at(ui, rect, w, gesture.as_ref(), at) {
                self.press = Some(Press::Grip { grip: Box::new(grip), start: at, moved: false });
                return;
            }
        }
        let kind = gesture.map(|g| g.kind).filter(|k| !matches!(k, GestureKind::Link { .. })).or_else(|| tool_gesture(w));
        match kind {
            Some(GestureKind::Pick { done } | GestureKind::Click { done }) => self.press = Some(Press::Click { start: at, done: Some(done) }),
            Some(kind) => self.begin_shape(w, kind, at, from),
            None if w.mode == ToolMode::Pan && w.eyedropper.is_none() => self.press = Some(Press::Pan { start: at, last: at }),
            None => self.press = Some(Press::Click { start: at, done: None }),
        }
    }

    fn begin_shape(&mut self, w: &mut Workspace, kind: GestureKind, start: Pos2, from: Px) {
        w.canvas.dragging_shape = true;
        self.press = Some(Press::Shape { kind, start, from, path: vec![from] });
    }

    fn moved(&mut self, ui: &Ui, rect: Rect, w: &mut Workspace, at: Pos2) {
        let painter = ui.painter_at(rect);
        let here = self.place(&painter, rect, w, None).image_at(at);
        match &mut self.press {
            Some(Press::Pan { last, .. }) => {
                let d = at - *last;
                if d != egui::Vec2::ZERO {
                    w.view = pan_by(w.view, d.x as f64, d.y as f64);
                    w.canvas.adjusted = true;
                }
                *last = at;
            }
            Some(Press::Grip { grip, start, moved }) => {
                if grip.marker.draggable != Some(true) || (!*moved && near(*start, at)) {
                    return;
                }
                *moved = true;
                // the grip keeps its distance from the pointer: taking hold of its edge does not shift it
                let d = (at - *start) / w.view.scale as f32;
                let to = grip.bound((grip.marker.x + d.x as f64, grip.marker.y + d.y as f64));
                w.canvas.drag = Some(LiveDrag { id: grip.marker.id.clone(), at: to });
                if let Some(f) = grip.on.moved {
                    f(w, &grip.marker.id, to.0, to.1);
                }
            }
            Some(Press::Shape { kind, path, .. }) => {
                if !matches!(kind, GestureKind::Lasso { .. }) {
                    path.truncate(1);
                }
                if path.last() != Some(&here) {
                    path.push(here);
                }
            }
            _ => {}
        }
    }

    fn released(&mut self, ui: &Ui, rect: Rect, w: &mut Workspace, at: Pos2, modifiers: Modifiers) {
        let here = {
            let painter = ui.painter_at(rect);
            self.place(&painter, rect, w, None).image_at(at)
        };
        let live = w.canvas.drag.take();
        w.canvas.dragging_shape = false;
        let Some(press) = self.press.take() else { return };
        match press {
            Press::Pan { start, .. } => {
                if near(start, at) && !w.marks_hidden {
                    self.line_click(ui, rect, w, at);
                }
            }
            Press::Grip { grip, moved, .. } => match live {
                Some(d) if moved => {
                    w.canvas.adjusted = true;
                    (grip.on.dropped)(w, &grip.marker.id, d.at.0, d.at.1);
                }
                _ => {
                    w.canvas.adjusted = true;
                    if grip.clickable {
                        (grip.on.clicked)(w, &grip.marker.id, modifiers.shift);
                    } else {
                        w.canvas_click(here.0, here.1);
                    }
                }
            },
            Press::Shape { kind, start, from, path } => {
                w.canvas.adjusted = true;
                match kind {
                    GestureKind::Box { done, .. } => done(w, BoxDrag { from, to: here, click: near(start, at) }),
                    GestureKind::Link { done, .. } => done(w, from, here),
                    GestureKind::Lasso { done } => done(w, if path.len() >= 3 { path } else { Vec::new() }),
                    GestureKind::Pick { .. } | GestureKind::Click { .. } => {}
                }
            }
            Press::Click { start, done } => {
                if near(start, at) {
                    w.canvas.adjusted = true;
                    match done {
                        Some(f) => f(w, here.0, here.1),
                        None if self.line_click(ui, rect, w, at) => {}
                        None => w.canvas_click(here.0, here.1),
                    }
                }
            }
        }
    }

    /// Click the drawn line under the pointer, if one takes clicks.
    fn line_click(&self, ui: &Ui, rect: Rect, w: &mut Workspace, at: Pos2) -> bool {
        let painter = ui.painter_at(rect);
        let (under, over) = layers(w);
        let place = self.place(&painter, rect, w, None);
        let hit = over.iter().rev().chain(under.iter().rev()).find_map(|m| match m {
            Mark::Line(l) => l.clicked.filter(|_| distance_to_line(&place, l, at) <= 6.0),
            _ => None,
        });
        if let Some(f) = hit {
            f(w);
        }
        hit.is_some()
    }

    fn open_menu(&mut self, ui: &Ui, rect: Rect, w: &mut Workspace, at: Pos2) {
        let gesture = armed(w);
        let items = self.grip_at(ui, rect, w, gesture.as_ref(), at).and_then(|g| Some(g.on.menu?(w, &g.marker.id))).filter(|i| !i.is_empty());
        w.canvas.menu = Some(crate::canvas_ui::Menu::new(at, items.unwrap_or_else(crate::canvas_cards::view_menu)));
    }

    // ---------------------------------------------------------------- what is being dragged

    fn rubber(&self, place: &Place, w: &Workspace, out: &mut Vec<Shape>) {
        let Some(Press::Shape { kind, start, from, path }) = &self.press else { return };
        let to = path.last().copied().unwrap_or(*from);
        let teal = alpha(theme::PRIMARY, 0.12);
        match kind {
            GestureKind::Box { solid, .. } => {
                if near(*start, place.at(to)) {
                    return;
                }
                let Some(r) = (BoxDrag { from: *from, to, click: false }).rect() else { return };
                let violet = theme::hex(plottracer_engine::category_tick_overlay::CATEGORY_TICK_COLOR);
                let l = if *solid { LineMark::rect(r).color(violet).fill(alpha(violet, 0.15)) } else { LineMark::rect(r).color(theme::PRIMARY).dashed().fill(teal) };
                out.extend(shapes(std::iter::once(&Mark::Line(l)), place));
            }
            GestureKind::Lasso { .. } => {
                let pts: Vec<Pos2> = path.iter().map(|&p| place.at(p)).collect();
                fill_loop(&pts, teal, out);
                Shape::dashed_line_many(&[pts.clone(), pts.first().copied().into_iter().collect()].concat(), Stroke::new(1.5, theme::PRIMARY), 6.0, 4.0, out);
            }
            GestureKind::Link { .. } => {
                let _ = w;
                let l = LineMark::new(vec![*from, to]).color(theme::PRIMARY).width(2.0);
                let dot = |at| Mark::Circle { at, radius: Radius::Screen(3.5), stroke: Stroke::new(1.0, Color32::WHITE), dashed: false, fill: Some(theme::PRIMARY) };
                out.extend(shapes([Mark::Line(l), dot(*from), dot(to)].iter(), place));
            }
            GestureKind::Pick { .. } | GestureKind::Click { .. } => {}
        }
    }

    fn cursor(&self, ui: &Ui, resp: &egui::Response, w: &Workspace) {
        if !resp.hovered() && self.press.is_none() {
            return;
        }
        let picking = matches!(armed(w), Some(Gesture { kind: GestureKind::Pick { .. }, .. }));
        ui.ctx().set_cursor_icon(match &self.press {
            Some(Press::Pan { .. } | Press::Grip { .. }) => CursorIcon::Grabbing,
            _ if self.space => CursorIcon::Grab,
            _ if w.mode != ToolMode::Pan || w.eyedropper.is_some() || picking => CursorIcon::Crosshair,
            _ => CursorIcon::Grab,
        });
    }
}

/// A part of the figure as the graphics card holds it: a card takes no picture past a certain size whole.
struct Tile {
    texture: TextureHandle,
    /// What of the figure it shows, and what of the figure is in it: one pixel more on each side that has a
    /// neighbor, so that no seam shows where two meet. Left, top, right, bottom.
    shows: [usize; 4],
    holds: [usize; 4],
}

fn tiles(ctx: &egui::Context, img: &crate::raster::Raster) -> Vec<Tile> {
    // smooth when shrunk, whole pixels when enlarged: a pixel is what is being read
    let opts = TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, ..Default::default() };
    let most = ctx.input(|i| i.max_texture_side).max(16);
    let step = |len: usize| if len <= most { len.max(1) } else { most - 2 };
    let (sx, sy) = (step(img.width), step(img.height));
    let mut out = Vec::new();
    for y in (0..img.height).step_by(sy) {
        for x in (0..img.width).step_by(sx) {
            let shows = [x, y, (x + sx).min(img.width), (y + sy).min(img.height)];
            let holds = [x.saturating_sub(1), y.saturating_sub(1), (shows[2] + 1).min(img.width), (shows[3] + 1).min(img.height)];
            let (w, h) = (holds[2] - holds[0], holds[3] - holds[1]);
            let picture = if (w, h) == (img.width, img.height) {
                egui::ColorImage::from_rgba_unmultiplied([w, h], &img.rgba)
            } else {
                let rows = (holds[1]..holds[3]).flat_map(|r| &img.rgba[(r * img.width + holds[0]) * 4..(r * img.width + holds[2]) * 4]);
                egui::ColorImage::from_rgba_unmultiplied([w, h], &rows.copied().collect::<Vec<u8>>())
            };
            out.push(Tile { texture: ctx.load_texture("figure", picture, opts), shows, holds });
        }
    }
    out
}

impl Tile {
    fn mesh(&self, place: &Place) -> Mesh {
        let mut m = Mesh::with_texture(self.texture.id());
        let ([x0, y0, x1, y1], h) = (self.shows, self.holds);
        for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
            let uv = pos2((x - h[0]) as f32 / (h[2] - h[0]) as f32, (y - h[1]) as f32 / (h[3] - h[1]) as f32);
            m.vertices.push(egui::epaint::Vertex { pos: place.at((x as f64, y as f64)), uv, color: Color32::WHITE });
        }
        m.indices = vec![0, 1, 2, 0, 2, 3];
        m
    }
}

fn near(a: Pos2, b: Pos2) -> bool {
    is_click(a.x as f64, a.y as f64, b.x as f64, b.y as f64, CLICK_DRAG_THRESHOLD_PX)
}

fn armed(w: &Workspace) -> Option<Gesture> {
    GESTURES.iter().find_map(|g| g(w))
}

/// The banner of the gesture in hand and what its Cancel does.
pub fn armed_hint(w: &Workspace) -> Option<(String, fn(&mut Workspace))> {
    armed(w).and_then(|g| g.hint)
}

fn layers(w: &Workspace) -> (Vec<Mark>, Vec<Mark>) {
    let run = |list: &[Layer]| {
        let mut o = Overlay::default();
        list.iter().for_each(|l| l(w, &mut o));
        o.marks
    };
    (run(UNDER), run(OVER))
}

/// The wheel zooms about the pointer.
fn wheel(ui: &Ui, resp: &egui::Response, rect: Rect, w: &mut Workspace) {
    let Some(h) = resp.hover_pos() else { return };
    let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y as f64, i.zoom_delta() as f64));
    // a notch of a wheel is 100 to the web app and 40 to egui; a touchpad's points are the same to both
    let id = egui::Id::unique("wheel-notches");
    let unit = ui.input(|i| i.events.iter().rev().find_map(|e| if let Event::MouseWheel { unit, .. } = e { Some(*unit) } else { None }));
    if let Some(u) = unit {
        ui.data_mut(|d| d.insert_temp(id, u != egui::MouseWheelUnit::Point));
    }
    let notches = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let scroll = if notches { scroll * 2.5 } else { scroll };
    let at = h - rect.min;
    let (x, y) = (at.x as f64, at.y as f64);
    if scroll != 0.0 {
        w.view = zoom_at(w.view, x, y, -scroll, DEFAULT_VIEW_LIMITS);
        w.canvas.adjusted = true;
    }
    if pinch != 1.0 {
        w.view = zoom_by_factor(w.view, x, y, pinch, DEFAULT_VIEW_LIMITS);
        w.canvas.adjusted = true;
    }
}

/// Fill a loop of any shape: even-odd over scanlines, a point apart.
fn fill_loop(pts: &[Pos2], color: Color32, out: &mut Vec<Shape>) {
    if pts.len() < 3 {
        return;
    }
    let b = Rect::from_points(pts);
    let mut mesh = Mesh::default();
    for row in b.top().floor() as i32..b.bottom().ceil() as i32 {
        let y = row as f32 + 0.5;
        let mut xs: Vec<f32> = (0..pts.len())
            .filter_map(|i| {
                let (a, c) = (pts[i], pts[(i + 1) % pts.len()]);
                ((a.y > y) != (c.y > y)).then(|| a.x + (y - a.y) / (c.y - a.y) * (c.x - a.x))
            })
            .collect();
        xs.sort_by(f32::total_cmp);
        for s in xs.chunks_exact(2) {
            mesh.add_colored_rect(Rect::from_min_max(pos2(s[0], row as f32), pos2(s[1], row as f32 + 1.0)), color);
        }
    }
    out.push(Shape::mesh(mesh));
}

// ---------------------------------------------------------------- the engine's own marks

/// A marked rectangle with a dot on each corner, following the corner that is dragged.
fn region_mark(o: &mut Overlay, r: DataArea, ids: String, label: &'static str, color: Color32, shade: Option<f32>) {
    o.push(Mark::Draw(Arc::new(move |p: &Place| {
        let (mut a, mut b) = ((r.x, r.y), (r.x + r.width, r.y + r.height));
        if let Some((corner, at)) = p.drag.and_then(|d| Some((d.id.strip_prefix(&ids)?, d.at))) {
            let (left, top) = (corner.ends_with('l'), corner.starts_with('t'));
            *(if left { &mut a.0 } else { &mut b.0 }) = at.0;
            *(if top { &mut a.1 } else { &mut b.1 }) = at.1;
        }
        let area = BoxDrag { from: a, to: b, click: false }.rect().unwrap_or(r);
        let mut l = LineMark::rect(area).color(color).width(2.0);
        l.fill = shade.map(|s| alpha(color, s));
        let dots = l.points.clone().into_iter().map(|at| Mark::Circle { at, radius: Radius::Screen(3.5), stroke: Stroke::NONE, dashed: false, fill: Some(color) });
        let text = TextMark { at: (area.x, area.y - 4.0), offset: vec2(8.0, -18.0), align: Align2::LEFT_TOP, text: label.into(), color, bold: true };
        let marks: Vec<Mark> = std::iter::once(Mark::Line(l)).chain(dots).chain([Mark::Text(text)]).collect();
        shapes(marks.iter(), p)
    })));
}

/// A grip on something the engine keeps: `Workspace` says what a click and a drop mean.
fn own_grip(m: plottracer_engine::canvas_overlays::CanvasMarker) -> Mark {
    let clickable = m.draggable == Some(true) && m.click_through != Some(true) && region_corner_from_id(&m.id).is_none() && category_tick_index_from_id(&m.id).is_none();
    let mut g = Grip::new(m, Workspace::marker_dragged).clicked(Workspace::marker_click);
    g.clickable = clickable;
    g.on.menu = Some(crate::canvas_cards::point_menu);
    Mark::Grip(g)
}

fn engine_marks(w: &Workspace, i: &Inputs) -> Vec<Mark> {
    let s = &w.session;
    let mut o = Overlay::default();
    // a spider's live spoke follows the point the user picked to look at
    let spoke = i.picked.filter(|&p| i.point == Some(p) && s.get_config().axes_kind.as_str() == "spider").map(|p| s.get_spoke_index_of_point(p as i64));
    let preview = s.get_calibration_preview(spoke);
    let emphasized = preview.segments.iter().any(|x| x.emphasis == Some(true));
    for g in &preview.segments {
        let l = LineMark::new(vec![(g.from.x, g.from.y), (g.to.x, g.to.y)]);
        let color = theme::hex(&g.color);
        o.push(Mark::Line(if g.emphasis == Some(true) { l.color(color).width(3.0) } else { l.color(alpha(color, if emphasized { 0.3 } else { 0.75 })).dashed() }));
    }
    for c in &preview.circles {
        let (at, color) = ((c.cx, c.cy), theme::hex(&c.color));
        if c.marker == Some(true) {
            let r = c.r as f32;
            o.push(Mark::Draw(Arc::new(move |p: &Place| {
                let q = p.at(at);
                let arm = r * 1.9;
                let line = |d: egui::Vec2| Shape::line_segment([q - d, q + d], Stroke::new(2.0, color));
                vec![line(vec2(arm, 0.0)), line(vec2(0.0, arm)), crate::overlays::circle_line(q, r, Stroke::new(2.5, color))]
            })));
        } else if let Some([a, b]) = c.half_axes {
            let outline = (0..=180).map(|k| (f64::from(k) / 180.0 * std::f64::consts::TAU).sin_cos()).map(|(s, t)| (c.cx + a.0 * t + b.0 * s, c.cy + a.1 * t + b.1 * s));
            o.push(Mark::Line(LineMark::new(outline.collect()).color(alpha(color, 0.75)).width(1.5).dashed()));
        } else {
            o.push(Mark::Circle { at, radius: Radius::Image(c.r), stroke: Stroke::new(1.5, alpha(color, 0.75)), dashed: true, fill: None });
        }
    }
    for line in s.series_lines("#333333") {
        for run in &line.runs {
            o.push(Mark::Line(LineMark::new(run.iter().map(|&q| px(q)).collect()).color(theme::hex(&line.color)).width(1.8)));
        }
    }
    let active = s.get_active_dataset_index() as i64;
    let mut last: Option<(i64, Vec<_>)> = None;
    for &(line, point) in i.lines.iter().filter(|l| l.0 != active) {
        if last.as_ref().is_none_or(|(l, _)| *l != line) {
            last = Some((line, s.get_line_points(line).unwrap_or_default()));
        }
        if let Some(p) = last.as_ref().and_then(|(_, pts)| pts.get(usize::try_from(point).ok()?)) {
            o.push(Mark::Circle { at: (p.x, p.y), radius: Radius::Screen(7.5), stroke: Stroke::new(2.5, theme::PRIMARY), dashed: false, fill: None });
        }
    }

    // the data area's grips come first, so under every other: the origin is often the frame's corner
    if let (Some(area), true) = (s.get_data_area(), i.mode == ToolMode::Calibrate && i.captured && i.card_open && !i.over_grips) {
        let r = plottracer_core::model::plot_data_format::Rect { x: area.x, y: area.y, width: area.width, height: area.height };
        data_area_corner_markers(&r, DATA_AREA_COLOR, !i.boxing).into_iter().for_each(|m| o.push(own_grip(m)));
    }
    let mut markers = s.canvas_markers(&OverlayUi {
        mode: i.mode.as_str(),
        calibration_card_open: i.card_open,
        active_handle_key: i.handle.as_deref(),
        active_point_index: i.point,
        selected_point_indices: &i.selected,
        error_target_index: i.error_target,
        pending_pixel_color: theme::PENDING_MARKER_FILL,
        fallback_color: "#333333",
    });
    s.number_slices_once(&mut markers);
    let selected_cap: Vec<String> = markers.iter().filter(|m| m.selected == Some(true) && m.kind == Some(MarkerKind::Cap)).map(|m| m.id.clone()).collect();
    markers.into_iter().for_each(|m| o.push(own_grip(m)));
    for (n, rim, c) in s.slice_numbers() {
        o.push(Mark::Draw(Arc::new(move |p: &Place| {
            let (q, c) = (p.at(rim), p.at(c));
            let at = q + (c - q).normalized() * 13.0;
            let g = p.painter.layout_no_wrap(n.to_string(), theme::font(11.0), theme::OVERLAY_STROKE);
            let badge = Rect::from_center_size(at, vec2((g.size().x + 7.0).max(16.0), 16.0));
            vec![
                Shape::rect_filled(badge, 8.0, Color32::from_white_alpha(225)),
                Shape::galley(Align2::CENTER_CENTER.anchor_size(at, g.size()).min, g, theme::OVERLAY_STROKE),
            ]
        })));
    }
    for g in s.category_aid_glyphs() {
        o.push(Mark::Aid(g));
    }
    s.category_tick_markers(i.names.as_deref()).into_iter().for_each(|m| o.push(own_grip(m)));
    if i.mode == ToolMode::Legend {
        let colors = RegionColors { mask: MASK_COLOR, legend: LEGEND_COLOR };
        region_corner_markers(&s.get_not_data_regions(), &colors).into_iter().for_each(|m| o.push(own_grip(m)));
    }

    let ink = theme::OVERLAY_STROKE;
    for glyph in s.get_box_plot_glyphs() {
        for g in glyph {
            o.push(Mark::Line(LineMark::new(vec![px(g.from), px(g.to)]).color(ink)));
        }
    }
    for c in s.get_candlestick_glyphs() {
        for g in &c.segments {
            o.push(Mark::Line(LineMark::new(vec![px(g.from), px(g.to)]).color(ink)));
        }
        if !c.rising {
            let mut l = LineMark::new(c.body.iter().map(|&q| px(q)).collect()).color(ink).closed();
            l.fill = Some(alpha(ink, 0.35));
            o.push(Mark::Line(l));
        }
    }
    for t in s.get_tuple_glyphs() {
        o.segments(&t, ink, 2.0);
    }
    let edges = s.get_band_edges();
    // on a curve read point by point the dots would run into one another
    let dots = !edges.iter().any(|e| plottracer_engine::series_line::run_coverage(&e.through).0);
    for e in edges {
        o.push(Mark::Line(LineMark::new(e.through).color(theme::rgb(e.color)).width(1.8)));
    }
    for g in s.get_error_whiskers() {
        let selected = g.cap_marker_id.as_ref().is_some_and(|id| selected_cap.contains(id));
        // an end on the edge of a band is a dot on that edge; picked, it is an error bar's end like any other
        if g.on_band && !selected {
            if dots && g.cap_marker_id.is_some() {
                o.push(Mark::Circle { at: px(g.shape.bar.to), radius: Radius::Screen(2.5), stroke: Stroke::NONE, dashed: false, fill: Some(theme::rgb(g.color)) });
            }
            continue;
        }
        o.push(Mark::Whisker { glyph: g, selected });
    }

    if let Some(a) = s.get_data_area() {
        region_mark(&mut o, a, "data-area:".into(), "Data area", theme::DATA_AREA, None);
    }
    for (n, r) in s.get_not_data_regions().iter().enumerate() {
        let area = DataArea { x: r.x, y: r.y, width: r.width, height: r.height };
        let (label, color, shade) = if r.legend { ("Legend", LEGEND_COLOR, 0.22) } else { ("Masked", MASK_COLOR, 0.35) };
        region_mark(&mut o, area, format!("region:{n}:"), label, theme::hex(color), Some(shade));
    }
    o.marks
}

fn edited_corner(c: RegionCorner) -> Corner {
    match c {
        RegionCorner::Tl => Corner::Tl,
        RegionCorner::Tr => Corner::Tr,
        RegionCorner::Br => Corner::Br,
        RegionCorner::Bl => Corner::Bl,
    }
}

impl Workspace {
    /// A marker was dragged to a place and let go.
    pub fn marker_dragged(&mut self, id: &str, x: f64, y: f64) {
        use plottracer_core::model::category_axis::CategoryAxisPoint;
        let changed = if let Some((index, corner)) = region_corner_from_id(id) {
            self.session.move_not_data_region_corner(index as usize, edited_corner(corner), x, y)
        } else if let Some(corner) = data_area_corner_from_id(id) {
            self.session.move_data_area_corner(edited_corner(corner), x, y)
        } else if let Some(tick) = category_tick_index_from_id(id) {
            self.session.move_category_tick(tick, CategoryAxisPoint { x, y });
            true
        } else if let Some(i) = crate::workspace::point_index(id) {
            self.session.update_data_point_pixel(i as i64, x, y);
            true
        } else {
            self.session.update_calib_point_pixel(id, x, y);
            true
        };
        if changed {
            self.commit();
        }
    }

    /// Add a point where the figure was clicked. A contour clicked all the way round closes by itself, when its own ink
    /// fills the gap back to where it began.
    pub fn place_point(&mut self, x: f64, y: f64) {
        // a line's own width on the screen, and a little: what looks like a click on it is one
        if self.place_point_like_a_click(x, y, 5.0 / self.view.scale) {
            self.commit();
        }
    }

    /// The point alone, not yet a step of its own. Whether it was placed. `reach`: how near an outline goes into it.
    pub(crate) fn place_point_like_a_click(&mut self, x: f64, y: f64, reach: f64) -> bool {
        self.note_off_axis(x, y);
        let before = self.session.get_data_points().len();
        let placed = if self.reads_bubbles() {
            Ok(self.place_bubble(x, y))
        } else if self.shape_in_hand() == plottracer_engine::shapes::ShapeKind::Points {
            self.session.add_data_point(x, y)
        } else {
            let ring = self.ring_waits();
            self.canvas.new_ring = None;
            Ok(self.session.add_shape_vertex(x, y, ring, reach))
        };
        match placed {
            Ok(DataPointClickResult::PointAdded) => {}
            Ok(DataPointClickResult::Ignored) => return false,
            Err(e) => {
                self.error = Some(e.to_string());
                return false;
            }
        }
        let pts: Vec<Px> = self.session.get_data_points().iter().map(|p| (p.px, p.py)).collect();
        // a bubble's point stands in its middle, wherever on it the click was
        self.active_point = if self.reads_bubbles() { Some(before) } else { index_of_placed_point(&pts, x, y, true).and_then(|i| usize::try_from(i).ok()) };
        self.canvas.picked = None;
        if self.config_id == "contour" && self.closes_on_its_ink() {
            let line = self.session.get_active_dataset_index() as i64;
            self.session.close_line(line);
            self.active_point = None;
        }
        true
    }

    fn closes_on_its_ink(&self) -> bool {
        let line = self.session.get_line_points(self.session.get_active_dataset_index() as i64).unwrap_or_default();
        if line.len() < 6 {
            return false;
        }
        let Some(img) = self.reading_image() else { return false };
        let source = PixelSource { data: &img.rgba, width: img.width, height: img.height };
        let Some(ink) = sample_ink_rgb(&source, line[0].x, line[0].y, 3) else { return false };
        let points: Vec<[f64; 2]> = line.iter().map(|p| [p.x, p.y]).collect();
        ink_closes_loop(&img.rgba, img.width, img.height, &points, ink, 60.0)
    }

    /// Read each candle's direction off its body's color. A pass that turned none is no change.
    fn read_candles(&mut self) {
        if self.config_id != "candlestick" || !self.session.is_calibrated() {
            return;
        }
        let Some(img) = self.reading_image() else { return };
        if self.session.quiet().read_candle_directions(&img.rgba, img.width, img.height, None) > 0 {
            self.session.touch();
        }
    }

    /// Bring a place on the figure to the middle of the view, zoomed in to at least `min_scale`.
    pub fn center_on(&mut self, x: f64, y: f64, min_scale: f64) {
        if self.image.is_none() || self.canvas.dragging_shape {
            return;
        }
        let scale = self.view.scale.max(min_scale).min(DEFAULT_VIEW_LIMITS.max_scale);
        self.view = ViewState { scale, offset_x: self.canvas_size.0 / 2.0 - x * scale, offset_y: self.canvas_size.1 / 2.0 - y * scale };
        self.canvas.adjusted = true;
    }

    /// Show the whole figure; a window resize fits it again from here on.
    pub fn fit(&mut self) {
        if self.canvas.dragging_shape {
            return;
        }
        if let Some(i) = &self.image {
            self.view = fit_to_container(i.width as f64, i.height as f64, self.canvas_size.0, self.canvas_size.1);
            self.canvas.adjusted = false;
        }
    }

    pub fn zoom(&mut self, factor: f64) {
        if self.image.is_none() || self.canvas.dragging_shape {
            return;
        }
        self.view = zoom_by_factor(self.view, self.canvas_size.0 / 2.0, self.canvas_size.1 / 2.0, factor, DEFAULT_VIEW_LIMITS);
        self.canvas.adjusted = true;
    }

    pub fn zoom_to(&mut self, scale: f64) {
        self.zoom(scale / self.view.scale);
    }
}
