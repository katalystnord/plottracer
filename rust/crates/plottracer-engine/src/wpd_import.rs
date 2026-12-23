//! Rust port of `engine/wpdImport.ts`: reading WebPlotDigitizer projects at the file level (Tenet 6).
//!
//! A WebPlotDigitizer project is a `.tar` (optionally gzipped) holding `<project>/info.json`, `<project>/wpd.json`
//! and the image or PDF the figures were digitized on. One project may hold several figures (axes), each with its
//! own datasets; the user is shown the list and opens one. A figure this build cannot open faithfully (axis breaks,
//! an image reshaped inside WebPlotDigitizer, an axes type we do not build) is listed with the reason rather than
//! opened wrong.
//!
//! Deviations, none reachable from a file WebPlotDigitizer writes: an `axesColl` that is not a list (the TypeScript
//! throws iterating it) reads as an empty list, and a damaged gzip reports fflate's error in other words.

use crate::base64::bytes_to_base64;
use crate::import_notes::{IMAGE_IS_A_PDF_NOTE, IMAGE_UNREADABLE_NOTE};
use crate::project_container::gunzip_if_gzip;
use crate::tar_read::{entry_text, read_tar, TarEntryType};
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::Clock;
use plottracer_core::model::plot_data::{AxesId, DeserializeResult, PlotData};
use plottracer_core::model::plot_data_axes::{axes_type_name, PlotAxes, DESERIALIZED_AXES_TYPES};
use plottracer_core::model::plot_data_format::{js_string, js_to_number};
use serde_json::Value;

/// One figure (axes) of a project.
#[derive(Debug, Clone, PartialEq)]
pub struct WpdFigure {
    /// Position in the file's axes list.
    pub index: usize,
    /// Position among the axes the reader built, or `None` for one it did not build.
    pub loaded_index: Option<usize>,
    /// Which of the archive's pictures it sits on, counted from 0.
    pub file: f64,
    pub name: String,
    pub axes_type: String,
    /// The graph type it opens as, or `None` when it cannot be opened (then `unsupported_reason` says why).
    pub config_id: Option<String>,
    pub unsupported_reason: Option<String>,
    pub dataset_names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WpdImage {
    /// Path inside the project folder.
    pub name: String,
    pub bytes: Vec<u8>,
    pub mime: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WpdArchive {
    pub wpd_json: Value,
    pub images: Vec<WpdImage>,
}

fn wpd_axes_to_config(t: &str) -> Option<&'static str> {
    Some(match t {
        "XYAxes" => "xy",
        "BarAxes" => "bar",
        "PolarAxes" => "polar",
        "TernaryAxes" => "ternary",
        "MapAxes" => "map",
        "CircularChartRecorderAxes" => "ccr",
        _ => return None,
    })
}

/// The MIME type from the file's magic bytes; a name ending `.pdf` is a PDF, anything else is taken as PNG.
fn mime_for(name: &str, bytes: &[u8]) -> &'static str {
    let starts = |sig: &[u8]| bytes.starts_with(sig);
    if starts(b"%PDF") {
        "application/pdf"
    } else if starts(&[0x89, 0x50, 0x4e, 0x47]) {
        "image/png"
    } else if starts(&[0xff, 0xd8, 0xff]) {
        "image/jpeg"
    } else if starts(b"GIF8") {
        "image/gif"
    } else if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else if starts(b"BM") {
        "image/bmp"
    } else if name.to_lowercase().ends_with(".pdf") {
        "application/pdf"
    } else {
        "image/png"
    }
}

/// Unpacks a project archive: the parsed `wpd.json` and every non-JSON file in it.
pub fn read_wpd_archive(bytes: &[u8]) -> Result<WpdArchive, String> {
    let entries = gunzip_if_gzip(bytes)
        .map_err(|e| e.message().to_string())
        .and_then(|b| read_tar(&b))
        .map_err(|e| format!("Could not read this .tar - {e}"))?;
    let Some(info) = entries.iter().find(|e| e.kind == TarEntryType::File && e.name.ends_with("/info.json")) else {
        return Err("This .tar doesn't look like a WebPlotDigitizer project - no info.json inside it.".into());
    };
    let project = info.name.strip_suffix("/info.json").unwrap_or(&info.name).to_string();
    let wanted = format!("{project}/wpd.json");
    let Some(json_entry) = entries.iter().find(|e| e.name == wanted) else {
        return Err(format!("This WebPlotDigitizer project is missing its {project}/wpd.json."));
    };
    let wpd_json: Value =
        crate::bounded_json::parse(&entry_text(json_entry)).map_err(|e| match e {
            crate::bounded_json::JsonError::TooMuch => crate::bounded_json::TOO_MUCH.to_string(),
            crate::bounded_json::JsonError::NotJson => "This project's wpd.json is not valid JSON.".to_string(),
        })?;
    let prefix = format!("{project}/");
    let images = entries
        .iter()
        .filter(|e| e.kind == TarEntryType::File && !e.name.ends_with(".json"))
        .map(|e| WpdImage {
            name: e.name.strip_prefix(&prefix).unwrap_or(&e.name).to_string(),
            bytes: e.data.clone(),
            mime: mime_for(&e.name, &e.data).into(),
        })
        .collect();
    Ok(WpdArchive { wpd_json, images })
}

