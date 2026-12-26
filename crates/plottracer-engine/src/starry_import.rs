//! Rust port of `engine/starryImport.ts`: import a StarryDigitizer project (`.zip`).
//!
//! StarryDigitizer (Copyright (c) 2021 MATO Tomoya, MIT license, https://github.com/t29mato/starry-digitizer) is
//! read at the file level only; nothing of it is reused.
//!
//! The collision that shapes this module: a StarryDigitizer project is a zip holding `project.json` and
//! `image.png`, the same container shape and entry names as our own project archive. Neither the zip magic nor the
//! entry names can tell them apart, only a key inside `project.json`: ours carries `plotTracerProject: 1`, theirs
//! `axisSets`. So sniffing must look inside the container.
//!
//! The format (v1.11): `project.json { version, axisSets: [{ id, name, x1|x2|y1|y2: { name, value, coord: { xPx,
//! yPx } }, xIsLogScale, yIsLogScale, considerGraphTilt }], activeAxisSetId, datasets: [{ id, name, axisSetId,
//! points: [{ id, xPx, yPx }] }] }` beside `image.png|jpg|jpeg`. It maps almost one to one onto our XY axes: four
//! calibration points carrying their own values, plus per-axis log flags.
//!
//! The file is someone else's JSON, so this reads it with JavaScript's semantics: absent and null differ, `===`
//! between values, truthiness, and the TypeErrors the TypeScript throws on a null where an object belongs (those
//! come back as [`ImportError::Threw`] with V8's message). Deviations, all on JSON that `JSON.parse` accepts and
//! `serde_json` refuses: a number beyond the doubles (`1e400`, which JavaScript reads as Infinity), a lone surrogate
//! escape, and nesting deeper than 128 levels are reported as invalid JSON.

use crate::base64::bytes_to_base64;
use crate::import_notes::IMAGE_UNREADABLE_NOTE;
use crate::tar_read::utf8_decode;
use crate::zip_read::{unzip_bounded, unzip_entry, ZipError, ZipFiles, DEFAULT_ENTRY_MAX, MAX_TOTAL_UNCOMPRESSED};
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::dataset::{Dataset, PixelMetadata};
use plottracer_core::model::date_conversion::Clock;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_axes::AnyAxes;
use plottracer_core::model::axes::xy::XYAxes;
use serde_json::Value;

/// Why a foreign project did not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The TypeScript's `{ error }`: a refusal with a reason the UI shows.
    Refused(String),
    /// An exception the TypeScript lets escape (a TypeError on a malformed file), with V8's message.
    Threw(String),
}

/// The entry every StarryDigitizer project keeps its data in: the same name we use, which is why the marker inside
/// it decides.
const PROJECT_ENTRY: &str = "project.json";

// JavaScript's reading of a JSON value. `None` is undefined.

/// `v.key` where reading a property of null throws, as V8 words it.
fn prop<'a>(v: Option<&'a Value>, key: &str) -> Result<Option<&'a Value>, ImportError> {
    match v {
        Some(Value::Null) => Err(ImportError::Threw(format!("Cannot read properties of null (reading '{key}')"))),
        None => Err(ImportError::Threw(format!("Cannot read properties of undefined (reading '{key}')"))),
        Some(Value::Object(m)) => Ok(m.get(key)),
        Some(_) => Ok(None),
    }
}

/// `v?.key`.
fn prop_opt<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match v {
        Some(Value::Object(m)) => m.get(key),
        _ => None,
    }
}

/// `===` between two JSON values: by value for primitives, never for two distinct objects or arrays.
fn strict_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Null), Some(Value::Null)) => true,
        (Some(Value::Bool(x)), Some(Value::Bool(y))) => x == y,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(Value::String(x)), Some(Value::String(y))) => x == y,
        _ => false,
    }
}

/// `v == null`.
fn missing(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null))
}

