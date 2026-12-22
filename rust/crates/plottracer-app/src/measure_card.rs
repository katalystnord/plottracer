//! The ruler on screen: its strip of instruments beside the rail (`MeasureCard.tsx`), the recorded measurements in
//! the sidebar (`panels/MeasurementsCard.tsx`), and what is drawn on the figure.

use crate::app::PlotTracerApp;
use crate::canvas_ui::MenuItem;
use crate::card::{self, CardLook};
use crate::icons::{Icon, Icons};
use crate::measures::MeasureReference;
use crate::overlays::{Grip, LineMark, Mark, Overlay, Px, Radius, TextMark};
use crate::rail::RailTool;
use crate::theme;
use crate::sidebar::heading;
use crate::widgets::name;
use crate::workspace::Workspace;
use egui::{vec2, Align, Align2, Color32, Key, Layout, Margin, RichText, Sense, Stroke, TextEdit, Ui};
use plottracer_core::model::measurement_values::{Point2D, RecordedMeasureTool};
use plottracer_engine::canvas_overlays::{CanvasMarker, MarkerKind};
use plottracer_engine::tool_mode::ToolMode;

use RecordedMeasureTool as T;

const TOOLS: [(T, Icon, &str); 5] = [
    (T::Distance, Icon::MeasureDistance, "Distance - Click point A, then point B."),
    (T::Angle, Icon::MeasureAngle, "Angle - Click the vertex, then the two arms."),
    (T::Area, Icon::MeasureArea, "Area - Click the polygon corners, then Finish (or Enter) to close."),
    (T::Slope, Icon::MeasureSlope, "Slope - Click two points \u{2192} slope of the line in the axes' units."),
    // the app's one eyedropper: the same picture for the same act everywhere
    (T::Color, Icon::Eyedropper, "Colour - Click a pixel to read its colour - and its value, where a colour key is calibrated."),
];
const SET_SCALE: &str = "Set scale - click two points a known distance apart, then type the real distance + unit.";

fn tool_icon(t: T) -> Icon {
    TOOLS.iter().find(|(id, ..)| *id == t).map_or(Icon::Measure, |(_, i, _)| *i)
}

fn instrument(ui: &mut Ui, icons: &mut Icons, icon: Icon, on: bool, tip: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    let label = tip.split(" - ").next().unwrap_or(tip);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    let (fill, ink) = if on { (theme::PRIMARY_CLICKED, theme::BG_PRIMARY) } else { (theme::BG_PRIMARY, theme::ICON) };
    let edge = if on || r.hovered() { theme::PRIMARY } else { theme::BORDER };
    ui.painter().rect(rect, theme::RADIUS, fill, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    icons.image(ui.ctx(), icon, 18.0).tint(ink).paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(18.0, 18.0)));
    r.on_hover_text(tip).clicked()
}

/// A small icon without a frame, darker under the pointer.
fn quiet_icon(ui: &mut Ui, icons: &mut Icons, icon: Icon, tip: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(17.0, 17.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    let ink = if r.hovered() { theme::TEXT } else { theme::TEXT_LEGEND };
    icons.image(ui.ctx(), icon, 13.0).tint(ink).paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(13.0, 13.0)));
    r.on_hover_text(tip).clicked()
}

fn small_button(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Button::new(RichText::new(label).size(theme::SMALL)).small()).clicked()
}

/// A step the instrument is in the middle of, under its strip.
fn step(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(theme::BG_CANVAS).corner_radius(theme::RADIUS).inner_margin(Margin::symmetric(6, 4)).show(ui, |ui| {
        ui.style_mut().override_font_id = Some(theme::font(theme::SMALL));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            content(ui);
        });
    });
}

