//! Rust port of `core/plotDataWrite.ts`: writes the whole project model as plain, JSON-ready data (format version
//! [4, 2]). Keys added in later releases are written only when they carry something, so a project that uses none
//! of them keeps the shape older readers expect. Never fails for a model built through the normal paths.
//!
//! The result is a [`Json`] tree with the TypeScript's key order; [`Json::stringify`] gives the file text.

use super::category_axis::CategoryAxis;
use super::color::Channel;
use super::connected_points::ConnectedPoints;
use super::dataset::{Dataset, PixelMetadata};
use super::plot_data::{measurement_kind, DatasetId, MeasurementKind, PlotData};
use super::plot_data_axes::{axes_flags, axes_type_name, calibration_points_of, AnyAxes, PlotAxes};
use super::plot_data_format::{js_truthy, prop_opt, Json};
use serde_json::Value;

/// Adds `file` and `page` from the caller's document metadata, each only when it names this member
/// (`doc.file?.[group]?.[key]`).
fn add_file_page(target: &mut Json, doc: Option<&Value>, group: &str, key: &str) {
    if doc.is_none() {
        return;
    }
    for where_ in ["file", "page"] {
        let found = prop_opt(prop_opt(prop_opt(doc, where_), group), key);
        if let Some(v) = found {
            target.set(where_, Json::from_value(v));
        }
    }
}

fn axes_entry(ax: &PlotAxes, doc: Option<&Value>) -> Json {
    let ty = axes_type_name(&ax.axes);
    let mut entry = Json::Obj(vec![("name".into(), Json::Str(ax.name.clone())), ("type".into(), Json::Str(ty.into()))]);
    add_file_page(&mut entry, doc, "axes", &ax.name);
    for (k, v) in axes_flags(&ax.axes) {
        entry.set(&k, v);
    }
    let metadata = ax.axes.as_axes().get_metadata();
    if !metadata.is_empty() {
        entry.set("metadata", Json::from_map(&metadata));
    }
    if !matches!(ax.axes, AnyAxes::Image(_)) {
        entry.set("calibrationPoints", Json::Arr(calibration_points_of(&ax.axes)));
    }
    entry
}

fn metadata_json(m: &PixelMetadata) -> Json {
    match m {
        PixelMetadata::Absent => Json::Undefined,
        PixelMetadata::Null => Json::Null,
        PixelMetadata::Map(m) => Json::from_map(m),
    }
}

fn pixel_entries(ds: &Dataset, axes: Option<&AnyAxes>) -> Vec<Json> {
    let slotted = ds.has_slots();
    ds.all_points()
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let mut entry = Json::Obj(vec![
                ("x".into(), Json::Num(p.x)),
                ("y".into(), Json::Num(p.y)),
                ("metadata".into(), metadata_json(&p.metadata)),
            ]);
            if slotted {
                // A hole in the tuple list (which no loader leaves) reads as no tuple here, where the TypeScript
                // would throw.
                let tuple = ds.tuple_holding(index as i64).unwrap_or(-1);
                if tuple >= 0 {
                    entry.set("tuple", Json::Num(tuple as f64));
                    entry.set("group", Json::Num(ds.get_slot_index_in_tuple(tuple, index as i64) as f64));
                }
            }
            // Informative for other tools only; the reader recomputes from pixels.
            if let Some(axes) = axes {
                entry.set("value", Json::nums(&axes.pixel_to_data(p.x, p.y)));
            }
            entry
        })
        .collect()
}

fn channel_json(c: Channel) -> Json {
    match c {
        Channel::Value(x) => Json::Num(x),
        Channel::Null => Json::Null,
        Channel::Undefined => Json::Undefined,
    }
}

fn dataset_entry(plot: &PlotData, id: DatasetId, ds: &Dataset, doc: Option<&Value>) -> Json {
    let axes = plot.axes_of_series(id).flatten().and_then(|a| plot.axes(a));
    let mut entry = Json::Obj(vec![
        ("name".into(), Json::Str(ds.name.clone())),
        ("axesName".into(), Json::Str(axes.map_or(String::new(), |a| a.name.clone()))),
        ("colorRGB".into(), Json::Arr(ds.color_rgb.serialize().into_iter().map(channel_json).collect())),
        ("metadataKeys".into(), Json::strs(ds.point_metadata_keys())),
        ("data".into(), Json::Arr(pixel_entries(ds, axes.map(|a| &a.axes)))),
    ]);
    if let Some(category) = plot.get_category_axis_for_dataset(id).flatten().and_then(|c| plot.category_axis(c)) {
        entry.set("categoryAxisName", Json::Str(category.name.clone()));
    }
    add_file_page(&mut entry, doc, "datasets", &ds.name);
    if ds.has_slots() {
        entry.set("groupNames", Json::strs(ds.get_slot_names()));
    }
    let metadata = ds.get_metadata();
    if !metadata.is_empty() {
        entry.set("metadata", Json::from_map(&metadata));
    }
    entry.set(
        "autoDetectionData",
        plot.extraction_settings_of(id).map_or(Json::Null, |v| if v.is_null() { Json::Null } else { Json::from_value(v) }),
    );
    entry
}

