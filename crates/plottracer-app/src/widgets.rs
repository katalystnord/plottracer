//! The buttons every part of the window shares (`layout.tsx`, `IconButton.tsx`).

use crate::icons::{Icon, Icons};
use crate::theme;
use egui::{vec2, Align2, Color32, CornerRadius, Response, RichText, Sense, Shape, Stroke, Ui, Role, WidgetInfo};

fn named(r: &Response, enabled: bool, name: &str) {
    r.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
}

/// Name a control that carries no text of its own, for assistive technology and the window's tests.
pub fn name(ui: &Ui, r: &Response, label: &str) {
    ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(label));
}

/// A top bar action: an icon and a short label, flat inside its group.
pub fn bar_button(ui: &mut Ui, icons: &mut Icons, icon: Icon, label: &str, menu: bool, enabled: bool, tip: &str) -> Response {
    let text_color = if enabled { theme::TEXT } else { theme::TEXT_LEGEND.gamma_multiply(0.5) };
    let galley = ui.painter().layout_no_wrap(label.to_string(), theme::font(theme::REGULAR), text_color);
    let text_w = if label.is_empty() { 0.0 } else { galley.size().x + 4.0 };
    let width = 8.0 + 24.0 + text_w + if menu { 4.0 + 24.0 } else { 0.0 } + 8.0;
    let (rect, r) = ui.allocate_exact_size(vec2(width, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    named(&r, enabled, if label.is_empty() { tip } else { label });
    if enabled && r.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS, theme::BG_CANVAS);
    }
    let tint = if enabled { theme::TEXT } else { text_color };
    let at = egui::Rect::from_center_size(rect.left_center() + vec2(20.0, 0.0), vec2(24.0, 24.0));
    icons.image(ui.ctx(), icon, 24.0).tint(tint).paint_at(ui, at);
    if !label.is_empty() {
        ui.painter().galley(egui::pos2(at.right() + 4.0, rect.center().y - galley.size().y / 2.0), galley, text_color);
    }
    if menu {
        let c = egui::Rect::from_center_size(rect.right_center() - vec2(20.0, 0.0), vec2(24.0, 24.0));
        icons.image(ui.ctx(), Icon::ChevronDown, 24.0).tint(tint).paint_at(ui, c);
    }
    r.on_hover_text(tip)
}

pub struct ToolButton<'a> {
    pub icon: Icon,
    pub label: &'a str,
    pub shortcut: &'a str,
    pub pressed: bool,
    /// Why it cannot be used now, or None when it can.
    pub refused: Option<&'a str>,
    pub foldout: bool,
}

/// A 36 px icon button. A greyed one says on hover what unlocks it.
pub fn tool_button(ui: &mut Ui, icons: &mut Icons, b: ToolButton) -> Response {
    let enabled = b.refused.is_none();
    let (rect, r) = ui.allocate_exact_size(vec2(36.0, 36.0), if enabled { Sense::click() } else { Sense::hover() });
    named(&r, enabled, b.label);
    let hover = enabled && r.hovered();
    let (fill, edge, ink) = match (b.pressed, hover) {
        (true, true) => (theme::PRIMARY_HOVER, theme::PRIMARY_HOVER, Color32::WHITE),
        (true, false) => (theme::PRIMARY_CLICKED, theme::PRIMARY, Color32::WHITE),
        (false, true) => (theme::BG_CANVAS, theme::BORDER_HOVER, theme::ICON),
        (false, false) => (theme::BG_PANEL, theme::BORDER, theme::ICON),
    };
    // the whole button fades, a picked one too
    let faint = |c: Color32| if enabled { c } else { c.gamma_multiply(REFUSED) };
    let (fill, edge, ink) = (faint(fill), faint(edge), faint(ink));
    let p = ui.painter();
    p.rect(rect, theme::RADIUS, fill, theme::line(edge), egui::StrokeKind::Inside);
    icons.image(ui.ctx(), b.icon, 24.0).tint(ink).paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(24.0, 24.0)));
    if !b.shortcut.is_empty() {
        p.text(rect.min + vec2(3.0, 1.0), Align2::LEFT_TOP, b.shortcut, theme::font(9.0), ink.gamma_multiply(0.75));
    }
    if b.foldout {
        let c = rect.max - vec2(3.0, 3.0);
        p.add(Shape::convex_polygon(vec![c - vec2(0.0, 8.0), c, c - vec2(8.0, 0.0)], ink.gamma_multiply(0.85), Stroke::NONE));
    }
    match b.refused {
        Some(why) => r.on_hover_cursor(egui::CursorIcon::NotAllowed).on_hover_text(why),
        None if b.shortcut.is_empty() => r.on_hover_text(b.label),
        None => r.on_hover_text(format!("{} ({})", b.label, b.shortcut)),
    }
}

