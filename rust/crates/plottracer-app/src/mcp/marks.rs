//! The agent points at things on the figure (`agentMarks.ts`, `useAgentMarksLatch.ts`): numbered magenta marks that
//! the person and the agent can both refer to. Pointing is looking, not a step. A refused call shows nothing, so the
//! agent never believes the person sees a mark they do not.

use crate::mcp::args::{number, read_region, read_xy, Args};
use crate::mcp::state::{box_text, counted, num, Region};
use crate::overlays::{Mark, Place, Px};
use crate::theme;
use egui::{pos2, vec2, Align2, Color32, Event, Key, PointerButton, Pos2, Shape, Stroke};
use plottracer_core::model::math_functions::js;
use plottracer_engine::calibration_preview::LIVE_STEP_COLOR;
use plottracer_engine::canvas_view::{is_click, CLICK_DRAG_THRESHOLD_PX};
use serde_json::Value;
use std::sync::Arc;

pub const MAX_MARKS: usize = 9;
/// The longest sentence of a mark, in characters: the strip shows it whole, over the canvas.
const MAX_SAY: usize = 1000;

#[derive(Debug, Clone, PartialEq)]
pub enum Where {
    At(Px),
    /// On a data point, and which.
    Point(Px, String),
    Region(Region),
}

/// They are numbered from 1 in this order.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentMark {
    pub at: Where,
    pub say: String,
}

/// Finds a data point's pixel by its series and its number, as list_points counts.
pub type FindPoint<'a> = &'a dyn Fn(Option<&Value>, Option<&Value>) -> Result<(Px, String), String>;

pub fn read_marks(args: &Args, w: f64, h: f64, find: Option<FindPoint>) -> Result<Vec<AgentMark>, String> {
    let list = args.get("marks").and_then(Value::as_array).filter(|l| !l.is_empty());
    let Some(list) = list else {
        return Err(format!("marks needs 1 to {MAX_MARKS} marks, each with at (a spot) or region (a rectangle) and say; nothing is shown."));
    };
    if list.len() > MAX_MARKS {
        return Err(format!("{} marks is more than the {MAX_MARKS} the person can tell apart; nothing is shown.", list.len()));
    }
    let inside = |x: f64, y: f64| x >= 0.0 && y >= 0.0 && x <= w && y <= h;
    let mut out = Vec::new();
    for (i, raw) in list.iter().enumerate() {
        let n = i + 1;
        let say = raw.get("say").and_then(Value::as_str).map(js::trim).unwrap_or_default().to_string();
        if say.chars().count() > MAX_SAY {
            return Err(format!("Mark {n} says more than the {MAX_SAY} characters the strip has room for; nothing is shown."));
        }
        let (point, at, region) = (raw.get("point"), raw.get("at"), raw.get("region"));
        if let Some(p) = point {
            let Some(find) = find.filter(|_| !say.is_empty() && at.is_none() && region.is_none()) else {
                return Err(format!("Mark {n} needs one of point, at or region, and say (its sentence); nothing is shown."));
            };
            let (at, of) = find(p.get("series"), p.get("point")).map_err(|e| format!("Mark {n}: {e} Nothing is shown."))?;
            out.push(AgentMark { at: Where::Point(at, of), say });
            continue;
        }
        let place = match (at, region) {
            (Some(at), None) => read_xy(at).map(Where::At),
            (None, Some(r)) => read_region(r).map(Where::Region),
            _ => None,
        };
        let Some(place) = place.filter(|_| !say.is_empty()) else {
            return Err(format!("Mark {n} needs either at (a spot) or region (a rectangle), not both, and say (its sentence); nothing is shown."));
        };
        let fits = match &place {
            Where::At((x, y)) | Where::Point((x, y), _) => inside(*x, *y),
            Where::Region(r) => inside(r.x, r.y) && inside(r.x + r.width, r.y + r.height),
        };
        if !fits {
            return Err(format!("Mark {n} is outside the figure (x 0 to {}, y 0 to {}); nothing is shown.", num(w), num(h)));
        }
        out.push(AgentMark { at: place, say });
    }
    Ok(out)
}

/// What the agent is told once its marks are up.
pub fn point_out_result(marks: &[AgentMark]) -> String {
    let pixel = |(x, y): Px| format!("at pixel ({}, {})", num(js::round(x)), num(js::round(y)));
    let place = |m: &AgentMark| match &m.at {
        Where::At(p) => pixel(*p),
        Where::Point(p, of) => format!("{of}, {}", pixel(*p)),
        Where::Region(r) => box_text(r),
    };
    let mut lines = vec![format!("The person sees {} on the figure, numbered in magenta, and your sentences in the agent strip:", counted(marks.len(), "mark", "marks"))];
    lines.extend(marks.iter().enumerate().map(|(i, m)| format!("  {}. {}: \"{}\"", i + 1, place(m), m.say)));
    lines.push("They stay up until the person presses a key, clicks, or switches window; a pan or a zoom leaves them up. A new point_out replaces them. get_state says whether they are still up.".into());
    lines.join("\n")
}

pub struct StripText {
    pub head: String,
    pub items: String,
    pub hint: &'static str,
}

