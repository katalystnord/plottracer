//! The Data extraction card (`DataExtractionCard.tsx`): the series the tools record into and the ways to get points on
//! top; how the picked tool reads, and what it said, below. A tool the graph type has no use for is greyed in its place.

use crate::app::PlotTracerApp;
use crate::card::{self, small, CardLook};
use crate::extraction::RunKind;
use crate::icons::Icon;
use crate::overlays::{Gesture, GestureKind, LineMark, Mark, Overlay};
use crate::rail::RailTool;
use crate::series_panel::field;
use crate::theme;
use crate::widgets::{auto_button, automatic, name, warning_line, wide_button};
use crate::workspace::Workspace;
use egui::{vec2, Button, Color32, DragValue, Id, Margin, RichText, Sense, Stroke, StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui};
use plottracer_core::algorithms::color_filter::{color_filter, mask_to_rgba, ColorFilterMode};
use plottracer_core::algorithms::grid_removal::hex_to_rgb;
use plottracer_engine::axes_type_configs::{option_bool, AutoExtractKind};
use plottracer_engine::canvas_click_route::EyedropperTarget;
use plottracer_engine::color_trace_report::{format_count, swatch_hold_back_offer};
use plottracer_engine::data_area::DataArea;
use plottracer_engine::tool_mode::{data_extraction_label, data_extraction_tool_greyed, find_lines_kind, FindLinesKind, ToolMode};

/// Bright magenta over the pixels a trace would take: no scientific figure's own color.
const PREVIEW: [u8; 4] = [255, 0, 200, 150];

/// The pixels the color and tolerance match now, laid over the figure while Colour trace is picked.
pub struct Preview {
    of: (u64, u64, String, u64),
    texture: TextureHandle,
    width: usize,
    height: usize,
    count: usize,
}

/// The little crop of the figure where the color was picked.
pub struct Crop {
    of: (u64, u64, u64),
    texture: TextureHandle,
}

#[derive(Default)]
pub struct Pictures {
    preview: Option<Preview>,
    crop: Option<Crop>,
}

/// A small button of the card, filled teal while it is the picked one; greyed in its place with the reason on hover.
pub(crate) fn pick_button(ui: &mut Ui, width: f32, label: &str, on: bool, refused: Option<&str>) -> egui::Response {
    let ink = if on { Color32::WHITE } else { theme::TEXT };
    let mut b = crate::widgets::quiet(Button::new(RichText::new(label).size(theme::SMALL).color(ink))).wrap_mode(egui::TextWrapMode::Extend);
    if on {
        b = b.fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY));
    }
    let r = wide_button(ui, refused.is_none(), vec2(width, 24.0), b);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, refused.is_none(), on, label));
    match refused {
        Some(why) => r.on_disabled_hover_text(why),
        None => r,
    }
}

/// The button that runs the tool in hand: the one with weight on the card.
fn run_button(ui: &mut Ui, label: &str) -> egui::Response {
    let text = RichText::new(label).font(theme::bold(theme::REGULAR)).color(Color32::WHITE);
    ui.add(Button::new(text).fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY)).corner_radius(theme::RADIUS).min_size(vec2(70.0, 24.0)))
}

fn swatch(ui: &mut Ui, side: f32, color: Option<Color32>) {
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    ui.painter().rect(rect, if side > 12.0 { 4.0 } else { 2.0 }, color.unwrap_or(Color32::TRANSPARENT), if side > 12.0 { theme::line(theme::BORDER) } else { Stroke::NONE }, StrokeKind::Inside);
}

fn small_button(ui: &mut Ui, label: &str, enabled: bool, tip: &str) -> bool {
    ui.add_enabled(enabled, Button::new(RichText::new(label).size(theme::SMALL))).on_hover_text(tip).clicked()
}

fn wrapped(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(small(text)).wrap());
}

fn number(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>) {
    let r = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| ui.add_sized(vec2(52.0, 20.0), DragValue::new(v).range(range).max_decimals(0)));
    name(ui, &r, label);
}

