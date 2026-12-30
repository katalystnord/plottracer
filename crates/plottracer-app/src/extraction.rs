//! What the Data extraction card holds and does beside the session (`Workspace.tsx`'s extraction handlers). The readers
//! themselves are in `extraction_runs.rs`; here are the settings, what they said, and how a run gets its thread.
//!
//! A run works on a copy of the document in a thread of its own, and is taken over whole when it is done: one undo
//! step, never half of one. A document changed meanwhile keeps the change, and the run's result is dropped and said so.

use crate::format::rgb_to_hex;
use crate::places::LinePlace;
use crate::raster::Raster;
use crate::status_ring::Share;
use crate::workspace::Workspace;
use plottracer_core::algorithms::axis_ink::AxisSide;
use plottracer_core::algorithms::color_filter::FilterRegion;
use plottracer_core::algorithms::detected_bars::BarBox;
use plottracer_core::algorithms::find_lines::from_drawing::PlacedDrawing;
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::find_lines::labels::RawRead;
use plottracer_core::algorithms::find_lines::levels::{infer_levels_in_scale, LevelInput, LevelSource};
use plottracer_core::algorithms::grid_removal::hex_to_rgb;
use plottracer_core::algorithms::sample_pixel::{sample_ink_rgb, sample_pixel_rgb, PixelSource};
use plottracer_core::algorithms::spider_trace::SpiderTraceOptions;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_engine::auto_extract::auto_extract_all_greyed;
use plottracer_engine::ocr_words_to_ticks::TickReading;
use plottracer_models::reader::Band;
use plottracer_engine::axes_type_configs::option_bool;
use plottracer_engine::calibration_session::{CalibrationSession, SessionSnapshot};
use plottracer_engine::canvas_click_route::{index_of_placed_point, EyedropperTarget};
use plottracer_engine::color_trace_run::{picked_colour_adopts, tracing_a_different_colour};
use plottracer_engine::contour_level::ContourLevelSource;
use plottracer_engine::data_area::{search_area, DataArea};
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::image_edit::CropRect;
use plottracer_engine::legend_read::OcrWord;
use plottracer_engine::picture_axes::Detection;
use plottracer_engine::seen_markers::SeenMarker;
use plottracer_engine::segment_fill_run::{run_segment_fill, Region};
use plottracer_engine::spider_trace_run::spider_box_region;
use plottracer_engine::tool_mode::{data_extraction_tools_for, find_lines_kind, ToolMode, AUTO_EXTRACT_MODES, DATA_EXTRACTION_MODES};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

/// What reads the picture for a run: the detector and the text reader. Every method blocks, and is only ever called
/// from a run's own thread; an `Err` is the sentence that says why there is no answer.
pub trait FigureReaders: Send + Sync {
    /// The chart's parts: the legend and its samples, every drawn bar as one box, the labels.
    fn elements(&self, img: &Raster) -> Result<Vec<Detection>, String>;
    /// The markers on the picture, the legend's among them, surest first.
    fn markers(&self, _img: &Raster) -> Result<Vec<SeenMarker>, String> {
        Ok(Vec::new())
    }
    /// How likely a figure with an X and a Y axis is a scatter plot and no line chart, 0 to 1.
    fn scatter(&self, _img: &Raster) -> Result<f64, String> {
        Err(String::new())
    }
    /// The words in a part of the picture, in the picture's own pixels. `whiten_color` takes colored ink away first.
    fn words(&self, img: &Raster, part: &CropRect, whiten_color: bool) -> Result<Vec<OcrWord>, String>;
    /// The names in a row of printed labels, each with the band it stands at.
    fn names(&self, img: &Raster, band: Band) -> Result<Vec<TickReading>, String>;
    /// One contour label, upright and cleaned, with the confidence as 0 to 1.
    fn label(&self, crop: &Raster) -> Result<RawRead, String>;
}

/// The figure's drawing (a PDF's own lines and text), placed on the picture as it stands. Only for a figure that is
/// drawn, or partly drawn: a scan has none. Whoever edits the picture places it again.
pub struct FigureDrawing {
    pub placed: PlacedDrawing,
    pub text: Vec<PlacedText>,
}

