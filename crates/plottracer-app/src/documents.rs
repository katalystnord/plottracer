//! Opening and saving: images, PlotTracer projects, other programs' projects, a dropped or pasted file, and the
//! question before unsaved work is lost (`openProject`, `saveProject`, `openFileContent` in `Workspace.tsx`, and the
//! Electron shell's dialogs and close guard).
//!
//! Everything that leaves the drawing thread is a [`Wanted`]: a button or a key asks for it (`Workspace::ask_for`,
//! which puts the question first when work would be lost), and `documents_frame` carries it out at the start of the
//! next frame. What comes back is an [`Arrived`]. A file is told by its content, never by its name.

use crate::app::PlotTracerApp;
use crate::clock;
use crate::dialogs::{read_whole, write_whole, Filter};
use crate::figures::{picture_of, FigureSlot, FigureState, Figures};
use crate::graphs::{GraphSlot, Graphs, WaitingGraph};
use crate::measures::Measures;
use crate::raster::{Raster, TOO_LARGE};
use crate::theme;
use crate::workspace::{AfterDiscard, Confirm, Workspace};
use egui::{Align2, Key, Modifiers, Rect, Stroke};
use plottracer_core::model::category_axis::CategoryAxis;
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::plot_data_axes::PlotAxes;
use plottracer_engine::graphs::GraphPlace;
use plottracer_engine::series_names::unique_dataset_name;
use plottracer_engine::axes_type_configs::{config_by_id, xy_axes_config};
use plottracer_engine::base64::{base64_to_bytes, bytes_to_base64};
use plottracer_engine::bounded_json::{self, JsonError};
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::import_registry::{identify_project, list_project, unsupported_file_message, ForeignFigure, ImportFormatId, ImportedFigure, ListedProject};
use plottracer_engine::pdf_detect::paged_document_format;
use plottracer_engine::project_container::{
    deserialize_multi_figure_zip, deserialize_project_zip, is_multi_figure_container, is_zip_container, serialize_multi_figure_zip, serialize_project_zip,
};
use plottracer_engine::project_file::{self, deserialize_project, serialize_multi_figure_project, serialize_project, DeserializedMultiFigureProject, DeserializedProject, FigureSource, FigureToSave, ProjectStamp};
use plottracer_engine::project_save_inputs::{figures_for_opened_project, shared_project_source, source_descriptor, SourceDocument};
use plottracer_engine::starry_import::ImportError;
use plottracer_engine::zip_read::{entry_is_intact, unpacked_size, MAX_TOTAL_UNCOMPRESSED};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

pub const IMAGE_EXTENSIONS: [&str; 16] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "svg", "pdf", "tif", "tiff", "jp2", "j2k", "jpx", "jpf", "j2c", "jpc"];
pub(crate) const SUPPORTED_IMAGE_FORMATS: &str = "PNG, JPG, GIF, BMP, WEBP, SVG, PDF, TIFF, JPEG 2000";

pub const UNSAVED_WORK: &str = "The calibration or data points of this figure have not been saved or exported.";

/// What the third answer does, where a picture would replace the work.
pub const KEEP_BOTH: &str = "Keep both opens the new picture as another figure of this project. The arrows at the top of the picture go from one to the other.";

pub(crate) fn cannot_open(name: &str) -> String {
    let what = if name.is_empty() { "that file".to_string() } else { format!("\"{name}\"") };
    format!("Can't open {what} - PlotTracer reads {SUPPORTED_IMAGE_FORMATS}.")
}

// -------------------------------------------------------------------- the picture's own bytes

/// The picture as it was opened, so that saving writes the very file that came in instead of a copy of its pixels.
#[derive(Clone)]
pub struct Original {
    /// `data:<mime>;base64,<bytes>`
    pub url: Arc<str>,
    /// The pixels made from it; None until they are needed.
    raster: Option<Arc<Raster>>,
}

impl Original {
    pub fn new(url: Arc<str>, raster: Option<Arc<Raster>>) -> Self {
        Original { url, raster }
    }

    /// These pixels are the opened picture, not an edit of it.
    pub fn is_of(&self, image: &Arc<Raster>) -> bool {
        self.raster.as_ref().is_some_and(|r| Arc::ptr_eq(r, image))
    }

    pub fn decode(&mut self) -> Result<Arc<Raster>, String> {
        if let Some(r) = &self.raster {
            return Ok(r.clone());
        }
        let r = Arc::new(decode_data_url(&self.url)?);
        self.raster = Some(r.clone());
        Ok(r)
    }
}

fn decode_data_url(url: &str) -> Result<Raster, String> {
    let (_, b64) = url.split_once(";base64,").ok_or("The image is not in a form PlotTracer reads.")?;
    Raster::decode(&base64_to_bytes(b64)?)
}

/// A picture on its way into a project file.
pub(crate) enum Picture {
    AsOpened(Arc<str>),
    Pixels(Arc<Raster>),
    /// The one before it: another graph of that figure.
    TheSame,
}

impl Picture {
    fn data_url(&self, before: Option<&String>) -> Result<String, String> {
        match self {
            Picture::TheSame => Ok(before.cloned().unwrap_or_default()),
            Picture::AsOpened(u) => Ok(u.to_string()),
            Picture::Pixels(r) => Ok(format!("data:image/png;base64,{}", bytes_to_base64(&r.to_png()?))),
        }
    }
}

// -------------------------------------------------------------------- what is asked for, and what comes back

/// Which door a file came through: each button opens its own kind, a drop or the command line opens either.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Door {
    Image,
    Project,
    Any,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Wanted {
    PickImage,
    PickProject,
    File(PathBuf, Door),
    /// "Keep both" was pressed: the picture this brings is another figure, not one in place of those there are.
    Beside(Box<Wanted>),
    /// What was read while the document changed under it (`Documents::parked`).
    Parked,
    SaveProject,
    ExtractAnother,
    /// Another page of the open document.
    TurnPage(usize),
    /// One figure of the project the picker lists.
    ForeignFigure(usize),
    /// All it lists that can be opened: those on one picture as graphs of one figure.
    EveryForeignFigure,
    Export(crate::export_menu::ExportFormat),
    /// Put everything away: an empty window, as the app opens.
    CloseDocument,
    CloseWindow,
}

/// A file as read, ready to be put in hand.
pub enum Arrived {
    /// A dialog was closed without choosing.
    Nothing,
    /// A dialog's answer: the file still to be read.
    Picked(PathBuf, Door),
    /// A file dropped on the browser's window, whose bytes come a moment later. Nothing was asked yet.
    Dropped(PathBuf),
    Image { raster: Arc<Raster>, original: Option<Original>, name: String },
    /// A page of a PDF or a TIFF (`paged.rs`).
    Page(Box<crate::paged::ArrivedPage>),
    Project(Box<DeserializedProject>, Option<Arc<Raster>>),
    Figures(Box<DeserializedMultiFigureProject>, Option<Arc<Raster>>),
    /// Another program's project with more to choose from than one figure.
    Foreign(Arc<ListedProject>),
    ForeignFigure(Box<ImportedFigure>, String, Option<Arc<Raster>>),
    /// The figures with their names, the first one's picture, and what could not be opened.
    ForeignFigures(Vec<(ImportedFigure, String)>, Option<Arc<Raster>>, Vec<String>),
    /// It could not be opened, and why.
    Refused(String),
    /// Written. `edits` is the document as it was then: clean, if nothing has changed since.
    Written { edits: Option<u64> },
}