/// `v.length` as JavaScript reads it, for the breaks check: a list's or a string's length, an object's `length`.
fn js_length(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Array(a)) => a.len() as f64,
        Some(Value::String(s)) => s.encode_utf16().count() as f64,
        Some(Value::Object(m)) => m.get("length").and_then(Value::as_f64).unwrap_or(0.0),
        _ => 0.0,
    }
}

/// `v[key]` on an object or (by canonical index) a list.
fn member<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match v? {
        Value::Object(m) => m.get(key),
        Value::Array(a) if key == "0" || (!key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit())) => {
            key.parse::<usize>().ok().and_then(|i| a.get(i))
        }
        _ => None,
    }
}

/// Whether WebPlotDigitizer cropped, rotated or otherwise reshaped the image this axes sits on: its calibration
/// pixels then refer to the edited image, which we do not have.
fn geometric_edits_on(wpd: &Value, entry: Option<&Value>) -> bool {
    let edits = member(member(Some(wpd), "misc"), "imageEdits");
    if !matches!(edits, Some(Value::Object(_) | Value::Array(_))) {
        return false;
    }
    let or = |k: &str, d: Value| {
        let v = member(entry, k).filter(|v| !v.is_null()).cloned().unwrap_or(d);
        js_string(Some(&v))
    };
    let (file, page) = (or("file", Value::from(0)), or("page", Value::from(1)));
    matches!(member(member(member(edits, &file), &page), "ops"), Some(Value::Array(ops)) if !ops.is_empty())
}

/// The datasets bound to an axes.
pub fn datasets_for_axes(pd: &PlotData, axes: AxesId) -> Vec<Dataset> {
    pd.get_datasets().iter().filter(|(id, _)| pd.get_axes_for_dataset(*id) == Some(Some(axes))).map(|(_, d)| d.clone()).collect()
}

/// Reads a `wpd.json` and lists its figures. `clock` places a bare-time calibration value on today's date.
pub fn list_wpd_figures(wpd: &Value, clock: &Clock) -> Result<(PlotData, Vec<WpdFigure>), String> {
    if !matches!(wpd, Value::Object(_) | Value::Array(_)) {
        return Err("Not a valid WebPlotDigitizer project file.".into());
    }
    let mut pd = PlotData::new();
    if pd.deserialize(wpd, clock) == DeserializeResult::Failed {
        return Err("Could not read this WebPlotDigitizer project - its data could not be parsed.".into());
    }
    let axes_coll: Vec<(AxesId, PlotAxes)> = pd.get_axes_coll().to_vec();
    if axes_coll.is_empty() {
        return Err("This WebPlotDigitizer project has no calibrated axes.".into());
    }
    let raw = member(Some(wpd), "axesColl")
        .filter(|v| !v.is_null())
        .or_else(|| member(member(Some(wpd), "wpd"), "axesColl").filter(|v| !v.is_null()));
    let raw: &[Value] = match raw {
        Some(Value::Array(a)) => a,
        _ => &[],
    };
    // Pair each file entry with the axes the reader built from it: it builds exactly the entries of a known type,
    // in order. If the count disagrees, list the built axes alone rather than pair them wrong.
    let mut entries: Vec<(Option<&Value>, Option<usize>)> = Vec::new();
    let mut loaded = 0usize;
    for entry in raw {
        let builds = matches!(entry.get("type"), Some(Value::String(t)) if DESERIALIZED_AXES_TYPES.contains(&t.as_str()));
        let li = (builds && loaded < axes_coll.len()).then(|| {
            loaded += 1;
            loaded - 1
        });
        entries.push((Some(entry), li));
    }
    if loaded != axes_coll.len() {
        entries = (0..axes_coll.len()).map(|i| (None, Some(i))).collect();
    }
    let figures = entries
        .into_iter()
        .enumerate()
        .map(|(index, (entry, loaded_index))| {
            let axes = loaded_index.map(|i| &axes_coll[i]);
            let serialized_type = match member(entry, "type") {
                Some(Value::String(t)) => t.clone(),
                _ => axes.map_or("unknown".to_string(), |(_, a)| axes_type_name(&a.axes).to_string()),
            };
            let name = match (axes, member(entry, "name")) {
                (Some((_, a)), _) => a.name.clone(),
                (None, Some(Value::String(n))) => n.clone(),
                _ => format!("Figure {}", index + 1),
            };
            let breaks = member(entry, "breaks");
            let has_breaks = plottracer_core::model::plot_data_format::js_truthy(breaks)
                && (js_length(member(breaks, "x")) > 0.0 || js_length(member(breaks, "y")) > 0.0);
            let reshaped = geometric_edits_on(wpd, entry);
            let config_id = if has_breaks || reshaped { None } else { wpd_axes_to_config(&serialized_type).map(str::to_string) };
            let unsupported_reason = config_id.is_none().then(|| {
                if reshaped {
                    "its image was cropped, rotated or otherwise reshaped in WebPlotDigitizer, and opening such a figure isn't supported yet".to_string()
                } else if has_breaks {
                    "XY axes with axis breaks aren't supported yet".to_string()
                } else if serialized_type == "ImageAxes" {
                    "Image (raw pixel) axes aren't supported yet".to_string()
                } else {
                    format!("{serialized_type} isn't supported yet")
                }
            });
            WpdFigure {
                index,
                loaded_index,
                file: Some(js_to_number(member(entry, "file"))).filter(|f| f.is_finite() && f.fract() == 0.0).unwrap_or(0.0),
                name,
                axes_type: serialized_type,
                config_id,
                unsupported_reason,
                dataset_names: axes.map_or(Vec::new(), |(id, _)| datasets_for_axes(&pd, *id).into_iter().map(|d| d.name).collect()),
            }
        })
        .collect();
    Ok((pd, figures))
}