/// A picture and what the detector saw on it.
pub(crate) type PartsSeen = Option<(Arc<Raster>, Arc<Vec<Detection>>)>;

/// The card's settings and what a run reads from: all that is copied to a run's thread.
#[derive(Clone)]
pub struct ExtractionInputs {
    /// As typed: it may be no color at all, and is refused where it is used.
    pub color: String,
    pub tolerance: f64,
    /// Scattered points, instead of a curve.
    pub scattered: bool,
    pub min_blob: f64,
    pub fill_threshold: f64,
    pub points_per_trace: usize,
    pub read_contour_labels: bool,
    pub label_confidence: f64,
    pub drawing: Option<Arc<FigureDrawing>>,
    pub readers: Option<Arc<dyn FigureReaders>>,
    /// The detector's bars and the picture they were asked for.
    pub(crate) parts_seen: PartsSeen,
    /// The side the value axis of the graph in hand stands on, where the figure has one on either side.
    pub(crate) value_side: Option<AxisSide>,
}

impl Default for ExtractionInputs {
    fn default() -> Self {
        ExtractionInputs {
            color: "#000000".into(),
            tolerance: 60.0,
            scattered: false,
            min_blob: 3.0,
            fill_threshold: 40.0,
            points_per_trace: 500,
            read_contour_labels: true,
            label_confidence: 0.8,
            drawing: None,
            readers: None,
            parts_seen: None,
            value_side: None,
        }
    }
}

/// What the tools said; a run's thread hands its own back whole.
#[derive(Clone, Default)]
pub struct Said {
    /// Colour trace's last word.
    pub info: Option<String>,
    /// Find lines' last word.
    pub summary: Option<String>,
    pub fill_notice: Option<String>,
    /// Auto-extract's report, a line per series.
    pub auto: Option<Vec<String>>,
    /// Check against the figure's last word: its own press, or the end of Auto-extract.
    pub check: Option<String>,
    /// Why nothing was read: a run's own word for the bottom bar, handed on to it at once.
    pub refusal: Option<String>,
    /// Bars that look like legend swatches: not recorded, and offered back.
    pub held_back: Vec<BarBox>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RunKind {
    Trace,
    FindLines,
    /// Only the line through this pixel.
    FindOne([f64; 2]),
    AutoExtract,
    /// The record laid back over the figure; it changes nothing and lists where they disagree.
    Check,
    DetectLegend,
    /// A bubble chart's size key, in this box: x, y, width, height.
    ReadSizeKey([f64; 4]),
}

enum News {
    Busy(String, Option<Share>),
    Done(Box<Finished>),
}

struct Finished {
    session: SessionSnapshot,
    changed: bool,
    said: Said,
    places: Vec<LinePlace>,
    parts_seen: PartsSeen,
}

pub struct Running {
    pub kind: RunKind,
    /// What it is doing now ("Reading labels 3 of 9…").
    pub busy: String,
    share: Option<Share>,
    news: Receiver<News>,
    /// When something was last heard of it.
    heard: Instant,
    /// The document it was started on.
    session: u64,
    image: u64,
    /// Raised when nobody waits for it any more.
    given_up: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.given_up.store(true, Ordering::Relaxed);
    }
}

/// How long a run may be silent before it is given up.
const SILENCE: Duration = Duration::from_secs(120);

#[derive(Default)]
pub struct Extraction {
    pub inputs: ExtractionInputs,
    /// Where the color was picked, for the little crop beside it; None once a color is typed.
    pub picked_at: Option<(f64, f64)>,
    pub said: Said,
    /// Why the last region could not be filled.
    pub fill_error: Option<String>,
    pub places: Vec<LinePlace>,
    pub name_notice: Option<String>,
    /// The settings the tolerance and the threshold were last started from.
    pub(crate) started_from: Option<(f64, f64)>,
    pub(crate) pictures: crate::extraction_card::Pictures,
    /// The figure's bubbles, found once for every click on it.
    pub(crate) bubbles: crate::bubbles::Seen,
    /// The colors of the series a bubble chart is being read into.
    pub(crate) other_bubbles: Vec<plottracer_core::algorithms::find_lines::ink::Rgb>,
    /// The run in hand takes every bubble, whatever its color.
    pub every_bubble: bool,
    /// Whether the figure looks like a scatter plot, asked at each Auto-extract.
    pub scattered: Option<bool>,
    /// The markers seen in the picture while its words were in it, for the run that begins.
    pub(crate) seen_with_words: Option<Vec<plottracer_engine::seen_markers::SeenMarker>>,
    asked: Option<RunKind>,
    pub run: Option<Running>,
    /// The state of the document the last run left, when it changed it (`Workspace::stamp`).
    pub(crate) applied: Option<u64>,
    /// The record `said.check` is about: after an edit it says nothing any more.
    pub(crate) checked: Option<u64>,
    /// A run's thread talks through this; only a run's own copy of the document has one.
    pub(crate) line: Option<Line>,
}