/// The document's side of files: what it was opened from, and the figures that wait.
#[derive(Default)]
pub struct Documents {
    /// The PDF or TIFF the figure was captured from. Saved with the project.
    pub source: Option<Arc<SourceDocument>>,
    /// The pages the bottom bar turns.
    pub pager: Option<crate::paged::Pager>,
    pub(crate) original: Option<Original>,
    pub figures: Figures,
    pub wanted: Option<Wanted>,
    /// A file chosen in a dialog while a save or an export waited: after it.
    then: Option<Wanted>,
    /// Another program's project whose figures are listed for choosing.
    pub picker: Option<Arc<ListedProject>>,
    parked: Option<Arrived>,
    /// Counts changes to the document, so a save knows whether it holds the last of them.
    edits: u64,
}

impl Documents {
    /// Another document is coming in: nothing of the old one's files stays.
    pub(crate) fn forget(&mut self) {
        self.source = None;
        self.pager = None;
        self.original = None;
        self.picker = None;
        self.figures = Figures::default();
    }
}

impl Arrived {
    fn is_picture(&self) -> bool {
        matches!(self, Arrived::Image { .. } | Arrived::Page(_))
    }
}

/// A project ready to be written, but for the pictures: those are packed off the drawing thread.
pub struct ProjectToSave {
    file: ProjectKind,
    pictures: Vec<Picture>,
    /// What the file is called unless the person says otherwise.
    pub file_name: String,
    /// The graphs that are not in it, in a sentence.
    pub left_out: Option<String>,
}

enum ProjectKind {
    One(project_file::ProjectFile),
    Several(project_file::MultiFigureProjectFile),
}

impl ProjectToSave {
    pub fn bytes(self) -> Result<Vec<u8>, String> {
        let mut urls: Vec<String> = Vec::new();
        for p in &self.pictures {
            urls.push(p.data_url(urls.last())?);
        }
        // in the file once, and in memory once for each graph when it is opened
        let again: f64 = self.pictures.iter().zip(&urls).filter(|(p, _)| matches!(p, Picture::TheSame)).map(|(_, u)| u.len() as f64 * 0.75).sum();
        let clock = clock::now();
        let bytes = match self.file {
            ProjectKind::One(mut f) => {
                f.image_data_url = urls.into_iter().next().unwrap_or_default();
                serialize_project_zip(&f, &clock)
            }
            ProjectKind::Several(mut f) => {
                for (figure, url) in f.figures.iter_mut().zip(urls) {
                    figure.image_data_url = url;
                }
                serialize_multi_figure_zip(&f, &clock)
            }
        }?;
        can_be_opened_again(&bytes, again)?;
        Ok(bytes)
    }
}

/// Better said now than when it is opened again.
fn can_be_opened_again(bytes: &[u8], again: f64) -> Result<(), String> {
    let size = unpacked_size(bytes) + again;
    if size > MAX_TOTAL_UNCOMPRESSED {
        return Err(format!("its pictures and pages come to {} MB, more than a project PlotTracer can open again ({} MB).", (size / 1048576.0).ceil(), MAX_TOTAL_UNCOMPRESSED / 1048576.0));
    }
    Ok(())
}

/// `/\.[^.]+$/` off: the name without its extension.
pub(crate) fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => &name[..i],
        _ => name,
    }
}

fn project_file_name(stem: &str) -> String {
    let mut safe = String::new();
    for c in stem.chars() {
        match c {
            '/' | '\\' if safe.ends_with('\u{0}') => {}
            '/' | '\\' => safe.push('\u{0}'),
            c => safe.push(c),
        }
    }
    let safe = safe.replace('\u{0}', "_");
    format!("project_{}.zip", if safe.is_empty() { "figures" } else { &safe })
}

// -------------------------------------------------------------------- reading a file

fn why(e: ImportError) -> String {
    match e {
        ImportError::Refused(m) => m,
        ImportError::Threw(m) => format!("Could not open the project - {m}"),
    }
}

pub fn read_file(path: &Path, door: Door) -> Arrived {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match read_whole(path) {
        Ok(bytes) => read_bytes(bytes, name, door),
        Err(e) => Arrived::Refused(format!("Could not open {} - {e}", if door == Door::Project { "the project" } else { "the image" })),
    }
}

pub fn read_bytes(bytes: Vec<u8>, name: String, door: Door) -> Arrived {
    if door != Door::Project {
        if paged_document_format(&bytes).is_some() {
            return crate::paged::open(bytes, name);
        }
    }
    let format = if door == Door::Image { None } else { identify_project(&bytes) };
    match format {
        Some(f) => read_project(f.id, &bytes).unwrap_or_else(Arrived::Refused),
        None if door == Door::Project => Arrived::Refused(unsupported_file_message()),
        None => read_image(&bytes, name),
    }
}

fn read_image(bytes: &[u8], name: String) -> Arrived {
    let raster = match Raster::decode(bytes) {
        Ok(r) => r,
        Err(why) if why.starts_with(TOO_LARGE) => return Arrived::Refused(format!("Can't open \"{name}\" - {why}.")),
        Err(_) => return Arrived::Refused(cannot_open(&name)),
    };
    let raster = Arc::new(raster);
    let original = Raster::mime(bytes).map(|m| Original::new(format!("data:{m};base64,{}", bytes_to_base64(bytes)).into(), Some(raster.clone())));
    Arrived::Image { raster, original, name }
}

/// The values can still be read, so they are not kept from the person: they are told not to trust them.
fn say_damaged(notice: &mut Option<String>) {
    let said = "This project file is damaged: what it holds is not what was saved. Check the values against the figure.";
    *notice = Some(notice.take().map_or_else(|| said.to_string(), |n| format!("{said} {n}")));
}

fn read_project(id: ImportFormatId, bytes: &[u8]) -> Result<Arrived, String> {
    let clock = clock::now();
    if let Some(listed) = list_project(id, bytes, &clock) {
        return read_foreign(Arc::new(listed.map_err(why)?));
    }
    let picture = |url: &str| decode_data_url(url).ok().map(Arc::new);
    if is_zip_container(bytes) {
        if is_multi_figure_container(bytes) {
            let mut multi = deserialize_multi_figure_zip(bytes, &clock)?;
            if let (false, Some(f)) = (entry_is_intact(bytes, "project.json"), multi.figures.first_mut()) {
                say_damaged(&mut f.project.notice);
            }
            let active = multi.figures.get(multi.active_figure as usize).or(multi.figures.first());
            let raster = active.and_then(|f| picture(&f.project.image_data_url));
            return Ok(Arrived::Figures(Box::new(multi), raster));
        }
        let mut p = deserialize_project_zip(bytes, &clock)?;
        if !entry_is_intact(bytes, "project.json") {
            say_damaged(&mut p.notice);
        }
        let raster = picture(&p.image_data_url);
        return Ok(Arrived::Project(Box::new(p), raster));
    }
    // from before the archive: the project as plain JSON
    let text = String::from_utf8_lossy(bytes);
    let json = bounded_json::parse(text.trim_start_matches('\u{feff}')).map_err(|e| match e {
        JsonError::TooMuch => bounded_json::TOO_MUCH,
        JsonError::NotJson => "Could not open project - not a PlotTracer project (.zip) or valid JSON.",
    })?;
    let p = deserialize_project(&json, &clock)?;
    let raster = picture(&p.image_data_url);
    Ok(Arrived::Project(Box::new(p), raster))
}

/// One figure that can be opened is opened. Anything else is a choice, or the file's own reason why not.
fn read_foreign(listed: Arc<ListedProject>) -> Result<Arrived, String> {
    let figures = listed.figures();
    match figures.as_slice() {
        [one] if one.config_id.is_none() => Err(one.unsupported_reason.clone().unwrap_or_else(|| "This project holds no figure PlotTracer can open yet.".into())),
        [one] => read_foreign_figure(&listed, one),
        [] => Err("This project holds no figure PlotTracer can open yet.".into()),
        _ => Ok(Arrived::Foreign(listed)),
    }
}

