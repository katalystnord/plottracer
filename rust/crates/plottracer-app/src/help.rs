//! Help (`panels/HelpMenu.tsx`, `HelpOverlay.tsx`): the card with the workflow and the keys, the bundled examples,
//! the Trace Challenge, the manual, and what this program is.

use crate::app::PlotTracerApp;
use crate::examples::EXAMPLES;
use crate::icons::Icon;
use crate::panel;
use crate::theme;
use crate::widgets::name;
use egui::text::{LayoutJob, TextFormat};
use egui::{vec2, Align, Color32, CornerRadius, FontId, Key, Layout, Margin, RichText, Sense, Ui};
use plottracer_engine::trace_challenge::{rounds_per_game, DEFAULT_GRADE_PLAN};

pub const MANUAL_URL: &str = "https://github.com/katalystnord/plottracer/blob/master/MANUAL.md";
const MANUAL_TIP: &str = "Open the full manual in your browser - every chart type, every export format, and what each tool refuses";

/// The app's version, from the one place it is written down.
pub fn version() -> String {
    let package: serde_json::Value = serde_json::from_str(include_str!("../../../../package.json")).unwrap_or_default();
    package["version"].as_str().unwrap_or(env!("CARGO_PKG_VERSION")).to_string()
}

/// The six steps, in the order they happen.
const WORKFLOW: [(&str, &str); 6] = [
    ("Open a figure", "An image, or a page from a PDF."),
    ("Pick the graph type", "XY, bar, pie, spider\u{2026} the type decides what a datum IS."),
    ("Calibrate", "Click the prompted points and type their known values."),
    ("Extract the data", "Pick a tool in Data extraction: place points by hand, or find a series by its colour."),
    ("Correct", "Drag, nudge, delete. Nothing is committed until you export."),
    ("Export", "CSV, XLSX, ODS, JSON, LaTeX, MATLAB, Python, R - or save the project."),
];

/// The rail's keys with the rail's own glyphs: match the picture, press the digit.
const TOOLS: [(&str, &str, Icon); 10] = [
    ("0", "Pan", Icon::Hand),
    ("1", "Edit image", Icon::ImageEdit),
    ("2", "Calibrate", Icon::PlacePoint),
    ("3", "Legend", Icon::Legend),
    ("4", "Data extraction", Icon::AutoTrace),
    ("5", "Select", Icon::SelectBox),
    ("6", "Error bars", Icon::ErrorBars),
    ("7", "Measure", Icon::Measure),
    ("8", "Curve fit", Icon::CurveFit),
    ("9", "Geometry", Icon::Geometry),
];

const EDITING: [(&str, &str); 6] = [
    ("\u{2191} \u{2193} \u{2190} \u{2192}", "Nudge the selection"),
    ("Shift + arrows", "Nudge coarsely"),
    ("Q / W", "Previous / next point"),
    ("Enter", "Accept the current step"),
    ("Esc", "Back out, or clear the selection"),
    ("Del", "Delete the active point"),
];

const DOCUMENT: [(&str, &str); 5] = [
    ("Ctrl + Z", "Undo"),
    ("Ctrl + Shift + Z", "Redo"),
    ("Ctrl + O / S", "Open / save project"),
    ("Ctrl + + / \u{2212}", "Zoom in / out"),
    ("Ctrl + 0 / 1", "Fit / actual size"),
];

const MOUSE: [(&str, &str); 3] = [("Wheel", "Zoom"), ("Ctrl + drag", "Pan (or middle-drag)"), ("Right-click", "Context menu")];

/// Text with **bold** runs.
pub(crate) fn runs(text: &str, size: f32, color: Color32, strong: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (i, part) in text.split("**").enumerate() {
        let (font, color) = if i % 2 == 1 { (theme::bold(size), strong) } else { (theme::font(size), color) };
        job.append(part, 0.0, TextFormat { font_id: font, color, line_height: Some(size * 1.45), ..Default::default() });
    }
    job
}

fn about() -> String {
    format!(
        "**PlotTracer** v{} - a desktop plot digitizer, distributed under AGPL-3.0. Several algorithms are clean-room \
         reimplementations of **Engauge Digitizer** ideas (GPL-2.0); the icon set derives from **Ketcher** by EPAM Systems \
         (Apache-2.0). Project files written by **WebPlotDigitizer** (AGPL-3.0) and **StarryDigitizer** (MIT) are read at \
         the file level. Text is read off figures with the **PP-OCRv6** models from **PaddleOCR** (Apache-2.0, converted to \
         ONNX) run by **ONNX Runtime** (MIT), both bundled so that reading a label needs no network. Developed by Katalyst \
         Nord AB, Stockholm.",
        version()
    )
}