impl PlotTracerApp {
    pub(crate) fn measure_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::Measure) else { return };
        let (w, icons) = (&mut self.w, &mut self.icons);
        card::show(ctx, "measure", at, CardLook { width: 0.0, margin: Margin::same(4), gap: 4.0, ..Default::default() }, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (tool, icon, tip) in TOOLS {
                    if instrument(ui, icons, icon, w.ruler.tool == tool && !w.ruler.setting_scale, tip) {
                        w.select_measure_tool(tool);
                    }
                }
                if instrument(ui, icons, Icon::SetScale, w.ruler.setting_scale, SET_SCALE) {
                    w.start_set_scale();
                }
            });
            if let Some(distance) = w.ruler.scale_px {
                step(ui, |ui| {
                    ui.label(format!("{} px =", distance.round()));
                    let value = ui.add(TextEdit::singleline(&mut w.ruler.scale_value).hint_text("value").desired_width(48.0));
                    name(ui, &value, "Scale value");
                    if std::mem::take(&mut w.ruler.focus_scale) {
                        value.request_focus();
                    }
                    let unit = ui.add(TextEdit::singleline(&mut w.ruler.scale_unit).hint_text("unit").desired_width(38.0));
                    name(ui, &unit, "Scale unit");
                    let entered = (value.lost_focus() || unit.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
                    if small_button(ui, "Set", true) || entered {
                        w.confirm_set_scale();
                    }
                    if quiet_icon(ui, icons, Icon::Cross, "Cancel") {
                        w.ruler.abandon();
                    }
                });
            }
            let corners = w.ruler.pending.len();
            if w.ruler.tool == T::Area && !w.ruler.setting_scale && corners > 0 {
                step(ui, |ui| {
                    ui.label("Polygon:");
                    ui.label(RichText::new(corners.to_string()).font(theme::bold(theme::SMALL)));
                    ui.label(if corners == 1 { "point" } else { "points" });
                    ui.add_space(12.0);
                    if small_button(ui, "Finish", corners >= 3) {
                        w.finish_area();
                    }
                    if quiet_icon(ui, icons, Icon::Cross, "Cancel") {
                        w.ruler.abandon();
                    }
                });
            }
        });
    }

    /// What was measured: shown while the ruler is out, even with nothing recorded yet, and after.
    pub(crate) fn measurements_section(&mut self, ui: &mut Ui) {
        if self.w.mode != ToolMode::Measure && self.w.measures.is_empty() {
            return;
        }
        let (w, icons) = (&mut self.w, &mut self.icons);
        let views = w.measure_views();
        heading(ui, "Measurements");
        let small = |t: &str| RichText::new(t).size(theme::SMALL);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // what it reads against in bold, or why there is nothing to read against
            let (said, against) = match w.measure_reference() {
                MeasureReference::Chart => ("Ref: ", "chart axes".to_string()),
                MeasureReference::Scale(s) => ("Scale: ", s),
                MeasureReference::Degrees => ("Measured in ", "degrees".to_string()),
                MeasureReference::ColorKey => ("Read against the ", "colour key".to_string()),
                MeasureReference::ColorOnly => ("Colour only (no colour key calibrated)", String::new()),
                MeasureReference::NoScale => ("Pixels - set a scale for a real length", String::new()),
                MeasureReference::NoXyAxes => ("Pixels - a slope reads against calibrated XY axes", String::new()),
            };
            let ink = if against.is_empty() { theme::TEXT_LEGEND } else { theme::TEXT_SECONDARY };
            ui.label(crate::help::runs(&format!("{said}**{against}**"), theme::SMALL, ink, ink));
            if !views.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link(small("Copy all")).on_hover_text("Copy all as text").clicked() {
                        ui.ctx().copy_text(views.iter().map(|v| v.text()).collect::<Vec<_>>().join("\n"));
                    }
                });
            }
        });
        if views.is_empty() {
            ui.label(small("No measurements yet.").color(theme::TEXT_LEGEND));
            return;
        }
        let mut delete = None;
        ui.spacing_mut().item_spacing.y = 3.0;
        for v in &views {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add(icons.image(ui.ctx(), tool_icon(v.tool), 18.0).tint(theme::ICON));
                if let Some(c) = v.swatch {
                    let (rect, r) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                    ui.painter().rect(rect, 2.0, theme::rgb(c), Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
                    r.on_hover_text(format!("rgb({}, {}, {})", c[0], c[1], c[2]));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if quiet_icon(ui, icons, Icon::Cross, "Delete") {
                        delete = Some(v.id.clone());
                    }
                    if quiet_icon(ui, icons, Icon::Copy, "Copy value") {
                        ui.ctx().copy_text(v.text());
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let mut text = format!("**{}**", v.value);
                        if let Some(n) = &v.note {
                            text.push_str(&format!(" \u{b7} {n}"));
                        }
                        ui.add(egui::Label::new(crate::help::runs(&text, theme::SMALL, theme::TEXT_LEGEND, theme::TEXT)).truncate());
                    });
                });
            });
            card::divider(ui);
        }
        if let Some(id) = delete {
            w.delete_measurement(&id);
        }
    }
}