/// From a run's thread to the window.
#[derive(Clone)]
pub(crate) struct Line {
    tx: Sender<News>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Extraction {
    pub fn busy(&self) -> bool {
        self.run.is_some() || self.asked.is_some()
    }

    /// How far the run is, when it knows how much there is to do.
    pub fn share(&self) -> Option<Share> {
        self.run.as_ref()?.share
    }

    pub(crate) fn tell(&self, busy: String, share: Option<Share>) {
        if let Some(l) = &self.line {
            let _ = l.tx.send(News::Busy(busy, share));
            (l.wake)();
        }
    }

    /// The document was rolled back: what was said about a result may be about one that is gone.
    pub fn document_restored(&mut self) {
        self.fill_error = None;
        self.said.held_back.clear();
        self.places.clear();
        self.said.summary = None;
        self.said.fill_notice = None;
    }

    /// Another figure: nothing said about the last one stays, and a run on it is let go.
    pub fn forget_figure(&mut self) {
        self.document_restored();
        self.said = Said::default();
        self.picked_at = None;
        self.run = None;
        self.asked = None;
        self.inputs.parts_seen = None;
    }
}

pub fn bars_from_boxes(boxes: &[BarBox]) -> Vec<((f64, f64), (f64, f64))> {
    boxes.iter().map(|b| ((b.start.x, b.start.y), (b.end.x, b.end.y))).collect()
}

/// A run in a browser, between two frames of the page. It cannot wait for the models there, so it goes until it meets
/// something it has to know; the models read that, and it goes again from the start with the answers.
#[cfg(target_arch = "wasm32")]
fn go_until_known(go: impl Fn() -> Finished + 'static, back: Line, given_up: Arc<AtomicBool>) -> Result<(), String> {
    use crate::extraction_readers::later;
    /// More than any run needs: the legend, its words, the bars, the labels.
    const MOST_GOES: usize = 8;
    let tell = move |n: News| {
        let _ = back.tx.send(n);
        (back.wake)();
    };
    wasm_bindgen_futures::spawn_local(async move {
        let models = plottracer_models::Models;
        later::begin();
        for n in 1..=MOST_GOES {
            crate::web::pause(40).await;
            if given_up.load(Ordering::Relaxed) {
                return;
            }
            let done = go();
            let asked = later::asked();
            if asked.is_empty() || n == MOST_GOES {
                tell(News::Done(Box::new(done)));
                break;
            }
            let all = asked.len();
            for (i, (question, of, img)) in asked.into_iter().enumerate() {
                let size = (img.width, img.height);
                let mut pending = models.put(question.clone(), img, size, || {});
                let answer = loop {
                    if let Some(a) = pending.poll() {
                        break a;
                    }
                    if given_up.load(Ordering::Relaxed) {
                        return;
                    }
                    let doing = if all > 1 { format!("Reading labels {} of {all}\u{2026}", i + 1) } else { "Reading the figure\u{2026}".into() };
                    tell(News::Busy(models.fetching().unwrap_or(doing), (all > 1).then_some((i, all))));
                    crate::web::pause(100).await;
                };
                later::tell(question, of, answer);
            }
        }
        later::begin();
    });
    Ok(())
}

impl Workspace {
    /// Of a figure with a value axis at the left and one at the right, the side of the graph in hand's.
    fn value_side(&self) -> Option<AxisSide> {
        if !(self.second_axis || self.graphs.several()) {
            return None;
        }
        let plot = self.session.get_data_area()?;
        let at = self.session.get_placed_points().get(crate::graphs::first_value_step(&self.session)?)?.px;
        Some(if at > plot.x + plot.width / 2.0 { AxisSide::Right } else { AxisSide::Left })
    }