/// `Boolean(v)`.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `typeof v === 'number' && Number.isFinite(v)`.
fn finite_number(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// `typeof v === 'string' && v.length > 0 ? v : fallback`.
fn name_or(v: Option<&Value>, fallback: &str) -> String {
    match v {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => fallback.to_string(),
    }
}

/// `Array.isArray(v) ? v : []`.
fn array_or_empty(v: Option<&Value>) -> &[Value] {
    match v {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

/// The elements `for (const p of v ?? [])` visits: an array's elements, a string's characters (as one-character
/// strings, which carry no coordinates); anything else throws V8's TypeError.
fn iterate_or_empty(v: Option<&Value>) -> Result<Vec<Value>, ImportError> {
    match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => Ok(a.clone()),
        Some(Value::String(s)) => Ok(s.chars().map(|c| Value::String(c.to_string())).collect()),
        Some(Value::Number(n)) => Err(not_iterable(&format!("number {}", js::number_to_string(n.as_f64().unwrap_or(f64::NAN))))),
        Some(Value::Bool(b)) => Err(not_iterable(&format!("boolean {b}"))),
        Some(Value::Object(_)) => Err(not_iterable("object")),
    }
}

fn not_iterable(what: &str) -> ImportError {
    ImportError::Threw(format!("{what} is not iterable (cannot read property Symbol(Symbol.iterator))"))
}

/// Axis sets times datasets, far past any project.
const MOST_PAIRS: usize = 4_000_000;

fn parse_json(bytes: &[u8]) -> Option<Value> {
    crate::bounded_json::parse(&utf8_decode(bytes)).ok()
}

/// Does this zip hold a StarryDigitizer project? Reads only `project.json` (a sniffer runs on every candidate file,
/// so it must not inflate a stranger's whole archive) and looks for `axisSets` and the absence of our own marker,
/// so a file carrying both is never claimed. False rather than an error on anything unreadable: the reader that
/// follows reports the real error.
pub fn is_starry_project(bytes: &[u8]) -> bool {
    let Ok(Some(entry)) = unzip_entry(bytes, PROJECT_ENTRY, DEFAULT_ENTRY_MAX) else { return false };
    let Some(json) = parse_json(&entry) else { return false };
    let Ok(marker) = prop(Some(&json), "plotTracerProject") else { return false };
    if strict_eq(marker, Some(&Value::from(1))) {
        return false;
    }
    matches!(prop_opt(Some(&json), "axisSets"), Some(Value::Array(_)))
}

/// The image entry, by name, with its MIME type. Their writer emits `image.png` and their reader accepts jpg and
/// jpeg too, so exactly that set is accepted. An empty entry does not count.
fn find_image(files: &ZipFiles) -> Option<(&[u8], &'static str)> {
    for (name, mime) in [("image.png", "image/png"), ("image.jpg", "image/jpeg"), ("image.jpeg", "image/jpeg")] {
        if let Some((_, b)) = files.iter().find(|(n, _)| n == name) {
            if !b.is_empty() {
                return Some((b, mime));
            }
        }
    }
    None
}

/// One figure of several, listed before anything is opened. Each axis set is its own calibrated figure; opening the
/// active one and naming the rest would be a decision taken on the user's behalf. The shape mirrors the other
/// importers' so the picker is written once.
#[derive(Debug, Clone, PartialEq)]
pub struct StarryFigure {
    pub index: usize,
    pub name: String,
    /// Our graph type, or `None` when we cannot open it.
    pub config_id: Option<String>,
    pub unsupported_reason: Option<String>,
    pub dataset_names: Vec<String>,
}

/// A read project, held so a figure can be opened without parsing twice.
#[derive(Debug, Clone)]
pub struct StarryProject {
    pub json: Value,
    pub files: ZipFiles,
    pub figures: Vec<StarryFigure>,
}

/// A StarryDigitizer figure turned into our own model.
#[derive(Debug, Clone)]
pub struct ImportedStarryFigure {
    pub config_id: String,
    pub axes: AnyAxes,
    pub datasets: Vec<Dataset>,
    pub image_data_url: Option<String>,
    /// What the file held that we did not carry, in plain words.
    pub notes: Vec<String>,
}

struct AxisPoint {
    px: f64,
    py: f64,
    value: f64,
}

/// A calibration point when its pixel position and value are all finite numbers.
fn axis_point(a: Option<&Value>) -> Option<AxisPoint> {
    let coord = prop_opt(a, "coord");
    Some(AxisPoint {
        px: finite_number(prop_opt(coord, "xPx"))?,
        py: finite_number(prop_opt(coord, "yPx"))?,
        value: finite_number(prop_opt(a, "value"))?,
    })
}

/// The datasets bound to axis set `a`, or the unbound ones when none is: carrying another set's datasets would place
/// points against a calibration that is not theirs.
fn datasets_of<'a>(all: &'a [Value], a: Option<&Value>) -> Result<Vec<&'a Value>, ImportError> {
    let id = prop(a, "id")?;
    let mut mine = Vec::new();
    for d in all {
        if strict_eq(prop(Some(d), "axisSetId")?, id) {
            mine.push(d);
        }
    }
    if !mine.is_empty() {
        return Ok(mine);
    }
    let mut unbound = Vec::new();
    for d in all {
        if missing(prop(Some(d), "axisSetId")?) {
            unbound.push(d);
        }
    }
    Ok(unbound)
}

