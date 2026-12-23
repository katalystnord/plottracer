//! The top bar: document actions on the left, view and undo on the right.

use crate::app::PlotTracerApp;
use crate::icons::{graph_type_icon, Icon, Icons};
use crate::keys::{bar_tip, redo_shortcut, shortcut};
use crate::widgets::{bar_button, tool_button, ToolButton};
use crate::workspace::{Confirm, Workspace};
use crate::theme;
use egui::{vec2, Color32, Id, Rect, Stroke, Ui};
use plottracer_engine::axes_type_configs::all_axes_type_configs;
use plottracer_engine::marks_visibility::marks_toggle_label;

/// Buttons that belong together, on one ground. All as tall as the icon buttons, so that they stand on one line.
fn group(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    theme::group_frame().show(ui, |ui| {
        ui.set_min_height(36.0);
        ui.horizontal_centered(add);
    });
}

impl PlotTracerApp {
    pub(crate) fn top_bar(&mut self, ui: &mut Ui) {
        // in a narrow window the groups that find no room go to a row of their own, by the widths they had a frame ago
        const GAP: f32 = 4.0;
        let memory = Id::unique("top-bar-widths");
        let was = ui.data(|d| d.get_temp::<[f32; PARTS]>(memory)).unwrap_or_default();
        let rows = rows(&was, ui.available_width(), GAP);
        let mut now = was;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            for row in rows {
                ui.horizontal(|ui| {
                    // the row's height first, or what is placed early is centered on less than the rest
                    ui.set_min_height(40.0);
                    for &part in &row {
                        if part == VIEW_PART {
                            // the view's groups stand at the right end of the row they start on
                            let right: f32 = row.iter().filter(|p| **p >= VIEW_PART).map(|p| was[*p] + GAP).sum();
                            ui.add_space((ui.available_width() - right + GAP).max(0.0));
                        }
                        let from = ui.cursor().left();
                        match part {
                            VIEW_PART => self.view_group(ui),
                            UNDO_PART => self.undo_group(ui),
                            HELP_PART => group(ui, |ui| {
                                self.settings_menu(ui);
                                self.help_menu(ui);
                            }),
                            _ => self.document_part(ui, part),
                        }
                        now[part] = ui.min_rect().right() - from;
                    }
                });
            }
        });
        if now.iter().zip(&was).any(|(a, b)| (a - b).abs() > 0.5) {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|d| d.insert_temp(memory, now));
    }

    /// What is done to the document: the groups on the left, by their place.
    fn document_part(&mut self, ui: &mut Ui, part: usize) {
        let icons = &mut self.icons;
        match part {
            0 => {
                let has_points = !self.w.session.get_data_points().is_empty();
                group(ui, |ui| {
                    if bar_button(ui, icons, Icon::Delete, "", false, has_points, "Clear all points in the active series").clicked() {
                        self.w.confirm = Some(Confirm::ClearPoints);
                    }
                });
            }
            1 => {
                let mut open = false;
                group(ui, |ui| {
                    let b = bar_button(ui, icons, Icon::Image, "Open Image", false, true, "Open an image or PDF to digitize - PNG, JPG, GIF, BMP, WEBP, SVG, PDF (or drag-and-drop / paste one)");
                    bar_tip(ui.ctx(), b.rect, &shortcut("O", false), true);
                    open = b.clicked();
                });
                if open {
                    self.w.ask_for(crate::documents::Wanted::PickImage);
                }
            }
            2 => group(ui, |ui| graph_type_picker(ui, icons, &mut self.w)),
            3 => group(ui, |ui| self.project_group(ui)),
            4 => group(ui, |ui| self.export_group(ui)),
            _ => group(ui, |ui| self.grid_removal_menu(ui)),
        }
    }

    fn undo_group(&mut self, ui: &mut Ui) {
        let icons = &mut self.icons;
        group(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let undo = ToolButton { icon: Icon::Undo, label: "Undo (Ctrl+Z)", shortcut: "", pressed: false, refused: (!self.w.can_undo()).then_some("Nothing to undo"), foldout: false };
            let b = tool_button(ui, icons, undo);
            bar_tip(ui.ctx(), b.rect, &shortcut("Z", false), self.w.can_undo());
            if b.clicked() {
                self.w.undo();
            }
            let redo = ToolButton { icon: Icon::Redo, label: "Redo (Ctrl+Y or Ctrl+Shift+Z)", shortcut: "", pressed: false, refused: (!self.w.can_redo()).then_some("Nothing to redo"), foldout: false };
            let b = tool_button(ui, icons, redo);
            bar_tip(ui.ctx(), b.rect, &redo_shortcut(), self.w.can_redo());
            if b.clicked() {
                self.w.redo();
            }
        });
    }

    /// The zoom, and the marks shown or hidden.
    fn view_group(&mut self, ui: &mut Ui) {
        let icons = &mut self.icons;
        group(ui, |ui| {
            crate::zoom_control::show(ui, icons, &mut self.w);
            let hidden = self.w.marks_hidden;
            let label = format!("{} (H)", marks_toggle_label(hidden));
            let marks = ToolButton {
                icon: if hidden { Icon::MarksHidden } else { Icon::MarksVisible },
                label: &label,
                shortcut: "",
                pressed: hidden,
                refused: self.w.image.is_none().then_some("Open an image first"),
                foldout: false,
            };
            let b = tool_button(ui, icons, marks);
            bar_tip(ui.ctx(), b.rect, &shortcut("H", false), true);
            if b.clicked() {
                self.w.marks_hidden = !hidden;
            }
        });
    }
}

