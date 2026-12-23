//! What stands over the figure without being drawn on it: the right-click menu and the banner of an armed gesture.

use crate::app::PlotTracerApp;
use crate::canvas_ui::{Menu, MenuItem};
use crate::theme;
use crate::workspace::{point_index, Confirm, Workspace};
use egui::{vec2, Align2, Color32, Context, Id, Margin, Order, Rect, RichText, Shadow};
use plottracer_engine::axes_type_configs::{OutputPanel, TupleMembers};
use plottracer_engine::canvas_overlays::PointRole;
use plottracer_engine::spreadsheet_model::edits_values_in_table;

/// Right click on the bare figure.
pub fn view_menu() -> Vec<MenuItem> {
    vec![MenuItem::new("Fit to view", Workspace::fit), MenuItem::new("Reset zoom (100%)", |w| w.zoom_to(1.0))]
}

/// Right click on one of the active series' points; nothing for any other mark.
pub fn point_menu(w: &Workspace, id: &str) -> Vec<MenuItem> {
    let Some(i) = point_index(id) else { return Vec::new() };
    let c = w.session.get_config();
    let mut items = vec![MenuItem::new("Set as active", move |w| {
        w.active_point = Some(i);
        w.canvas.picked = Some(i);
    })];
    let panel = c.output_panel.map(OutputPanel::as_str);
    let derived = w.session.get_data_point_roles().get(i).copied().flatten() == Some(PointRole::Interpolated);
    if edits_values_in_table(c.axes_kind.as_str(), panel, w.session.has_slots()) && !derived {
        items.push(MenuItem::new("Edit value\u{2026}", move |w| {
            w.active_point = Some(i);
            w.canvas.edit_value = Some(i);
        }));
    }
    let whole = w.session.has_slots() && c.tuple_members != Some(TupleMembers::Independent);
    items.push(MenuItem::new(if whole { format!("Delete {}", w.session.tuple_noun()) } else { "Delete point".into() }, move |w| w.remove_point(i)));
    let infos = w.session.get_dataset_infos();
    if let (true, Some(active)) = (infos.len() > 1, infos.iter().find(|d| d.active)) {
        let index = active.index;
        items.push(MenuItem::Divider);
        items.push(MenuItem::new(format!("Delete series \u{201c}{}\u{201d}", active.name), move |w| w.request_delete_series(index)));
    }
    items
}

impl PlotTracerApp {
    pub(crate) fn canvas_menu(&mut self, ctx: &Context) {
        let Some(menu) = &self.w.canvas.menu else { return };
        let mut run = None;
        let shown = egui::Area::new(Id::unique("canvas-menu")).order(Order::Foreground).fixed_pos(menu.at).show(ctx, |ui| {
            let frame = egui::Frame::new().fill(theme::BG_PRIMARY).corner_radius(4).inner_margin(Margin::symmetric(0, 8)).shadow(Shadow { offset: [0, 5], blur: 10, spread: 0, color: Color32::from_black_alpha(60) });
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_min_width(112.0);
                let wide = menu.items.iter().filter_map(|i| if let MenuItem::Do { label, .. } = i { Some(label) } else { None });
                let width = wide.map(|l| ui.painter().layout_no_wrap(l.clone(), theme::font(16.0), theme::TEXT).size().x + 32.0).fold(112.0, f32::max);
                for (n, item) in menu.items.iter().enumerate() {
                    match item {
                        MenuItem::Divider => {
                            let (r, _) = ui.allocate_exact_size(vec2(width, 17.0), egui::Sense::hover());
                            ui.painter().hline(r.x_range(), r.center().y, theme::line(theme::BORDER));
                        }
                        MenuItem::Do { label, enabled, .. } => {
                            let (r, b) = ui.allocate_exact_size(vec2(width, 36.0), if *enabled { egui::Sense::click() } else { egui::Sense::hover() });
                            b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, *enabled, label));
                            if *enabled && (b.hovered() || b.has_focus()) {
                                ui.painter().rect_filled(r, 0.0, theme::BG_CANVAS);
                            }
                            let ink = if *enabled { theme::TEXT } else { theme::TEXT.gamma_multiply(0.4) };
                            ui.painter().text(r.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, label, theme::font(16.0), ink);
                            if b.clicked() {
                                run = Some(n);
                            }
                        }
                    }
                }
            });
        });
        let outside = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()).is_some_and(|p| !shown.response.rect.contains(p));
        let left = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))));
        let fresh = self.w.canvas.menu.as_mut().is_some_and(|m| std::mem::take(&mut m.fresh));
        if let Some(n) = run {
            if let Some(MenuItem::Do { run, .. }) = self.w.canvas.menu.take().and_then(|Menu { mut items, .. }| (n < items.len()).then(|| items.swap_remove(n))) {
                run(&mut self.w);
            }
        } else if !fresh && (outside || left) {
            self.w.canvas.menu = None;
        }
    }

    /// What an armed gesture is waiting for, with its way out. The figure takes every press but the Cancel's.
    pub(crate) fn gesture_banner(&mut self, ctx: &Context, canvas: Rect) {
        let Some((text, cancel)) = crate::canvas::armed_hint(&self.w).filter(|_| self.w.confirm.is_none()) else { return };
        let id = Id::unique("gesture-banner");
        let button = ctx.data(|d| d.get_temp::<Rect>(id));
        let over = ctx.input(|i| if i.pointer.any_down() { i.pointer.press_origin() } else { i.pointer.latest_pos() }).zip(button).is_some_and(|(p, b)| b.contains(p));
        let mut out = false;
        egui::Area::new(id).order(Order::Middle).interactable(over).pivot(Align2::CENTER_BOTTOM).fixed_pos(canvas.center_bottom() - vec2(0.0, 10.0)).show(ctx, |ui| {
            let shadow = Shadow { offset: [0, 2], blur: 6, spread: 0, color: Color32::from_black_alpha(64) };
            egui::Frame::new().fill(theme::PRIMARY).corner_radius(6).inner_margin(Margin::symmetric(12, 6)).shadow(shadow).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.add(egui::Label::new(RichText::new(text).size(theme::SMALL).color(Color32::WHITE)).extend());
                    let b = egui::Button::new(RichText::new("Cancel").size(13.0).color(Color32::WHITE)).fill(Color32::TRANSPARENT).stroke(theme::line(Color32::from_white_alpha(153))).corner_radius(4);
                    let b = ui.add(b);
                    ui.ctx().data_mut(|d| d.insert_temp(id, b.rect));
                    out = b.clicked();
                });
            });
        });
        if out {
            cancel(&mut self.w);
        }
    }

    /// Nothing under a question may be pressed by a key either.
    pub(crate) fn is_asking(&self) -> bool {
        // the help card, the names read and the picker stand over the figure too, and close on their own Escape
        !matches!(self.w.confirm, None::<Confirm>) || self.help_open || self.w.calib.checking.is_some() || self.w.documents.picker.is_some()
    }
}