    // ---------------------------------------------------------------- a run and its thread

    /// Start a run at the next frame. One at a time: a second is not taken.
    pub fn ask_run(&mut self, kind: RunKind) {
        if self.extraction.busy() || self.image.is_none() {
            return;
        }
        match kind {
            RunKind::Trace => self.extraction.said.info = None,
            RunKind::FindLines | RunKind::FindOne(_) => {
                self.extraction.said.summary = None;
                self.extraction.said.fill_notice = None;
            }
            RunKind::AutoExtract => self.extraction.said.auto = None,
            RunKind::Check | RunKind::DetectLegend | RunKind::ReadSizeKey(_) => {}
        }
        self.extraction.said.check = None;
        self.calib.refusal = None;
        self.extraction.inputs.value_side = self.value_side();
        self.extraction.asked = Some(kind);
    }

    /// Start what was asked for, and take over what is done. Called every frame; `wake` asks for another.
    pub fn follow_run(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        if let Some(kind) = self.extraction.asked.take() {
            let (tx, rx) = channel();
            let line = Line { tx, wake: Arc::new(wake) };
            let back = line.clone();
            let session = self.session.revision();
            let busy = match kind {
                RunKind::FindLines | RunKind::FindOne(_) => "Finding lines\u{2026}".to_string(),
                _ => String::new(),
            };
            let copy = (self.config_id.clone(), self.session.capture_state(), self.image.clone(), self.extraction.inputs.clone(), self.extraction.said.clone(), self.extraction.places.clone());
            let job = kind.clone();
            let given_up = Arc::new(AtomicBool::new(false));
            let flag = given_up.clone();
            let go = move || {
                let (config_id, snapshot, image, inputs, said, places) = &copy;
                let mut w = Workspace::working_copy(config_id, snapshot, image.clone());
                w.extraction.inputs = inputs.clone();
                w.extraction.said = said.clone();
                w.extraction.places = places.clone();
                w.extraction.line = Some(line.clone());
                let changed = w.carry_out(&job);
                let e = std::mem::take(&mut w.extraction);
                Finished { session: w.session.capture_state(), changed, said: e.said, places: e.places, parts_seen: e.inputs.parts_seen }
            };
            #[cfg(not(target_arch = "wasm32"))]
            let started = crate::background::start("extraction", move || {
                plottracer_core::given_up::watch(flag);
                let _ = back.tx.send(News::Done(Box::new(go())));
                (back.wake)();
            });
            #[cfg(target_arch = "wasm32")]
            let started = go_until_known(go, back, flag);
            match started {
                Ok(_) => self.extraction.run = Some(Running { kind, busy, share: None, news: rx, heard: Instant::now(), session, image: self.image_revision, given_up }),
                Err(e) => self.refuse_run(&kind, format!("The reading could not be started: {e}")),
            }
            return;
        }
        let Some(run) = &mut self.extraction.run else { return };
        loop {
            match run.news.try_recv() {
                Ok(News::Busy(t, share)) => {
                    (run.busy, run.share) = (t, share);
                    run.heard = Instant::now();
                }
                Ok(News::Done(f)) => {
                    let (kind, session, image) = (run.kind.clone(), run.session, run.image);
                    self.extraction.run = None;
                    return self.take_over(&kind, *f, session, image);
                }
                Err(TryRecvError::Empty) if run.heard.elapsed() > SILENCE => {
                    let kind = run.kind.clone();
                    self.extraction.run = None;
                    let t = match kind {
                        RunKind::FindLines | RunKind::FindOne(_) => "Find lines did not finish within two minutes, so it was stopped. Try a smaller plot box, or crop the figure first.",
                        _ => "The reading did not finish within two minutes, so it was stopped. Crop the figure first, or read one series at a time.",
                    };
                    return self.refuse_run(&kind, t.into());
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    let kind = run.kind.clone();
                    self.extraction.run = None;
                    return self.refuse_run(&kind, "Find lines failed: the worker stopped".replace("Find lines", what_ran(&kind)));
                }
            }
        }
    }

