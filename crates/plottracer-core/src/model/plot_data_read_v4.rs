//! Rust port of `core/plotDataReadV4.ts`: reads a version 4 project file into a [`PlotData`], PlotTracer's own
//! format and WebPlotDigitizer 4.x project files, which share the envelope. Axes come first because datasets and
//! measurements refer to them by name; category axes come before datasets for the same reason.
//!
//! Deviations on damaged files, where the Rust model types hold text or numbers only: a category name that is not
//! text is converted with `String(v)`; a connection that is not a list reads as an empty one, and a non-number in
//! one as NaN; per-point metadata that is neither an object, a list nor null is read as absent; dataset metadata,
//! metadata keys and slot names that are not of their type are read as absent.

use super::category_axis::{CategoryAxis, CategoryAxisPoint, CategoryClicks, TickConvention};
use super::color::Channel;
use super::connected_points::ConnectedPoints;
use super::dataset::{Dataset, PixelMetadata};
use super::date_conversion::Clock;
use super::plot_data::{AxesId, CategoryAxisId, DatasetId, MeasurementId, PlotData};
use super::plot_data_axes::axes_from_entry;
use super::plot_data_format::{iterate_or_empty, js_integer, js_string, missing, prop, real_finite, ReadError};
use super::plot_data_layers::{read_data_area, read_heatmap_layer, read_axis_names, read_not_data_regions, read_size_key};
use super::plot_data_read_v3::connection;
use serde_json::{Map, Value};

/// A member of the project that a `file` or `page` entry named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Member {
    Axes(AxesId),
    Dataset(DatasetId),
    Measurement(MeasurementId),
}

/// One `file` or `page` group of the document metadata: per kind, the key (`String(entry.file)`) and the members
/// that named it, in the order read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadGroup {
    pub axes: Option<Vec<(String, Vec<Member>)>>,
    pub datasets: Option<Vec<(String, Vec<Member>)>>,
    pub measurements: Option<Vec<(String, Vec<Member>)>>,
}

/// The document metadata a version 4 read returns.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadDocument {
    pub file: Option<ReadGroup>,
    pub page: Option<ReadGroup>,
    pub misc: Option<Value>,
}

#[derive(Clone, Copy)]
enum Group {
    Axes,
    Datasets,
    Measurements,
}

/// Tuples times groups one dataset may have.
const MOST_SLOTS: f64 = 20_000_000.0;

/// Collects the `file` and `page` keys of an entry into the document metadata, indexed by the key's text.
fn collect_file_page(doc: &mut ReadDocument, entry: &Value, group: Group, built: Member) {
    for where_ in ["file", "page"] {
        // `where in entry`: only an object has the key.
        let Value::Object(m) = entry else { continue };
        let Some(v) = m.get(where_) else { continue };
        let key = js_string(Some(v));
        let g = if where_ == "file" { &mut doc.file } else { &mut doc.page };
        let g = g.get_or_insert_with(ReadGroup::default);
        let lists = match group {
            Group::Axes => &mut g.axes,
            Group::Datasets => &mut g.datasets,
            Group::Measurements => &mut g.measurements,
        };
        let lists = lists.get_or_insert_with(Vec::new);
        match lists.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(built),
            None => lists.push((key, vec![built])),
        }
    }
}

fn point(v: Option<&Value>) -> Option<CategoryAxisPoint> {
    Some(CategoryAxisPoint { x: real_finite(prop(v, "x").ok()?)?, y: real_finite(prop(v, "y").ok()?)? })
}

fn category_axis_from(e: &Value) -> Result<CategoryAxis, ReadError> {
    let e = Some(e);
    let mut ax = CategoryAxis::new();
    let name = prop(e, "name")?;
    ax.name = name.and_then(Value::as_str).map_or_else(|| js_string(name), str::to_string);
    let Some(Value::Array(categories)) = prop(e, "categories")? else { return Err(ReadError) };
    for c in categories {
        ax.add_category(c.as_str().map_or_else(|| js_string(Some(c)), str::to_string));
    }
    let g = prop(e, "geometry")?;
    if !matches!(g, Some(Value::Object(_)) | Some(Value::Array(_))) {
        return Ok(ax);
    }
    let Some(Value::Array(edges)) = prop(g, "edges")? else { return Ok(ax) };
    let (Some(a), Some(b)) = (point(edges.first()), point(edges.get(1))) else { return Ok(ax) };
    if !ax.set_axis_edges(a, b) {
        return Ok(ax);
    }
    // A file from before `clicked` existed recorded the outer edges.
    let ticks_clicked = matches!(prop(g, "clicked")?, Some(Value::String(s)) if s == "ticks");
    ax.set_clicked(if ticks_clicked { CategoryClicks::Ticks } else { CategoryClicks::Edges });
    if let Some(convention) = prop(g, "convention")?.and_then(Value::as_str).and_then(TickConvention::parse) {
        ax.set_convention(convention);
    }
    let ticks: Vec<f64> = match prop(g, "ticks")? {
        Some(Value::Array(t)) => t.iter().map(|v| real_finite(Some(v)).unwrap_or(f64::NAN)).collect(),
        _ => Vec::new(),
    };
    let adjusted = matches!(prop(g, "adjusted")?, Some(Value::Bool(true)));
    ax.restore_tick_params(&ticks, adjusted);
    if matches!(prop(g, "countDeclared")?, Some(Value::Bool(true))) {
        ax.mark_count_declared();
    }
    if matches!(prop(g, "marked")?, Some(Value::Bool(true))) {
        ax.mark_categories();
    }
    Ok(ax)
}