const VIEW_PART: usize = 6;
const UNDO_PART: usize = 7;
const HELP_PART: usize = 8;
const PARTS: usize = 9;

/// Which parts stand on which row.
fn rows(widths: &[f32; PARTS], room: f32, gap: f32) -> Vec<Vec<usize>> {
    let mut rows = vec![Vec::new()];
    let mut used = 0.0;
    for (part, w) in widths.iter().enumerate() {
        if used > 0.0 && used + w > room {
            rows.push(Vec::new());
            used = 0.0;
        }
        rows.last_mut().expect("there is always a row").push(part);
        used += w + gap;
    }
    rows
}

fn graph_type_picker(ui: &mut Ui, icons: &mut Icons, w: &mut Workspace) {
    ui.spacing_mut().item_spacing.x = 6.0;
    ui.add_space(8.0);
    ui.label("Graph type");
    let label = w.session.get_config().label;
    let r = bar_button(ui, icons, graph_type_icon(&w.config_id), label, true, true, "Choose the graph type");
    let mut pick = None;
    egui::Popup::menu(&r).show(|ui| {
        egui::Grid::new("types").num_columns(3).spacing(vec2(6.0, 6.0)).show(ui, |ui| {
            let types = all_axes_type_configs();
            let suggested = w.suggestion.shown.as_deref();
            for (n, c) in types.iter().enumerate() {
                let on = c.id == w.config_id;
                let offered = suggested == Some(c.id);
                // the cards of a row are of one height: a name on two lines or a note under it sets it
                let name = |label: &str, ink| {
                    let mut job = egui::text::LayoutJob::simple(label.to_string(), theme::font(11.0), ink, 98.0);
                    job.halign = egui::Align::Center;
                    ui.painter().layout_job(job)
                };
                let height = |t: &plottracer_engine::axes_type_configs::AxesTypeConfig| {
                    43.0 + 13.0 * name(t.label, theme::TEXT).rows.len() as f32 + if suggested == Some(t.id) { 14.0 } else { 0.0 }
                };
                let tall = types.iter().skip(n / 3 * 3).take(3).map(height).fold(0.0, f32::max);
                let ink = if on { Color32::WHITE } else { theme::TEXT };
                let words = name(c.label, ink);
                let (rect, card) = ui.allocate_exact_size(vec2(108.0, tall), egui::Sense::click());
                card.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, c.label));
                let edge = if offered { theme::SUGGESTED } else if on || card.hovered() { theme::PRIMARY } else { theme::BORDER };
                ui.painter().rect(rect, theme::RADIUS, if on { theme::PRIMARY_CLICKED } else { theme::BG_PRIMARY }, Stroke::new(if offered { 2.0 } else { 1.0 }, edge), egui::StrokeKind::Inside);
                let at = Rect::from_center_size(rect.center_top() + vec2(0.0, 19.0), vec2(22.0, 22.0));
                icons.image(ui.ctx(), graph_type_icon(c.id), 22.0).tint(ink).paint_at(ui, at);
                let under = 35.0 + 13.0 * words.rows.len() as f32;
                ui.painter().galley(rect.center_top() + vec2(0.0, under - words.size().y), words, ink);
                if offered {
                    let ink = if on { Color32::WHITE } else { theme::SUGGESTED };
                    ui.painter().text(rect.center_top() + vec2(0.0, under + 15.0), egui::Align2::CENTER_BOTTOM, "Suggested", theme::bold(10.0), ink);
                }
                let card = card.on_hover_text(if offered { format!("{}: suggested from the captured figure", c.label) } else { c.label.to_string() });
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_without_room_starts_a_row_of_its_own() {
        let w = [40.0, 100.0, 200.0, 200.0, 100.0, 150.0, 120.0, 80.0, 100.0];
        assert_eq!(rows(&w, 1200.0, 4.0), [vec![0, 1, 2, 3, 4, 5, 6, 7, 8]]);
        assert_eq!(rows(&w, 1000.0, 4.0), [vec![0, 1, 2, 3, 4, 5, 6], vec![7, 8]]);
        assert_eq!(rows(&w, 700.0, 4.0), [vec![0, 1, 2, 3, 4], vec![5, 6, 7, 8]]);
        assert_eq!(rows(&[900.0; PARTS], 700.0, 4.0).len(), PARTS, "each has a row, however narrow the window");
    }
}