fn read_foreign_figure(listed: &ListedProject, f: &ForeignFigure) -> Result<Arrived, String> {
    let figure = listed.open(f.index as i64, &clock::now()).map_err(why)?;
    let raster = figure.image_data_url.as_deref().and_then(|u| decode_data_url(u).ok()).map(Arc::new);
    Ok(Arrived::ForeignFigure(Box::new(figure), f.name.clone(), raster))
}

fn read_every_foreign_figure(listed: &ListedProject) -> Arrived {
    let (mut opened, mut refused) = (Vec::new(), Vec::new());
    for f in listed.figures().iter().filter(|f| f.config_id.is_some()) {
        match listed.open(f.index as i64, &clock::now()).map_err(why) {
            Ok(figure) => opened.push((figure, f.name.clone())),
            Err(e) => refused.push(format!("{}: {e}", f.name)),
        }
    }
    if opened.is_empty() {
        return Arrived::Refused(refused.join(" "));
    }
    let raster = opened[0].0.image_data_url.as_deref().and_then(|u| decode_data_url(u).ok()).map(Arc::new);
    Arrived::ForeignFigures(opened, raster, refused)
}

/// Another program's figure as one of ours.
fn figure_of_foreign(f: ImportedFigure, name: String, raster: Option<Arc<Raster>>) -> FigureState {
    let original = f.image_data_url.filter(|u| !u.is_empty()).map(|u| Original::new(u.into(), raster.clone()));
    let height = raster.as_ref().map(|r| r.height);
    let loaded = Loaded { config_id: f.config_id, axes: f.axes, datasets: f.datasets, category_axis: None, heatmap_layer: None, not_data_regions: Vec::new(), data_area: None };
    FigureState {
        session: session_of(loaded, height),
        graphs: Default::default(),
        image: raster,
        original,
        image_name: name,
        measures: Measures::default(),
        provenance: Default::default(),
        captured: true,
        source: None,
    }
}

// -------------------------------------------------------------------- the document

/// One graph on its way into a project file.
struct SavedGraph<'a> {
    name: String,
    session: &'a CalibrationSession,
    measures: &'a Measures,
    image_name: &'a str,
    provenance: &'a plottracer_engine::project_file::Provenance,
    graph: Option<GraphPlace>,
    source: FigureSource,
}

/// The figures of a project, the graphs of one put together again: each figure's name and its graphs' numbers.
fn pictures_of(figures: &[plottracer_engine::project_file::DeserializedFigure]) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, f) in figures.iter().enumerate() {
        let on = |j: usize| figures[j].graph.as_ref().map(|g| g.picture);
        match (&f.graph, out.last_mut()) {
            (Some(g), Some((_, graphs))) if on(graphs[0]) == Some(g.picture) => graphs.push(i),
            _ => out.push((f.graph.as_ref().and_then(|g| g.figure.clone()).unwrap_or_else(|| f.name.clone()), vec![i])),
        }
    }
    out
}

/// What a file gives of one figure.
struct Loaded {
    config_id: String,
    axes: PlotAxes,
    datasets: Vec<Dataset>,
    category_axis: Option<CategoryAxis>,
    heatmap_layer: Option<plottracer_core::model::plot_data_format::HeatmapLayer>,
    not_data_regions: Vec<plottracer_core::model::plot_data_format::NotDataRegion>,
    data_area: Option<plottracer_core::model::plot_data_format::Rect>,
}

/// A calibrated session from a file. `height` is the picture's: a map measures up from its foot.
fn session_of(l: Loaded, height: Option<usize>) -> CalibrationSession {
    let mut s = new_session(&l.config_id);
    if let Some(h) = height {
        s.set_image_height(h as f64);
    }
    let area = l.data_area.map(|r| plottracer_engine::data_area::DataArea { x: r.x, y: r.y, width: r.width, height: r.height });
    s.load_calibrated(l.axes, l.datasets, l.category_axis, l.heatmap_layer, &l.not_data_regions, area);
    s
}

/// An empty session of this graph type, reading times in this computer's zone.
pub fn new_session(config_id: &str) -> CalibrationSession {
    let mut s = CalibrationSession::new(config_by_id(config_id).unwrap_or_else(xy_axes_config));
    s.set_clock(None, &clock::LOCAL);
    s
}

fn figure_of(p: DeserializedProject, raster: Option<Arc<Raster>>, source: Option<Arc<SourceDocument>>) -> FigureState {
    let measures = Measures::from_project(&p.measurements, p.measure_scale.as_ref());
    let height = raster.as_ref().map(|r| r.height);
    let loaded = Loaded {
        config_id: p.config_id,
        axes: p.axes,
        datasets: p.datasets,
        category_axis: Some(p.category_axis),
        heatmap_layer: p.heatmap_layer,
        not_data_regions: p.not_data_regions,
        data_area: p.data_area,
    };
    let mut session = session_of(loaded, height);
    session.set_size_key(&p.size_key);
    session.set_axis_names(&p.axis_names);
    FigureState {
        session,
        graphs: Default::default(),
        image: raster.clone(),
        original: Some(Original::new(p.image_data_url.into(), raster)),
        image_name: p.image_file_name.unwrap_or_default(),
        measures,
        provenance: p.provenance,
        captured: true,
        source,
    }
}

/// The document the figures came from, as a project keeps it.
fn described_source(s: Option<&Arc<SourceDocument>>) -> Option<project_file::SourceDocument> {
    let d = source_descriptor(s.map(Arc::as_ref), |b| paged_document_format(b).map(|f| f.as_str().to_string()))?;
    Some(project_file::SourceDocument { name: d.name, mime: d.mime.into(), bytes: d.bytes })
}

impl Workspace {
    /// Something was changed that a save would keep.
    pub(crate) fn mark_unsaved(&mut self) {
        self.dirty = true;
        self.documents.edits += 1;
    }

    /// Undo starts here: the document as it stands is the first state.
    pub(crate) fn start_history(&mut self) {
        self.note_standing();
        let doc = self.doc();
        self.history.reset(doc);
    }

    /// What belonged to the figure that is going and must not show over the next one.
    pub(crate) fn reset_figure_ui(&mut self) {
        // another figure's step or series means nothing here, and the menu that shows the choice is closed
        self.export_x = Default::default();
        self.export_step.clear();
        self.forget_card();
        self.clear_selection();
        self.ruler.abandon();
        self.image_editing = Default::default();
        self.forget_card();
        self.extraction.forget_figure();
        self.error_bars.forget_figure();
        self.legend_drag = None;
        self.off_axis = None;
        self.eyedropper = None;
        self.marks_hidden = false;
        self.common_origin = true;
        self.analysis.closed = false;
        self.error = None;
        self.notice = None;
        self.documents.picker = None;
        self.documents.figures.name_draft = None;
        self.documents.figures.name_notice = None;
    }

    /// Ask for one of the file actions; it is carried out at the start of the next frame. One that replaces the
    /// document puts the question first when work would be lost.
    pub fn ask_for(&mut self, what: Wanted) {
        let replaces = matches!(what, Wanted::PickImage | Wanted::PickProject | Wanted::File(..) | Wanted::CloseDocument | Wanted::CloseWindow | Wanted::Parked);
        if replaces && self.is_dirty() {
            self.confirm = Some(Confirm::Discard(Box::new(AfterDiscard::Do(what))));
        } else {
            self.documents.wanted = Some(what);
        }
    }