/// The one emphasized button of a card: teal, and it ends the card's step.
pub fn ending_button(ui: &mut Ui, label: &str) -> Response {
    let text = RichText::new(label).size(12.0).color(Color32::WHITE);
    ui.add(egui::Button::new(text).fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY)).corner_radius(theme::RADIUS))
}

/// How a window over the app is answered: `yes`, named for what it does, where there is something to agree to, and
/// Cancel, side by side at its lower right. The row has a height of its own: one that fills what is left would keep
/// the window as tall as it once was.
pub fn answers(ui: &mut Ui, yes: Option<&str>) -> Option<bool> {
    three_answers(ui, yes, None).map(|a| a == Answer::Yes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    /// The other way out, between the two.
    Instead,
    No,
}

/// The same with a third button, where there is another way out than going on or going back.
pub fn three_answers(ui: &mut Ui, yes: Option<&str>, instead: Option<&str>) -> Option<Answer> {
    const TALL: f32 = 32.0;
    let mut answer = None;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), TALL), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().button_padding.x = 16.0;
        ui.spacing_mut().item_spacing.x = 8.0;
        let size = vec2(88.0, TALL);
        if let Some(yes) = yes {
            let text = RichText::new(yes).font(theme::bold(theme::REGULAR)).color(Color32::WHITE);
            if ui.add(egui::Button::new(text).fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY)).corner_radius(theme::RADIUS).min_size(size)).clicked() {
                answer = Some(Answer::Yes);
            }
        }
        if let Some(words) = instead {
            if ui.add(quiet(egui::Button::new(words)).min_size(size)).clicked() {
                answer = Some(Answer::Instead);
            }
        }
        if ui.add(quiet(egui::Button::new("Cancel")).min_size(size)).clicked() {
            answer = Some(Answer::No);
        }
    });
    answer
}

/// A button as wide as it is told, its words in the middle.
pub fn wide_button(ui: &mut Ui, enabled: bool, size: egui::Vec2, button: egui::Button) -> Response {
    ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, button)).inner
}

/// The buttons drawn in `add` have the app read the figure by itself: a light teal tint, the same on every card (David,
/// 2026-12-23). Solid teal stays the card's main button.
pub fn automatic<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let usual = ui.style().clone();
    let w = &mut ui.visuals_mut().widgets;
    for (state, fill) in [(&mut w.inactive, theme::AUTO_BUTTON), (&mut w.hovered, theme::AUTO_BUTTON_HOVER), (&mut w.active, theme::AUTO_BUTTON_DOWN)] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.bg_stroke = theme::line(theme::PRIMARY);
        state.corner_radius = theme::RADIUS;
    }
    let r = add(ui);
    ui.set_style(usual);
    r
}

/// An automatic button at the top of a card, as wide as `size` says.
pub fn auto_button(ui: &mut Ui, enabled: bool, size: egui::Vec2, label: egui::RichText) -> Response {
    automatic(ui, |ui| wide_button(ui, enabled, size, egui::Button::new(label).wrap_mode(egui::TextWrapMode::Extend)))
}

/// A button of the app's own look: white with the light edge, among the browser's gray ones.
pub fn quiet(button: egui::Button<'_>) -> egui::Button<'_> {
    button.fill(theme::BG_PRIMARY).stroke(theme::line(theme::BORDER)).corner_radius(theme::RADIUS)
}

/// What is chosen from or typed in stands on white: `edge` is the browser's dark one, or the app's own light one.
pub fn on_white<R>(ui: &mut Ui, edge: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let usual = ui.style().clone();
    let w = &mut ui.visuals_mut().widgets;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        state.weak_bg_fill = theme::BG_PRIMARY;
        state.bg_fill = theme::BG_PRIMARY;
        state.bg_stroke = theme::line(edge);
        if edge == theme::BORDER {
            state.corner_radius = theme::RADIUS;
        }
    }
    let r = add(ui);
    ui.set_style(usual);
    r
}

/// The thin arrow of a list to choose from.
pub fn chevron(ui: &Ui, at: egui::Rect, look: &egui::style::WidgetVisuals, _open: bool) {
    let (c, h) = (at.center(), vec2(3.5, 1.75));
    let points = vec![c - h, c + vec2(0.0, h.y), c + vec2(h.x, -h.y)];
    ui.painter().add(Shape::line(points, Stroke::new(1.5, look.fg_stroke.color)));
}

/// How much of a control is left when it is greyed.
pub const REFUSED: f32 = 0.4;

/// The blue the web app's boxes are ticked in.
const TICKED: Color32 = Color32::from_rgb(0x00, 0x75, 0xff);
/// The edge of a box that is not ticked: dark enough to be seen on white.
const BOX_EDGE: Color32 = theme::CONTROL_EDGE;