/// Per-point metadata: a list is named by the dataset's keys (values past the last key have no name and are left
/// out); an object is kept as it is.
fn point_metadata(raw: Option<&Value>, keys: Option<&Value>) -> PixelMetadata {
    match raw {
        Some(Value::Array(values)) => {
            let keys: Vec<String> = match keys {
                Some(Value::Array(k)) => k.iter().map(|k| js_string(Some(k))).collect(),
                _ => Vec::new(),
            };
            let mut out = Map::new();
            for (k, v) in keys.iter().zip(values) {
                out.insert(k.clone(), v.clone());
            }
            PixelMetadata::Map(out)
        }
        Some(Value::Object(m)) => PixelMetadata::Map(m.clone()),
        Some(Value::Null) => PixelMetadata::Null,
        _ => PixelMetadata::Absent,
    }
}

fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    match v {
        Some(Value::Array(a)) => Some(a.iter().map(|s| s.as_str().map_or_else(|| js_string(Some(s)), str::to_string)).collect()),
        _ => None,
    }
}

fn dataset_from(plot: &mut PlotData, e: &Value) -> Result<(Dataset, Vec<Binding>), ReadError> {
    let e = Some(e);
    let mut ds = Dataset::new(None);
    let name = prop(e, "name")?;
    ds.name = name.and_then(Value::as_str).map_or_else(|| js_string(name), str::to_string);
    // Applied only when the first three places hold real finite numbers; anything else keeps the default color.
    // The file's alpha is not used.
    if let Some(Value::Array(rgb)) = prop(e, "colorRGB")? {
        if let (Some(r), Some(g), Some(b)) = (real_finite(rgb.first()), real_finite(rgb.get(1)), real_finite(rgb.get(2))) {
            ds.color_rgb.deserialize(&[Channel::Value(r), Channel::Value(g), Channel::Value(b), Channel::Value(255.0)]);
        }
    }
    if let Some(Value::Object(m)) = prop(e, "metadata")? {
        ds.set_metadata(m.clone());
    }
    let group_names = prop(e, "groupNames")?;
    if group_names.is_some() {
        // `setSlotNames(null)` leaves a list the next step cannot measure: the TypeScript throws.
        if matches!(group_names, Some(Value::Null)) {
            return Err(ReadError);
        }
        if let Some(names) = strings(group_names) {
            ds.set_slot_names(names);
        }
    }
    let raw_keys = prop(e, "metadataKeys")?;
    if let Some(keys) = strings(raw_keys) {
        ds.set_point_metadata_keys(keys);
    }
    let Some(Value::Array(data)) = prop(e, "data")? else { return Err(ReadError) };

    let slot_count = ds.slots_per_tuple() as f64;
    let mut claims: Vec<(f64, i64, i64)> = Vec::new();
    for p in data {
        let p = Some(p);
        let (Some(x), Some(y)) = (real_finite(prop(p, "x")?), real_finite(prop(p, "y")?)) else { continue };
        let index = ds.add_pixel(x, y, point_metadata(prop(p, "metadata")?, raw_keys)) as i64;
        let tuple = js_integer(prop(p, "tuple")?);
        let group = js_integer(prop(p, "group")?);
        if let (Some(t), Some(g)) = (tuple, group) {
            if slot_count > 0.0 && t >= 0.0 && g >= 0.0 && g < slot_count {
                claims.push((t, g as i64, index));
            }
        }
    }
    if !claims.is_empty() {
        // File tuple numbers are positions, not sizes: renumber the distinct ones densely, so a gap or a huge
        // number never makes empty tuples.
        let mut used: Vec<f64> = claims.iter().map(|c| c.0).collect();
        used.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
        used.dedup();
        // a tuple has a slot for every group, filled or not: past this it is no figure's, and would take all memory
        if used.len() as f64 * slot_count > MOST_SLOTS {
            return Err(ReadError);
        }
        for i in 0..used.len() {
            ds.insert_blank_tuple(i as i64);
        }
        for (t, g, index) in claims {
            let dense = used.partition_point(|u| *u < t) as i64;
            // A later claim on the same slot takes it. Each claim names a different point, so the "already holds
            // this point" refusal of `fill_tuple_slot` never applies and this is a plain assignment.
            ds.fill_tuple_slot(dense, g, index).map_err(|_| ReadError)?;
        }
    }

    let mut bindings = Vec::new();
    let axes_name = prop(e, "axesName")?;
    if let Some(n) = axes_name.and_then(Value::as_str) {
        if let Some((id, _)) = plot.axes_list().iter().find(|(_, a)| a.name == n) {
            bindings.push(Binding::Axes(*id));
        }
    }
    if let Some(cat_name) = prop(e, "categoryAxisName")? {
        if let Some(n) = cat_name.as_str() {
            if let Some((id, _)) = plot.get_category_axis_coll().iter().find(|(_, c)| c.name == n) {
                bindings.push(Binding::Category(*id));
            }
        }
    }
    let auto = prop(e, "autoDetectionData")?;
    if !missing(auto) {
        bindings.push(Binding::Auto(auto.expect("present").clone()));
    }
    Ok((ds, bindings))
}