    /// What would replace the unsaved work is a picture, which can stand beside it as another figure.
    pub(crate) fn can_keep_both(&self, then: &AfterDiscard) -> bool {
        // a run under way would put what it finds in the wrong figure
        !self.extraction.busy()
            && match then {
                AfterDiscard::OpenImage { .. } | AfterDiscard::Do(Wanted::PickImage) => true,
                AfterDiscard::Do(Wanted::File(p, _)) => p.extension().is_some_and(|e| IMAGE_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())),
                AfterDiscard::Do(Wanted::Parked) => self.documents.parked.as_ref().is_some_and(Arrived::is_picture),
                _ => false,
            }
    }

    /// "Keep both", the third answer to the question about unsaved work.
    pub fn keep_both(&mut self) {
        let Some(Confirm::Discard(then)) = self.confirm.take() else { return };
        match *then {
            AfterDiscard::OpenImage { raster, name } => self.figure_beside(raster, name),
            AfterDiscard::Do(what) => self.documents.wanted = Some(Wanted::Beside(Box::new(what))),
            _ => {}
        }
    }

    fn arrived(&mut self, a: Arrived, beside: bool) {
        match a {
            Arrived::Nothing | Arrived::Picked(..) | Arrived::Dropped(_) => {}
            Arrived::Page(mut p) => {
                if beside {
                    p.what = crate::paged::PageFor::Beside;
                }
                self.show_page(*p);
            }
            Arrived::Refused(why) => self.error = Some(why),
            Arrived::Written { edits } => {
                if edits == Some(self.documents.edits) {
                    self.mark_clean();
                }
            }
            Arrived::Image { raster, original, name } => {
                if beside {
                    self.figure_beside(raster, name);
                } else {
                    self.open_image(raster, name);
                }
                self.documents.original = original;
                self.suggestion.opened();
            }
            Arrived::Project(p, raster) => self.open_project(*p, raster),
            Arrived::Figures(m, raster) => self.open_figures(*m, raster),
            Arrived::Foreign(listed) => {
                self.error = None;
                self.notice = None;
                self.documents.picker = Some(listed);
            }
            Arrived::ForeignFigure(f, name, raster) => self.open_foreign_figure(*f, name, raster),
            Arrived::ForeignFigures(all, raster, refused) => self.open_foreign_figures(all, raster, refused),
        }
    }

    fn open_project(&mut self, p: DeserializedProject, raster: Option<Arc<Raster>>) {
        if config_by_id(&p.config_id).is_none() {
            self.error = Some(format!("Unsupported axes type: {}", p.config_id));
            return;
        }
        let notice = p.notice.clone();
        let source = p.source_document.clone().map(|s| Arc::new(SourceDocument { name: s.name, bytes: s.bytes }));
        self.documents.figures = Figures::default();
        self.install_figure(figure_of(p, raster, source));
        let layered = self.session.get_layered_notice().map(|_| "This project holds series of different kinds on one graph. They are shown and read separately, each under its own columns. + Add a graph gives one kind a graph of its own.".to_string());
        let said: Vec<String> = notice.into_iter().chain(layered).collect();
        self.notice = (!said.is_empty()).then(|| said.join(" "));
        self.mark_clean();
    }

    fn open_figures(&mut self, m: DeserializedMultiFigureProject, active_raster: Option<Arc<Raster>>) {
        let opened = |s: project_file::SourceDocument| Arc::new(SourceDocument { name: s.name, bytes: s.bytes });
        let source = m.source_document.map(opened);
        let others: Vec<_> = m.other_sources.into_iter().map(|s| s.map(opened)).collect();
        let relabeled: Vec<String> = m.figures.iter().filter_map(|f| f.project.notice.as_ref().map(|n| format!("{}: {n}", f.name))).collect();
        let pictures = pictures_of(&m.figures);
        let active_graph = m.active_figure as usize;
        let active_picture = pictures.iter().position(|(_, graphs)| graphs.contains(&active_graph)).unwrap_or(0);
        let order: Vec<usize> = (0..pictures.len()).collect();
        let opened = figures_for_opened_project(&order, active_picture as i64);
        let shown = opened.restore.unwrap_or(0);
        let mut list: Vec<FigureSlot> = Vec::new();
        let mut figures: Vec<_> = m.figures.into_iter().map(Some).collect();
        for (i, (name, numbers)) in pictures.into_iter().enumerate() {
            let mut graphs = Graphs { active: numbers.iter().position(|n| *n == active_graph).unwrap_or(0), ..Default::default() };
            let mut in_hand = None;
            for (k, n) in numbers.iter().enumerate() {
                let Some(f) = figures[*n].take() else { continue };
                let own = match f.source {
                    // only a figure that came from the source document claims it
                    FigureSource::Projects => source.clone().filter(|_| f.project.provenance.source.is_some()),
                    FigureSource::Other(i) => others.get(i).cloned().flatten(),
                    FigureSource::Missing => None,
                };
                let raster = active_raster.clone().filter(|_| i == shown);
                let graph = f.graph.map_or(f.name, |g| g.name);
                let state = figure_of(f.project, raster, own);
                let waiting = (k != graphs.active).then(|| Arc::new(WaitingGraph::of(&state.session, state.measures.clone(), false)));
                if waiting.is_none() {
                    in_hand = Some(state);
                }
                graphs.list.push(GraphSlot::new(graph, waiting));
            }
            let Some(mut state) = in_hand else { continue };
            if graphs.several() {
                state.graphs = graphs;
            }
            list.push(FigureSlot { name, waiting: Some(Box::new(state)) });
        }
        let Some(state) = list.get_mut(shown).and_then(|s| s.waiting.take()) else { return };
        let several = !opened.figures.is_empty();
        self.documents.figures = if several { Figures { list, active: opened.active, ..Default::default() } } else { Figures::default() };
        self.install_figure(*state);
        self.notice = (!relabeled.is_empty()).then(|| relabeled.join(" "));
        self.mark_clean();
    }

    fn open_foreign_figure(&mut self, f: ImportedFigure, name: String, raster: Option<Arc<Raster>>) {
        if config_by_id(&f.config_id).is_none() {
            self.error = Some(format!("Unsupported axes type: {}", f.config_id));
            return;
        }
        let notes = f.notes.clone();
        self.documents.figures = Figures::default();
        self.install_figure(figure_of_foreign(f, name, raster));
        self.notice = (!notes.is_empty()).then(|| notes.join(" "));
        self.mark_clean();
    }

    /// Every figure of another program's project. Those on one picture are the graphs of one figure.
    fn open_foreign_figures(&mut self, all: Vec<(ImportedFigure, String)>, raster: Option<Arc<Raster>>, refused: Vec<String>) {
        let mut said = refused;
        let mut pictures: Vec<(Option<String>, Vec<(ImportedFigure, String)>)> = Vec::new();
        for (f, name) in all {
            said.extend(f.notes.iter().map(|n| format!("{name}: {n}")));
            match pictures.iter_mut().find(|(url, _)| *url == f.image_data_url) {
                Some((_, graphs)) => graphs.push((f, name)),
                None => pictures.push((f.image_data_url.clone(), vec![(f, name)])),
            }
        }
        let mut names: Vec<String> = Vec::new();
        let mut list = Vec::new();
        for (i, (_, graphs)) in pictures.into_iter().enumerate() {
            let mut in_hand = None;
            let mut slots = Vec::new();
            for (f, name) in graphs {
                let state = figure_of_foreign(f, name.clone(), raster.clone().filter(|_| i == 0));
                let waiting = in_hand.is_some().then(|| Arc::new(WaitingGraph::of(&state.session, Measures::default(), false)));
                let taken: Vec<String> = slots.iter().map(|g: &GraphSlot| g.name.clone()).collect();
                slots.push(GraphSlot::new(unique_dataset_name(&name, &taken), waiting));
                in_hand.get_or_insert(state);
            }
            let Some(mut state) = in_hand else { continue };
            let name = unique_dataset_name(&state.image_name, &names);
            names.push(name.clone());
            if slots.len() > 1 {
                state.graphs = Graphs { list: slots, active: 0 };
            }
            list.push(FigureSlot { name, waiting: Some(Box::new(state)) });
        }
        let Some(first) = list.first_mut().and_then(|s| s.waiting.take()) else { return };
        self.documents.figures = if list.len() > 1 { Figures { list, ..Default::default() } } else { Figures::default() };
        self.install_figure(*first);
        self.notice = (!said.is_empty()).then(|| said.join(" "));
        self.mark_clean();
    }

    /// The document as a project file, or why it cannot be saved yet.
    pub fn project_to_save(&self) -> Result<ProjectToSave, String> {
        let stamp = ProjectStamp { app_version: Some(crate::help::VERSION.into()), saved_at: Some(clock::iso_now()) };
        let docs = &self.documents;
        if docs.figures.several() || self.graphs.several() {
            // the figure in hand is the workspace itself, never an older copy of it
            let in_hand = (&*self.session, &self.image, &docs.original, self.image_name.as_str(), &self.measures, &self.provenance, &self.graphs);
            let all: Vec<_> = match docs.figures.list.as_slice() {
                [] => vec![(None, in_hand)],
                list => list.iter().map(|slot| (Some(&slot.name), slot.waiting.as_ref().map_or(in_hand, |f| (&f.session, &f.image, &f.original, f.image_name.as_str(), &f.measures, &f.provenance, &f.graphs)))).collect(),
            };
            let (shared, other_sources, came_from) = self.sources_of_figures();
            let height = |image: &Option<Arc<Raster>>| image.as_ref().map_or(0, |i| i.height);
            let waiting: Vec<Vec<Option<CalibrationSession>>> = all.iter().map(|(_, f)| f.6.list.iter().map(|g| Some(g.waiting.as_ref()?.session(height(f.1)))).collect()).collect();
            let (mut pictures, mut graphs, mut active, mut left_out) = (Vec::new(), Vec::new(), 0, Vec::new());
            for (n, ((figure, (session, image, original, image_name, measures, provenance, others)), waiting)) in all.iter().zip(&waiting).enumerate() {
                let picture = || picture_of(image.as_ref(), original.as_ref()).unwrap_or_else(|| Picture::AsOpened("".into()));
                if n == docs.figures.active {
                    active = graphs.len();
                }
                if !others.several() {
                    pictures.push(picture());
                    graphs.push(SavedGraph { name: figure.cloned().unwrap_or_default(), session, measures, image_name, provenance, graph: None, source: came_from[n] });
                    continue;
                }
                let before = graphs.len();
                for (k, (g, was)) in others.list.iter().zip(waiting).enumerate() {
                    let in_it = was.as_ref().unwrap_or(session);
                    if !in_it.is_calibrated() {
                        // one just added holds nothing yet, and must not keep the others from being saved
                        if in_it.all_series().iter().any(|s| s.get_count() > 0) {
                            return Err(format!("Can't save \u{201c}{}\u{201d}: it holds points and its axes are not calibrated. Calibrate them, or delete that graph.", g.name));
                        }
                        left_out.push(format!("\u{201c}{}\u{201d}", g.name));
                        continue;
                    }
                    if n == docs.figures.active && k == others.active {
                        active = graphs.len();
                    }
                    pictures.push(if graphs.len() == before { picture() } else { Picture::TheSame });
                    let name = figure.map_or_else(|| g.name.clone(), |f| format!("{f}: {}", g.name));
                    let place = GraphPlace { picture: n, figure: figure.map(|f| f.to_string()), name: g.name.clone() };
                    let (session, measures) = (was.as_ref().unwrap_or(session), g.waiting.as_ref().map_or(*measures, |w| &w.measures));
                    graphs.push(SavedGraph { name, session, measures, image_name, provenance, graph: Some(place), source: came_from[n] });
                }
                match graphs.len() - before {
                    0 => return Err(figure.map_or("Calibrate the axes before saving a project.".into(), |f| format!("Can't save \"{f}\" - Calibrate the axes before saving a project."))),
                    // one graph is a figure as any other
                    1 => {
                        let one = graphs.last_mut().expect("just put there");
                        (one.graph, one.name) = (None, figure.cloned().unwrap_or_default());
                    }
                    _ => {}
                }
            }
            let left_out = (!left_out.is_empty()).then(|| format!("{} not in the project yet: its axes are not calibrated.", if left_out.len() == 1 { format!("{} is", left_out[0]) } else { format!("{} are", left_out.join(", ")) }));
            if let ([one], false) = (graphs.as_slice(), docs.figures.several()) {
                return self.one_to_save(one.session, one.measures, pictures.remove(0), &stamp, left_out);
            }
            let figures: Vec<FigureToSave> = graphs
                .into_iter()
                .map(|g| FigureToSave {
                    name: g.name,
                    session: g.session,
                    image_data_url: String::new(),
                    image_file_name: Some(g.image_name.to_string()),
                    measures: Some(g.measures.to_project()),
                    provenance: Some(g.provenance.clone()),
                    graph: g.graph,
                    source: g.source,
                })
                .collect();
            let mut file = serialize_multi_figure_project(&figures, active as f64, described_source(shared.as_ref()).as_ref(), Some(&stamp))?;
            file.other_sources = other_sources.iter().filter_map(|s| described_source(Some(s))).collect();
            let file_name = match docs.figures.active_name() {
                Some(n) => project_file_name(n),
                None if self.image_name.is_empty() => project_file_name("figure"),
                None => project_file_name(stem(&self.image_name)),
            };
            return Ok(ProjectToSave { file: ProjectKind::Several(file), pictures, file_name, left_out });
        }
        let Some(picture) = picture_of(self.image.as_ref(), docs.original.as_ref()) else {
            return Err("Load an image before saving a project.".into());
        };
        self.one_to_save(&self.session, &self.measures, picture, &stamp, None)
    }

    /// The document the project says its figures came from, the others there are, and which of them is each figure's.
    fn sources_of_figures(&self) -> (Option<Arc<SourceDocument>>, Vec<Arc<SourceDocument>>, Vec<FigureSource>) {
        let docs = &self.documents;
        let mine = (docs.source.clone(), self.provenance.source.is_some());
        let of: Vec<(Option<Arc<SourceDocument>>, bool)> = match docs.figures.list.as_slice() {
            [] => vec![mine],
            list => list.iter().map(|s| s.waiting.as_ref().map_or_else(|| mine.clone(), |f| (f.source.clone(), f.provenance.source.is_some()))).collect(),
        };
        let shared = shared_project_source(&of.iter().map(|f| f.0.clone()).collect::<Vec<_>>(), docs.source.clone());
        let same = |a: &Arc<SourceDocument>, b: &Arc<SourceDocument>| Arc::ptr_eq(a, b) || a == b;
        let mut others: Vec<Arc<SourceDocument>> = Vec::new();
        let whose = of
            .iter()
            .map(|(source, named)| match (source, &shared) {
                (Some(s), Some(p)) if !same(s, p) => FigureSource::Other(others.iter().position(|o| same(o, s)).unwrap_or_else(|| {
                    others.push(s.clone());
                    others.len() - 1
                })),
                (None, Some(_)) if *named => FigureSource::Missing,
                _ => FigureSource::Projects,
            })
            .collect();
        (shared, others, whose)
    }

    /// A project of one figure with one graph.
    fn one_to_save(&self, session: &CalibrationSession, measures: &Measures, picture: Picture, stamp: &ProjectStamp, left_out: Option<String>) -> Result<ProjectToSave, String> {
        let source = described_source(self.documents.source.as_ref());
        let file = serialize_project(session, "", Some(&self.image_name), Some(&measures.to_project()), Some(&self.provenance), source.as_ref(), Some(stamp))?;
        let name = if self.image_name.is_empty() { "figure" } else { stem(&self.image_name) };
        Ok(ProjectToSave { file: ProjectKind::One(file), pictures: vec![picture], file_name: project_file_name(name), left_out })
    }

    pub(crate) fn edits(&self) -> u64 {
        self.documents.edits
    }
}