fn connections_of(ms: &ConnectedPoints) -> Vec<Json> {
    (0..ms.connection_count() as i64).map(|i| Json::nums(ms.connection_points(i).unwrap_or(&[]))).collect()
}

fn measurement_entry(plot: &PlotData, id: super::plot_data::MeasurementId, ms: &ConnectedPoints, index: usize, doc: Option<&Value>) -> Json {
    let kind = measurement_kind(ms);
    let ty = match kind {
        MeasurementKind::Distance => "Distance",
        MeasurementKind::Angle => "Angle",
        MeasurementKind::Area => "Area",
    };
    let mut entry = Json::Obj(vec![
        ("type".into(), Json::Str(ty.into())),
        ("name".into(), Json::Str(ty.into())),
        ("data".into(), Json::Arr(connections_of(ms))),
    ]);
    // The angle's binding is not part of the format.
    if kind != MeasurementKind::Angle {
        let axes = plot.axes_of_measure(id).flatten().and_then(|a| plot.axes(a));
        entry.set("axesName", Json::Str(axes.map_or(String::new(), |a| a.name.clone())));
    }
    add_file_page(&mut entry, doc, "measurements", &index.to_string());
    entry
}

fn category_axis_entry(ax: &CategoryAxis) -> Json {
    let mut entry = Json::Obj(vec![
        ("name".into(), Json::Str(ax.name.clone())),
        ("categories".into(), Json::strs(ax.get_categories())),
    ]);
    if let Some(edges) = ax.get_axis_edges() {
        let pt = |p: &super::category_axis::CategoryAxisPoint| {
            Json::Obj(vec![("x".into(), Json::Num(p.x)), ("y".into(), Json::Num(p.y))])
        };
        let mut geometry = Json::Obj(vec![
            ("edges".into(), Json::Arr(vec![pt(&edges[0]), pt(&edges[1])])),
            ("convention".into(), Json::Str(ax.get_convention().as_str().into())),
        ]);
        if ax.get_clicked() == super::category_axis::CategoryClicks::Ticks {
            geometry.set("clicked", Json::Str("ticks".into()));
        }
        geometry.set("ticks", Json::nums(ax.get_tick_params()));
        if ax.has_adjustments() {
            geometry.set("adjusted", Json::Bool(true));
        }
        if ax.has_declared_count() {
            geometry.set("countDeclared", Json::Bool(true));
        }
        if ax.categories_marked() {
            geometry.set("marked", Json::Bool(true));
        }
        entry.set("geometry", geometry);
    }
    entry
}

pub fn serialize_plot_data(plot: &PlotData, doc: Option<&Value>) -> Json {
    let mut out = Json::Obj(vec![
        ("version".into(), Json::nums(&[4.0, 2.0])),
        ("axesColl".into(), Json::Arr(plot.axes_list().iter().map(|(_, ax)| axes_entry(ax, doc)).collect())),
        (
            "datasetColl".into(),
            Json::Arr(plot.all_series().iter().map(|(id, ds)| dataset_entry(plot, *id, ds, doc)).collect()),
        ),
        (
            "measurementColl".into(),
            Json::Arr(
                plot.measure_list().iter().enumerate().map(|(i, (id, ms))| measurement_entry(plot, *id, ms, i, doc)).collect(),
            ),
        ),
    ]);
    if let Some(heatmap) = plot.get_heatmap_layer() {
        out.set("heatmapLayer", heatmap.to_json());
    }
    let regions = plot.get_not_data_regions();
    if !regions.is_empty() {
        out.set("notDataRegions", Json::Arr(regions.iter().map(|r| r.to_json()).collect()));
    }
    if let Some(area) = plot.get_data_area() {
        out.set("dataArea", area.to_json());
    }
    if !plot.size_key.is_empty() {
        out.set("sizeKey", Json::Arr(plot.size_key.iter().map(|k| k.to_json()).collect()));
    }
    if plot.axis_names.iter().any(|n| !n.is_empty()) {
        let [x, y] = &plot.axis_names;
        out.set("axisNames", Json::Obj(vec![("x".into(), Json::strs(x)), ("y".into(), Json::strs(y))]));
    }
    let categories = plot.get_category_axis_coll();
    if !categories.is_empty() {
        out.set("categoryAxisColl", Json::Arr(categories.iter().map(|(_, c)| category_axis_entry(c)).collect()));
    }
    let misc = doc.and_then(|d| prop_opt(Some(d), "misc"));
    if js_truthy(misc) {
        out.set("misc", Json::from_value(misc.expect("truthy")));
    }
    out
}
