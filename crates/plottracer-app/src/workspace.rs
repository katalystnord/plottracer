//! The document and what can be done to it, without a window: the state `Workspace.tsx` holds beside the engine's
//! session, and its handlers. The screen modules read this and call its actions; nothing here draws.

use crate::graphs::Graphs;
use crate::image_edits::ImageEditing;
use crate::measures::{Measures, Ruler};
use crate::raster::Raster;
use crate::tracked::Tracked;
use plottracer_engine::axes_type_configs::{all_axes_type_configs, calibration_compatible, common_origin_reuse, xy_axes_config};
use plottracer_engine::calibration_session::{CalibrationClickResult, CalibrationSession, SessionSnapshot};
use plottracer_engine::canvas_click_route::{route_canvas_click, CanvasClickInput, CanvasClickRoute, EyedropperTarget};
use plottracer_engine::canvas_view::{screen_to_image, ViewState};
use plottracer_engine::history::History;
use plottracer_engine::image_edit::{clamp_crop_rect, crop_image, CropRect};
use plottracer_engine::marks_visibility::inert_while_marks_hidden;
use plottracer_engine::project_file::Provenance;
use plottracer_engine::tool_mode::ToolMode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// One undoable state of the document.
#[derive(Clone)]
pub struct Doc {
    pub config_id: String,
    session: SessionSnapshot,
    /// The snapshot's data, as text in one block: as values, every key of every point was a block of its own.
    data: Arc<[u8]>,
    pub image: Option<Arc<Raster>>,
    pub measures: Measures,
    pub provenance: Provenance,
    /// The other graphs of the figure, and which one this is.
    graphs: Graphs,
    /// Its own number: tells whether the document is still in the state somebody left it in.
    pub stamp: u64,
}

/// What the undo steps of one figure may take together, and the steps that are kept whatever they take.
const MOST_KEPT: usize = if cfg!(target_arch = "wasm32") { 256 << 20 } else { 1 << 30 };
const LEAST_STEPS: usize = 10;

/// A session as undo keeps it: its data apart, as text in one block.
pub(crate) fn packed(session: &CalibrationSession) -> (SessionSnapshot, Arc<[u8]>) {
    let mut snapshot = session.capture_state();
    let data = serde_json::to_vec(&snapshot.plot_data.take()).unwrap_or_default().into();
    (snapshot, data)
}

pub(crate) fn unpacked(session: &SessionSnapshot, data: &[u8]) -> SessionSnapshot {
    SessionSnapshot { plot_data: serde_json::from_slice(data).unwrap_or_default(), ..session.clone() }
}

impl Doc {
    fn new(session: &CalibrationSession, image: Option<Arc<Raster>>, measures: Measures, provenance: Provenance, graphs: Graphs) -> Doc {
        let (snapshot, data) = packed(session);
        Doc { config_id: session.get_config().id.to_string(), session: snapshot, data, image, measures, provenance, graphs, stamp: next_stamp() }
    }

    /// The bytes that going back to this from `next` needs.
    fn size(&self, next: &Doc) -> usize {
        let shared = matches!((&self.image, &next.image), (Some(a), Some(b)) if Arc::ptr_eq(a, b));
        let picture = self.image.as_ref().filter(|_| !shared).map_or(0, |i| i.rgba.len());
        let kept = |g: &Arc<crate::graphs::WaitingGraph>| next.graphs.waiting().any(|n| Arc::ptr_eq(n, g));
        let waiting: usize = self.graphs.waiting().filter(|g| !kept(g)).map(|g| g.data.len()).sum();
        picture + waiting + if Arc::ptr_eq(&self.data, &next.data) { 0 } else { self.data.len() }
    }
}

fn next_stamp() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

/// A question that stops everything until it is answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Confirm {
    Capture,
    ClearPoints,
    ResetCalibration,
    DeleteSeries { index: usize, name: String, points: usize },
    DeleteGraph { index: usize, name: String, points: usize },
    /// The figure in hand, out of the several there are.
    RemoveFigure,
    /// Unsaved work would be lost by this.
    Discard(Box<AfterDiscard>),
}