// -------------------------------------------------------------------- the window

/// The work that is off the drawing thread now. One thing at a time.
#[derive(Default)]
pub struct Errand {
    rx: Option<Receiver<Arrived>>,
    /// The document as it was when it left.
    edits: u64,
    /// Since when it reads. A file that takes for ever must not keep the work in hand from being saved.
    reads: Option<Instant>,
    /// A file is being written. The window stays until it is whole.
    writing: Arc<AtomicBool>,
    /// The window was asked to close meanwhile.
    close_after: bool,
    /// The picture it brings is to stand beside the figures there are.
    beside: bool,
}

/// After this long a reading makes way for the next thing asked for.
const PATIENCE: Duration = Duration::from_secs(3);

impl Errand {
    pub fn is_out(&self) -> bool {
        self.rx.is_some()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Arrived {
    /// Another program's project with all its figures, where the window asks which.
    pub(crate) fn every_figure(self) -> Arrived {
        match self {
            Arrived::Foreign(listed) => read_every_foreign_figure(&listed),
            a => a,
        }
    }
}

impl PlotTracerApp {
    /// Put in hand what was read, or say why it is not.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn take_opened(&mut self, a: Arrived) -> Result<(), String> {
        self.w.arrived(a, false);
        self.w.error.take().map_or(Ok(()), Err)
    }

    /// Open a file now, on this thread: the command line, and tests.
    pub fn open_path(&mut self, path: &Path) {
        self.take_in(read_file(path, Door::Any), None, false);
    }

    /// Read something off the drawing thread; what it gives is taken in when it is there.
    pub(crate) fn send_out(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Arrived + Send + 'static) {
        self.send(ctx, work);
        self.errand.reads = Some(Instant::now());
    }

    /// The same for a dialog or a writing, which nothing cuts short.
    fn send(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Arrived + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        self.errand = Errand { rx: Some(rx), edits: self.w.edits(), ..Errand::default() };
        // one that does not start drops the sender, and `documents_frame` says so
        let _ = crate::background::start("file", move || {
            let _ = tx.send(work());
            ctx.request_repaint();
        });
    }

    /// A dialog, and what is done with the path it gives.
    fn send_asked(&mut self, ctx: &egui::Context, asked: crate::dialogs::Asked, then: impl FnOnce(Option<PathBuf>) -> Arrived + Send + 'static) {
        #[cfg(not(target_arch = "wasm32"))]
        self.send(ctx, move || then(asked.wait()));
        #[cfg(target_arch = "wasm32")]
        {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            self.errand = Errand { rx: Some(rx), edits: self.w.edits(), ..Errand::default() };
            wasm_bindgen_futures::spawn_local(async move {
                let path = asked.answer().await;
                let _ = tx.send(then(path));
                ctx.request_repaint();
            });
        }
    }

    /// `left_at`: the edits when the work left. A document changed since then is asked about before it is replaced.
    /// `beside`: a picture is another figure, and replaces nothing.
    fn take_in(&mut self, a: Arrived, left_at: Option<u64>, beside: bool) {
        if let Arrived::Dropped(p) = a {
            self.w.ask_for(Wanted::File(p, Door::Any));
            return;
        }
        if let Arrived::Picked(p, door) = a {
            let what = Wanted::File(p, door);
            if self.w.is_dirty() && !beside && left_at != Some(self.w.edits()) {
                self.w.ask_for(what);
                return;
            }
            let what = if beside { Wanted::Beside(Box::new(what)) } else { what };
            // what was asked for while the dialog was up is not forgotten for it
            let next = if self.w.documents.wanted.is_some() { &mut self.w.documents.then } else { &mut self.w.documents.wanted };
            *next = Some(what);
            return;
        }
        if beside && a.is_picture() {
            self.w.arrived(a, true);
            return;
        }
        // the work was to be kept, and what came is no picture after all: ask again
        let left_at = left_at.filter(|_| !beside);
        let replaces = !matches!(a, Arrived::Nothing | Arrived::Refused(_) | Arrived::Written { .. } | Arrived::Foreign(_))
            // another figure beside the others replaces none
            && !matches!(&a, Arrived::Page(p) if p.what == crate::paged::PageFor::Another);
        if replaces && self.w.is_dirty() && left_at != Some(self.w.edits()) {
            self.w.documents.parked = Some(a);
            self.w.ask_for(Wanted::Parked);
            return;
        }
        self.w.arrived(a, false);
    }

    /// Everything about files that happens between frames: what was asked for, what came back, what was dropped or
    /// pasted, the file keys, and the window being closed.
    pub(crate) fn documents_frame(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        match self.errand.rx.as_ref().map(Receiver::try_recv) {
            Some(Ok(a)) => {
                let (left_at, beside) = (self.errand.edits, self.errand.beside);
                let close = self.errand.close_after && matches!(a, Arrived::Written { .. });
                self.errand = Errand::default();
                self.take_in(a, Some(left_at), beside);
                if close && self.w.is_dirty() {
                    self.w.ask_for(Wanted::CloseWindow);
                } else if close {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.errand.rx = None;
                self.w.error = Some("The file could not be read or written: the work on it stopped unexpectedly.".into());
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && self.errand.is_out() && self.errand.writing.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.errand.close_after = true;
        } else if closing && self.w.is_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.w.confirm.is_none() {
                self.w.ask_for(Wanted::CloseWindow);
            }
        }
        if self.w.confirm.is_none() {
            self.incoming(ctx);
            self.file_keys(ctx);
        }
        let waits = self.w.documents.wanted.as_ref().is_some_and(|w| !matches!(w, Wanted::TurnPage(_) | Wanted::ExtractAnother));
        if waits && self.errand.reads.is_some_and(|since| since.elapsed() > PATIENCE) {
            self.errand = Errand::default();
        }
        if !self.errand.is_out() {
            let docs = &mut self.w.documents;
            if let Some(w) = docs.wanted.take().or_else(|| docs.then.take()) {
                self.carry_out(w, ctx, frame);
            }
        }
    }

    fn incoming(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        if let Some(f) = ctx.input(|i| i.raw.dropped_files.first().cloned()) {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            self.errand = Errand { rx: Some(rx), edits: self.w.edits(), ..Errand::default() };
            wasm_bindgen_futures::spawn_local(async move {
                let name = f.path().to_string_lossy().into_owned();
                let _ = tx.send(match f.bytes_async().await {
                    Ok(b) => Arrived::Dropped(crate::web::keep(&name, b)),
                    Err(e) => Arrived::Refused(format!("Could not read {name} - {e}")),
                });
                ctx.request_repaint();
            });
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            self.w.ask_for(Wanted::File(p, Door::Any));
            return;
        }
        // a paste into a text box is that box's own
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(p) = crate::web::pasted() {
            self.w.ask_for(Wanted::File(p, Door::Any));
            return;
        }
        let pasted = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::PasteImage(img) => Some(Ok(img.clone())),
                egui::Event::Paste(t) => pasted_file(t).map(Err),
                _ => None,
            })
        });
        match pasted {
            Some(Ok(img)) => {
                let rgba = img.pixels().iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
                let raster = Arc::new(Raster { rgba, width: img.resolution()[0], height: img.resolution()[1] });
                self.take_in(Arrived::Image { raster, original: None, name: "image.png".into() }, None, false);
            }
            Some(Err(p)) => self.w.ask_for(Wanted::File(p, Door::Any)),
            None => {}
        }
    }

    fn file_keys(&mut self, ctx: &egui::Context) {
        let ctrl = Modifiers::COMMAND;
        let shift = ctrl | Modifiers::SHIFT;
        // the longer chord first: Ctrl+O would take Ctrl+Shift+O too
        let keys = [
            (shift, Key::O, Wanted::PickProject),
            (ctrl, Key::O, Wanted::PickImage),
            (shift, Key::S, Wanted::Export(crate::export_menu::ExportFormat::CSV)),
            (ctrl, Key::S, Wanted::SaveProject),
            // a browser closes its own tab with it
            #[cfg(not(target_arch = "wasm32"))]
            (ctrl, Key::W, Wanted::CloseDocument),
        ];
        for (mods, key, what) in keys {
            // in a text box it takes the word away, as everywhere
            if key == Key::W && ctx.egui_wants_keyboard_input() {
                continue;
            }
            if ctx.input_mut(|i| i.consume_key(mods, key)) {
                self.w.ask_for(what);
                return;
            }
        }
    }

    fn carry_out(&mut self, w: Wanted, ctx: &egui::Context, frame: &eframe::Frame) {
        match w {
            Wanted::PickImage => {
                let filters: [Filter; 3] = [("Images, PDF & TIFF", IMAGE_EXTENSIONS.to_vec()), ("Scanned documents (PDF, TIFF)", vec!["pdf", "tif", "tiff"]), ("All Files", vec!["*"])];
                let asked = self.dialogs.open_file(&filters, frame);
                self.send_asked(ctx, asked, |p| p.map_or(Arrived::Nothing, |p| Arrived::Picked(p, Door::Image)));
            }
            Wanted::PickProject => {
                let filters: [Filter; 2] = [("Project files", plottracer_engine::import_registry::import_dialog_extensions()), ("All Files", vec!["*"])];
                let asked = self.dialogs.open_file(&filters, frame);
                self.send_asked(ctx, asked, |p| p.map_or(Arrived::Nothing, |p| Arrived::Picked(p, Door::Project)));
            }
            Wanted::Beside(what) if *what == Wanted::Parked => {
                if let Some(a) = self.w.documents.parked.take() {
                    self.take_in(a, None, true);
                }
            }
            Wanted::Beside(what) => {
                self.carry_out(*what, ctx, frame);
                self.errand.beside = true;
            }
            Wanted::File(p, door) => self.send_out(ctx, move || read_file(&p, door)),
            Wanted::ForeignFigure(i) => {
                let Some(listed) = self.w.documents.picker.clone() else { return };
                self.send_out(ctx, move || {
                    let figures = listed.figures();
                    let Some(f) = figures.iter().find(|f| f.index == i) else { return Arrived::Nothing };
                    read_foreign_figure(&listed, f).unwrap_or_else(Arrived::Refused)
                });
            }
            Wanted::EveryForeignFigure => {
                let Some(listed) = self.w.documents.picker.clone() else { return };
                self.send_out(ctx, move || read_every_foreign_figure(&listed));
            }
            Wanted::Parked => {
                if let Some(a) = self.w.documents.parked.take() {
                    let now = self.w.edits();
                    self.take_in(a, Some(now), false);
                }
            }
            Wanted::SaveProject => match self.w.project_to_save() {
                Err(e) => self.w.error = Some(e),
                Ok(p) => {
                    self.w.error = None;
                    if p.left_out.is_some() {
                        self.w.notice = p.left_out.clone();
                    }
                    let asked = self.dialogs.save_file(&p.file_name, &[("PlotTracer Project", vec!["zip"]), ("All Files", vec!["*"])], frame);
                    self.write_out(ctx, asked, "Could not save the project", true, move || p.bytes());
                }
            },
            Wanted::Export(f) => self.export(f, ctx, frame),
            Wanted::ExtractAnother => self.extract_another(ctx),
            Wanted::TurnPage(n) => self.draw_page(ctx, n),
            // in the game the figure is a round's, and there is no round without it
            Wanted::CloseDocument if self.w.challenge.phase.is_some() => self.w.end_challenge(),
            Wanted::CloseDocument => self.w.close_document(),
            Wanted::CloseWindow => {
                self.w.mark_clean();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Write what `make` gives to the file the person chooses. `saves`: writing it means the work is saved.
    pub(crate) fn write_out(&mut self, ctx: &egui::Context, asked: crate::dialogs::Asked, what: &'static str, saves: bool, make: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static) {
        let edits = saves.then(|| self.w.edits());
        let writing = Arc::new(AtomicBool::new(false));
        let now = writing.clone();
        self.send_asked(ctx, asked, move |path| {
            let Some(path) = path else { return Arrived::Nothing };
            now.store(true, Ordering::Relaxed);
            match make().and_then(|b| write_whole(&path, &b).map_err(|e| e.to_string())) {
                Ok(()) => Arrived::Written { edits },
                Err(e) => Arrived::Refused(format!("{what} - {e}")),
            }
        });
        self.errand.writing = writing;
    }

    /// Over the canvas while a file is held above the window.
    pub(crate) fn drop_hint(&self, ctx: &egui::Context, canvas: Rect) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop-hint")));
        p.rect(canvas, 0.0, theme::PRIMARY.gamma_multiply(0.06), Stroke::new(2.0, theme::PRIMARY), egui::StrokeKind::Inside);
        let c = canvas.center();
        p.text(c - egui::vec2(0.0, 2.0), Align2::CENTER_BOTTOM, "Drop an image to digitize", theme::bold(15.0), theme::PRIMARY);
        p.text(c + egui::vec2(0.0, 2.0), Align2::CENTER_TOP, SUPPORTED_IMAGE_FORMATS, theme::font(12.0), theme::PRIMARY.gamma_multiply(0.75));
    }

    /// The figures of another program's project, to choose one from.
    pub(crate) fn figure_picker(&mut self, ctx: &egui::Context) {
        let Some(listed) = self.w.documents.picker.clone() else { return };
        let figures = listed.figures();
        let mut chosen = None;
        let (mut close, mut all) = (false, false);
        let shown = egui::Modal::new(egui::Id::unique("figure-picker")).frame(crate::theme::question_frame()).show(ctx, |ui| {
            ui.set_width(384.0);
            ui.label(egui::RichText::new("Choose a figure to import").font(theme::bold(theme::REGULAR)));
            let what = format!("This project holds {} figures. Pick one, or import them all: those on one picture become the graphs of one figure.", figures.len());
            ui.label(egui::RichText::new(what).size(theme::SMALL).color(theme::TEXT_LEGEND));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.7 - 110.0).show(ui, |ui| {
                for f in &figures {
                    if foreign_row(ui, f) {
                        chosen = Some(f.index);
                    }
                }
            });
            let can = figures.iter().filter(|f| f.config_id.is_some()).count();
            let label = format!("Import all {can}");
            match crate::widgets::answers(ui, (can > 1).then_some(label.as_str())) {
                Some(true) => all = true,
                Some(false) => close = true,
                None => {}
            }
        });
        if all {
            self.w.ask_for(Wanted::EveryForeignFigure);
            return;
        }
        if let Some(i) = chosen {
            self.w.ask_for(Wanted::ForeignFigure(i));
        } else if close || shown.should_close() {
            self.w.documents.picker = None;
        }
    }
}

