//! The window: top bar, canvas with its floating rail and calibration card, sidebar, tips bar (`layout.tsx`).

use crate::canvas::Canvas;
use crate::icons::Icons;
use crate::widgets::ending_button;
use crate::workspace::{Confirm, Workspace};
use crate::theme;
use egui::{vec2, Align, Color32, Layout, Rect, RichText, Ui};

#[derive(Default)]
pub struct PlotTracerApp {
    pub w: Workspace,
    pub(crate) icons: Icons,
    canvas: Canvas,
    canvas_rect: Option<Rect>,
    pub dialogs: crate::dialogs::Dialogs,
    pub errand: crate::documents::Errand,
    pub export_menu: crate::export_menu::ExportMenu,
    pub rail_state: crate::rail::Rail,
    pub sidebar_state: crate::sidebar::SidebarState,
    pub auto_axes: crate::auto_axes::AutoAxes,
    pub settings: crate::settings::SettingsStore,
    pub help_open: bool,
    pub page_drawings: crate::page_drawing::PageDrawings,
    pub suggesting: crate::suggestion::Suggesting,
    pub(crate) reading_kinds: crate::error_bars_card::ReadingKinds,
    pub status_ring: crate::status_ring::StatusRing,
    pub agents: crate::mcp::Agents,
    #[cfg(target_os = "linux")]
    pub wayland_drops: crate::wayland_drop::WaylandDrops,
}

impl PlotTracerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        PlotTracerApp {
            #[cfg(target_os = "linux")]
            wayland_drops: crate::wayland_drop::WaylandDrops::listen(&cc.egui_ctx),
            ..Default::default()
        }
    }

    /// Where the canvas starts in the window, for a test that clicks on the figure.
    pub fn canvas_origin(&self) -> egui::Pos2 {
        self.canvas_rect.map_or(egui::Pos2::ZERO, |r| r.min)
    }

    pub(crate) fn canvas_marks(&mut self) -> Vec<crate::overlays::Mark> {
        self.canvas.marks(&self.w)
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
            Confirm::DeleteSeries { name, points, .. } => &format!("Delete series \"{name}\" and its {points} point{}? This can be undone with Ctrl+Z.", if *points == 1 { "" } else { "s" }),
            Confirm::RemoveFigure => "Remove this figure? Its calibration, points and measurements will be discarded.",
            Confirm::Discard(_) => crate::documents::UNSAVED_WORK,
        };
        let mut answer = None;
        let shown = egui::Modal::new(egui::Id::unique("question")).frame(theme::question_frame()).show(ctx, |ui| {
            ui.set_max_width(440.0);
            ui.label(RichText::new(text).size(14.0));
            ui.add_space(20.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().button_padding = vec2(18.0, 7.0);
                ui.spacing_mut().item_spacing.x = 8.0;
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

    /// Nothing open yet: what to do first, and what can be opened (`ImageCanvas.tsx`).
    fn empty_canvas(&mut self, ctx: &egui::Context, canvas: Rect) {
        let mut open = false;
        egui::Area::new(egui::Id::unique("empty")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_CENTER).fixed_pos(canvas.center()).show(ctx, |ui| {
            ui.set_width((canvas.width() - 48.0).clamp(100.0, 400.0));
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Open an image to start digitizing").font(theme::bold(16.0)));
                let text = RichText::new("Open Image\u{2026}").font(theme::bold(14.0)).color(Color32::WHITE);
                open = ui.add(egui::Button::new(text).fill(theme::PRIMARY).stroke(theme::line(theme::PRIMARY)).corner_radius(theme::RADIUS).min_size(vec2(128.0, 34.0))).clicked();
                ui.label(RichText::new("\u{2026}or drag & drop or paste one").size(12.0).color(theme::TEXT_LEGEND));
                ui.label(RichText::new(format!("Supported: {}", crate::documents::SUPPORTED_IMAGE_FORMATS)).size(12.0).color(theme::TEXT_LEGEND));
            });
        });
        if open {
            self.w.ask_for(crate::documents::Wanted::PickImage);
        }
    }
}

impl eframe::App for PlotTracerApp {
    /// Behind everything, and so in any part of a pixel that nothing fills.
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        theme::BG_PANEL.to_normalized_gamma_f32()
    }

    #[cfg(target_os = "linux")]
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if let Some(e) = self.wayland_drops.hand_over(input) {
            self.w.error = Some(e);
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.agents_while_hidden(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // a name can hold any character: one that no font draws is a box, never the end of the program
        ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
        theme::follow_scale(&ctx);
        self.documents_frame(&ctx, frame);
        #[cfg(target_arch = "wasm32")]
        crate::web::set_unsaved(self.w.is_dirty());
        self.agents_frame(&ctx, frame);
        self.keys(&ctx);
        self.open_pdf_example(&ctx);
        self.w.refresh_analysis();
        self.w.refresh_color_key();
        self.w.follow_calibration();
        self.follow_page_drawing(&ctx);
        self.follow_suggestion(&ctx);
        self.read_error_kinds(&ctx);
        self.follow_reader(&ctx);
        let bar = |x, y| egui::Frame::new().fill(theme::BG_PANEL).inner_margin(egui::Margin::symmetric(x, y));
        let top = egui::Panel::top("top").show_separator_line(false).frame(bar(10, 5)).show(ui, |ui| self.top_bar(ui));
        let bottom = egui::Panel::bottom("bottom").show_separator_line(false).frame(bar(12, 5)).show(ui, |ui| self.bottom_bar(ui));
        let right = self.right_panel(ui);
        let sharp = self.sharp_part();
        let canvas = egui::CentralPanel::no_frame().show(ui, |ui| self.canvas.show(ui, &mut self.w, sharp)).inner;
        self.canvas_rect = Some(canvas);
        // drawn here and not by egui, whose own line lies in a gap where the window's dark ground shines through
        theme::panel_edge(ui, right, egui::Align2::LEFT_CENTER);
        theme::panel_edge(ui, top.response.rect, egui::Align2::CENTER_BOTTOM);
        theme::panel_edge(ui, bottom.response.rect, egui::Align2::CENTER_TOP);
        if self.drawing_picture(&ctx) {
            self.take_picture(&ctx, canvas);
            return;
        }
        self.open_clicked_fit();
        self.rail(&ctx, canvas);
        self.foldouts(&ctx);
        self.figure_controls(&ctx, canvas);
        if self.w.image.is_some() {
            self.calibration_card(&ctx, canvas);
        } else if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            self.empty_canvas(&ctx, canvas);
        }
        self.agent_strip(&ctx, canvas);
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
        self.question(&ctx);
    }
}