/// The color picks of this card and of the series panel, while one is armed.
pub fn pick_gesture(w: &Workspace) -> Option<Gesture> {
    let (says, done): (_, fn(&mut Workspace, f64, f64)) = match w.eyedropper? {
        EyedropperTarget::Trace => ("Pipette armed - click the curve on the image to sample the color to trace", |w, x, y| w.pick_trace_color(EyedropperTarget::Trace, x, y)),
        EyedropperTarget::FindOne => ("Find this line - click the line to find on the image; only that line is added", |w, x, y| w.pick_trace_color(EyedropperTarget::FindOne, x, y)),
        EyedropperTarget::Series => ("Pipette armed - click the series\u{2019} curve on the image to take its color", Workspace::pick_series_color),
        EyedropperTarget::Grid => return None,
    };
    Some(Gesture::new(GestureKind::Pick { done }).hint(says, |w| w.eyedropper = None))
}

/// The matching pixels, under every mark.
pub fn preview_layer(w: &Workspace, o: &mut Overlay) {
    if w.mode != ToolMode::ColorTrace || w.eyedropper.is_some() {
        return;
    }
    if let Some(p) = &w.extraction.pictures.preview {
        o.push(Mark::Image { texture: p.texture.id(), area: [0.0, 0.0, p.width as f64, p.height as f64] });
    }
}

/// The bars held back, outlined on the figure while the card offers them. Two strokes: what they outline is always the
/// very ink being traced.
pub fn held_back_layer(w: &Workspace, o: &mut Overlay) {
    if w.mode != ToolMode::ColorTrace {
        return;
    }
    for b in &w.extraction.said.held_back {
        let rect = DataArea { x: b.start.x.min(b.end.x), y: b.start.y.min(b.end.y), width: (b.end.x - b.start.x).abs(), height: (b.end.y - b.start.y).abs() };
        o.push(Mark::Line(LineMark::rect(rect).color(Color32::from_rgba_unmultiplied(255, 255, 255, 242)).width(3.5)));
        o.push(Mark::Line(LineMark::rect(rect).color(Color32::from_rgb(0x11, 0x18, 0x27)).width(1.5).dash(4.0, 3.0)));
    }
}

impl PlotTracerApp {
    /// Once a frame: start or take over a run, and keep the settings a run reads in step with the user's.
    pub(crate) fn follow_extraction(&mut self, ctx: &egui::Context) {
        let s = &self.settings.now;
        let i = &mut self.w.extraction.inputs;
        i.points_per_trace = s.points_per_trace.max(1.0) as usize;
        i.read_contour_labels = s.read_contour_labels;
        i.label_confidence = s.label_confidence;
        let start = (s.color_tolerance, s.flood_fill_threshold);
        if self.w.extraction.started_from != Some(start) {
            self.w.extraction.started_from = Some(start);
            (i.tolerance, i.fill_threshold) = start;
        }
        let wake = ctx.clone();
        self.w.follow_run(move || wake.request_repaint());
        if self.w.extraction.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        self.follow_pictures(ctx);
    }

    fn follow_pictures(&mut self, ctx: &egui::Context) {
        let w = &mut self.w;
        if w.mode == ToolMode::ColorTrace {
            let of = (w.image_revision, w.session.revision(), w.extraction.inputs.color.clone(), w.extraction.inputs.tolerance.to_bits());
            if w.extraction.pictures.preview.as_ref().is_none_or(|p| p.of != of) {
                w.extraction.pictures.preview = hex_to_rgb(&of.2).zip(w.reading_image()).map(|(target, img)| {
                    let region = w.search_region();
                    let f = color_filter(&img.rgba, img.width, img.height, target.map(f64::from), w.extraction.inputs.tolerance, ColorFilterMode::Foreground, region.as_ref());
                    let rgba = mask_to_rgba(&f.mask, img.width, img.height, PREVIEW.map(f64::from));
                    let picture = egui::ColorImage::from_rgba_unmultiplied([img.width, img.height], &rgba);
                    Preview { of, texture: ctx.load_texture("color-match", picture, TextureOptions::NEAREST), width: img.width, height: img.height, count: f.count }
                });
                ctx.request_repaint();
            }
        } else {
            w.extraction.pictures.preview = None;
        }
        let at = w.extraction.picked_at.map(|(x, y)| (w.image_revision, x.to_bits(), y.to_bits()));
        if w.extraction.pictures.crop.as_ref().map(|c| c.of) != at {
            w.extraction.pictures.crop = at.zip(w.color_crop()).map(|(of, c)| {
                let picture = egui::ColorImage::from_rgba_unmultiplied([c.width, c.height], &c.rgba);
                Crop { of, texture: ctx.load_texture("color-crop", picture, TextureOptions::NEAREST) }
            });
        }
    }

