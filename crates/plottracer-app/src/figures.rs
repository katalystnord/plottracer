//! Several figures in one document (the figure jumper, `FigureRecord` in `Workspace.tsx`). The figure in hand IS the
//! workspace; the others wait here, whole. While there is one figure the list is empty and none of this shows.

use crate::app::PlotTracerApp;
use crate::documents::{Original, Picture};
use crate::graphs::Graphs;
use crate::measures::Measures;
use crate::raster::Raster;
use crate::theme;
use crate::widgets::{name, warning_line};
use crate::workspace::{Confirm, Workspace};
use egui::{pos2, vec2, Rect, RichText, Ui};
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::project_file::{Provenance, ProvenanceSource};
use plottracer_engine::project_save_inputs::SourceDocument;
use plottracer_engine::series_names::{dataset_name_error, unique_dataset_name};
use plottracer_engine::tool_mode::ToolMode;
use std::sync::Arc;

/// Everything a figure is, while another one is in hand.
pub struct FigureState {
    pub session: CalibrationSession,
    /// Its other graphs.
    pub graphs: Graphs,
    pub image: Option<Arc<Raster>>,
    pub original: Option<Original>,
    pub image_name: String,
    pub measures: Measures,
    pub provenance: Provenance,
    pub captured: bool,
    /// The paged document it was captured from: what "Extract another graph" goes back to.
    pub source: Option<Arc<SourceDocument>>,
}

pub struct FigureSlot {
    pub name: String,
    /// None for the figure in hand, which is the workspace itself.
    pub waiting: Option<Box<FigureState>>,
}

#[derive(Default)]
pub struct Figures {
    /// Empty while there is only one figure.
    pub list: Vec<FigureSlot>,
    pub active: usize,
    /// The name being typed, and what is wrong with it.
    pub name_draft: Option<String>,
    pub name_notice: Option<String>,
}

impl Figures {
    /// How many figures the document holds, the one in hand included.
    pub fn count(&self) -> usize {
        self.list.len().max(1)
    }

    pub fn several(&self) -> bool {
        self.list.len() >= 2
    }

    pub fn active_name(&self) -> Option<&str> {
        self.list.get(self.active).map(|f| f.name.as_str())
    }

    fn other_names(&self) -> Vec<String> {
        self.list.iter().enumerate().filter(|(i, _)| *i != self.active).map(|(_, f)| f.name.clone()).collect()
    }
}

/// The page a picture was drawn from.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageOrigin {
    pub name: Option<String>,
    /// Counted from 1.
    pub page: usize,
    /// From the page's own space to the picture's pixels.
    pub page_transform: Option<[f64; 6]>,
}

impl Workspace {
    /// Take the figure in hand out of the workspace, leaving an empty one of its type.
    pub(crate) fn take_figure(&mut self) -> FigureState {
        let empty = crate::documents::new_session(&self.config_id);
        FigureState {
            session: std::mem::replace(&mut *self.session, empty),
            graphs: std::mem::take(&mut self.graphs),
            image: self.image.take(),
            original: self.documents.original.take(),
            image_name: std::mem::take(&mut self.image_name),
            measures: std::mem::take(&mut self.measures),
            provenance: std::mem::take(&mut self.provenance),
            captured: self.figure_captured,
            source: self.documents.source.take(),
        }
    }

    /// Put a figure in hand. Undo starts again here. Whether there is unsaved work is the caller's to say.
    pub(crate) fn install_figure(&mut self, mut f: FigureState) {
        let mut unreadable = None;
        if f.image.is_none() {
            if let Some(o) = &mut f.original {
                match o.decode() {
                    Ok(r) => f.image = Some(r),
                    Err(_) => unreadable = Some(crate::documents::cannot_open(&f.image_name)),
                }
            }
        }
        self.config_id = f.session.get_config().id.to_string();
        self.session.replace(f.session);
        self.graphs = f.graphs;
        self.measures = f.measures;
        self.provenance = f.provenance;
        self.set_image(f.image);
        self.image_name = f.image_name;
        self.documents.original = f.original;
        self.documents.source = f.source;
        self.documents.pager = None;
        // an answer on its way is about the figure that was here
        self.suggestion.forget();
        self.figure_captured = f.captured;
        self.reset_figure_ui();
        let calibrated = self.session.is_calibrated();
        self.mode = if calibrated { ToolMode::Pan } else { ToolMode::Calibrate };
        self.calib_expanded = !calibrated;
        self.prefill_values();
        self.error = unreadable;
        self.start_history();
    }