const INK: Color32 = Color32::from_rgb(0xe8, 0x91, 0x2d);

fn px(p: Point2D) -> Px {
    (p.x, p.y)
}

/// A grip's id: the measurement and which of its points.
fn vertex_of(id: &str) -> Option<(&str, usize)> {
    let (m, v) = id.strip_prefix("measure:")?.rsplit_once(':')?;
    Some((m, v.parse().ok()?))
}

/// The measurements over the figure, and the one being placed.
pub fn measure_layer(w: &Workspace, o: &mut Overlay) {
    let measuring = w.mode == ToolMode::Measure;
    let dot = |o: &mut Overlay, at| o.push(Mark::Circle { at, radius: Radius::Screen(3.5), stroke: Stroke::NONE, dashed: false, fill: Some(INK) });
    for m in &w.measures.list {
        if m.points.len() > 1 {
            let mut l = LineMark::new(m.points.iter().map(|&p| px(p)).collect()).color(INK).width(2.0);
            l.closed = m.closed;
            o.push(Mark::Line(l));
        }
        for (i, &p) in m.points.iter().enumerate() {
            if measuring && w.ruler.active.as_ref().is_some_and(|(id, v)| *id == m.id && *v == i) {
                o.push(Mark::Circle { at: px(p), radius: Radius::Screen(7.0), stroke: Stroke::new(2.5, theme::PRIMARY), dashed: false, fill: None });
            }
            dot(o, px(p));
            if measuring {
                let mut marker = CanvasMarker::new(format!("measure:{}:{i}", m.id), p.x, p.y, String::new(), "#e8912d".into());
                // drawn above; here it only takes the click
                marker.kind = Some(MarkerKind::Cap);
                let mut g = Grip::new(marker, |_, _, _, _| {}).clicked(|w, id, _| {
                    if let Some((m, v)) = vertex_of(id) {
                        w.select_measure_vertex(m, v);
                    }
                });
                g.reach = Some(9.0);
                g.on.menu = Some(|_, id| {
                    let of = vertex_of(id).map(|(m, _)| m.to_string());
                    of.into_iter().map(|m| MenuItem::new("Delete measurement", move |w: &mut Workspace| w.delete_measurement(&m))).collect()
                });
                o.push(Mark::Grip(g));
            }
        }
        o.push(Mark::Text(TextMark { at: px(m.label_at), offset: vec2(8.0, -18.0), align: Align2::LEFT_TOP, text: w.measure_view(m).value, color: INK, bold: true }));
    }
    if !measuring {
        return;
    }
    let pending = &w.ruler.pending;
    if pending.len() > 1 {
        o.push(Mark::Line(LineMark::new(pending.iter().map(|&p| px(p)).collect()).color(INK).width(2.0)));
    }
    if let (Some(&last), Some(to)) = (pending.last(), w.canvas.hover) {
        o.push(Mark::Line(LineMark::new(vec![px(last), to]).color(INK).width(1.5).dash(5.0, 4.0)));
    }
    for &p in pending {
        dot(o, px(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grip_names_its_measurement_and_point() {
        assert_eq!(vertex_of("measure:meas-3:12"), Some(("meas-3", 12)));
        assert_eq!(vertex_of("point-3"), None);
    }

    #[test]
    fn every_instrument_has_its_own_picture() {
        let icons: std::collections::HashSet<_> = TOOLS.iter().map(|t| format!("{:?}", t.1)).collect();
        assert_eq!(icons.len(), TOOLS.len());
    }
}