/// Drawn in the row it stands in, which breaks before it where it does not fit: a scope of its own would not.
fn boxed(ui: &mut Ui, enabled: bool, edge: Color32, fill: Color32, mark: Color32, w: impl egui::Widget) -> Response {
    let usual = ui.style().clone();
    if ui.layout().is_horizontal() {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    }
    let v = ui.visuals_mut();
    for state in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        state.bg_stroke = theme::line(edge);
        state.bg_fill = fill;
        state.fg_stroke = Stroke::new(1.5, mark);
    }
    v.override_text_color = Some(theme::TEXT);
    let r = ui.add_enabled(enabled, w);
    ui.set_style(usual);
    r
}

/// A box to tick.
pub fn checkbox(ui: &mut Ui, enabled: bool, on: &mut bool, text: RichText) -> Response {
    let (edge, fill, mark) = if *on { (TICKED, TICKED, Color32::WHITE) } else { (BOX_EDGE, theme::BG_PRIMARY, theme::TEXT) };
    boxed(ui, enabled, edge, fill, mark, egui::Checkbox::new(on, text))
}

/// One of several, of which one is picked.
pub fn radio(ui: &mut Ui, enabled: bool, on: bool, text: RichText) -> Response {
    boxed(ui, enabled, if on { TICKED } else { BOX_EDGE }, theme::BG_PRIMARY, TICKED, egui::RadioButton::new(on, text))
}

/// A slider that carries no number: its line filled up to the knob. egui's own takes the hand and the keys.
pub fn slider(ui: &mut Ui, label: &str, at: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64) -> Response {
    let s = ui.scope(|ui| {
        ui.set_opacity(0.0);
        ui.add(egui::Slider::new(at, range.clone()).step_by(step).clamping(egui::SliderClamping::Never).show_value(false))
    });
    let mut s = s.inner;
    // pressed, it has the keyboard, so that the arrows take it the rest of the way a step at a time
    if s.drag_started() || s.clicked() {
        s.request_focus();
    }
    if s.has_focus() {
        let end = ui.input_mut(|i| [(egui::Key::Home, *range.start()), (egui::Key::End, *range.end())].into_iter().find(|(k, _)| i.consume_key(egui::Modifiers::NONE, *k)));
        if let Some((_, v)) = end {
            *at = v;
            s.mark_changed();
        }
    }
    let line = s.rect.shrink2(vec2(6.0, 0.0));
    let share = ((*at - range.start()) / (range.end() - range.start())).clamp(0.0, 1.0);
    let knob = egui::pos2(egui::lerp(line.x_range(), share as f32), line.center().y);
    let p = ui.painter();
    p.hline(s.rect.x_range(), knob.y, Stroke::new(4.0, theme::BORDER));
    p.hline(s.rect.left()..=knob.x, knob.y, Stroke::new(4.0, theme::PRIMARY));
    if s.hovered() || s.has_focus() || s.dragged() {
        p.circle_filled(knob, 12.0, theme::PRIMARY.gamma_multiply(0.13));
    }
    p.circle_filled(knob, 6.0, theme::BG_PRIMARY);
    p.circle_filled(knob, 4.0, theme::PRIMARY);
    name(ui, &s, label);
    s
}

/// A line saying something could not be done, with the warning triangle every such line carries.
pub fn warning_line(ui: &mut Ui, icons: &mut Icons, text: &str) {
    warning_line_sized(ui, icons, text, theme::SMALL);
}

pub fn warning_line_sized(ui: &mut Ui, icons: &mut Icons, text: &str, size: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let side = if size > theme::SMALL { 16.0 } else { 14.0 };
        ui.add(icons.image(ui.ctx(), Icon::Warning, side).tint(theme::ERROR));
        ui.label(RichText::new(text).size(size).color(theme::TEXT_SECONDARY));
    });
}

/// A calibration step's chip: its color as an outline, filled once placed, ringed while it is the one asked for.
pub fn chip(ui: &mut Ui, label: &str, color: Color32, filled: bool, active: bool) -> Response {
    let ink = if filled { Color32::WHITE } else { theme::TEXT_SECONDARY };
    let galley = ui.painter().layout_no_wrap(label.to_string(), theme::bold(12.0), ink);
    let (rect, r) = ui.allocate_exact_size(vec2((galley.size().x + 14.0).max(36.0), 20.0), Sense::click());
    named(&r, true, label);
    let round = CornerRadius::same(9);
    if active {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(11), Stroke::new(2.0, theme::PRIMARY), egui::StrokeKind::Inside);
    }
    ui.painter().rect(rect, round, if filled { color } else { Color32::TRANSPARENT }, Stroke::new(1.5, color), egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    r
}
