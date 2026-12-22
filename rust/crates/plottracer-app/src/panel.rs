//! A panel dropping down from a top bar button (`FloatingPanel.tsx`): Grid Removal, Settings, Help. It stays open
//! while it is used, and closes on a press outside it, on Escape, or when what is pressed in it says so.

use crate::icons::{Icon, Icons};
use crate::theme;
use crate::widgets::bar_button;
use egui::{Margin, Popup, PopupCloseBehavior, RichText, Ui};

/// The button and its panel. What `content` returns while the panel is open; the flag it is handed closes it.
/// The button is an icon alone, named by its hover.
pub fn top_bar_panel<R>(ui: &mut Ui, icons: &mut Icons, icon: Icon, label: &str, shortcut: &str, width: f32, content: impl FnOnce(&mut Ui, &mut Icons) -> R) -> Option<R> {
    let tip = if shortcut.is_empty() { label.to_string() } else { format!("{label} ({shortcut})") };
    let r = bar_button(ui, icons, icon, "", true, true, &tip);
    under(&r, width, |ui| content(ui, icons))
}

/// The panel under a button, open while the button says so.
pub fn under<R>(button: &egui::Response, width: f32, content: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    let popup = Popup::from_toggle_button_response(button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(2.0)
        // the web app blurs what is behind its panels; without that they are read more easily when hardly anything shows through
        .frame(theme::floating_card(true).fill(egui::Color32::from_white_alpha(248)).inner_margin(Margin::symmetric(14, 10)));
    let room = button.ctx.content_rect().bottom() - button.rect.bottom() - 40.0;
    popup
        .show(|ui| {
            ui.set_width(width - 28.0);
            ui.set_max_height(room.max(80.0));
            egui::ScrollArea::vertical().max_height(room.max(80.0)).auto_shrink([false, true]).show(ui, |ui| content(ui)).inner
        })
        .map(|r| r.inner)
}

/// A group's name.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(text.to_uppercase()).font(theme::bold(theme::SMALL)).color(theme::TEXT_LEGEND));
}

/// A hairline between groups.
pub fn rule(ui: &mut Ui) {
    crate::card::divider(ui);
}