    pub(crate) fn extraction_card(&mut self, ctx: &egui::Context) {
        let Some(at) = self.rail_state.anchor(RailTool::DataExtraction) else { return };
        let look = CardLook { width: 254.0, margin: Margin::symmetric(10, 8), gap: 8.0, click_through: true };
        card::show(ctx, "data-extraction", at, look, |ui| {
            card::title(ui, "Data extraction");
            self.auto_extract_part(ui);
            card::divider(ui);
            ui.label(small("Find individual series"));
            self.series_part(ui);
            self.shape_part(ui);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                self.tool_row(ui, &[ToolMode::FindLines, ToolMode::ColorTrace]);
                self.tool_row(ui, &[ToolMode::SegmentFill, ToolMode::Interpolate]);
            });
            card::divider(ui);
            ui.label(small("Trace by hand"));
            self.by_hand_row(ui);
            card::divider(ui);
            self.correct_row(ui);
            self.picked_tool_part(ui);
        });
    }

    /// Split a line, and beside it the record compared with the figure, for what every tool above recorded.
    fn correct_row(&mut self, ui: &mut Ui) {
        if !self.w.can_check() {
            return self.tool_row(ui, &[ToolMode::Cut]);
        }
        let half = (ui.available_width() - 4.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 2.0;
            self.tool_button(ui, half, ToolMode::Cut);
            let checking = self.w.extraction.run.as_ref().is_some_and(|r| r.kind == RunKind::Check);
            let greyed = self.w.check_greyed().or(self.w.extraction.busy().then_some("A reading is under way."));
            let tip = "Lays what is recorded back over the figure, and lists where they disagree. Nothing is changed.";
            if pick_button(ui, half, if checking { "Checking\u{2026}" } else { "Check against figure" }, false, greyed).on_hover_text(tip).clicked() {
                self.w.ask_run(RunKind::Check);
            }
        });
        let now = self.w.session.revision();
        if let Some(said) = self.w.extraction.said.check.as_ref().filter(|_| self.w.extraction.checked == Some(now)) {
            wrapped(ui, said);
        }
    }

    fn tool_button(&mut self, ui: &mut Ui, width: f32, m: ToolMode) {
        let greyed = data_extraction_tool_greyed(m, &self.w.session.tool_mode_config(), self.w.challenge.by_hand());
        if pick_button(ui, width, data_extraction_label(m).unwrap_or_default(), self.w.mode == m, greyed.as_deref()).clicked() {
            self.w.pick_extraction_tool(m);
        }
    }

    /// Place points, and on a box plot Place outliers beside it: the points beyond the whiskers go to a series of their
    /// own, any number to a category. The one in hand is lit, and either leads to the other.
    fn by_hand_row(&mut self, ui: &mut Ui) {
        if self.w.session.get_config().id != "boxplot" {
            return self.tool_row(ui, &[ToolMode::PlacePoint]);
        }
        let greyed = data_extraction_tool_greyed(ToolMode::PlacePoint, &self.w.session.tool_mode_config(), self.w.challenge.by_hand());
        let active = self.w.session.get_active_dataset_index();
        let (outliers, placing) = (self.w.session.holds_outliers(active), self.w.mode == ToolMode::PlacePoint);
        let half = (ui.available_width() - 4.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 2.0;
            let label = data_extraction_label(ToolMode::PlacePoint).unwrap_or_default();
            if pick_button(ui, half, label, placing && !outliers, greyed.as_deref()).on_hover_text("Click the five marks of each box").clicked() {
                if let Some(boxes) = self.w.session.boxes_of(active) {
                    self.w.select_series(boxes);
                }
                if outliers || !placing {
                    self.w.set_mode(ToolMode::PlacePoint);
                } else {
                    self.w.pick_extraction_tool(ToolMode::PlacePoint);
                }
            }
            let tip = "Click each point beyond the whiskers: they go to a series of their own, any number to a category";
            if pick_button(ui, half, "Place outliers", placing && outliers, greyed.as_deref()).on_hover_text(tip).clicked() && !(placing && outliers) {
                if !outliers {
                    self.w.session.outliers_of(active);
                    self.w.commit();
                }
                self.w.set_mode(ToolMode::PlacePoint);
            }
        });
    }

    fn auto_extract_part(&mut self, ui: &mut Ui) {
        let greyed = self.w.auto_extract_greyed();
        let cells = self.w.is_heatmap();
        let half = (ui.available_width() - 4.0) / 2.0;
        let reading = self.w.extraction.run.as_ref().is_some_and(|r| r.kind == RunKind::AutoExtract);
        let slices = self.w.is_pie();
        let label = match (reading, cells) {
            (true, _) if slices => "Reading the slices\u{2026}",
            (false, _) if slices => "Auto-extract all slices",
            (true, true) => "Reading the cells\u{2026}",
            (true, false) => "Reading the series\u{2026}",
            (false, true) => "Auto-extract all cells",
            (false, false) => "Auto-extract all series",
        };
        ui.scope(|ui| {
            ui.spacing_mut().button_padding.x = 2.0;
            let r = auto_button(ui, greyed.is_none() && !self.w.extraction.busy(), vec2(half, 24.0), RichText::new(label).size(theme::SMALL));
            let r = match greyed {
                Some(why) => r.on_disabled_hover_text(why),
                None => r,
            };
            if r.clicked() {
                self.w.ask_run(RunKind::AutoExtract);
            }
        });
        wrapped(ui, if slices { "Finds the edges of every slice, and its name in the legend or beside it." } else if cells { "Reads the grid, the names beside it, and every cell off the color key." } else { "Reads every series the legend names, each with the tool that suits it." });
        if let Some(said) = &self.w.extraction.said.auto {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for t in said {
                    wrapped(ui, t);
                }
            });
        }
    }

    /// The series every tool records into: its name to change on the spot, the others, and another one.
    fn series_part(&mut self, ui: &mut Ui) {
        let infos = self.w.session.get_dataset_infos();
        let Some(active) = infos.iter().find(|i| i.active).cloned() else { return };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(small("Series:"));
            let room = (ui.available_width() - 46.0).max(60.0);
            egui::Frame::new().fill(theme::BG_PRIMARY).stroke(theme::line(theme::BORDER)).corner_radius(theme::RADIUS).inner_margin(Margin { left: 4, right: 0, top: 0, bottom: 0 }).show(ui, |ui| {
                swatch(ui, 10.0, Some(theme::rgb(active.color)));
                let f = field(ui, Id::unique("extract-series-name"), &active.name, room - 48.0, |t| t.frame(egui::Frame::NONE).font(theme::font(theme::SMALL)));
                name(ui, &f.response, "Rename the series");
                if let Some(typed) = f.done {
                    self.w.extraction.name_notice = self.w.commit_series_name(active.index, &typed);
                } else if f.draft.is_some_and(|d| d != active.name) {
                    self.w.extraction.name_notice = None;
                }
                // the arrow alone, without a button's face
                ui.visuals_mut().button_frame = false;
                let list = ui.menu_button(RichText::new("\u{23f7}").size(10.0), |ui| {
                    for i in &infos {
                        let row = Button::selectable(i.active, RichText::new(&i.name).size(theme::SMALL));
                        let hit = ui.horizontal(|ui| {
                            swatch(ui, 10.0, Some(theme::rgb(i.color)));
                            ui.add(row).clicked()
                        });
                        if hit.inner {
                            self.w.select_series(i.index);
                            self.w.extraction.name_notice = None;
                            ui.close();
                        }
                    }
                });
                name(ui, &list.response, "Pick another series");
            });
            if small_button(ui, "+ Add", self.w.session.get_axes().is_some(), "Add a new series") {
                self.w.add_series();
            }
        });
        if let Some(n) = self.w.extraction.name_notice.clone() {
            warning_line(ui, &mut self.icons, &n);
        }
    }

    fn tool_row(&mut self, ui: &mut Ui, tools: &[ToolMode]) {
        let half = (ui.available_width() - 4.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.spacing_mut().button_padding.x = 2.0;
            tools.iter().for_each(|&m| self.tool_button(ui, half, m));
        });
    }

    /// The bottom of the card: the color, the picked tool's settings, what it offers and what it said.
    fn picked_tool_part(&mut self, ui: &mut Ui) {
        let mode = self.w.mode;
        let lines = find_lines_kind(&self.w.config_id);
        match mode {
            ToolMode::FindLines | ToolMode::ColorTrace | ToolMode::SegmentFill => card::divider(ui),
            _ => return,
        }
        if mode == ToolMode::SegmentFill {
            ui.horizontal(|ui| {
                ui.label(small("Color distance threshold:"));
                number(ui, "Color distance threshold", &mut self.w.extraction.inputs.fill_threshold, 1.0..=255.0);
            });
            if let Some(e) = self.w.extraction.fill_error.clone() {
                warning_line(ui, &mut self.icons, &e);
            }
            return;
        }
        self.color_part(ui);
        if mode == ToolMode::FindLines {
            if let Some(kind) = lines {
                self.find_lines_part(ui, kind);
            }
            return;
        }
        self.color_trace_part(ui, lines.is_some());
    }

    fn color_part(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(small("Color:"));
            let mut typed = self.w.extraction.inputs.color.clone();
            swatch(ui, 22.0, hex_to_rgb(&typed).map(|c| Color32::from_rgb(c[0], c[1], c[2])));
            let r = ui.add(TextEdit::singleline(&mut typed).desired_width(70.0));
            name(ui, &r, "Color");
            if r.changed() {
                self.w.type_color(typed);
            }
            if let Some(c) = &self.w.extraction.pictures.crop {
                let shown = ui.add(egui::Image::new((c.texture.id(), vec2(22.0, 22.0))).corner_radius(4.0));
                shown.on_hover_text("The figure where the color was picked");
            }
            let armed = self.w.eyedropper == Some(EyedropperTarget::Trace);
            let icon = self.icons.image(ui.ctx(), Icon::Eyedropper, 24.0).tint(theme::ICON);
            if ui.add(Button::image_and_text(icon, RichText::new("Pick from image").size(theme::SMALL)).selected(armed)).clicked() {
                self.w.eyedropper = Some(EyedropperTarget::Trace);
            }
        });
    }

    fn find_lines_part(&mut self, ui: &mut Ui, kind: FindLinesKind) {
        let contours = kind == FindLinesKind::Contours;
        let busy = self.w.extraction.busy();
        if contours && !self.w.extraction.inputs.read_contour_labels {
            wrapped(ui, "Label reading is off (Settings).");
        }
        let replaces = self.w.session.replaceable_found_lines().len();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let tip = match replaces {
                0 => "Find every line of this color".to_string(),
                n => format!("Find the lines again - replaces the {n} found last time (a line you renamed is kept)"),
            };
            // the picked tool above has the same words: this one runs it
            let run = ui.add_enabled_ui(!busy, |ui| run_button(ui, "Find lines")).inner;
            if run.on_hover_text(tip).clicked() {
                self.w.ask_run(RunKind::FindLines);
            }
            let tip = "Click one line on the figure: only that line is found and added, its color taken from where you click. The lines already found stay.";
            if ui.add_enabled(!busy, Button::new(RichText::new("Find this line").size(theme::SMALL))).on_hover_text(tip).clicked() {
                self.w.eyedropper = Some(EyedropperTarget::FindOne);
            }
        });
        if contours {
            wrapped(ui, "Set the levels you can see (type them, or use what a label reads), then fill in the rest - in equal steps between the lines you set.");
            if option_bool(self.w.session.get_options(), "hasColourKey") && automatic(ui, |ui| small_button(ui, "Read levels from the color key", true, "Give every line the level its color has on the figure's color key")) {
                self.w.levels_from_key();
            }
            if ui.add(Button::new(RichText::new("Fill in the other levels").size(theme::SMALL))).clicked() {
                self.w.fill_levels();
            }
        }
        if let Some(r) = self.w.extraction.run.as_ref().filter(|r| matches!(r.kind, RunKind::FindLines | RunKind::FindOne(_))) {
            wrapped(ui, &r.busy);
        }
        if let Some(t) = &self.w.extraction.said.summary {
            wrapped(ui, t);
        }
        if let Some(t) = self.w.extraction.said.fill_notice.clone() {
            warning_line(ui, &mut self.icons, &t);
        }
    }

    fn color_trace_part(&mut self, ui: &mut Ui, points_only: bool) {
        let kind = self.w.session.get_config().auto_extract_kind;
        let bars = kind == Some(AutoExtractKind::BoundingBox);
        let curve = matches!(kind, None | Some(AutoExtractKind::Curve));
        let whole = self.w.reads_mosaic() || self.w.reads_bubbles();
        let i = &mut self.w.extraction.inputs;
        if curve && !points_only {
            ui.horizontal(|ui| {
                ui.label(small("Shape:"));
                let now = if i.scattered { "Scattered points" } else { "Curve (line)" };
                let c = crate::widgets::on_white(ui, theme::CONTROL_EDGE, |ui| egui::ComboBox::from_id_salt("color-trace-shape").selected_text(now).icon(crate::widgets::chevron).show_ui(ui, |ui| {
                    ui.selectable_value(&mut i.scattered, false, "Curve (line)");
                    ui.selectable_value(&mut i.scattered, true, "Scattered points");
                }));
                name(ui, &c.response, "Shape");
            });
        }
        if (bars && !whole) || (curve && (points_only || i.scattered)) {
            ui.horizontal(|ui| {
                let what = format!("Min {} \u{2300}:", if bars { self.w.session.tuple_noun() } else { "marker" });
                ui.label(small(&what));
                number(ui, what.trim_end_matches(':'), &mut i.min_blob, 0.0..=200.0);
                ui.label(small("px"));
            });
        }
        let reading = self.w.extraction.run.as_ref().is_some_and(|r| r.kind == RunKind::Trace);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(small("Tolerance:"));
            number(ui, "Tolerance", &mut self.w.extraction.inputs.tolerance, 1.0..=255.0);
            let idle = !self.w.extraction.busy() || reading;
            if ui.add_enabled_ui(idle, |ui| run_button(ui, "Trace")).inner.on_hover_text("Trace this color into the series").clicked() {
                self.w.ask_run(RunKind::Trace);
            }
        });
        let offer = |ui: &mut Ui, says: &str, does: &str, tip: &str| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(small(says).color(theme::TEXT_LEGEND));
                ui.button(RichText::new(does).size(theme::SMALL)).on_hover_text(tip).clicked()
            })
            .inner
        };
        if self.w.tracing_a_new_color() && offer(ui, "This series was traced from a different color.", "Trace into a new series", "Add a series and trace this color into it") {
            self.w.trace_into_new_series();
        }
        if let Some((says, does)) = swatch_hold_back_offer(self.w.extraction.said.held_back.len() as i64) {
            if offer(ui, &says, does, "Record them as bars after all") {
                self.w.add_held_back();
            }
        }
        if let Some(p) = &self.w.extraction.pictures.preview {
            let share = p.count as f64 / (p.width * p.height) as f64 * 100.0;
            let text = match p.count {
                0 => "No pixels match - repick the color or raise the tolerance.".to_string(),
                n => format!(
                    "{} px highlighted ({share:.1}% of the image){}",
                    format_count(n as f64),
                    if share > 25.0 { " - a lot; if it grabbed the grid/axes, lower the tolerance or run Grid Removal first." } else { "." }
                ),
            };
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                swatch(ui, 12.0, Some(Color32::from_rgb(PREVIEW[0], PREVIEW[1], PREVIEW[2])));
                wrapped(ui, text);
            });
        }
        if let Some(t) = &self.w.extraction.said.info {
            wrapped(ui, t);
        }
    }
}