fn foreign_row(ui: &mut egui::Ui, f: &ForeignFigure) -> bool {
    use egui::text::{LayoutJob, TextFormat};
    let openable = f.config_id.is_some();
    let ink = if openable { theme::TEXT } else { theme::TEXT_LEGEND };
    let part = |font, color| TextFormat { font_id: font, color, ..Default::default() };
    let mut job = LayoutJob::default();
    job.append(&f.name, 0.0, part(theme::bold(theme::REGULAR), ink));
    if let Some(c) = f.config_id.as_deref().and_then(config_by_id) {
        job.append(&format!(" \u{b7} {}", c.label), 0.0, part(theme::font(theme::REGULAR), theme::TEXT_LEGEND));
    }
    let under = match (openable, f.dataset_names.is_empty()) {
        (true, false) => f.dataset_names.join(", "),
        (true, true) => "no data series".into(),
        (false, _) => f.unsupported_reason.clone().unwrap_or_default(),
    };
    job.append(&format!("\n{under}"), 0.0, part(theme::font(theme::SMALL), theme::TEXT_LEGEND));
    let b = egui::Button::new(job).wrap().fill(theme::BG_PRIMARY).corner_radius(theme::RADIUS).min_size(egui::vec2(ui.available_width(), 40.0));
    let r = ui.add_enabled(openable, b);
    crate::widgets::name(ui, &r, &f.name);
    let tip = if openable { format!("Import \"{}\"", f.name) } else { f.unsupported_reason.clone().unwrap_or_default() };
    r.on_hover_text(&tip).on_disabled_hover_text(&tip).clicked()
}

