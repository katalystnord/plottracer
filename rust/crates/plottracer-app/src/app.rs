//! The window: top bar, canvas with its floating rail and calibration card, sidebar, tips bar (`layout.tsx`).

use crate::canvas::Canvas;
use crate::icons::{Icon, Icons};
use crate::raster::Raster;
use crate::widgets::ending_button;
use crate::workspace::{Confirm, Workspace};
use crate::theme;
use egui::{vec2, Align, Color32, Key, Layout, Modifiers, Rect, RichText, Ui};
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
    pub rail_state: crate::rail::Rail,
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

    /// The magnifier, clear of the rail and of the card open beside it.
    fn loupe(&self, ctx: &egui::Context) {
        let Some(scene) = self.canvas.scene().filter(|_| !egui::Popup::is_any_open(ctx) && self.w.confirm.is_none() && self.w.canvas.menu.is_none()) else { return };
        let card = crate::card::open_card(ctx);
        let avoid = self.rail_state.rect.map(|r| card.map_or(r, |c| r.union(c)));
        crate::loupe::show(ctx, scene, avoid, card, self.w.canvas.drag.is_some());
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
        self.foldouts(&ctx);
        if self.w.image.is_some() {
            self.calibration_card(&ctx, canvas);
        } else {
            self.empty_canvas(&ctx, canvas);
        }
        self.question(&ctx);
    }
}
        self.names_window(&ctx);
        self.figure_jumper(&ctx, canvas);
        self.gesture_banner(&ctx, canvas);
        self.canvas_menu(&ctx);
        self.loupe(&ctx);
        self.drop_hint(&ctx, canvas);
        self.figure_picker(&ctx);
        if self.w.analysis_is_behind() {
            ctx.request_repaint();
        }
        self.challenge_screens(&ctx);
        self.help_overlay(&ctx);