    pub fn switch_to_figure(&mut self, target: usize) {
        let figs = &self.documents.figures;
        // a run under way would put what it finds in the wrong figure
        if target == figs.active || target >= figs.list.len() || self.extraction.busy() {
            return;
        }
        let live = self.take_figure();
        let figs = &mut self.documents.figures;
        let active = figs.active;
        figs.list[active].waiting = Some(Box::new(live));
        figs.active = target;
        self.put_active_in_hand();
    }

    fn put_active_in_hand(&mut self) {
        let figs = &mut self.documents.figures;
        let active = figs.active;
        if let Some(f) = figs.list.get_mut(active).and_then(|s| s.waiting.take()) {
            self.install_figure(*f);
        }
        if self.documents.figures.list.len() < 2 {
            self.documents.figures = Figures::default();
        }
    }

    /// The figure in hand holds something a page turn or a removal would lose.
    pub fn figure_has_work(&self) -> bool {
        self.graph_has_work() || self.waiting_graphs_have_work()
    }

    pub(crate) fn graph_has_work(&self) -> bool {
        self.session.is_calibrated() || self.session.all_series().iter().any(|s| s.get_count() > 0) || !self.measures.is_empty()
    }

    /// Remove the figure in hand, asking first when it holds work.
    pub fn request_remove_figure(&mut self) {
        if !self.documents.figures.several() || self.extraction.busy() {
            return;
        }
        if self.figure_has_work() {
            self.confirm = Some(Confirm::RemoveFigure);
        } else {
            self.remove_figure();
        }
    }

    pub fn remove_figure(&mut self) {
        let figs = &mut self.documents.figures;
        if !figs.several() {
            return;
        }
        figs.list.remove(figs.active);
        figs.active = figs.active.min(figs.list.len() - 1);
        self.put_active_in_hand();
        // the saved file still has the figure that is gone
        self.mark_unsaved();
    }

    pub fn draft_figure_name(&mut self, text: String) {
        let figs = &mut self.documents.figures;
        figs.name_notice = dataset_name_error(&text, &figs.other_names());
        figs.name_draft = Some(text);
    }

    /// Take the typed name, or keep the old one and say why.
    pub fn commit_figure_name(&mut self) {
        let figs = &mut self.documents.figures;
        let Some(draft) = figs.name_draft.take() else { return };
        figs.name_notice = None;
        let new = draft.trim().to_string();
        let others = figs.other_names();
        let Some(slot) = figs.list.get_mut(figs.active) else { return };
        if new == slot.name {
            return;
        }
        match dataset_name_error(&new, &others) {
            Some(e) => figs.name_notice = Some(format!("{e} Kept the previous name.")),
            None => {
                slot.name = new;
                self.mark_unsaved();
            }
        }
    }

    // ---------------------------------------------------------------- pages of a source document

    /// A paged document was opened: its bytes are kept, and saved with the project, so that another figure can be
    /// taken from it later. `raster` is its first page.
    pub fn open_source(&mut self, source: Arc<SourceDocument>, raster: Raster, origin: PageOrigin) {
        self.open_image(Arc::new(raster), String::new());
        self.documents.source = Some(source);
        self.show_page_of(origin);
    }

    /// Another page of the open document, in place of the figure in hand. Ask first when `page_turn_loses_work`.
    pub fn open_page(&mut self, raster: Raster, origin: PageOrigin) {
        let (source, figures, dirty) = (self.documents.source.take(), std::mem::take(&mut self.documents.figures), self.is_dirty());
        self.open_image(Arc::new(raster), String::new());
        self.documents.source = source;
        self.documents.figures = figures;
        self.show_page_of(origin);
        // the figures that wait are as unsaved as they were
        if dirty && self.documents.figures.several() {
            self.mark_unsaved();
        }
    }