fn manual_button(ui: &mut Ui) {
    let text = RichText::new("Manual \u{2197}").font(theme::bold(theme::REGULAR));
    if ui.add(egui::Button::new(text).fill(theme::BG_PANEL).corner_radius(theme::RADIUS).min_size(vec2(0.0, 32.0))).on_hover_text(MANUAL_TIP).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(MANUAL_URL));
        ui.close();
    }
}

enum Pick {
    Overlay,
    Example(&'static str),
    Challenge,
}

impl PlotTracerApp {
    pub(crate) fn help_menu(&mut self, ui: &mut Ui) {
        let pick = panel::top_bar_panel(ui, &mut self.icons, Icon::Help, "Help", "F1", 488.0, |ui, icons| {
            let mut pick = None;
            let first = egui::Button::new(RichText::new("How to use PlotTracer").font(theme::bold(theme::REGULAR)))
                .right_text(RichText::new("F1").size(theme::SMALL).color(theme::TEXT_LEGEND))
                .fill(theme::BG_PANEL)
                .stroke(theme::line(theme::BORDER))
                .corner_radius(theme::RADIUS)
                .min_size(vec2(ui.available_width(), 32.0));
            let r = ui.add(first).on_hover_text("The workflow and the keys, on one card");
            name(ui, &r, "How to use PlotTracer");
            if r.clicked() {
                pick = Some(Pick::Overlay);
            }
            panel::caption(ui, "Open example");
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let width = (ui.available_width() - 4.0) / 2.0;
            for pair in EXAMPLES.chunks(2) {
                let texts: Vec<_> = pair.iter().map(|e| ui.painter().layout(e.name.to_string(), theme::font(11.5), theme::TEXT, width - 38.0)).collect();
                let height = texts.iter().map(|t| t.size().y).fold(20.0, f32::max) + 8.0;
                ui.horizontal(|ui| {
                    for (e, text) in pair.iter().zip(texts) {
                        let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::click());
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, e.name));
                        if r.hovered() {
                            ui.painter().rect_filled(rect, theme::RADIUS, theme::BG_CANVAS);
                        }
                        let at = egui::Rect::from_min_size(rect.min + vec2(6.0, 4.0), vec2(20.0, 20.0));
                        icons.image(ui.ctx(), e.icon(), 20.0).tint(theme::TEXT_SECONDARY).paint_at(ui, at);
                        ui.painter().galley(rect.min + vec2(32.0, 5.0), text, theme::TEXT);
                        if r.on_hover_text(e.name).clicked() {
                            pick = Some(Pick::Example(e.id));
                        }
                    }
                });
            }
            panel::rule(ui);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 32.0), Layout::right_to_left(Align::Center), |ui| {
                manual_button(ui);
                let text = RichText::new("Take The Trace Challenge").font(theme::bold(theme::REGULAR)).color(theme::TEXT);
                let target = icons.image(ui.ctx(), Icon::Target, 16.0);
                let b = egui::Button::image_and_text(target, text).fill(theme::PRIMARY_CLICKED).stroke(theme::line(theme::PRIMARY)).corner_radius(theme::RADIUS);
                let tip = format!(
                    "Race the clock tracing {} pre-calibrated example figures by hand, scored against their true values",
                    rounds_per_game(&DEFAULT_GRADE_PLAN)
                );
                let r = ui.add(b.min_size(vec2(ui.available_width(), 32.0))).on_hover_text(tip);
                name(ui, &r, "Take The Trace Challenge");
                if r.clicked() {
                    pick = Some(Pick::Challenge);
                }
            });
            panel::rule(ui);
            ui.label(runs(&about(), theme::SMALL, theme::TEXT_SECONDARY, theme::TEXT_SECONDARY));
            if pick.is_some() {
                ui.close();
            }
            pick
        });
        match pick.flatten() {
            Some(Pick::Overlay) => self.help_open = true,
            Some(Pick::Example(id)) => self.w.request_example(id),
            Some(Pick::Challenge) => self.w.request_challenge(),
            None => {}
        }
    }

    /// F1's card: the workflow and the keys, in the middle of a job.
    pub(crate) fn help_overlay(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::F1)) {
            self.help_open = true;
        }
        if !self.help_open {
            return;
        }
        let icons = &mut self.icons;
        let frame = egui::Frame::new()
            .fill(theme::BG_PRIMARY)
            .stroke(theme::line(theme::BORDER))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin { left: 22, right: 22, top: 18, bottom: 16 })
            .shadow(egui::Shadow { offset: [0, 8], blur: 32, spread: 0, color: Color32::from_black_alpha(77) });
        let room = ctx.content_rect().size() - vec2(48.0, 48.0);
        let shown = egui::Modal::new(egui::Id::unique("help-overlay")).frame(frame).backdrop_color(Color32::from_black_alpha(89)).show(ctx, |ui| {
            let width = 860.0f32.min(room.x - 46.0);
            ui.set_width(width);
            ui.set_max_height(room.y - 36.0);
            egui::ScrollArea::vertical().max_height(room.y - 36.0).show(ui, |ui| {
                let mut close = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("How to use PlotTracer").font(theme::bold(17.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let r = ui.add(egui::Button::new(RichText::new("\u{2715}").size(16.0).color(theme::TEXT_LEGEND)).frame(false));
                        name(ui, &r, "Close");
                        close = r.clicked();
                    });
                });
                ui.add_space(8.0);
                let unit = (width - 44.0) / 3.1;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 22.0;
                    column(ui, unit * 1.25, |ui| {
                        heading(ui, "The workflow");
                        for (i, (step, detail)) in WORKFLOW.iter().enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(RichText::new(format!("{}.", i + 1)).size(12.5));
                                ui.add(egui::Label::new(runs(&format!("**{step}** - {detail}"), 12.5, theme::TEXT_SECONDARY, theme::TEXT)).wrap());
                            });
                            ui.add_space(5.0);
                        }
                    });
                    column(ui, unit * 0.85, |ui| {
                        heading(ui, "Tools");
                        for (key, what, icon) in TOOLS {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                key_cap(ui, key);
                                ui.add(icons.image(ui.ctx(), icon, 24.0).tint(theme::TEXT_SECONDARY));
                                ui.label(RichText::new(what).size(12.0).color(theme::TEXT_SECONDARY));
                            });
                        }
                        ui.add_space(14.0);
                        keys(ui, "Mouse", &MOUSE);
                    });
                    column(ui, unit, |ui| {
                        keys(ui, "While you work", &EDITING);
                        ui.add_space(14.0);
                        keys(ui, "Document & view", &DOCUMENT);
                    });
                });
                ui.add_space(8.0);
                panel::rule(ui);
                ui.horizontal(|ui| {
                    ui.label(runs("**F1** reopens this card. Hold **Alt** for key tips on the buttons.", 11.5, theme::TEXT_LEGEND, theme::TEXT_LEGEND));
                    ui.with_layout(Layout::right_to_left(Align::Center), manual_button);
                });
                close
            })
        });
        if shown.inner.inner || shown.should_close() {
            self.help_open = false;
        }
    }
}