/// One figure ready to load.
#[derive(Debug, Clone)]
pub struct ImportedWpdFigure {
    pub config_id: String,
    pub axes: PlotAxes,
    pub datasets: Vec<Dataset>,
}

/// An opened figure with the project's image (as a data URL, or `None` with a note saying why there is none).
#[derive(Debug, Clone)]
pub struct ImportedFigureLike {
    pub config_id: String,
    pub axes: PlotAxes,
    pub datasets: Vec<Dataset>,
    pub image_data_url: Option<String>,
    pub notes: Vec<String>,
}

/// Opens the figure with this `index`, refusing one listed as unsupported or whose calibration does not hold here.
pub fn import_wpd_figure(pd: &PlotData, figures: &[WpdFigure], index: f64) -> Result<ImportedWpdFigure, String> {
    let shown = plottracer_core::model::color::js_number_string(index);
    let Some(figure) = figures.iter().find(|f| f.index as f64 == index) else {
        return Err(format!("This project has no figure {shown}."));
    };
    let Some(config_id) = &figure.config_id else {
        return Err(format!("Can't open \"{}\" - {}.", figure.name, figure.unsupported_reason.clone().unwrap_or_default()));
    };
    let Some((id, axes)) = figure.loaded_index.and_then(|i| pd.get_axes_coll().get(i)) else {
        return Err(format!("This project has no figure {shown}."));
    };
    if !axes.axes.as_axes().is_calibrated() {
        return Err(format!(
            "Can't open \"{}\" - its axes could not be calibrated here. WebPlotDigitizer accepts some calibrations this tool refuses, such as two axis ticks carrying the same value, or a log axis through zero.",
            figure.name
        ));
    }
    Ok(ImportedWpdFigure { config_id: config_id.clone(), axes: axes.clone(), datasets: datasets_for_axes(pd, *id) })
}

/// A project read and listed, ready to open any of its figures.
#[derive(Debug, Clone)]
pub struct ListedWpdProject {
    pub figures: Vec<WpdFigure>,
    pub plot_data: PlotData,
    /// The archive's pictures, in its order: a figure is on the one its `file` numbers.
    images: Vec<WpdImage>,
}

impl ListedWpdProject {
    pub fn open(&self, index: f64) -> Result<ImportedFigureLike, String> {
        let f = import_wpd_figure(&self.plot_data, &self.figures, index)?;
        let file = self.figures.iter().find(|g| g.index as f64 == index).map_or(0.0, |g| g.file);
        let img = (file >= 0.0).then(|| self.images.get(file as usize)).flatten();
        let (image_data_url, notes) = match img {
            Some(i) if i.mime != "application/pdf" => (Some(format!("data:{};base64,{}", i.mime, bytes_to_base64(&i.bytes))), Vec::new()),
            Some(_) => (None, vec![IMAGE_IS_A_PDF_NOTE.to_string()]),
            None => (None, vec![IMAGE_UNREADABLE_NOTE.to_string()]),
        };
        Ok(ImportedFigureLike { config_id: f.config_id, axes: f.axes, datasets: f.datasets, image_data_url, notes })
    }
}

/// Reads a project archive and lists its figures, each on its own picture. A PDF cannot be shown as one, so a figure on
/// it (or on no image at all) opens without one and a note says why.
pub fn list_wpd_project(bytes: &[u8], clock: &Clock) -> Result<ListedWpdProject, String> {
    let archive = read_wpd_archive(bytes)?;
    let (plot_data, figures) = list_wpd_figures(&archive.wpd_json, clock)?;
    Ok(ListedWpdProject { figures, plot_data, images: archive.images })
}