    pub(crate) fn show_page_of(&mut self, o: PageOrigin) {
        self.image_name = o.name.clone().unwrap_or_default();
        self.provenance.source = Some(ProvenanceSource { name: o.name, page: Some(o.page as f64), page_transform: o.page_transform });
        self.start_history();
    }

    /// Turning the page would lose unsaved work of the figure in hand.
    pub fn page_turn_loses_work(&self) -> bool {
        self.is_dirty() && (!self.documents.figures.several() || self.figure_has_work())
    }

    /// Extract another graph: the figure in hand waits, and a new one starts on this page of the same document.
    pub fn another_figure(&mut self, raster: Raster, origin: PageOrigin) {
        let source = self.documents.source.clone();
        self.figure_beside(Arc::new(raster), String::new());
        self.documents.source = source;
        self.show_page_of(origin);
    }

    /// The figure in hand waits, and a new one starts on this picture.
    pub fn figure_beside(&mut self, raster: Arc<Raster>, name: String) {
        let dirty = self.is_dirty();
        let live = self.take_figure();
        let mut figs = std::mem::take(&mut self.documents.figures);
        if figs.list.is_empty() {
            figs.list.push(FigureSlot { name: "Figure 1".into(), waiting: None });
        }
        figs.list[figs.active].waiting = Some(Box::new(live));
        let names: Vec<String> = figs.list.iter().map(|f| f.name.clone()).collect();
        figs.list.push(FigureSlot { name: unique_dataset_name(&format!("Figure {}", figs.list.len() + 1), &names), waiting: None });
        figs.active = figs.list.len() - 1;
        self.open_image(raster, name);
        self.documents.figures = figs;
        if dirty {
            self.mark_unsaved();
        }
    }

    /// Where the figure came from, for the bottom bar: the document and its page, and any crop.
    pub fn provenance_text(&self) -> Option<String> {
        use plottracer_core::model::math_functions::js::number_to_string;
        use plottracer_core::model::plot_data_format::Json;
        let mut parts = Vec::new();
        if let Some(s) = &self.provenance.source {
            let page = s.page.map(|p| format!("p.{}", number_to_string(p)));
            let named = s.name.clone().filter(|n| !n.is_empty());
            parts.extend(match (named, page) {
                (Some(n), Some(p)) => Some(format!("{n} \u{b7} {p}")),
                (Some(n), None) => Some(n),
                (None, p) => p,
            });
        }
        let edits = self.provenance.edits.iter().flatten();
        let crops: Vec<&Json> = edits.filter(|e| matches!(e.get("kind"), Some(Json::Str(k)) if k == "crop")).collect();
        if let Some(first) = crops.first() {
            let n = |k: &str| if let Some(Json::Num(n)) = first.get(k) { number_to_string(*n) } else { "?".into() };
            let more = if crops.len() > 1 { format!(" ({} crops)", crops.len()) } else { String::new() };
            parts.push(format!("cropped from {}\u{d7}{}{more}", n("fromWidth"), n("fromHeight")));
        }
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }
}

/// A picture as the project file holds it, for the figure in hand or a waiting one.
pub(crate) fn picture_of(image: Option<&Arc<Raster>>, original: Option<&Original>) -> Option<Picture> {
    match (image, original) {
        (Some(i), Some(o)) if o.is_of(i) => Some(Picture::AsOpened(o.url.clone())),
        (Some(i), _) => Some(Picture::Pixels(i.clone())),
        (None, Some(o)) => Some(Picture::AsOpened(o.url.clone())),
        (None, None) => None,
    }
}

fn small_frame() -> egui::Frame {
    egui::Frame::new().fill(theme::BG_PRIMARY).stroke(theme::line(theme::BORDER)).corner_radius(theme::RADIUS).inner_margin(egui::Margin::symmetric(8, 2))
}