/// Read a StarryDigitizer `.zip` and list its figures. Refuses with a reason rather than listing a partial project.
pub fn list_starry_figures(bytes: &[u8]) -> Result<StarryProject, ImportError> {
    let files = match unzip_bounded(bytes, MAX_TOTAL_UNCOMPRESSED) {
        Ok(f) => f,
        Err(ZipError::TooLarge) => return Err(ImportError::Refused(ZipError::TooLarge.message().into())),
        Err(_) => return Err(ImportError::Refused("Could not open this project - the archive is unreadable.".into())),
    };
    let Some((_, entry)) = files.iter().find(|(n, _)| n == PROJECT_ENTRY) else {
        return Err(ImportError::Refused("This is not a StarryDigitizer project (no project.json inside it).".into()));
    };
    let Some(json) = parse_json(entry) else {
        return Err(ImportError::Refused("Could not open this project - its project.json is not valid JSON.".into()));
    };

    let axis_sets = array_or_empty(prop(Some(&json), "axisSets")?);
    if axis_sets.is_empty() {
        return Err(ImportError::Refused("This StarryDigitizer project has no calibrated axes.".into()));
    }
    let all = array_or_empty(prop(Some(&json), "datasets")?);
    // each axis set is looked for in every dataset
    if axis_sets.len().saturating_mul(all.len()) > MOST_PAIRS {
        return Err(ImportError::Refused(crate::bounded_json::TOO_MUCH.into()));
    }
    let mut figures = Vec::new();
    for (index, a) in axis_sets.iter().enumerate() {
        let a = Some(a);
        let complete = axis_point(prop(a, "x1")?).is_some()
            && axis_point(prop(a, "x2")?).is_some()
            && axis_point(prop(a, "y1")?).is_some()
            && axis_point(prop(a, "y2")?).is_some();
        let source = datasets_of(all, a)?;
        figures.push(StarryFigure {
            index,
            name: name_or(prop(a, "name")?, &format!("Axis set {}", index + 1)),
            // Every StarryDigitizer figure is an XY chart; the format has no other kind.
            config_id: complete.then(|| "xy".to_string()),
            unsupported_reason: (!complete).then(|| "its axes are incomplete - all four calibration points are needed".to_string()),
            dataset_names: source.iter().map(|d| name_or(prop_opt(Some(d), "name"), "Data")).collect(),
        });
    }
    Ok(StarryProject { json, files, figures })
}

/// Read a project and open a single figure: the one the file marks active. A reasonable default for one figure,
/// not a judgement about which of several matters; anything showing a choice lists first and opens the pick. This
/// path chose, so it is the one that says so in a note.
pub fn import_starry_project(bytes: &[u8], clock: &Clock) -> Result<ImportedStarryFigure, ImportError> {
    let listed = list_starry_figures(bytes)?;
    let axis_sets = array_or_empty(prop_opt(Some(&listed.json), "axisSets"));
    let active_id = prop_opt(Some(&listed.json), "activeAxisSetId");
    let mut found = None;
    for (i, a) in axis_sets.iter().enumerate() {
        if strict_eq(prop(Some(a), "id")?, active_id) {
            found = Some(i);
            break;
        }
    }
    let active_index = found.unwrap_or(0);
    let mut opened = import_starry_figure_at(&listed, active_index as i64, clock)?;
    if listed.figures.len() > 1 {
        opened.notes.push(format!(
            "This project holds {} figures; \"{}\" was opened.",
            listed.figures.len(),
            listed.figures[active_index].name
        ));
    }
    Ok(opened)
}

