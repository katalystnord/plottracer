//! [Automatic axis detection] (`detectAxes` in `Workspace.tsx`), and the reading of printed names: what is asked of
//! the figure's reader, and what is placed from its answer. The points are placed as clicks and typed values would
//! place them, so what is recorded is the same.

use crate::app::PlotTracerApp;
use crate::calibration::{LabelTarget, NamesRead};
use crate::raster::Raster;
use crate::workspace::Workspace;
use plottracer_core::model::banded_axis::TickConvention;
use plottracer_core::model::math_functions::js;
use plottracer_engine::axis_detection::{axis_ends, break_points, bar_calibration_from_labels, calibration_from_labels, names_beside_axes, DetectedNames};
use plottracer_engine::calibration_session::CalibrationClickResult;
use plottracer_engine::data_area::{drawn_frame, DataArea};
use plottracer_engine::drawing_placement::PlacedText;
use plottracer_engine::heatmap_axes::{heatmap_from_labels, HeatmapAxis};
use plottracer_engine::image_edit::CropRect;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_engine::label_calibration::{axis_doubt, read_axes_from_labels, AxesFromLabels, AxisFromLabels};
use plottracer_engine::ocr_region::axis_runs_along_x;
use plottracer_engine::ocr_words_to_ticks::{Along, TickReading};
use plottracer_engine::picture_axes::Picture;
use plottracer_engine::spider_read::SpiderRead;
use std::sync::Arc;

const NONE_FIXED: &str = "No calibration points could be fixed on this figure - place them by hand: click a point\u{2019}s chip, then the figure.";
const READER_MISSING: &str = "Could not find the chart's axes: the reader is not part of this build.";

/// Called when an answer is there, so the window draws again.
pub type Wake = Box<dyn FnOnce() + Send>;
/// Asked every frame until it answers. Dropping it gives the question up.
pub type Answer<T> = Box<dyn FnMut() -> Option<Result<T, String>>>;

/// A row of printed labels to read, and the marks that split it.
#[derive(Debug, Clone)]
pub struct LabelBand {
    pub rect: CropRect,
    pub dividers: Vec<(f64, f64)>,
    pub along: Along,
    pub axis_at: f64,
    /// None measures it.
    pub angle_radians: Option<f64>,
}

/// What reads a picture's labels. It answers off the drawing thread, and says in a sentence what it could not do.
pub trait FigureReader {
    fn axes(&self, img: Arc<Raster>, wake: Wake) -> Answer<AxesFromLabels>;
    /// The center and the axes of a spider chart; None where none was found.
    fn spider(&self, img: Arc<Raster>, wake: Wake) -> Answer<Option<SpiderRead>>;
    /// The names along a row, and the angle they were read at, in radians.
    fn names(&self, img: Arc<Raster>, band: LabelBand, wake: Wake) -> Answer<(Vec<TickReading>, f64)>;
}

/// Which figure a question was about: an answer for another one is dropped.
#[derive(Clone, PartialEq)]
struct Asked {
    image: u64,
    config: String,
    figure: usize,
    /// Which of how many graphs of the figure.
    graph: (usize, usize),
}

struct AskedNames {
    of: Asked,
    target: LabelTarget,
    band: CropRect,
    /// Offered on the card, not put up for checking.
    offer: bool,
    /// The angle asked for, in degrees, when it is the user's own.
    degrees: Option<f64>,
    answer: Answer<(Vec<TickReading>, f64)>,
}

#[derive(Default)]
pub struct AutoAxes {
    pub reader: Option<Box<dyn FigureReader>>,
    axes: Option<(Asked, Answer<AxesFromLabels>)>,
    spider: Option<(Asked, Answer<Option<SpiderRead>>)>,
    names: Option<AskedNames>,
}

impl AutoAxes {
    pub fn busy(&self) -> bool {
        self.axes.is_some() || self.spider.is_some()
    }

    /// A reader is at work on the axes or on the names.
    pub fn reading(&self) -> bool {
        self.busy() || self.names.is_some()
    }

    pub fn reading_again(&self) -> bool {
        self.names.as_ref().is_some_and(|n| n.degrees.is_some())
    }
}

impl PlotTracerApp {
    fn asked(&self) -> Asked {
        Asked { image: self.w.image_revision, config: self.w.config_id.clone(), figure: self.w.documents.figures.active, graph: (self.w.graphs.active, self.w.graphs.list.len()) }
    }

