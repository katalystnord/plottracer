//! The top bar: document actions on the left, view and undo on the right.

use crate::app::PlotTracerApp;
use crate::icons::{graph_type_icon, Icon, Icons};
use crate::widgets::{bar_button, tool_button, ToolButton};
use crate::workspace::{Confirm, Workspace};
use crate::theme;
use egui::{vec2, Align, Color32, Layout, Rect, Stroke, Ui};
use plottracer_engine::axes_type_configs::all_axes_type_configs;
use plottracer_engine::marks_visibility::marks_toggle_label;

impl PlotTracerApp {
    pub(crate) fn top_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let has_image = self.w.image.is_some();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let icons = &mut self.icons;
            let has_points = !self.w.session.get_data_points().is_empty();
            theme::group_frame().show(ui, |ui| {
                if bar_button(ui, icons, Icon::Delete, "", false, has_points, "Clear all points in the active series").clicked() {
                    self.w.confirm = Some(Confirm::ClearPoints);
                }
            });
            let mut open = false;
            theme::group_frame().show(ui, |ui| {
                open = bar_button(ui, icons, Icon::Image, "Open Image", false, true, "Open an image to digitize (or drag and drop one)").clicked();
            });
            theme::group_frame().show(ui, |ui| graph_type_picker(ui, icons, &mut self.w));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                theme::group_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let redo = ToolButton { icon: Icon::Redo, label: "Redo (Ctrl+Y or Ctrl+Shift+Z)", shortcut: "", pressed: false, refused: (!self.w.can_redo()).then_some("Nothing to redo"), foldout: false };
                    if tool_button(ui, icons, redo).clicked() {
                        self.w.redo();
                    }
                    let undo = ToolButton { icon: Icon::Undo, label: "Undo (Ctrl+Z)", shortcut: "", pressed: false, refused: (!self.w.can_undo()).then_some("Nothing to undo"), foldout: false };
                    if tool_button(ui, icons, undo).clicked() {
                        self.w.undo();
                    }
                });
                theme::group_frame().show(ui, |ui| {
                    let hidden = self.w.marks_hidden;
                    let label = format!("{} (H)", marks_toggle_label(hidden));
                    let marks = ToolButton {
                        icon: if hidden { Icon::MarksHidden } else { Icon::MarksVisible },
                        label: &label,
                        shortcut: "",
                        pressed: hidden,
                        refused: (!has_image).then_some("Open an image first"),
                        foldout: false,
                    };
                    if tool_button(ui, icons, marks).clicked() {
                        self.w.marks_hidden = !hidden;
                    }
                    ui.add_enabled_ui(has_image, |ui| {
                        ui.menu_button(format!("{}%", (self.w.view.scale * 100.0).round()), |ui| {
                            for (label, scale) in [("Zoom in", None), ("Zoom out", None), ("Fit", None), ("50%", Some(0.5)), ("100%", Some(1.0)), ("200%", Some(2.0)), ("400%", Some(4.0))] {
                                if ui.button(label).clicked() {
                                    match (label, scale) {
                                        ("Zoom in", _) => self.w.zoom(1.25),
                                        ("Zoom out", _) => self.w.zoom(0.8),
                                        (_, Some(s)) => self.w.zoom_to(s),
                                        _ => self.w.fit(),
                                    }
                                    ui.close();
                                }
                            }
                        });
                    });
                });
            });
            if open {
                self.pick_image(&ctx);
            }
        });
    }
}

fn graph_type_picker(ui: &mut Ui, icons: &mut Icons, w: &mut Workspace) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(8.0);
        ui.label("Graph type");
        let label = w.session.get_config().label;
        let r = bar_button(ui, icons, graph_type_icon(&w.config_id), label, true, true, "Choose the graph type");
        let mut pick = None;
        egui::Popup::menu(&r).show(|ui| {
            egui::Grid::new("types").num_columns(3).spacing(vec2(6.0, 6.0)).show(ui, |ui| {
                for (n, c) in all_axes_type_configs().iter().enumerate() {
                    let on = c.id == w.config_id;
                    let (rect, card) = ui.allocate_exact_size(vec2(108.0, 56.0), egui::Sense::click());
                    card.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, c.label));
                    let ink = if on { Color32::WHITE } else { theme::TEXT };
                    let edge = if on || card.hovered() { theme::PRIMARY } else { theme::BORDER };
                    ui.painter().rect(rect, theme::RADIUS, if on { theme::PRIMARY_CLICKED } else { theme::BG_PRIMARY }, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
                    let at = Rect::from_center_size(rect.center_top() + vec2(0.0, 19.0), vec2(22.0, 22.0));
                    icons.image(ui.ctx(), graph_type_icon(c.id), 22.0).tint(ink).paint_at(ui, at);
                    ui.painter().text(rect.center_bottom() - vec2(0.0, 8.0), egui::Align2::CENTER_BOTTOM, c.label, theme::font(11.0), ink);
                    if card.clicked() {
                        pick = Some(c.id);
                    }
                    if n % 3 == 2 {
                        ui.end_row();
                    }
                }
            });
        });
        if let Some(id) = pick {
            w.request_type(id);
        }
    });
}
