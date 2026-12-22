//! The window: top bar, canvas with its floating rail and calibration card, sidebar, tips bar (`layout.tsx`).

use crate::canvas::Canvas;
use crate::icons::{Icon, Icons};
use crate::raster::Raster;
use crate::widgets::ending_button;
use crate::workspace::{Confirm, Workspace};
use crate::theme;
use egui::{vec2, Align, Color32, Key, Layout, Modifiers, Rect, RichText, Ui};
use plottracer_engine::marks_visibility::{inert_while_marks_hidden, MARKS_HIDDEN_REASON};
use plottracer_engine::tool_mode::ToolMode;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

const IMAGE_EXTENSIONS: [&str; 9] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "svg"];

#[derive(Default)]
pub struct PlotTracerApp {
    pub w: Workspace,
    pub(crate) icons: Icons,
    canvas: Canvas,
    picking: Option<Receiver<Option<PathBuf>>>,
    canvas_rect: Option<Rect>,
}

impl PlotTracerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        PlotTracerApp::default()
    }

    /// Where the canvas starts in the window, for a test that clicks on the figure.
    pub fn canvas_origin(&self) -> egui::Pos2 {
        self.canvas_rect.map_or(egui::Pos2::ZERO, |r| r.min)
    }

    pub fn open_path(&mut self, path: &Path) {
        match Raster::open(path) {
            Ok(r) => self.w.request_open_image(r, path.file_name().unwrap_or_default().to_string_lossy().into_owned()),
            Err(e) => self.w.error = Some(format!("Could not open the image: {e}")),
        }
    }

    pub(crate) fn pick_image(&mut self, ctx: &egui::Context) {
        if self.picking.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        // the dialog waits for the user: never on the thread that draws
        std::thread::spawn(move || {
            let _ = tx.send(rfd::FileDialog::new().add_filter("Images", &IMAGE_EXTENSIONS).pick_file());
            ctx.request_repaint();
        });
        self.picking = Some(rx);
    }

    fn incoming_files(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.picking {
            match rx.try_recv() {
                Ok(p) => {
                    self.picking = None;
                    if let Some(p) = p {
                        self.open_path(&p);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.picking = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            self.open_path(&p);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let ctrl = Modifiers::COMMAND;
        if ctx.input_mut(|i| i.consume_key(ctrl | Modifiers::SHIFT, Key::Z) || i.consume_key(ctrl, Key::Y)) {
            self.w.redo();
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, Key::Z)) {
            self.w.undo();
        }
        if ctx.input_mut(|i| i.consume_key(ctrl, Key::O)) {
            self.pick_image(ctx);
        }
        if ctx.egui_wants_keyboard_input() || self.w.confirm.is_some() {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k) && i.modifiers.is_none());
        if pressed(Key::H) && self.w.image.is_some() {
            self.w.marks_hidden = !self.w.marks_hidden;
        }
        for (key, mode) in [(Key::Num0, ToolMode::Pan), (Key::Num2, ToolMode::Calibrate), (Key::Num4, ToolMode::PlacePoint), (Key::Num5, ToolMode::Select)] {
            if pressed(key) && self.refusal(mode).is_none() {
                self.pick_tool(mode);
            }
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.w.delete_selected();
        }
        if pressed(Key::Escape) {
            self.w.clear_selection();
        }
    }

    /// Why a tool cannot be used now, in the rail's own words.
    pub(crate) fn refusal(&self, mode: ToolMode) -> Option<&'static str> {
        let w = &self.w;
        if inert_while_marks_hidden(mode.as_str(), w.marks_hidden) {
            return Some(MARKS_HIDDEN_REASON);
        }
        let has_points = w.session.get_dataset_infos().iter().any(|d| d.point_count > 0);
        match mode {
            ToolMode::Pan => None,
            ToolMode::ImageEdit => w.image.is_none().then_some("Open an image first"),
            ToolMode::Calibrate | ToolMode::Legend => (!w.figure_captured).then_some(if w.image.is_some() { "Capture the figure first" } else { "Open an image first" }),
            ToolMode::ErrorBars => w.session.get_config().error_bars_refusal.or((!has_points).then_some("Add data points first")),
            ToolMode::Eraser => (!has_points).then_some("Add data points first"),
            _ => (!w.session.is_calibrated()).then_some("Calibrate the axes first"),
        }
    }

    pub(crate) fn pick_tool(&mut self, mode: ToolMode) {
        self.w.mode = mode;
        if mode == ToolMode::Calibrate {
            self.w.calib_expanded = true;
        }
    }

    fn question(&mut self, ctx: &egui::Context) {
        let Some(q) = &self.w.confirm else { return };
        let text = match q {
            Confirm::Capture => "Capture the figure to work from.\n\nIs the ENTIRE figure - plot, axes, tick labels and title - clearly visible in the view? Zoom or pan first if any of it is off-screen or too small.\n\nThe captured figure becomes the image you calibrate and trace on.",
            Confirm::ClearPoints => "Clear every point in the active series? This can be undone with Ctrl+Z.",
            Confirm::ResetCalibration => "Reset calibration will also clear every data point, series and measurement - the values depend on the calibration. This can be undone with Ctrl+Z. Continue?",
            Confirm::Discard(_) => "You have unsaved work. Continue and lose it?",
        };
        let mut answer = None;
        let shown = egui::Modal::new(egui::Id::unique("question")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(text);
            ui.add_space(10.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ending_button(ui, "OK").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if shown.should_close() && answer.is_none() {
            answer = Some(false);
        }
        if let Some(a) = answer {
            self.w.answer(a);
        }
    }

    fn empty_canvas(&mut self, ctx: &egui::Context, canvas: Rect) {
        let mut open = false;
        egui::Area::new(egui::Id::unique("empty")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_CENTER).fixed_pos(canvas.center()).show(ctx, |ui| {
            let image = self.icons.image(ui.ctx(), Icon::Image, 18.0).tint(Color32::WHITE);
            let text = RichText::new("Open an image").color(Color32::WHITE);
            open = ui.add(egui::Button::image_and_text(image, text).fill(theme::PRIMARY).corner_radius(theme::RADIUS).min_size(vec2(0.0, 32.0))).clicked();
        });
        if open {
            self.pick_image(ctx);
        }
    }
}

impl eframe::App for PlotTracerApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // a name can hold any character: one that no font draws is a box, never the end of the program
        ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        self.incoming_files(&ctx);
        self.keys(&ctx);
        let bar = |x, y| egui::Frame::new().fill(theme::BG_PANEL).inner_margin(egui::Margin::symmetric(x, y));
        egui::Panel::top("top").frame(bar(10, 5)).show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("bottom").frame(bar(12, 5)).show(ui, |ui| self.bottom_bar(ui));
        egui::Panel::right("right").frame(bar(12, 10)).default_size(320.0).size_range(240.0..=900.0).show(ui, |ui| self.sidebar(ui));
        let canvas = egui::CentralPanel::no_frame().show(ui, |ui| self.canvas.show(ui, &mut self.w)).inner;
        self.canvas_rect = Some(canvas);
        self.rail(&ctx, canvas);
        if self.w.image.is_some() {
            self.calibration_card(&ctx, canvas);
        } else {
            self.empty_canvas(&ctx, canvas);
        }
        self.question(&ctx);
    }
}