/// What a dataset entry binds once the dataset is in the model.
enum Binding {
    Axes(AxesId),
    Category(CategoryAxisId),
    Auto(Value),
}

fn measurement_from(plot: &mut PlotData, e: &Value) -> Result<Option<MeasurementId>, ReadError> {
    let e = Some(e);
    let ty = prop(e, "type")?.and_then(Value::as_str).unwrap_or("");
    let mut ms = match ty {
        "Distance" => ConnectedPoints::distance(),
        "Angle" => ConnectedPoints::angle(),
        "Area" => ConnectedPoints::area(),
        _ => return Ok(None),
    };
    let Some(Value::Array(data)) = prop(e, "data")? else { return Err(ReadError) };
    for c in data {
        ms.add_connection(connection(c));
    }
    let id = plot.add_measurement(ms, true);
    if ty != "Angle" {
        if let Some(n) = prop(e, "axesName")?.and_then(Value::as_str) {
            if let Some((ax, _)) = plot.axes_list().iter().find(|(_, a)| a.name == n) {
                let ax = *ax;
                plot.assign_measure_axes(id, Some(ax));
            }
        }
    }
    Ok(Some(id))
}

pub fn read_version4(plot: &mut PlotData, data: &Value, clock: &Clock) -> Result<ReadDocument, ReadError> {
    let mut doc = ReadDocument::default();
    let data = Some(data);

    for e in iterate_or_empty(prop(data, "axesColl")?)? {
        let Some(ax) = axes_from_entry(&e, clock)? else { continue };
        let id = plot.add_axes(ax);
        collect_file_page(&mut doc, &e, Group::Axes, Member::Axes(id));
    }

    plot.set_heatmap_layer(read_heatmap_layer(prop(data, "heatmapLayer")?));
    plot.set_not_data_regions(&read_not_data_regions(prop(data, "notDataRegions")?));
    plot.set_data_area(read_data_area(prop(data, "dataArea")?));
    plot.size_key = read_size_key(prop(data, "sizeKey")?);
    plot.axis_names = read_axis_names(prop(data, "axisNames")?);
    for e in iterate_or_empty(prop(data, "categoryAxisColl")?)? {
        let ax = category_axis_from(&e)?;
        plot.add_category_axis(ax);
    }

    for e in iterate_or_empty(prop(data, "datasetColl")?)? {
        let (ds, bindings) = dataset_from(plot, &e)?;
        let id = plot.add_dataset(ds);
        for b in bindings {
            match b {
                Binding::Axes(ax) => plot.assign_series_axes(id, Some(ax)),
                Binding::Category(c) => plot.set_category_axis_for_dataset(id, Some(c)),
                Binding::Auto(v) => plot.set_extraction_settings_of(id, v),
            }
        }
        collect_file_page(&mut doc, &e, Group::Datasets, Member::Dataset(id));
    }

    for e in iterate_or_empty(prop(data, "measurementColl")?)? {
        if let Some(id) = measurement_from(plot, &e)? {
            collect_file_page(&mut doc, &e, Group::Measurements, Member::Measurement(id));
        }
    }

    let misc = prop(data, "misc")?;
    if !missing(misc) {
        doc.misc = misc.cloned();
    }
    Ok(doc)
}