    /// Carry a run out here and now (for a test, or a caller that has a thread already).
    pub fn run_now(&mut self, kind: RunKind) {
        self.ask_run(kind);
        while self.extraction.busy() {
            self.follow_run(|| {});
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The document in another thread: the same session, picture and type, and nothing of the window.
    fn working_copy(config_id: &str, session: &SessionSnapshot, image: Option<Arc<Raster>>) -> Workspace {
        let mut w = Workspace::default();
        w.config_id = config_id.to_string();
        w.session.replace(CalibrationSession::new(plottracer_engine::axes_type_configs::config_by_id(config_id).unwrap_or_else(plottracer_engine::axes_type_configs::xy_axes_config)));
        if let Some(i) = &image {
            w.session.set_image_height(i.height as f64);
        }
        w.session.restore_state(session);
        w.image = image;
        w
    }

    /// The run itself, on this document. Returns whether the document changed.
    fn carry_out(&mut self, kind: &RunKind) -> bool {
        match kind {
            RunKind::Trace => {
                let hex = self.extraction.inputs.color.clone();
                let scattered = self.extraction.inputs.scattered || find_lines_kind(&self.config_id).is_some();
                self.trace_color(&hex, scattered, None)
            }
            RunKind::FindLines => self.find_lines(None, &Default::default()).found.is_some(),
            RunKind::FindOne(at) => self.find_lines(None, &crate::extraction_runs::FindOptions { at: Some(*at), ..Default::default() }).found.is_some(),
            RunKind::AutoExtract if self.is_heatmap() => self.auto_extract_cells(),
            RunKind::AutoExtract if self.is_pie() => self.auto_extract_slices(),
            RunKind::AutoExtract => self.auto_extract(),
            RunKind::DetectLegend => self.detect_legend(),
            RunKind::Check => {
                self.check_figure();
                false
            }
            &RunKind::ReadSizeKey([x, y, width, height]) => self.read_key_box(DataArea { x, y, width, height }),
        }
    }

    fn take_over(&mut self, kind: &RunKind, f: Finished, session: u64, image: u64) {
        self.extraction.inputs.parts_seen = f.parts_seen;
        if (f.changed || *kind == RunKind::Check) && (self.session.revision(), self.image_revision) != (session, image) {
            return self.refuse_run(kind, format!("The figure changed while {} ran, so its result was dropped.", what_ran(kind)));
        }
        self.extraction.said = f.said;
        self.calib.refusal = self.extraction.said.refusal.take();
        if *kind == RunKind::Check {
            self.extraction.places = f.places;
        } else if f.changed {
            self.extraction.places = f.places;
            self.session.restore_state(&f.session);
            if self.is_heatmap() {
                self.restore_heatmap();
            }
            self.clear_selection();
            self.commit();
            self.extraction.applied = Some(self.stamp());
        }
        self.extraction.checked = self.extraction.said.check.is_some().then(|| self.session.revision());
    }

    fn refuse_run(&mut self, kind: &RunKind, why: String) {
        match kind {
            RunKind::Trace => self.extraction.said.info = Some(why),
            RunKind::FindLines | RunKind::FindOne(_) => self.extraction.said.summary = Some(why),
            RunKind::AutoExtract | RunKind::Check | RunKind::DetectLegend | RunKind::ReadSizeKey(_) => self.calib.refusal = Some(why),
        }
    }

    // ---------------------------------------------------------------- where the readers look

    /// Why Auto-extract is grayed on this figure, or None when it applies.
    pub fn auto_extract_greyed(&self) -> Option<&'static str> {
        let by_hand = self.challenge.by_hand();
        if (self.is_heatmap() || self.is_pie()) && !by_hand {
            return None;
        }
        auto_extract_all_greyed(&self.session.auto_extract_config(), by_hand)
    }

    /// Every automatic tool searches the data area; with none marked, a spider's web, else the whole figure (None).
    pub fn search_region(&self) -> Option<FilterRegion> {
        let web = match self.session.get_axes() {
            Some(AnyAxes::Spider(s)) => spider_box_region(Some(s), SpiderTraceOptions::default().overshoot),
            _ => None,
        };
        let area = self.session.get_data_area().map(|a| FilterRegion { x: a.x, y: a.y, width: a.width, height: a.height });
        search_area(area.as_ref(), web.as_ref())
    }

    // ---------------------------------------------------------------- the card's gestures

    /// Pick one of the card's tools: what the last one said goes with it.
    pub fn pick_extraction_tool(&mut self, tool: ToolMode) {
        self.extraction.fill_error = None;
        self.extraction.said.info = None;
        self.set_mode(tool);
    }

    /// The color as typed; it was picked nowhere, so there is no crop to show.
    pub fn type_color(&mut self, text: String) {
        self.extraction.inputs.color = text;
        self.extraction.picked_at = None;
    }

    /// The eyedropper's click for this card: the color to read, or the one line to find.
    pub fn pick_trace_color(&mut self, target: EyedropperTarget, x: f64, y: f64) {
        self.eyedropper = None;
        let Some(img) = self.image.clone() else { return };
        let src = PixelSource { data: &img.rgba, width: img.width, height: img.height };
        // a thin line's pixel under the pointer is usually its pale edge: Find lines wants its ink
        let ink = target == EyedropperTarget::FindOne || self.mode == ToolMode::FindLines;
        let Some(rgb) = (if ink { sample_ink_rgb(&src, x, y, 3) } else { sample_pixel_rgb(&src, x, y) }) else { return };
        self.extraction.inputs.color = rgb_to_hex(rgb);
        self.extraction.picked_at = Some((x, y));
        if target == EyedropperTarget::FindOne {
            self.ask_run(RunKind::FindOne([x, y]));
            return;
        }
        self.extraction.said.info = None;
        // an empty series takes the picked color at once: it says which series is being filled
        if picked_colour_adopts(self.session.get_data_points().len()) {
            let i = self.session.get_active_dataset_index();
            self.session.set_dataset_color(i, rgb);
            self.commit();
        }
    }

    pub fn pick_series_color(&mut self, x: f64, y: f64) {
        self.eyedropper = None;
        let rgb = self.image.as_ref().and_then(|i| sample_pixel_rgb(&PixelSource { data: &i.rgba, width: i.width, height: i.height }, x, y));
        if let Some(rgb) = rgb {
            let i = self.session.get_active_dataset_index();
            self.session.set_dataset_color(i, rgb);
            self.commit();
        }
    }

    /// The figure where the color was picked, 15 pixels square.
    pub fn color_crop(&self) -> Option<Raster> {
        let (x, y) = self.extraction.picked_at?;
        let img = self.image.as_ref()?;
        const R: i64 = 7;
        let size = (2 * R + 1) as usize;
        let mut rgba = Vec::with_capacity(size * size * 4);
        for dy in -R..=R {
            for dx in -R..=R {
                let sx = (js::round(x) as i64 + dx).clamp(0, img.width as i64 - 1) as usize;
                let sy = (js::round(y) as i64 + dy).clamp(0, img.height as i64 - 1) as usize;
                let at = (sy * img.width + sx) * 4;
                rgba.extend_from_slice(&img.rgba[at..at + 4]);
            }
        }
        Some(Raster { rgba, width: size, height: size })
    }

    /// The active series holds readings of a different color than the one about to be traced.
    pub fn tracing_a_new_color(&self) -> bool {
        if !AUTO_EXTRACT_MODES.contains(&self.mode) {
            return false;
        }
        let infos = self.session.get_dataset_infos();
        let Some(info) = infos.iter().find(|d| d.active && d.point_count > 0) else { return false };
        hex_to_rgb(&self.extraction.inputs.color).is_some_and(|c| tracing_a_different_colour(info.color, c.map(f64::from), info.point_count))
    }

    pub fn trace_into_new_series(&mut self) {
        if self.extraction.busy() {
            return;
        }
        self.session.add_dataset(None);
        self.clear_selection();
        self.ask_run(RunKind::Trace);
    }

    pub fn add_series(&mut self) {
        self.session.add_shape();
        self.clear_selection();
        self.commit();
    }

    /// Record the shapes the last trace held back as ordinary bars.
    pub fn add_held_back(&mut self) {
        let boxes = std::mem::take(&mut self.extraction.said.held_back);
        if boxes.is_empty() {
            return;
        }
        let added = self.session.add_bar_detect_boxes(&bars_from_boxes(&boxes));
        let noun = self.session.tuple_noun();
        self.extraction.said.info = Some(format!("Added {added} held-back {noun}{}.", if added == 1 { "" } else { "s" }));
        self.commit();
    }

    /// Fill the region at a pixel into the active series.
    pub fn fill_region_at(&mut self, x: f64, y: f64) {
        match self.fill_points(x, y) {
            Err(e) => self.extraction.fill_error = Some(e),
            Ok(_) => self.commit(),
        }
    }

    /// The points of the region at a pixel, put in the active series; how many it holds more.
    pub(crate) fn fill_points(&mut self, x: f64, y: f64) -> Result<usize, String> {
        let img = self.reading_image().ok_or("No image loaded.")?;
        let region = self.search_region().map(|r| Region { x: r.x, y: r.y, width: r.width, height: r.height });
        if self.shape_in_hand() == plottracer_engine::shapes::ShapeKind::Area {
            return self.fill_outline(x, y, region);
        }
        let i = &self.extraction.inputs;
        let r = run_segment_fill(&img.rgba, img.width, img.height, x, y, i.fill_threshold, i.points_per_trace, region)?;
        self.extraction.fill_error = None;
        let before = self.session.get_data_points().len();
        self.session.add_segment_fill_points(&r.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>());
        Ok(self.session.get_data_points().len().saturating_sub(before))
    }

    /// The outline of the region at a pixel: the active area's, a ring more of it, or the next area's.
    fn fill_outline(&mut self, x: f64, y: f64, region: Option<Region>) -> Result<usize, String> {
        let img = self.reading_image().ok_or("No image loaded.")?;
        let mask = plottracer_engine::segment_fill_run::fill_region(&img.rgba, img.width, img.height, x, y, self.extraction.inputs.fill_threshold, region)?;
        // the stairs of its pixels, two high where the edge is blurred, are the picture's and not the outline's
        let outline = plottracer_engine::shapes::outline_of(&mask, img.width, img.height, 1.5);
        self.extraction.fill_error = None;
        let ring = self.ring_waits();
        self.canvas.new_ring = None;
        self.session.add_outline(&outline, ring);
        self.clear_selection();
        Ok(outline.len())
    }

    /// Follow guide points: another anchor, and the curve through all of them drawn again.
    pub fn add_anchor(&mut self, x: f64, y: f64) {
        self.session.add_anchor_point(x, y);
        // the series is in curve order, so the anchor just placed is found by its own pixel
        let pts: Vec<(f64, f64)> = self.session.get_data_points().iter().map(|p| (p.px, p.py)).collect();
        self.active_point = index_of_placed_point(&pts, x, y, false).and_then(|i| usize::try_from(i).ok());
        self.commit();
    }

    /// Split the line nearest a click, there.
    pub fn cut_at(&mut self, x: f64, y: f64) {
        let mut best: Option<(usize, usize, f64)> = None;
        for s in 0..self.session.series_count() {
            for (i, p) in self.session.get_line_points(s as i64).unwrap_or_default().iter().enumerate() {
                let d = v8::hypot(&[p.x - x, p.y - y]);
                if best.is_none_or(|(_, _, b)| d < b) {
                    best = Some((s, i, d));
                }
            }
        }
        let Some((s, i, _)) = best.filter(|b| b.2 <= 12.0) else {
            self.error = Some("Click ON a line to cut it there. (A series with error bars has no line to cut.)".into());
            return;
        };
        self.error = self.session.cut_line_at(s as i64, i as i64);
        if self.error.is_none() {
            self.session.set_active_dataset(s as i64);
            self.commit();
        }
    }

    /// The contour levels not set yet, in equal steps between those that are.
    pub fn fill_levels(&mut self) {
        let Some((w, h)) = self.image.as_ref().map(|i| (i.width, i.height)) else { return };
        let infos = self.session.get_dataset_infos();
        let inputs: Vec<LevelInput> = infos
            .iter()
            .map(|i| LevelInput {
                points: self.session.get_line_points(i.index as i64).unwrap_or_default().iter().map(|p| [p.x, p.y]).collect(),
                read: self.session.get_contour_level(i.index as i64).filter(|l| l.source != ContourLevelSource::Interpolated).map(|l| l.value),
            })
            .collect();
        let say = |e: &mut Extraction, t: String| e.said.fill_notice = Some(t);
        if inputs.iter().filter(|i| i.read.is_some()).count() < 2 {
            return say(&mut self.extraction, "Set at least two levels first - on neighboring lines - so the step between lines is known.".into());
        }
        let field = match infer_levels_in_scale(&inputs, w, h, option_bool(self.session.get_options(), "isLogLevel"), 3) {
            Ok(f) => f,
            Err(e) => return say(&mut self.extraction, format!("Nothing filled in: {e}. Change that level, or untick Log level.")),
        };
        if let Some(uneven) = field.uneven {
            return say(&mut self.extraction, format!("Nothing filled in: {uneven}, so the levels are values rather than equal steps. Type the rest."));
        }
        let mut filled = 0;
        let mut disputed = Vec::new();
        for (k, l) in field.levels.iter().enumerate() {
            if let Some(r) = &l.refused {
                disputed.push(format!("{} ({}: {})", infos[k].name, js::number_to_string(r.read), r.why));
            }
            if let (None, Some(LevelSource::Interpolated), Some(v)) = (inputs[k].read, l.source, l.value) {
                self.session.set_contour_level(infos[k].index as i64, Some(v), ContourLevelSource::Interpolated);
                filled += 1;
            }
        }
        let mut t = match filled {
            0 => "No level could be filled in - set levels on lines next to the unset ones.".to_string(),
            n => format!("{n} level{} filled in, shown as interpolated.", if n == 1 { "" } else { "s" }),
        };
        if !disputed.is_empty() {
            t += &format!(" Check: {}.", disputed.join("; "));
        }
        say(&mut self.extraction, t);
        if filled > 0 {
            self.commit();
        }
    }

    /// Give every line the level its color has on the figure's color key.
    pub fn levels_from_key(&mut self) {
        self.extraction.said.fill_notice = Some(match self.read_levels_from_key() {
            None => "The color key is not calibrated yet - place its two corners and two labeled ticks (Calibration card).".into(),
            Some((set, off)) => {
                let s = |n: usize| if n == 1 { "" } else { "s" };
                let rest = match off {
                    0 => String::new(),
                    n => format!("; {n} line{} not on the key - type {}", s(n), if n == 1 { "its level" } else { "their levels" }),
                };
                format!("{set} level{} read off the color key{rest}.", s(set))
            }
        });
        self.commit();
    }

    /// After an undo or a redo: a tool the restored document cannot use is put down.
    /// Changing tool drops what the cards had half done or refused.
    pub(crate) fn put_down_extraction(&mut self) {
        self.extraction.fill_error = None;
        self.extraction.said.info = None;
        self.error_bars.notice = None;
        self.legend_drag = None;
    }

    pub fn put_down_unusable_tool(&mut self) {
        if self.session.get_axes().is_none() && (DATA_EXTRACTION_MODES.contains(&self.mode) || self.mode == ToolMode::Eraser) {
            self.mode = ToolMode::Calibrate;
        }
        if self.mode != ToolMode::Extract && DATA_EXTRACTION_MODES.contains(&self.mode) && !data_extraction_tools_for(&self.session.tool_mode_config(), false).contains(&self.mode) {
            self.mode = ToolMode::Extract;
        }
    }
}

fn what_ran(kind: &RunKind) -> &'static str {
    match kind {
        RunKind::Trace => "Color trace",
        RunKind::FindLines | RunKind::FindOne(_) => "Find lines",
        RunKind::AutoExtract => "Auto-extract",
        RunKind::Check => "Check against figure",
        RunKind::DetectLegend => "Auto detect legend",
        RunKind::ReadSizeKey(_) => "Mark size key",
    }
}

pub(crate) fn as_box(r: &DataArea) -> plottracer_core::algorithms::find_lines::ink::Box {
    plottracer_core::algorithms::find_lines::ink::Box { x0: r.x, y0: r.y, x1: r.x + r.width, y1: r.y + r.height }
}