/// Open one figure of a listed project, by the index the user chose. The file's `activeAxisSetId` records where that
/// tool's cursor was, not which figure is worth reading.
pub fn import_starry_figure_at(project: &StarryProject, index: i64, clock: &Clock) -> Result<ImportedStarryFigure, ImportError> {
    let json = &project.json;
    let axis_sets = array_or_empty(prop_opt(Some(json), "axisSets"));
    let at = usize::try_from(index).ok();
    let active = at.and_then(|i| axis_sets.get(i));
    let listed = at.and_then(|i| project.figures.get(i));
    let (Some(active), Some(listed)) = (active.filter(|a| truthy(Some(a))), listed) else {
        return Err(ImportError::Refused(format!("This project has no figure {index}.")));
    };
    if listed.config_id.is_none() {
        return Err(ImportError::Refused(format!(
            "Can't open \"{}\" - {}.",
            listed.name,
            listed.unsupported_reason.as_deref().unwrap_or("null")
        )));
    }
    let a = Some(active);
    let (Some(x1), Some(x2), Some(y1), Some(y2)) =
        (axis_point(prop(a, "x1")?), axis_point(prop(a, "x2")?), axis_point(prop(a, "y1")?), axis_point(prop(a, "y2")?))
    else {
        return Err(ImportError::Refused(
            "This StarryDigitizer project's axes are incomplete - all four calibration points are needed.".into(),
        ));
    };

    // Values go in as TEXT: Calibration parses them through the input parser, which tries a date first, so a bare
    // number in 0..23 would become an hour of the day.
    let text = |v: f64| Some(CalValue::Str(js::number_to_string(v)));
    let zero = || Some(CalValue::Str("0".into()));
    let mut calib = Calibration::new(Some(2));
    calib.add_point(x1.px, x1.py, text(x1.value), zero(), None);
    calib.add_point(x2.px, x2.py, text(x2.value), zero(), None);
    calib.add_point(y1.px, y1.py, zero(), text(y1.value), None);
    calib.add_point(y2.px, y2.py, zero(), text(y2.value), None);

    // considerGraphTilt is their name for correcting a rotated figure; ours is the inverse flag. Absent means no
    // correction (their model defaults it to false), so only an explicit true asks for it.
    let is_true = |key: &str| -> Result<bool, ImportError> { Ok(matches!(prop(a, key)?, Some(Value::Bool(true)))) };
    let no_rotation_correction = !is_true("considerGraphTilt")?;
    let mut axes = XYAxes::new();
    if !axes.calibrate(&calib, is_true("xIsLogScale")?, is_true("yIsLogScale")?, no_rotation_correction, clock) {
        let log = truthy(prop(a, "xIsLogScale")?) || truthy(prop(a, "yIsLogScale")?);
        return Err(ImportError::Refused(if log {
            "This StarryDigitizer project's log axes could not be calibrated - a log scale needs axis values greater than zero.".into()
        } else {
            "This StarryDigitizer project's axes could not be calibrated.".into()
        }));
    }

    let every = array_or_empty(prop(Some(json), "datasets")?);
    let mut datasets = Vec::new();
    for d in datasets_of(every, a)? {
        let mut ds = Dataset::new(None);
        ds.name = name_or(prop(Some(d), "name")?, "Data");
        for p in iterate_or_empty(prop(Some(d), "points")?)? {
            let (x, y) = (prop(Some(&p), "xPx")?, prop(Some(&p), "yPx")?);
            let (Some(x), Some(y)) = (x.and_then(Value::as_f64), y.and_then(Value::as_f64)) else { continue };
            if !x.is_finite() || !y.is_finite() {
                continue;
            }
            ds.add_pixel(x, y, PixelMetadata::Absent);
        }
        datasets.push(ds);
    }
    if datasets.is_empty() {
        let mut ds = Dataset::new(None);
        ds.name = "Data".into();
        datasets.push(ds);
    }

    let img = find_image(&project.files);
    let mut notes = Vec::new();
    if img.is_none() {
        notes.push(IMAGE_UNREADABLE_NOTE.to_string());
    }
    Ok(ImportedStarryFigure {
        config_id: "xy".into(),
        axes: AnyAxes::XY(axes),
        datasets,
        image_data_url: img.map(|(b, mime)| format!("data:{mime};base64,{}", bytes_to_base64(b))),
        notes,
    })
}