fn column(ui: &mut Ui, width: f32, content: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 4.0;
        content(ui);
    });
}

fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).font(theme::bold(theme::SMALL)).color(theme::TEXT_LEGEND));
    ui.add_space(2.0);
}

fn key_cap(ui: &mut Ui, key: &str) {
    egui::Frame::new().fill(theme::BG_PANEL).stroke(theme::line(theme::BORDER)).corner_radius(CornerRadius::same(4)).inner_margin(Margin::symmetric(5, 1)).show(ui, |ui| {
        ui.label(RichText::new(key).font(FontId::monospace(11.0)));
    });
}

fn keys(ui: &mut Ui, title: &str, rows: &[(&str, &str)]) {
    heading(ui, title);
    let caps = rows.iter().map(|(key, _)| ui.painter().layout_no_wrap(key.to_string(), FontId::monospace(11.0), theme::TEXT).size().x + 12.0);
    let wide = caps.fold(0.0, f32::max);
    for (key, what) in rows {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            ui.allocate_ui_with_layout(vec2(wide, 20.0), Layout::left_to_right(Align::Min), |ui| {
                ui.set_min_width(wide);
                key_cap(ui, key);
            });
            ui.add(egui::Label::new(RichText::new(*what).size(12.0).color(theme::TEXT_SECONDARY)).wrap());
        });
    }
}