/// A file copied in a file manager arrives as text: its path, or its address.
fn pasted_file(text: &str) -> Option<PathBuf> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty() && !matches!(*l, "copy" | "cut" | "x-special/nautilus-clipboard"))?;
    let path = match line.strip_prefix("file://") {
        Some(p) => PathBuf::from(percent_decoded(p)),
        None => PathBuf::from(line),
    };
    (path.is_absolute() && path.is_file()).then_some(path)
}

fn percent_decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saving is what a person does when something hangs, so it must not wait behind what hangs.
    #[test]
    fn a_file_read_without_end_does_not_keep_the_work_from_being_saved() {
        let dir = std::env::temp_dir().join(format!("plottracer-endless-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let to = dir.join("work.zip");
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 700.0)).build_eframe(|cc| PlotTracerApp::new(cc));
        h.state_mut().w = crate::workspace::tests::calibrated();
        h.state_mut().w.commit();
        h.run_steps(2);
        let ctx = h.ctx.clone();
        h.state_mut().send_out(&ctx, || loop {
            std::thread::park();
        });
        h.state_mut().dialogs.answer_with(Some(to.clone()));
        h.state_mut().w.ask_for(Wanted::SaveProject);
        let start = Instant::now();
        while h.state().w.is_dirty() && start.elapsed() < Duration::from_secs(20) {
            h.step();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(to.is_file() && !h.state().w.is_dirty(), "{:?}", h.state().w.error);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_project_too_large_to_open_again_is_not_saved_as_if_it_could() {
        let mut zip = crate::workspace::tests::calibrated().project_to_save().unwrap().bytes().unwrap();
        assert_eq!(can_be_opened_again(&zip, 0.0), Ok(()));
        let at = zip.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        zip[at + 24..at + 28].copy_from_slice(&(600u32 << 20).to_le_bytes());
        assert!(can_be_opened_again(&zip, 0.0).unwrap_err().contains("more than a project PlotTracer can open again (512 MB)"));
    }

    /// The document changed while the dialog was up: the file chosen asks before it takes its place.
    #[test]
    fn a_file_chosen_over_work_done_meanwhile_asks() {
        let mut app = PlotTracerApp::default();
        app.w = crate::workspace::tests::calibrated();
        let left = app.w.edits();
        app.w.commit();
        app.take_in(Arrived::Picked("a.png".into(), Door::Image), Some(left), false);
        assert!(matches!(&app.w.confirm, Some(Confirm::Discard(_))) && app.w.documents.wanted.is_none());
        app.w.confirm = None;
        let now = app.w.edits();
        app.take_in(Arrived::Picked("a.png".into(), Door::Image), Some(now), false);
        assert_eq!(app.w.documents.wanted, Some(Wanted::File("a.png".into(), Door::Image)));
    }

    fn a_picture() -> Arrived {
        Arrived::Image { raster: Arc::new(Raster { rgba: vec![255; 4 * 20 * 20], width: 20, height: 20 }), original: None, name: "a.png".into() }
    }

    /// Unsaved work, a picture opened over it, and "Keep both".
    fn kept() -> (PlotTracerApp, u64) {
        let mut app = PlotTracerApp::default();
        app.w = crate::workspace::tests::calibrated();
        app.w.commit();
        app.w.ask_for(Wanted::File("a.png".into(), Door::Any));
        app.w.keep_both();
        let now = app.w.edits();
        (app, now)
    }

    #[test]
    fn saving_while_a_kept_picture_is_read_does_not_cost_the_work() {
        let (mut app, now) = kept();
        assert_eq!(app.w.documents.wanted.take(), Some(Wanted::Beside(Box::new(Wanted::File("a.png".into(), Door::Any)))));
        app.w.ask_for(Wanted::SaveProject);
        app.take_in(a_picture(), Some(now), true);
        assert_eq!((app.w.documents.figures.count(), app.w.documents.wanted.take()), (2, Some(Wanted::SaveProject)));
    }

    #[test]
    fn a_save_that_ends_does_not_forget_keep_both() {
        let (mut app, now) = kept();
        app.take_in(Arrived::Written { edits: None }, Some(now), false);
        assert!(matches!(&app.w.documents.wanted, Some(Wanted::Beside(_))), "the picture is still to come, beside the work");
    }

    #[test]
    fn a_save_asked_for_while_a_dialog_is_up_is_not_forgotten() {
        let (mut app, now) = kept();
        app.w.documents.wanted = Some(Wanted::SaveProject);
        app.take_in(Arrived::Picked("b.png".into(), Door::Image), Some(now), true);
        assert_eq!(app.w.documents.wanted, Some(Wanted::SaveProject));
        assert_eq!(app.w.documents.then, Some(Wanted::Beside(Box::new(Wanted::File("b.png".into(), Door::Image)))));
    }

    #[test]
    fn a_file_dropped_over_unsaved_work_asks_first() {
        let mut app = PlotTracerApp::default();
        app.w = crate::workspace::tests::calibrated();
        app.w.commit();
        let now = app.w.edits();
        app.take_in(Arrived::Dropped("a.png".into()), Some(now), false);
        assert!(matches!(&app.w.confirm, Some(Confirm::Discard(_))) && app.w.documents.wanted.is_none());
        app.w.confirm = None;
        app.w.mark_clean();
        app.take_in(Arrived::Dropped("a.png".into()), Some(now), false);
        assert_eq!(app.w.documents.wanted, Some(Wanted::File("a.png".into(), Door::Any)));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod closing {
    use super::*;
    use crate::dialogs::Asked;

    /// R5 of the 2026-12-23 review: the program ended with the thread that was writing.
    #[test]
    fn the_window_stays_until_the_file_is_whole() {
        let at = std::env::temp_dir().join(format!("plottracer-close-{}.txt", std::process::id()));
        let mut h = egui_kittest::Harness::builder().build_eframe(|cc| PlotTracerApp::new(cc));
        h.run_steps(2);
        let (go, wait) = channel::<()>();
        let (ctx, to) = (h.ctx.clone(), at.clone());
        h.state_mut().write_out(&ctx, Asked::Answer(Some(to)), "Could not write", true, move || {
            let _ = wait.recv();
            Ok(b"whole".to_vec())
        });
        while !h.state().errand.writing.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let said = |h: &egui_kittest::Harness<'_, PlotTracerApp>, c: egui::ViewportCommand| h.output().viewport_output.values().any(|v| v.commands.contains(&c));
        let events = |h: &mut egui_kittest::Harness<'_, PlotTracerApp>, close: bool| {
            let e = &mut h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events;
            e.clear();
            if close {
                e.push(egui::ViewportEvent::Close);
            }
        };
        events(&mut h, true);
        h.step();
        assert!(said(&h, egui::ViewportCommand::CancelClose), "the file is not whole yet");
        events(&mut h, false);
        go.send(()).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while !said(&h, egui::ViewportCommand::Close) {
            assert!(Instant::now() < end, "it closes by itself once the file is there");
            std::thread::sleep(Duration::from_millis(2));
            h.step();
        }
        assert_eq!(std::fs::read(&at).unwrap(), b"whole");
        std::fs::remove_file(at).unwrap();
    }
}