impl Confirm {
    /// The question, what it means, and the name of the button that agrees.
    pub fn words(&self) -> (String, &'static str, &'static str) {
        match self {
            Confirm::Capture => (
                "Capture this figure?".into(),
                "The plot, its axes, tick labels and title should all be clearly visible. If any of it is off-screen or too small, cancel and zoom or pan first.\n\nThe captured figure becomes the image you calibrate and trace on.",
                "Capture",
            ),
            Confirm::ClearPoints => ("Clear every point in the active series?".into(), "This can be undone with Ctrl+Z.", "Clear points"),
            Confirm::ResetCalibration => (
                "Reset the calibration?".into(),
                "This also clears every data point, series and measurement, as the values depend on the calibration. It can be undone with Ctrl+Z.",
                "Reset",
            ),
            Confirm::DeleteSeries { name, points, .. } => {
                (format!("Delete series \"{name}\" and its {points} point{}?", if *points == 1 { "" } else { "s" }), "This can be undone with Ctrl+Z.", "Delete series")
            }
            Confirm::DeleteGraph { name, points, .. } => {
                (format!("Delete graph \"{name}\", its series and {points} point{}?", if *points == 1 { "" } else { "s" }), "This can be undone with Ctrl+Z.", "Delete graph")
            }
            Confirm::RemoveFigure => ("Remove this figure?".into(), "Its calibration, points and measurements will be discarded.", "Remove figure"),
            Confirm::Discard(_) => ("Discard unsaved work?".into(), crate::documents::UNSAVED_WORK, "Discard work"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AfterDiscard {
    /// One of the file actions (`documents.rs`).
    Do(crate::documents::Wanted),
    ChangeType(String),
    OpenImage { raster: Arc<Raster>, name: String },
    OpenExample(&'static str),
    StartChallenge,
}

pub struct Workspace {
    /// Read it freely. Any `&mut` use counts as a change (`session.revision()`), and the canvas builds its marks again
    /// only then: use `session.quiet()` for a `&mut` method that only reads (`read_with_last_calibration`), and
    /// `session.replace(..)` for another session.
    pub session: Tracked<CalibrationSession>,
    pub config_id: String,
    /// The other graphs of this figure (`graphs.rs`).
    pub graphs: Graphs,
    /// The last axes read on this figure had a second Y axis at the right.
    pub second_axis: bool,
    /// The numbers along an axis do not all bear out the scale last read from them.
    pub axis_doubted: bool,
    pub image: Option<Arc<Raster>>,
    pub image_name: String,
    /// Bumped whenever the image is replaced, so its texture is made again.
    pub image_revision: u64,
    pub figure_captured: bool,
    pub mode: ToolMode,
    pub view: ViewState,
    /// The canvas's own state: hover, live drag, selection across lines, the menu.
    pub canvas: crate::canvas_ui::CanvasUi,
    /// The canvas's size in points, as last drawn; (0, 0) before the first frame.
    pub canvas_size: (f64, f64),
    /// Fit the image at the next draw, once the canvas's size is known.
    pub fit_pending: bool,
    pub calib_expanded: bool,
    pub common_origin: bool,
    /// What is typed in the pending step's boxes.
    pub value_inputs: Vec<String>,
    /// Put the keyboard in the first of those boxes at the next draw.
    pub focus_value: bool,
    pub marks_hidden: bool,
    pub eyedropper: Option<EyedropperTarget>,
    pub active_handle: Option<String>,
    pub active_point: Option<usize>,
    pub selected: Vec<usize>,
    pub export_all: bool,
    /// The X values an export's rows stand at, and what is typed as the step between them.
    pub export_x: plottracer_engine::common_x::XValues,
    pub export_step: String,
    pub confirm: Option<Confirm>,
    /// What went wrong, for the sidebar's warning line.
    pub error: Option<String>,
    pub notice: Option<String>,
    /// What the last spider click has to say about where it landed.
    pub off_axis: Option<crate::table_actions::OffAxis>,
    /// The recorded measurements and their scale.
    pub measures: Measures,
    pub ruler: Ruler,
    pub image_editing: ImageEditing,
    /// What the calibration card holds beside the session, and the heatmap's cells (`calibration.rs`, `heatmap.rs`).
    pub calib: crate::calibration::Calibration,
    /// The readers' settings, runs and answers, the legend's armed drag, and the error bars card.
    pub extraction: crate::extraction::Extraction,
    pub legend_drag: Option<crate::legend_card::LegendDrag>,
    pub error_bars: crate::error_bars_card::ErrorBars,
    pub heatmap: crate::heatmap::Heatmap,
    pub analysis: crate::analysis::Analysis,
    /// An example that is a PDF was asked for.
    pub pdf_example: Option<&'static crate::examples::Example>,
    pub grid_removal: crate::grid_removal::GridRemoval,
    pub challenge: crate::challenge::Challenge,
    /// Where the picture came from, and every edit made to it.
    pub provenance: Provenance,
    /// What it was opened from, and the other figures (`documents.rs`, `figures.rs`).
    pub documents: crate::documents::Documents,
    pub(crate) history: History<Doc>,
    pub(crate) dirty: bool,
    pub suggestion: crate::suggestion::Suggestion,
    /// Counts the pictures put in hand, each a new document.
    pub(crate) figures_opened: u64,
    /// The session (`Tracked::generation`) an agent pressed Calibrate on; nobody has looked at it since.
    pub(crate) calibrated_by_agent: Option<u64>,
}

impl Default for Workspace {
    fn default() -> Self {
        let session = crate::documents::new_session("xy");
        let doc = Doc::new(&session, None, Measures::default(), Provenance::default(), Graphs::default());
        Workspace {
            session: Tracked::new(session),
            config_id: "xy".into(),
            graphs: Graphs::default(),
            second_axis: false,
            axis_doubted: false,
            image: None,
            image_name: String::new(),
            image_revision: 0,
            figure_captured: false,
            mode: ToolMode::Calibrate,
            view: ViewState { scale: 1.0, offset_x: 0.0, offset_y: 0.0 },
            canvas: Default::default(),
            canvas_size: (0.0, 0.0),
            fit_pending: false,
            calib_expanded: true,
            common_origin: true,
            value_inputs: Vec::new(),
            focus_value: false,
            marks_hidden: false,
            eyedropper: None,
            active_handle: None,
            active_point: None,
            selected: Vec::new(),
            export_all: false,
            export_x: Default::default(),
            export_step: String::new(),
            confirm: None,
            error: None,
            notice: None,
            off_axis: None,
            measures: Measures::default(),
            ruler: Ruler::default(),
            image_editing: ImageEditing::default(),
            calib: Default::default(),
            extraction: Default::default(),
            legend_drag: None,
            error_bars: Default::default(),
            heatmap: Default::default(),
            analysis: Default::default(),
            pdf_example: None,
            grid_removal: Default::default(),
            challenge: Default::default(),
            provenance: Provenance::default(),
            documents: Default::default(),
            history: History::new(doc),
            dirty: false,
            suggestion: Default::default(),
            figures_opened: 0,
            calibrated_by_agent: None,
        }
    }
}

impl Workspace {
    pub(crate) fn doc(&self) -> Doc {
        Doc::new(&self.session, self.image.clone(), self.measures.clone(), self.provenance.clone(), self.graphs.clone())
    }

    /// Record the document as it now stands: one undoable step.
    pub fn commit(&mut self) {
        self.refresh_fits();
        self.graphs_follow();
        let mut doc = self.doc();
        // a step that left the data alone shares it with the one before
        let before = self.history.present();
        if before.data == doc.data {
            doc.data = before.data.clone();
        }
        self.history.commit(doc);
        self.history.keep_within(MOST_KEPT, LEAST_STEPS, Doc::size);
        self.mark_unsaved();
    }

    /// Which state of the document this is.
    pub(crate) fn stamp(&self) -> u64 {
        self.history.present().stamp
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        if let Some(d) = self.history.undo() {
            self.restore(d);
        }
    }

    pub fn redo(&mut self) {
        if let Some(d) = self.history.redo() {
            self.restore(d);
        }
    }

    fn restore(&mut self, d: Doc) {
        let ticks = |w: &Workspace| {
            let a = w.session.get_category_axis();
            (a.get_axis_edges().map(|e| e.map(|p| (p.x, p.y))), a.get_convention(), a.get_categories().len(), a.get_tick_params().to_vec())
        };
        let ticks_were = ticks(self);
        let snapshot = unpacked(&d.session, &d.data);
        let another_graph = (d.graphs.active, d.graphs.list.len()) != (self.graphs.active, self.graphs.list.len());
        self.graphs = d.graphs;
        if d.config_id != self.config_id || another_graph {
            let mut next = crate::documents::new_session(&d.config_id);
            // a map measures up from the picture's foot
            next.set_image_height(d.image.as_ref().map_or(0.0, |i| i.height as f64));
            self.session.replace(next);
            self.config_id = d.config_id;
        }
        self.session.restore_state(&snapshot);
        // names on offer are each for a category by its number: on other categories they would name the wrong ones
        if ticks(self) != ticks_were {
            self.calib.name_offer = None;
        }
        self.measures = d.measures;
        self.provenance = d.provenance;
        self.ruler.abandon();
        let same_image = match (&self.image, &d.image) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same_image {
            self.set_image(d.image);
        }
        self.restore_card();
        self.extraction.document_restored();
        self.put_down_unusable_tool();
        self.clear_selection();
        self.prefill_values();
        if another_graph {
            self.graph_in_hand();
        }
        self.mark_unsaved();
    }

    pub(crate) fn set_image(&mut self, image: Option<Arc<Raster>>) {
        if let Some(i) = &image {
            self.session.set_image_height(i.height as f64);
        }
        self.image = image;
        self.image_revision += 1;
        self.fit_pending = true;
        self.restore_heatmap();
    }

    /// The picture as an edit left it; `refit` shows the whole of it again.
    pub(crate) fn replace_image(&mut self, image: Arc<Raster>, refit: bool) {
        let pending = self.fit_pending;
        self.set_image(Some(image));
        self.fit_pending = refit || pending;
    }

    pub fn clear_selection(&mut self) {
        self.ruler.active = None;
        self.selected.clear();
        self.canvas.lines.clear();
        self.canvas.picked = None;
        self.active_point = None;
        self.active_handle = None;
    }

    // ---------------------------------------------------------------- opening and capturing

    /// Open an image, asking first when that would lose unsaved work.
    pub fn request_open_image(&mut self, raster: Raster, name: String) {
        let raster = Arc::new(raster);
        if self.dirty {
            self.confirm = Some(Confirm::Discard(Box::new(AfterDiscard::OpenImage { raster, name })));
        } else {
            self.open_image(raster, name);
        }
    }

    /// A clean document over this image, under the graph type in use: nothing of the old figure is inherited.
    pub fn open_image(&mut self, raster: Arc<Raster>, name: String) {
        self.start_document(Some(raster), name);
    }

    /// How the app opens: an XY graph and no image.
    pub fn close_document(&mut self) {
        self.config_id = "xy".into();
        self.start_document(None, String::new());
    }

    /// Undo starts again from the document as it now stands, with nothing unsaved.
    pub(crate) fn restart_history(&mut self) {
        self.prefill_values();
        self.history.reset(self.doc());
        self.dirty = false;
    }

    fn start_document(&mut self, raster: Option<Arc<Raster>>, name: String) {
        self.second_axis = false;
        self.figures_opened += 1;
        // another figure's step means nothing here
        self.export_x = Default::default();
        self.export_step.clear();
        self.session.replace(crate::documents::new_session(&self.config_id));
        self.clear_measurements();
        self.graphs = Graphs::default();
        self.provenance = Provenance::default();
        self.image_editing = ImageEditing::default();
        self.documents.forget();
        self.suggestion.forget();
        self.set_image(raster);
        self.forget_card();
        self.extraction.forget_figure();
        self.error_bars.forget_figure();
        self.legend_drag = None;
        self.common_origin = true;
        self.analysis.forget_figure();
        self.eyedropper = None;
        self.image_name = name;
        self.figure_captured = false;
        self.mode = ToolMode::Calibrate;
        self.calib_expanded = true;
        self.error = None;
        self.notice = None;
        self.clear_selection();
        self.prefill_values();
        self.history.reset(self.doc());
        self.dirty = false;
    }

    /// The part of the image the window shows, in whole image pixels.
    pub fn view_image_rect(&self) -> Option<(usize, usize, usize, usize)> {
        let img = self.image.as_ref()?;
        let (ax, ay) = screen_to_image(self.view, 0.0, 0.0);
        let (bx, by) = screen_to_image(self.view, self.canvas_size.0, self.canvas_size.1);
        let (x0, y0) = (ax.floor().max(0.0), ay.floor().max(0.0));
        let (x1, y1) = (bx.ceil().min(img.width as f64), by.ceil().min(img.height as f64));
        (x1 - x0 >= 1.0 && y1 - y0 >= 1.0).then_some((x0 as usize, y0 as usize, (x1 - x0) as usize, (y1 - y0) as usize))
    }

    /// Freeze what the window shows as the figure of record. The whole image in view is kept as it is.
    pub fn capture_figure(&mut self) {
        let captured = match self.view_image_rect() {
            Some((x, y, w, h)) => self.capture_rect(&CropRect { x: x as f64, y: y as f64, width: w as f64, height: h as f64 }),
            None => Err("Load an image before capturing the figure.".into()),
        };
        if let Err(why) = captured {
            self.error = Some(why);
        }
    }

    /// Freeze this part of the picture as the figure of record, or say why not.
    pub(crate) fn capture_rect(&mut self, rect: &CropRect) -> Result<(), String> {
        let img = self.image.clone().ok_or("Load an image before capturing the figure.")?;
        const NONE: &str = "That rectangle holds none of the figure.";
        let c = clamp_crop_rect(rect, img.width as f64, img.height as f64).ok_or(NONE)?;
        if (c.x, c.y, c.width, c.height) != (0.0, 0.0, img.width as f64, img.height as f64) {
            let cut = crop_image(&img.rgba, img.width, img.height, rect).ok_or(NONE)?;
            self.take_edited_image(cut, true);
        }
        self.figure_captured = true;
        self.mode = ToolMode::Calibrate;
        self.error = None;
        self.history.reset(self.doc());
        self.prefill_values();
        self.suggestion.captured();
        Ok(())
    }

    // ---------------------------------------------------------------- graph type

    pub fn request_type(&mut self, id: &str) {
        self.suggestion.picked_by_hand();
        if id == self.config_id {
            return;
        }
        // a graph just added holds nothing yet
        let nothing_lost = self.graphs.several() && !self.graph_has_work();
        if self.dirty && !nothing_lost {
            self.confirm = Some(Confirm::Discard(Box::new(AfterDiscard::ChangeType(id.to_string()))));
        } else {
            self.change_type(id);
        }
    }

    /// Switch graph type. A calibration the new type can use is kept, with the rectangles marked on the picture.
    pub fn change_type(&mut self, id: &str) {
        self.suggestion.picked_by_hand();
        let next_config = all_axes_type_configs().into_iter().find(|c| c.id == id).unwrap_or_else(xy_axes_config);
        self.clear_measurements();
        let keep = self.session.is_calibrated() && calibration_compatible(self.session.get_config(), &next_config);
        let inputs = keep.then(|| self.session.get_calibration_inputs());
        let id = next_config.id.to_string();
        let mut next = crate::documents::new_session(&id);
        if let Some(i) = &self.image {
            next.set_image_height(i.height as f64);
        }
        if let Some(inputs) = &inputs {
            next.adopt_calibration(inputs);
        }
        next.set_not_data_regions(&self.session.get_not_data_regions());
        if let Some(area) = self.session.get_data_area() {
            next.set_data_area(area);
        }
        self.session.replace(next);
        self.config_id = id;
        // the axis is where it was, so its printed names are read for this type too
        let names = self.calib.label_row.take().filter(|_| keep && self.session.get_category_axis().get_axis_edges().is_some());
        self.forget_card();
        self.calib.read_label_row = names.is_some();
        self.calib.label_row = names;
        self.extraction.forget_figure();
        self.error_bars.forget_figure();
        self.legend_drag = None;
        self.common_origin = true;
        self.analysis.forget_figure();
        self.eyedropper = None;
        self.restore_heatmap();
        self.mode = if keep { ToolMode::Pan } else { ToolMode::Calibrate };
        self.calib_expanded = !keep;
        self.clear_selection();
        self.prefill_values();
        self.commit();
    }

    // ---------------------------------------------------------------- calibration

    /// The current step's boxes, holding what the step offers.
    pub fn prefill_values(&mut self) {
        self.value_inputs = self
            .session
            .get_current_step()
            .map(|s| s.value_fields.iter().map(|f| f.default_value.clone().unwrap_or_default()).collect())
            .unwrap_or_default();
    }

    /// While the shared corner is on, the step in hand takes the pixel already placed for its partner. Returns
    /// whether one was taken.
    pub fn adopt_common_origin(&mut self) -> bool {
        let mut adopted = false;
        for _ in 0..8 {
            let step = self.session.get_current_step();
            let reuse = {
                let placed = self.session.get_placed_points();
                common_origin_reuse(
                    self.session.get_config(),
                    self.shares_corner(),
                    step.as_ref().map(|s| s.key.as_str()),
                    &|k| placed.has(k),
                    step.as_ref(),
                )
            };
            let Some((from, prefill)) = reuse else { break };
            if !self.session.reuse_step_pixel(&from, true) {
                break;
            }
            adopted = true;
            if step.is_some_and(|s| !s.value_fields.is_empty()) {
                self.prefill_values();
                for (box_, v) in self.value_inputs.iter_mut().zip(prefill) {
                    *box_ = v;
                }
                self.focus_value = true;
                break;
            }
        }
        adopted
    }

    /// The two axes start from one corner. An axis of names has none: its first name stands beside the corner.
    pub fn shares_corner(&self) -> bool {
        self.common_origin && !self.has_names_axis()
    }

    pub fn set_common_origin(&mut self, on: bool) {
        self.common_origin = on;
        let changed = if on { self.adopt_common_origin() } else { self.session.withdraw_reused_pixels() };
        if changed {
            self.commit();
        }
    }

    pub fn confirm_value(&mut self) {
        let values = self.value_inputs.clone();
        if self.session.confirm_calibration_values(&values) {
            self.prefill_values();
            self.adopt_common_origin();
            self.commit();
        }
    }

    pub fn choose_step(&mut self, key: &str) {
        self.mode = ToolMode::Calibrate;
        self.calib.data_area_chosen = false;
        self.active_handle = None;
        if self.session.choose_step(key) {
            self.prefill_values();
        }
    }

    pub fn run_calibration(&mut self) {
        self.calibrated_by_agent = None;
        if !self.session.run_calibration() {
            return;
        }
        if self.keeps_card_open() {
            self.calib_expanded = true;
        } else {
            self.mode = ToolMode::Pan;
            self.calib_expanded = false;
        }
        self.after_calibrate();
    }

    /// Reset, asking first when it would take data with it, and doing nothing when there is nothing to reset.
    pub fn request_reset(&mut self) {
        if !self.measures.is_empty() || self.session.get_dataset_infos().iter().any(|d| d.point_count > 0) {
            self.confirm = Some(Confirm::ResetCalibration);
        } else if self.session.is_calibrated() || !self.session.get_placed_points().0.is_empty() {
            self.reset_calibration();
        }
    }

    /// Start the calibration over; the points go with it, as in the web app.
    pub fn reset_calibration(&mut self) {
        self.session.reset();
        self.forget_card();
        self.restore_heatmap();
        self.clear_measurements();
        self.mode = ToolMode::Calibrate;
        self.calib_expanded = true;
        self.clear_selection();
        self.prefill_values();
        self.commit();
    }

    // ---------------------------------------------------------------- the canvas

    pub fn canvas_click(&mut self, x: f64, y: f64) {
        if inert_while_marks_hidden(self.mode.as_str(), self.marks_hidden) {
            return;
        }
        let route = route_canvas_click(&CanvasClickInput {
            eyedropper: self.eyedropper,
            mode: self.mode,
            figure_captured: self.figure_captured,
            has_image: Some(self.image.is_some()),
            reads_cells_from_a_grid: Some(self.config_id == "heatmap"),
        });
        match route {
            CanvasClickRoute::CaptureFirst { message } => self.error = Some(message),
            CanvasClickRoute::Calibrate => match self.session.handle_calibration_click(x, y) {
                CalibrationClickResult::AwaitingValue => {
                    self.prefill_values();
                    self.focus_value = true;
                    self.error = None;
                }
                CalibrationClickResult::PointPlaced => {
                    self.prefill_values();
                    self.adopt_common_origin();
                    self.error = None;
                    self.commit();
                }
                CalibrationClickResult::Ignored => {}
            },
            CanvasClickRoute::AddPoint => self.place_point(x, y),
            CanvasClickRoute::Measure => self.measure_click(x, y),
            CanvasClickRoute::SelectCell => self.pick_cell_at(x, y),
            CanvasClickRoute::ClearSelection => self.select_at(x, y),
            CanvasClickRoute::Cut => self.cut_at(x, y),
            CanvasClickRoute::SegmentFill => self.fill_region_at(x, y),
            CanvasClickRoute::Interpolate => self.add_anchor(x, y),
            _ => {}
        }
    }

    pub fn clear_points(&mut self) {
        self.session.clear_points();
        self.clear_selection();
        self.commit();
    }

    /// The answer to the open question.
    pub fn answer(&mut self, yes: bool) {
        let Some(q) = self.confirm.take() else { return };
        if !yes {
            return;
        }
        match q {
            Confirm::Capture => self.capture_figure(),
            Confirm::ClearPoints => self.clear_points(),
            Confirm::ResetCalibration => self.reset_calibration(),
            Confirm::DeleteSeries { index, .. } => self.delete_series(index),
            Confirm::DeleteGraph { index, .. } => self.delete_graph(index),
            Confirm::RemoveFigure => self.remove_figure(),
            Confirm::Discard(then) => match *then {
                AfterDiscard::Do(what) => self.documents.wanted = Some(what),
                AfterDiscard::ChangeType(id) => self.change_type(&id),
                AfterDiscard::OpenImage { raster, name } => self.open_image(raster, name),
                AfterDiscard::OpenExample(id) => self.open_example(id),
                AfterDiscard::StartChallenge => self.start_challenge(),
            },
        }
    }
}

/// The active series' point a marker id names.
pub fn point_index(id: &str) -> Option<usize> {
    id.strip_prefix("point-")?.parse().ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn figure() -> Raster {
        Raster { rgba: vec![255; 400 * 300 * 4], width: 400, height: 300 }
    }

    pub fn captured() -> Workspace {
        let mut w = Workspace::default();
        w.request_open_image(figure(), "fig.png".into());
        w.canvas_size = (400.0, 300.0);
        w.fit();
        w.capture_figure();
        w
    }

    fn step(w: &mut Workspace, x: f64, y: f64, v: &str) {
        w.canvas_click(x, y);
        w.value_inputs[0] = v.into();
        w.confirm_value();
    }

    /// X1 and Y1 share the corner, so the walk is three clicks and four values.
    pub fn calibrated() -> Workspace {
        let mut w = captured();
        step(&mut w, 50.0, 250.0, "0");
        step(&mut w, 350.0, 250.0, "10");
        assert_eq!(w.session.get_pending_pixel(), Some((50.0, 250.0)), "the shared corner is taken");
        w.value_inputs[0] = "0".into();
        w.confirm_value();
        step(&mut w, 50.0, 50.0, "100");
        w.run_calibration();
        assert!(w.session.is_calibrated(), "{:?}", w.session.get_calibration_error());
        w
    }

    #[test]
    fn a_click_before_capture_says_to_capture_first() {
        let mut w = Workspace::default();
        w.request_open_image(figure(), "fig.png".into());
        w.canvas_click(50.0, 50.0);
        assert_eq!(w.error.as_deref(), Some(plottracer_engine::canvas_click_route::CAPTURE_FIRST));
    }

    #[test]
    fn capture_keeps_what_the_window_shows() {
        let mut w = Workspace::default();
        w.request_open_image(figure(), "fig.png".into());
        w.canvas_size = (200.0, 100.0);
        w.view = ViewState { scale: 1.0, offset_x: -10.0, offset_y: -20.0 };
        w.capture_figure();
        let i = w.image.as_ref().unwrap();
        assert_eq!((i.width, i.height, w.figure_captured), (200, 100, true));
    }

    #[test]
    fn a_calibrated_figure_reads_a_placed_point() {
        let mut w = calibrated();
        assert_eq!((w.mode, w.calib_expanded), (ToolMode::Pan, false));
        w.mode = ToolMode::PlacePoint;
        w.canvas_click(200.0, 150.0);
        let d = w.session.get_data_points()[0].data.clone().unwrap();
        assert!((d[0] - 5.0).abs() < 1e-9 && (d[1] - 50.0).abs() < 1e-9, "{d:?}");
        assert_eq!(w.active_point, Some(0));
    }

    #[test]
    fn undo_takes_a_point_back_and_redo_returns_it() {
        let mut w = calibrated();
        w.mode = ToolMode::PlacePoint;
        w.canvas_click(200.0, 150.0);
        w.undo();
        assert_eq!(w.session.get_data_points().len(), 0);
        assert!(w.session.is_calibrated());
        w.redo();
        assert_eq!(w.session.get_data_points().len(), 1);
    }

    #[test]
    fn unsaved_work_is_asked_about_before_another_image() {
        let mut w = calibrated();
        w.request_open_image(figure(), "other.png".into());
        assert_eq!(w.image_name, "fig.png");
        w.answer(false);
        assert_eq!(w.image_name, "fig.png");
        w.request_open_image(figure(), "other.png".into());
        w.answer(true);
        assert_eq!((w.image_name.as_str(), w.session.is_calibrated(), w.is_dirty()), ("other.png", false, false));
    }

    #[test]
    fn a_type_that_can_use_the_calibration_keeps_it() {
        let mut w = calibrated();
        w.change_type("contour");
        assert_eq!((w.config_id.as_str(), w.session.is_calibrated()), ("contour", true));
        w.change_type("pie");
        assert!(!w.session.is_calibrated());
    }

    #[test]
    fn hidden_marks_leave_the_canvas_inert() {
        let mut w = calibrated();
        w.mode = ToolMode::PlacePoint;
        w.marks_hidden = true;
        w.canvas_click(200.0, 150.0);
        assert_eq!(w.session.get_data_points().len(), 0);
    }
}