/// The strip's line while marks are up: the sentences are there, the figure carries only numbers.
pub fn strip_text(marks: &[AgentMark]) -> StripText {
    StripText {
        head: format!("The agent is pointing at {} on the figure.", counted(marks.len(), "thing", "things")),
        items: marks.iter().enumerate().map(|(i, m)| format!("{}. {}", i + 1, m.say)).collect::<Vec<_>>().join(" \u{b7} "),
        hint: "A key press or a click takes them down; a pan or a zoom leaves them up.",
    }
}

/// The marks last shown. They belong to one figure and one connection; taken down, they are kept to say so.
pub struct MarksHeld {
    pub marks: Vec<AgentMark>,
    pub up: bool,
    /// The picture's size and the connection.
    pub of: (usize, usize, Option<u64>),
}

/// The marks as they are drawn, over everything of PlotTracer's own.
pub fn drawn(marks: &[AgentMark]) -> Mark {
    let marks = marks.to_vec();
    Mark::Draw(Arc::new(move |p| shapes(&marks, p)))
}

fn shapes(marks: &[AgentMark], p: &Place) -> Vec<Shape> {
    let magenta = theme::hex(LIVE_STEP_COLOR);
    let mut out = Vec::new();
    let badge = |out: &mut Vec<Shape>, at: Pos2, n: usize| {
        out.push(egui::epaint::CircleShape { center: at, radius: 10.0, fill: magenta, stroke: Stroke::new(1.5, Color32::WHITE) }.into());
        let g = p.painter.layout_no_wrap(n.to_string(), theme::bold(14.0), Color32::WHITE);
        out.push(Shape::galley(Align2::CENTER_CENTER.anchor_size(at, g.size()).min, g, Color32::WHITE));
    };
    for (i, m) in marks.iter().enumerate() {
        match &m.at {
            Where::At(at) | Where::Point(at, _) => {
                let q = p.at(*at);
                out.push(Shape::circle_stroke(q, 4.0, Stroke::new(2.0, magenta)));
                out.push(Shape::line_segment([q + vec2(3.0, -3.0), q + vec2(8.0, -8.0)], Stroke::new(2.0, magenta)));
                badge(&mut out, q + vec2(14.0, -14.0), i + 1);
            }
            Where::Region(r) => {
                let (a, b) = (p.at((r.x, r.y)), p.at((r.x + r.width, r.y + r.height)));
                let arm = 12f32.min((b.x - a.x) / 2.0).min((b.y - a.y) / 2.0);
                for (x, y, dx, dy) in [(a.x, a.y, 1.0, 1.0), (b.x, a.y, -1.0, 1.0), (a.x, b.y, 1.0, -1.0), (b.x, b.y, -1.0, -1.0)] {
                    out.push(Shape::line(vec![pos2(x + dx * arm, y), pos2(x, y), pos2(x, y + dy * arm)], Stroke::new(2.5, magenta)));
                }
                badge(&mut out, a, i + 1);
            }
        }
    }
    out
}

/// A press this soon after the window came forward is the press that brought it.
const FOCUS_CLICK: f64 = 0.5;

/// What takes the marks down: the person's first key press, click or change of window. A drag to pan and the wheel
/// leave them up, and so do the keys that pan or only modify.
#[derive(Default)]
pub struct Latch {
    press: Option<(Pos2, PointerButton)>,
    /// When the window last came forward; None while it is behind another.
    focused_at: Option<f64>,
    begun: bool,
}

impl Latch {
    /// Whether what happened this frame takes them down. Called every frame while they are up.
    pub fn takes_down(&mut self, ctx: &egui::Context) -> bool {
        ctx.input(|i| {
            if !std::mem::replace(&mut self.begun, true) {
                self.focused_at = i.focused.then_some(f64::NEG_INFINITY);
            }
            let mut down = i.viewport().minimized == Some(true);
            for e in &i.events {
                match e {
                    Event::Key { key, pressed: true, .. } if *key != Key::Space => down = true,
                    Event::Copy | Event::Cut | Event::Paste(_) => down = true,
                    Event::PointerButton { pos, button, pressed: true, .. } => {
                        let focusing = self.focused_at.is_none_or(|t| i.time - t < FOCUS_CLICK);
                        self.focused_at = Some(f64::NEG_INFINITY);
                        self.press = (!focusing).then_some((*pos, *button));
                    }
                    Event::PointerButton { pos, pressed: false, .. } => {
                        if let Some((from, _)) = self.press.take() {
                            down |= is_click(from.x as f64, from.y as f64, pos.x as f64, pos.y as f64, CLICK_DRAG_THRESHOLD_PX);
                        }
                    }
                    Event::WindowFocused(true) => self.focused_at = Some(i.time),
                    Event::WindowFocused(false) => {
                        self.focused_at = None;
                        down = true;
                    }
                    _ => {}
                }
            }
            down
        })
    }
}

/// A point's number as an agent gives it, from 1, as an index.
pub fn read_point(v: Option<&Value>) -> Option<usize> {
    number(v).filter(|n| n.fract() == 0.0 && *n >= 1.0).map(|n| n as usize - 1)
}
