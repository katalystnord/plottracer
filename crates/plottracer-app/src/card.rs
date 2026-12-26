//! The fold-out card beside the tool rail: one frame for every tool's card, as the web app's one card wrapper is.
//!
//! ```ignore
//! let Some(at) = self.rail_state.anchor(RailTool::Measure) else { return };
//! card::show(ctx, "measure", at, CardLook { width: 214.0, ..Default::default() }, |ui| { ... });
//! ```
//!
//! The card is centered on its button, held inside the window, and scrolls when it is taller than the window.
//! A `click_through` card floats over a figure that is clicked and dragged under it: only its controls take the
//! pointer, and everything between them belongs to the canvas.

use crate::theme;
use egui::{pos2, vec2, Id, LayerId, Margin, Rect, RichText, Ui};

/// Where a card goes: the button it belongs to and the rail's right edge.
#[derive(Debug, Clone, Copy)]
pub struct Anchor {
    pub button: Rect,
    pub left: f32,
    /// The top of the card is level with its button (Curve Fit, Geometry) instead of centered on it.
    pub level: bool,
}

pub struct CardLook {
    /// The card's whole width; 0 is as wide as what is in it.
    pub width: f32,
    pub margin: Margin,
    pub gap: f32,
    pub click_through: bool,
}

impl Default for CardLook {
    fn default() -> Self {
        CardLook { width: 214.0, margin: Margin { left: 8, right: 8, top: 6, bottom: 8 }, gap: 6.0, click_through: false }
    }
}

/// How far a card stays from the window's edge.
const EDGE: f32 = 8.0;

/// The card's top, centered on its button and held inside the window.
fn top_of(at: Anchor, height: f32, screen: Rect) -> f32 {
    let wish = if at.level { at.button.top() } else { at.button.center().y - height / 2.0 };
    wish.min(screen.bottom() - height - EDGE).max(screen.top() + EDGE)
}

#[derive(Clone, Default)]
struct Last {
    height: f32,
    /// The controls of a click-through card, as last drawn.
    controls: Vec<Rect>,
}

/// Draw a card. Returns its rectangle.
pub fn show(ctx: &egui::Context, name: &str, at: Anchor, look: CardLook, content: impl FnOnce(&mut Ui)) -> Rect {
    let id = Id::unique(("card", name));
    let last = ctx.data(|d| d.get_temp::<Last>(id));
    let was = last.clone().unwrap_or_default();
    let screen = ctx.content_rect();
    let room = screen.height() - 2.0 * EDGE;
    let top = top_of(at, was.height, screen);
    // told from where the controls were last drawn, so the card is ready before the press that follows a hover
    let solid = !look.click_through || on_a_control(ctx, &was.controls) || was.height >= room;
    let shown = egui::Area::new(id).order(egui::Order::Middle).constrain(false).interactable(solid).fixed_pos(pos2(at.left, top)).show(ctx, |ui| {
        // its height is not known before it has been drawn once: a first frame out of sight, never in the wrong place
        if last.is_none() {
            ui.set_opacity(0.0);
        }
        theme::floating_card(true).inner_margin(look.margin).show(ui, |ui| {
            if look.width > 0.0 {
                ui.set_width(look.width - look.margin.sum().x - 2.0);
            }
            let inside = room - look.margin.sum().y - 2.0;
            // the area offers the height it had last; what is in a card may have grown since
            ui.set_max_height(inside);
            let scroll = egui::scroll_area::ScrollSource { drag: egui::scroll_area::DragScroll::Never, ..Default::default() };
            egui::ScrollArea::vertical().max_height(inside).auto_shrink([look.width <= 0.0, true]).scroll_source(scroll).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = look.gap;
                // words that could be selected would take the press meant for the figure under them
                ui.style_mut().interaction.selectable_labels &= !look.click_through;
                content(ui);
            });
        });
    });
    let rect = shown.response.rect;
    let next = Last { height: rect.height(), controls: if look.click_through { controls(ctx, shown.response.layer_id, rect) } else { Vec::new() } };
    if last.is_none_or(|l| l.height != next.height) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, next));
    rect
}

/// Forget a card's size once it is closed, so it opens where it belongs.
pub fn closed(ctx: &egui::Context, name: &str) {
    ctx.data_mut(|d| d.remove::<Last>(Id::unique(("card", name))));
}

/// Every card's name, for the one that may be open beside the rail.
pub const CARDS: [&str; 8] = ["curve-fit", "geometry", "legend", "data-extraction", "error-bars", "measure", "image-edit", "select"];

/// Where the open card is, for what must keep clear of it.
pub fn open_card(ctx: &egui::Context) -> Option<Rect> {
    CARDS.iter().find_map(|name| {
        let id = Id::unique(("card", name));
        ctx.data(|d| d.get_temp::<Last>(id))?;
        ctx.memory(|m| m.area_rect(id))
    })
}

/// Is the pointer on one of these, or held since it was pressed on one?
fn on_a_control(ctx: &egui::Context, controls: &[Rect]) -> bool {
    let at = ctx.input(|i| if i.pointer.any_down() { i.pointer.press_origin() } else { i.pointer.latest_pos() });
    at.is_some_and(|p| controls.iter().any(|c| c.contains(p)))
}

fn controls(ctx: &egui::Context, layer: LayerId, card: Rect) -> Vec<Rect> {
    ctx.viewport(|v| {
        let all = v.this_pass.widgets.get_layer(layer);
        // the area's own background is a control the size of the card: it is not one of them
        all.filter(|w| (w.sense.senses_click() || w.sense.senses_drag()) && w.rect.height() < card.height() - 4.0).map(|w| w.interact_rect).collect()
    })
}

/// A card's name, in its first line.
pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::bold(theme::REGULAR)).color(theme::TEXT));
}

/// A hairline between a card's groups.
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().rect_filled(Rect::from_center_size(rect.center(), vec2(rect.width(), 1.0)), 0.0, theme::BORDER);
}

/// A card's explaining text: small and grey.
pub fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(theme::SMALL).color(theme::TEXT_SECONDARY)
}

/// The title line of a card that folds: the chevron and the name. Clicking the chevron folds it.
pub fn folding_title(ui: &mut Ui, icons: &mut crate::icons::Icons, text: &str, open: &mut bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, r) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::click());
        let word = if *open { "Fold" } else { "Unfold" };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, word));
        let turn = if *open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
        icons.image(ui.ctx(), crate::icons::Icon::ChevronDown, 24.0).tint(theme::ICON).rotate(turn, vec2(0.5, 0.5)).paint_at(ui, Rect::from_center_size(rect.center(), vec2(24.0, 24.0)));
        if r.on_hover_text(word).clicked() {
            *open = !*open;
        }
        title(ui, text);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    fn at(y: f32, level: bool) -> Anchor {
        Anchor { button: Rect::from_min_size(pos2(8.0, y), vec2(36.0, 36.0)), left: 60.0, level }
    }

    #[test]
    fn a_card_is_centered_on_its_button_and_stays_in_the_window() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0));
        assert_eq!(top_of(at(282.0, false), 200.0, screen), 200.0);
        assert_eq!(top_of(at(20.0, false), 200.0, screen), 8.0);
        assert_eq!(top_of(at(560.0, false), 200.0, screen), 392.0);
        assert_eq!(top_of(at(282.0, true), 200.0, screen), 282.0);
        assert_eq!(top_of(at(282.0, false), 900.0, screen), 8.0, "taller than the window: from the top, scrolling");
    }
}