    /// The graph type was switched by its suggestion, not by the user: axes being read are for the new type, as the
    /// reader looks at the picture alone. A type whose axes cannot be read so gets nothing.
    pub(crate) fn axes_follow_the_suggestion(&mut self, from: &str) {
        if !self.w.auto_axes_apply() {
            return;
        }
        if let Some((of, _)) = self.auto_axes.axes.as_mut().filter(|(of, _)| of.config == from) {
            of.config = self.w.config_id.clone();
        }
    }

    fn wake(ctx: &egui::Context) -> Wake {
        let ctx = ctx.clone();
        Box::new(move || ctx.request_repaint())
    }

    /// The button: a drawn figure is read from its own text at once, a picture by the reader.
    pub fn detect_axes(&mut self, ctx: &egui::Context) {
        let Some(img) = self.w.reading_image() else { return };
        if self.auto_axes.busy() || !self.w.auto_axes_apply() {
            return;
        }
        if self.w.is_pie() {
            self.w.place_outline(&img);
            return;
        }
        if self.w.is_spider() {
            let Some(reader) = &self.auto_axes.reader else {
                self.w.calib.refusal = Some(READER_MISSING.into());
                return;
            };
            let answer = reader.spider(img, Self::wake(ctx));
            self.auto_axes.spider = Some((self.asked(), answer));
            return;
        }
        // a drawn figure whose labels are shapes has no text to read: the picture reader reads it instead, and it
        // always reads one with a color key, which is looked for in the pixels
        if let Some(d) = self.w.extraction.inputs.drawing.clone().filter(|_| !self.w.has_key_steps()) {
            let inside = |t: &&PlacedText| {
                let (cx, cy) = ((t.r#box.x0 + t.r#box.x1) / 2.0, (t.r#box.y0 + t.r#box.y1) / 2.0);
                cx >= 0.0 && cy >= 0.0 && cx <= img.width as f64 && cy <= img.height as f64
            };
            let text: Vec<PlacedText> = d.text.iter().filter(inside).cloned().collect();
            if text.iter().any(|t| t.str.bytes().any(|b| b.is_ascii_digit())) {
                let mut read = read_axes_from_labels(&d.placed, &text, img.width as f64, img.height as f64);
                if read.x.ok() || read.y.ok() {
                    read.data_area = drawn_frame(&d.placed, &read);
                    read.tick_labels = Some(text.iter().map(|t| t.r#box).collect());
                    self.w.place_axes(&read);
                    return;
                }
            }
        }
        let Some(reader) = &self.auto_axes.reader else {
            self.w.calib.refusal = Some(READER_MISSING.into());
            return;
        };
        let answer = reader.axes(img, Self::wake(ctx));
        self.auto_axes.axes = Some((self.asked(), answer));
    }

    /// Read a row of printed labels: a dragged box, the row detection found (`offer`), or the same box again at an
    /// angle the user set (`degrees`).
    pub fn read_names(&mut self, ctx: &egui::Context, target: LabelTarget, rect: CropRect, offer: bool, degrees: Option<f64>) {
        let refuse = |app: &mut Self, why: String| {
            if degrees.is_some() {
                if let Some(c) = &mut app.w.calib.checking {
                    c.notice = Some(format!("{why} The names below are still the ones read at {}\u{b0}.", c.degrees));
                }
            } else if !offer {
                app.w.calib.refusal = Some(why);
            }
        };
        let Some(img) = self.w.reading_image() else { return };
        let Some((dividers, along, axis_at)) = self.w.label_frame(target) else {
            let why = if self.w.reads_bubbles() {
                "Calibrate first - where the names stand is what splits the box you drew."
            } else if target == LabelTarget::Category {
                "Mark the category axis first - its dividers are what split the box you drew."
            } else {
                "Place the grid first - its boundaries are what split the box you drew."
            };
            refuse(self, why.into());
            return;
        };
        let Some(reader) = &self.auto_axes.reader else {
            refuse(self, "Could not read the labels: the reader is not part of this build.".into());
            return;
        };
        let band = LabelBand { rect: rect.clone(), dividers, along, axis_at, angle_radians: degrees.map(f64::to_radians) };
        let answer = reader.names(img, band, Self::wake(ctx));
        self.auto_axes.names = Some(AskedNames { of: self.asked(), target, band: rect, offer, degrees, answer });
    }

    /// Once a frame: ask what was armed, and take the answers that have come.
    pub(crate) fn follow_reader(&mut self, ctx: &egui::Context) {
        if let Some((target, rect)) = self.w.calib.label_box.take() {
            self.read_names(ctx, target, rect, false, None);
        }
        if std::mem::take(&mut self.w.calib.read_label_row) {
            if let Some(row) = self.w.calib.label_row.clone() {
                self.read_names(ctx, LabelTarget::Category, row, true, None);
            }
        }
        let here = self.asked();
        if let Some((of, answer)) = &mut self.auto_axes.axes {
            if *of != here {
                self.auto_axes.axes = None;
            } else if let Some(read) = answer() {
                self.auto_axes.axes = None;
                match read {
                    Ok(read) => self.w.place_axes(&read),
                    Err(why) => self.w.calib.refusal = Some(why),
                }
            }
        }
        if let Some((of, answer)) = &mut self.auto_axes.spider {
            if *of != here {
                self.auto_axes.spider = None;
            } else if let Some(read) = answer() {
                self.auto_axes.spider = None;
                match read {
                    Ok(read) => self.w.place_spider(read.as_ref()),
                    Err(why) => self.w.calib.refusal = Some(why),
                }
            }
        }
        let Some(asked) = &mut self.auto_axes.names else { return };
        if asked.of != here {
            self.auto_axes.names = None;
            return;
        }
        let Some(read) = (asked.answer)() else { return };
        let Some(asked) = self.auto_axes.names.take() else { return };
        self.w.take_names(asked.target, asked.band, asked.offer, asked.degrees, read);
    }
}

/// What could not be done, one sentence after another.
fn joined(all: [Option<String>; 2]) -> Option<String> {
    let said: Vec<String> = all.into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(" "))
}

impl Workspace {
    /// The marks that split a row of labels, which way they run, and where the axis stands across it.
    pub(crate) fn label_frame(&self, target: LabelTarget) -> Option<(Vec<(f64, f64)>, Along, f64)> {
        if target != LabelTarget::Category {
            let columns = target == LabelTarget::Columns;
            let (dividers, x) = if self.reads_bubbles() { self.names_frame(columns)? } else { self.band_frame(columns)? };
            let at = dividers.first().map(|d| if x { d.1 } else { d.0 })?;
            return Some((dividers, if x { Along::X } else { Along::Y }, at));
        }
        let ca = self.session.get_category_axis();
        let edges = ca.get_axis_edges()?;
        let x = axis_runs_along_x((edges[0].x, edges[0].y), (edges[1].x, edges[1].y));
        let dividers = ca.get_divider_points().iter().map(|p| (p.x, p.y)).collect();
        Some((dividers, if x { Along::X } else { Along::Y }, if x { edges[0].y } else { edges[0].x }))
    }

    fn take_names(&mut self, target: LabelTarget, band: CropRect, offer: bool, degrees: Option<f64>, read: Result<(Vec<TickReading>, f64), String>) {
        let again = degrees.is_some();
        match read {
            Ok((names, radians)) => {
                if again {
                    // the same box at the user's own angle: the measured one stays known
                    if let Some(c) = &mut self.calib.checking {
                        let d = degrees.unwrap_or(c.degrees);
                        *c = NamesRead { names, degrees: d, slider: d, notice: None, ..c.clone() };
                    }
                    return;
                }
                let d = js::round(radians.to_degrees());
                let got = NamesRead { target, band, names, degrees: d, measured: d, slider: d, notice: None };
                if offer {
                    self.calib.name_offer = Some(got);
                } else {
                    self.calib.checking = Some(got);
                }
            }
            Err(why) if again => {
                if let Some(c) = &mut self.calib.checking {
                    c.notice = Some(format!("{why} The names below are still the ones read at {}\u{b0}.", c.degrees));
                }
            }
            Err(why) if !offer => self.calib.refusal = Some(why),
            Err(_) => {}
        }
    }

    fn place_read(&mut self, key: &str, px: f64, py: f64, value: Option<String>) {
        self.place_values(key, px, py, value.as_slice());
    }

    pub(crate) fn place_values(&mut self, key: &str, px: f64, py: f64, values: &[String]) {
        if self.session.choose_step(key) && self.session.handle_calibration_click(px, py) == CalibrationClickResult::AwaitingValue && !values.is_empty() {
            self.session.confirm_calibration_values(values);
        }
    }

    /// The break of an axis, where one was read, and the two numbers past it. Where none was, a box the user
    /// ticked stays, with its points to place.
    fn place_break(&mut self, option: &str, step: &str, axis: &AxisFromLabels) {
        if !self.session.get_config().options.iter().flatten().any(|o| o.key == option) {
            return;
        }
        let Some((at, past)) = break_points(axis) else { return };
        self.session.set_option(option, "true");
        self.place_read(&format!("{step}break"), at.0, at.1, None);
        for (key, (px, py, v)) in ["past1", "past2"].into_iter().zip(past) {
            self.place_read(&format!("{step}{key}"), px, py, Some(js::number_to_string(v)));
        }
        self.notice = Some("The numbers leave out a stretch of an axis, so it is read as broken, with a scale on each side. The break is placed halfway between the numbers around it: check that it stands on the figure's own mark.".into());
    }

    /// Place what was read: the data area whatever the labels gave, then every point that could be fixed. One press
    /// is one undo step.
    pub fn place_axes(&mut self, read: &AxesFromLabels) {
        plottracer_core::reading_record::note("axes", || serde_json::to_value(read).unwrap_or_default());
        let another = match self.axes_left(read) {
            Ok(r) => r,
            Err(why) => {
                self.calib.refusal = Some(why);
                return;
            }
        };
        let read = another.as_ref().unwrap_or(read);
        let area = read.data_area.is_some_and(|a: DataArea| self.session.set_data_area(a));
        if area {
            self.calib.data_area_chosen = false;
        }
        // a key that was read is a key the figure has
        if self.reads_bubbles() && matches!(read.key, Some(Ok(_))) {
            self.session.set_option("hasColourKey", "true");
        }
        let refusal = self.place_points(read);
        let refusal = match (self.has_key_steps(), refusal) {
            (true, axes) => joined([axes, self.place_key(read)]),
            (false, axes) => axes,
        };
        let rows = || self.reading_image().is_some_and(|i| self.rows_on(&i) >= 3);
        let refusal = match refusal {
            Some(_) if self.config_id == "xy" && read.x.ok() && !read.y.ok() && rows() => Some("The numbers run along the bottom, and each row has a name, with a marker and an interval: this looks like a forest plot. Pick Forest plot as the graph type and press Automatic axis detection again.".into()),
            r => r,
        };
        // the first and the last alone would be two words of anything
        self.calib.names_along_the_bottom = self.config_id == "xy" && !read.x.ok() && read.y.ok() && names_beside_axes(read)[0].is_some_and(|n| n.count >= 3);
        let refusal = match refusal {
            // Y may be placed without a word about X
            _ if self.calib.names_along_the_bottom => Some("The numbers run up the side, and names along the bottom: this looks like a line over categories. Pick Line as the graph type and press Automatic axis detection again.".into()),
            r => r,
        };
        let refusal = match (refusal, read.x.ok() || read.y.ok()) {
            (Some(why), false) => joined([Some(why), self.other_type()]),
            (r, _) => r,
        };
        if refusal.is_none() || area {
            self.commit();
        }
        self.calib.refusal = refusal;
        self.second_axis = read.right.as_ref().is_some_and(|r| self.graph_standing_on(r).is_none()) && self.value_axis_upright();
        if self.second_axis {
            self.notice = Some("There is a second Y axis at the right. Its series go in a graph of their own: calibrate this one, then press + Add a graph.".into());
        }
        self.say_doubts(read);
        self.prefill_values();
    }

    /// Where the numbers along an axis do not all bear its scale out, that is said: nothing else on the screen tells.
    fn say_doubts(&mut self, read: &AxesFromLabels) {
        self.axis_doubted = false;
        if self.calib.refusal.is_some() || self.is_heatmap() || self.is_pie() {
            return;
        }
        // of bars and rows, the axis of the values
        let axes = match self.session.get_config().axes_kind.as_str() {
            "bar" if self.session.is_rotated_bar() || self.config_id == "forest" => vec![&read.x],
            "bar" => vec![&read.y],
            _ => vec![&read.x, &read.y],
        };
        let doubts: Vec<String> = axes.into_iter().filter(|_| !read.by_bars).filter_map(axis_doubt).collect();
        if !doubts.is_empty() {
            self.axis_doubted = true;
            self.notice = joined([self.notice.take(), Some(doubts.join(" "))]);
        }
    }

    /// Does this graph read a value up the figure's side?
    fn value_axis_upright(&self) -> bool {
        self.config_id != "forest" && !self.is_heatmap() && !self.has_key_steps() && crate::graphs::first_value_step(&self.session).is_some() && self.session.get_options().get("isRotated").is_none_or(|v| v != "true")
    }

    /// On a figure with several graphs, an axis another graph stands on is not this one's: the read with the axis at the
    /// right in its place, None to take the read as it is, or why there is nothing left to take.
    fn axes_left(&self, read: &AxesFromLabels) -> Result<Option<AxesFromLabels>, String> {
        if !self.value_axis_upright() || !read.y.ok() {
            return Ok(None);
        }
        let right = read.right.clone().filter(|r| self.graph_standing_on(r).is_none());
        // another graph may read the axis at the left in units of its own
        let beside = || right.as_ref().and_then(|r| self.graph_beside(&read.y, r));
        let Some(name) = self.graph_standing_on(&read.y).or_else(beside) else { return Ok(None) };
        let Some(right) = right else {
            return Err(format!("The axes found are those of \"{name}\". Place this graph's own by hand; for the same axes, add it with The same axes."));
        };
        let mut left = AxesFromLabels { y: right, right: None, points: None, ..read.clone() };
        let placed = self.session.get_placed_points();
        if placed.has("x1") || placed.has("c1") {
            // shared with another graph, as it was calibrated there
            left.x.outcome = Err("shared".into());
            left.tick_labels = None;
        }
        Ok(Some(left))
    }

    /// No axis at all may mean that the figure is of another type than the one picked: what to do about it. None where
    /// the classifiers say the type is right.
    fn other_type(&self) -> Option<String> {
        let now = self.session.get_config().label;
        match self.suggestion.shown.as_deref() {
            Some(id) if id == self.config_id => None,
            Some(id) => plottracer_engine::axes_type_configs::config_by_id(id).map(|c| format!("The figure looks like a graph of type {}: pick that under Graph type in the top bar.", c.label)),
            None => Some(format!("If the figure is not of type {now}, pick its own under Graph type in the top bar.")),
        }
    }

    /// Does this walk go on to a color key's four points?
    fn has_key_steps(&self) -> bool {
        self.session.get_steps().iter().any(|s| s.key == "k1")
    }

    /// The color key's two corners and two of its values, or why not.
    fn place_key(&mut self, read: &AxesFromLabels) -> Option<String> {
        let key = match &read.key {
            Some(Ok(key)) => key,
            Some(Err(why)) => return Some(why.clone()),
            None => return Some("No numbers were found along a color key, so its points are still to place.".into()),
        };
        let log = if self.is_heatmap() || self.reads_bubbles() { "isLogValue" } else { "isLogLevel" };
        self.session.set_option(log, &key.log.to_string());
        for (step, (px, py)) in ["k1", "k2"].into_iter().zip(key.corners) {
            self.place_read(step, px, py, None);
        }
        for (step, (px, py, v)) in ["kv1", "kv2"].into_iter().zip(key.values) {
            self.place_read(step, px, py, Some(js::number_to_string(v)));
        }
        if self.is_heatmap() {
            self.set_key_edges(key.edges.clone());
        }
        None
    }

    /// A heatmap's corners, with the values or the categories along each axis and how many columns and rows there are.
    fn place_heatmap(&mut self, read: &AxesFromLabels) -> Option<String> {
        let img = self.reading_image()?;
        let Some(found) = heatmap_from_labels(read, Picture { data: &img.rgba, width: img.width, height: img.height }) else { return Some(NONE_FIXED.into()) };
        if !self.common_origin {
            self.common_origin = true;
        }
        let c = found.corners;
        let mut missing = Vec::new();
        for (axis, kind, bands, at, noun) in [
            ("X", found.x, found.columns, [("x1", c.x0, c.y1), ("x2", c.x1, c.y1)], "columns"),
            ("Y", found.y, found.rows, [("y1", c.x0, c.y1), ("y2", c.x0, c.y0)], "rows"),
        ] {
            let low = axis.to_lowercase();
            let categories = kind == HeatmapAxis::Categories;
            self.session.set_option(&format!("{low}IsCategory"), &categories.to_string());
            let mut values = [vec![], vec![]];
            match kind {
                // the outer edges are placed, not the names' middles
                HeatmapAxis::Categories => self.session.set_option(&format!("{low}TicksCentred"), "false"),
                HeatmapAxis::Values { ends, log } => {
                    self.session.set_option(&format!("isLog{axis}"), &log.to_string());
                    let Some((a, b)) = ends else {
                        missing.push(format!("the numbers along {axis} could not be read"));
                        continue;
                    };
                    values = [vec![js::number_to_string(a)], vec![js::number_to_string(b)]];
                }
            }
            let [first, mut last] = values;
            let (one, two) = (at[0], at[1]);
            self.place_values(one.0, one.1, one.2, &first);
            let Some(n) = bands else {
                missing.push(format!("the {noun} could not be counted"));
                continue;
            };
            last.push(n.to_string());
            self.place_values(two.0, two.1, two.2, &last);
        }
        (!missing.is_empty()).then(|| format!("Still to place by hand: {}.", missing.join(", and ")))
    }

    /// A bubble chart with names on an axis: the first and the last of them and their count, and the numbers of the other.
    fn place_names(&mut self, read: &AxesFromLabels, names: &[Option<DetectedNames>; 2]) -> Option<String> {
        let mut missing = Vec::new();
        for (k, axis) in ["x", "y"].into_iter().enumerate() {
            self.session.set_option(&format!("{axis}IsCategory"), &names[k].is_some().to_string());
            let (one, two) = (format!("{axis}1"), format!("{axis}2"));
            if let Some(n) = &names[k] {
                self.place_values(&one, n.first.0, n.first.1, &[]);
                self.place_values(&two, n.last.0, n.last.1, &[n.count.to_string()]);
                continue;
            }
            let side = if k == 0 { &read.x } else { &read.y };
            let Some((a, b)) = axis_ends(side) else {
                missing.push(format!("the numbers along {} could not be read", axis.to_uppercase()));
                continue;
            };
            self.session.set_option(&format!("isLog{}", axis.to_uppercase()), &side.outcome.as_ref().is_ok_and(|r| r.log).to_string());
            for (key, p) in [(one, a), (two, b)] {
                self.place_read(&key, p.0, p.1, Some(js::number_to_string(p.2)));
            }
        }
        (!missing.is_empty()).then(|| format!("Still to place by hand: {}.", missing.join(", and ")))
    }

    fn place_points(&mut self, read: &AxesFromLabels) -> Option<String> {
        let breaks = self.session.get_config().options.iter().flatten().any(|o| o.key.starts_with("isBroken"));
        if !breaks && (read.x.past.is_some() || read.y.past.is_some()) {
            return Some("The numbers leave out a stretch of an axis, and this graph type has no broken axes. Calibrate the part on one side of the break by hand.".into());
        }
        if self.is_heatmap() {
            return self.place_heatmap(read);
        }
        let keys: Vec<String> = self.session.get_steps().into_iter().map(|s| s.key).collect();
        let has = |k: &str| keys.iter().any(|x| x == k);
        let number = |v: f64| Some(js::number_to_string(v));
        if has("c1") && has("c2") {
            let config = self.session.get_config();
            let turns = config.options.iter().flatten().any(|o| o.key == "isRotated");
            let forest = config.id == "forest";
            let mut lying = forest || self.session.get_options().get("isRotated").is_some_and(|v| v == "true");
            let labels = read.tick_labels.clone().unwrap_or_default();
            let mut bars = bar_calibration_from_labels(read, &labels, read.data_area.as_ref(), lying);
            if turns && bars.as_ref().is_some_and(|b| b.other_way_round) {
                // where the numbers stand says which way the bars run: the box is ticked for the user, and stays theirs
                let turned = bar_calibration_from_labels(read, &labels, read.data_area.as_ref(), !lying);
                if turned.as_ref().is_some_and(|b| !b.value.is_empty()) {
                    lying = !lying;
                    self.session.set_option("isRotated", &lying.to_string());
                    self.notice = Some(if lying { "The numbers run along the bottom, so Horizontal bars is ticked now." } else { "The numbers run up the side, so Horizontal bars is no longer ticked." }.into());
                    bars = turned;
                }
            }
            // no names, and no bars: the boxes themselves say where the categories are
            if self.reads_boxes() && !forest && bars.as_ref().is_some_and(|b| !b.value.is_empty() && b.categories.is_none()) {
                let of = |b: &plottracer_core::algorithms::box_find::FoundBox| {
                    let ((a, z), (from, to)) = (b.across, (b.marks[1].unwrap_or(0.0), b.marks[3].unwrap_or(0.0)));
                    if lying { IBox { x0: from, y0: a, x1: to, y1: z } } else { IBox { x0: a, y0: from, x1: z, y1: to } }
                };
                if let Some(img) = self.reading_image() {
                    let boxes = self.found_boxes(&img).iter().map(of).collect();
                    bars = bar_calibration_from_labels(&AxesFromLabels { bars: boxes, ..read.clone() }, &labels, read.data_area.as_ref(), lying);
                }
            }
            self.calib.label_row = bars.as_ref().and_then(|b| b.categories.as_ref()?.names).map(|r| CropRect { x: r.x, y: r.y, width: r.width, height: r.height });
            let Some(bars) = bars else { return Some(NONE_FIXED.into()) };
            if bars.other_way_round {
                return Some(
                    match (forest, lying) {
                        (true, _) => "The numbers run up the side, and a forest plot has them along the bottom. With one marker to a category, the graph type is Line.",
                        (_, true) => "The numbers run up the side, so these bars look upright.",
                        _ => "The numbers run along the bottom, with the names down the side. With one marker to a row, the graph type is Forest plot.",
                    }
                    .into(),
                );
            }
            let has_log = self.session.get_config().options.iter().flatten().any(|o| o.key == "isLog");
            if !bars.value.is_empty() && has_log {
                self.session.set_option("isLog", &bars.log.to_string());
            }
            let value_steps: Vec<&String> = keys.iter().filter(|k| *k != "c1" && *k != "c2").collect();
            for (k, (px, py, v)) in value_steps.into_iter().zip(&bars.value) {
                self.place_read(k, *px, *py, number(*v));
            }
            self.place_break("isBroken", "b", if lying { &read.x } else { &read.y });
            if read.by_bars {
                self.notice = Some("No numbers stand along the value axis, so its scale is that of the numbers printed on the bars.".into());
            }
            if let Some(c) = &bars.categories {
                if c.names.is_none() {
                    let these = if self.reads_boxes() && !forest { "boxes" } else { "bars" };
                    self.notice = Some(format!("No names were found along the {these}, so the categories are placed where the {these} themselves stand. Check that they are right."));
                }
                // the first row of a forest plot is the one at the top, as it is read
                let (first, last) = if forest && c.first.1 > c.last.1 { (c.last, c.first) } else { (c.first, c.last) };
                // the labels are centered on their categories, so the ticks are too
                self.session.set_category_tick_convention(TickConvention::Centered);
                self.place_read("c1", first.0, first.1, None);
                self.place_read("c2", last.0, last.1, number(c.count as f64));
            }
            return None;
        }
        let names = if self.reads_bubbles() { names_beside_axes(read) } else { [None, None] };
        if names.iter().any(Option::is_some) {
            return self.place_names(read, &names);
        }
        if self.reads_bubbles() {
            for k in ["xIsCategory", "yIsCategory"] {
                self.session.set_option(k, "false");
            }
        }
        let Some(found) = calibration_from_labels(read) else { return Some(NONE_FIXED.into()) };
        // the box says what was read: one shared corner, or X1 and Y1 apart
        if found.shared_origin != self.common_origin {
            self.common_origin = found.shared_origin;
            if !found.shared_origin {
                self.session.withdraw_reused_pixels();
            }
        }
        let has = |k: &str| found.points.iter().any(|p| p.key.as_str() == k);
        if has("x1") {
            self.session.set_option("isLogX", &found.log_x.to_string());
        }
        if has("y1") {
            self.session.set_option("isLogY", &found.log_y.to_string());
        }
        for p in &found.points {
            self.place_read(p.key.as_str(), p.px, p.py, number(p.value));
        }
        self.place_break("isBrokenX", "x", &read.x);
        self.place_break("isBrokenY", "y", &read.y);
        None
    }
}