impl PlotTracerApp {
    /// The jumper: a step back and a step on beside the calibration card, and under it which figure this is, its
    /// name, and Remove.
    pub(crate) fn figure_jumper(&mut self, ctx: &egui::Context, canvas: Rect) {
        if !self.w.documents.figures.several() {
            return;
        }
        let top = canvas.center_top() + vec2(0.0, 8.0);
        let card = ctx.memory(|m| m.area_rect(egui::Id::unique("calibration"))).unwrap_or(Rect::from_min_max(top, top + vec2(0.0, 30.0)));
        let (active, count) = (self.w.documents.figures.active, self.w.documents.figures.list.len());
        let mut go = None;
        let step = |label: &str, tip: &str, at: egui::Pos2, pivot, enabled: bool| {
            let area = egui::Area::new(egui::Id::unique(tip)).order(egui::Order::Middle).pivot(pivot).fixed_pos(at);
            area.show(ctx, |ui| {
                let b = egui::Button::new(RichText::new(label).size(13.0)).fill(theme::BG_PRIMARY).corner_radius(theme::RADIUS).min_size(vec2(29.0, 25.0));
                let r = ui.add_enabled(enabled, b).on_hover_text(tip);
                name(ui, &r, tip);
                r.clicked()
            })
            .inner
        };
        if step("\u{25c0}", "Previous figure", pos2(card.left() - 6.0, card.top()), egui::Align2::RIGHT_TOP, active > 0) {
            go = active.checked_sub(1);
        }
        if step("\u{25b6}", "Next figure", pos2(card.right() + 6.0, card.top()), egui::Align2::LEFT_TOP, active + 1 < count) {
            go = Some(active + 1);
        }
        let under = egui::Area::new(egui::Id::unique("figure-jumper")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_TOP);
        under.fixed_pos(card.center_bottom() + vec2(0.0, 4.0)).show(ctx, |ui| self.figure_line(ui, active, count));
        if let Some(i) = go {
            self.w.switch_to_figure(i);
        }
    }

    fn figure_line(&mut self, ui: &mut Ui, active: usize, count: usize) {
        ui.horizontal(|ui| {
            // the row's height first, so that all three are centered on one line
            ui.set_min_height(26.0);
            ui.spacing_mut().item_spacing.x = 6.0;
            small_frame().show(ui, |ui| ui.label(RichText::new(format!("Figure {} of {count}", active + 1)).size(theme::SMALL).color(theme::TEXT_SECONDARY)));
            let figs = &self.w.documents.figures;
            let mut text = figs.name_draft.clone().or_else(|| figs.active_name().map(str::to_string)).unwrap_or_default();
            let bad = figs.name_notice.is_some();
            let edge = if bad { theme::ERROR } else { theme::BORDER };
            let frame = egui::Frame::new().fill(theme::BG_PRIMARY).stroke(theme::line(edge)).corner_radius(theme::RADIUS).inner_margin(egui::Margin::symmetric(6, 2));
            let r = frame.show(ui, |ui| ui.add(egui::TextEdit::singleline(&mut text).id_salt(("figure-name", active)).frame(egui::Frame::NONE).desired_width(138.0).font(theme::font(theme::SMALL)))).inner;
            name(ui, &r, "Name this figure");
            if r.changed() {
                self.w.draft_figure_name(text);
            }
            if r.lost_focus() {
                self.w.commit_figure_name();
            }
            r.on_hover_text("Name this figure");
            let b = egui::Button::new(RichText::new("\u{2715} Remove").size(theme::SMALL).color(theme::TEXT_SECONDARY)).fill(theme::BG_PRIMARY).corner_radius(theme::RADIUS);
            if ui.add(b).on_hover_text("Remove this figure").clicked() {
                self.w.request_remove_figure();
            }
        });
        if let Some(n) = self.w.documents.figures.name_notice.clone() {
            small_frame().show(ui, |ui| warning_line(ui, &mut self.icons, &n));
        }
    }

    /// The bottom bar's part about where the figure came from, right to left.
    pub(crate) fn document_status(&mut self, ui: &mut Ui) {
        let legend = |t: String| egui::Label::new(RichText::new(t).color(theme::TEXT_LEGEND)).truncate();
        let has_source = self.w.documents.source.is_some();
        if has_source {
            ui.add(legend("\u{1f4c4} source PDF included".into())).on_hover_text("The source PDF is bundled into the saved project");
        }
        if let Some(t) = self.w.provenance_text() {
            ui.add(legend(t)).on_hover_text("Where this figure came from");
        }
        if has_source && ui.button("+ Extract another graph").on_hover_text("Go back to the source document and capture another figure from it").clicked() {
            self.w.ask_for(crate::documents::Wanted::ExtractAnother);
        }
    }
}
