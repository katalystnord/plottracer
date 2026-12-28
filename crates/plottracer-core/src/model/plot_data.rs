//! Rust port of `core/plotData.ts`: the in-memory project model. Axes, datasets, measurements and category axes;
//! which dataset or measurement is read against which axes; and the per-figure layers (heatmap record, not-data
//! regions, data area). Writing and reading the file formats live in the `plot_data_*` modules beside this one.
//!
//! Relationships are by identity, never by name: the TypeScript keys them by object, here every member gets an id
//! when it is added ([`AxesId`], [`DatasetId`], [`MeasurementId`], [`CategoryAxisId`]). A binding is
//! `Option<Option<Id>>`: never set (`undefined`), set to nothing (`null`), or set to a member. Deleting an axes
//! leaves what was bound to it bound to nothing.
//!
//! A measurement is a [`ConnectedPoints`]; its connectivity says which kind (2 distance, 3 angle, otherwise area).

use super::category_axis::CategoryAxis;
use super::connected_points::ConnectedPoints;
use super::dataset::Dataset;
use super::date_conversion::Clock;
use super::plot_data_axes::{AnyAxes, PlotAxes};
use super::plot_data_format::{prop, HeatmapLayer, Json, NotDataRegion, Rect};
use super::plot_data_read_v3::read_version3;
use super::plot_data_read_v4::{read_version4, ReadDocument};
use super::plot_data_write::serialize_plot_data;
use serde_json::Value;
use std::collections::HashMap;

pub use super::plot_data_axes::DESERIALIZED_AXES_TYPES;

macro_rules! id_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u64);
    };
}
id_type!(AxesId);
id_type!(DatasetId);
id_type!(MeasurementId);
id_type!(CategoryAxisId);

/// Which kind of measurement a [`ConnectedPoints`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasurementKind {
    Distance,
    Angle,
    Area,
}

pub fn measurement_kind(ms: &ConnectedPoints) -> MeasurementKind {
    match ms.connectivity() {
        2 => MeasurementKind::Distance,
        3 => MeasurementKind::Angle,
        _ => MeasurementKind::Area,
    }
}

/// What `deserialize` gives: `false` when the project cannot be read, `true` for a WebPlotDigitizer version 3
/// file, the document metadata for a version 4 file.
#[derive(Debug, Clone, PartialEq)]
pub enum DeserializeResult {
    Failed,
    Version3,
    Version4(ReadDocument),
}

/// A binding as the TypeScript's `Map.get` answers it: never set, set to null, or set to a member.
pub type Binding<T> = Option<Option<T>>;

/// Rebinds every key bound to `from` so it is bound to nothing.
fn orphan<K: Copy + Eq + std::hash::Hash, V: PartialEq + Copy>(bindings: &mut HashMap<K, Option<V>>, from: V) {
    for value in bindings.values_mut() {
        if *value == Some(from) {
            *value = None;
        }
    }
}

/// Removes the member with that id; reports whether anything was removed.
fn remove_by_id<I: PartialEq, T>(list: &mut Vec<(I, T)>, id: I) -> bool {
    match list.iter().position(|(i, _)| *i == id) {
        Some(at) => {
            list.remove(at);
            true
        }
        None => false,
    }
}

#[derive(Debug, Clone, Default)]
pub struct PlotData {
    next_id: u64,
    axes_list: Vec<(AxesId, PlotAxes)>,
    dataset_list: Vec<(DatasetId, Dataset)>,
    measurement_list: Vec<(MeasurementId, ConnectedPoints)>,
    category_axis_list: Vec<(CategoryAxisId, CategoryAxis)>,
    dataset_axes: HashMap<DatasetId, Option<AxesId>>,
    dataset_category_axis: HashMap<DatasetId, Option<CategoryAxisId>>,
    measurement_axes: HashMap<MeasurementId, Option<AxesId>>,
    auto_detection: HashMap<DatasetId, Value>,
    heatmap_layer: Option<HeatmapLayer>,
    not_data_regions: Vec<NotDataRegion>,
    data_area: Option<Rect>,
    /// A bubble chart's size key.
    pub size_key: Vec<super::plot_data_format::KeyBubble>,
    /// The names along a bubble chart's X axis and Y axis, from the first; none for an axis of numbers.
    pub axis_names: [Vec<String>; 2],
    /// Deliberately survives `reset` (kept as the TypeScript has it).
    top_colors: Option<Value>,
    /// Nothing fills this in the current build; kept for the accessor.
    grid_detection_data: Option<Value>,
}

impl PlotData {
    pub fn new() -> Self {
        Self::default()
    }

    fn fresh(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn reset(&mut self) {
        self.axes_list.clear();
        self.dataset_list.clear();
        self.measurement_list.clear();
        self.category_axis_list.clear();
        self.dataset_axes.clear();
        self.dataset_category_axis.clear();
        self.measurement_axes.clear();
        self.auto_detection.clear();
        self.heatmap_layer = None;
        self.not_data_regions.clear();
        self.data_area = None;
        self.size_key.clear();
        self.axis_names = Default::default();
        self.grid_detection_data = None;
    }

    pub fn set_data_area(&mut self, area: Option<Rect>) {
        self.data_area = area;
    }

    pub fn get_data_area(&self) -> Option<Rect> {
        self.data_area
    }

    pub fn set_not_data_regions(&mut self, regions: &[NotDataRegion]) {
        self.not_data_regions = regions.to_vec();
    }

    pub fn get_not_data_regions(&self) -> Vec<NotDataRegion> {
        self.not_data_regions.clone()
    }

    pub fn set_heatmap_layer(&mut self, layer: Option<HeatmapLayer>) {
        self.heatmap_layer = layer;
    }

    pub fn get_heatmap_layer(&self) -> Option<&HeatmapLayer> {
        self.heatmap_layer.as_ref()
    }

    pub fn set_main_colors(&mut self, top_colors: Option<Value>) {
        self.top_colors = top_colors;
    }

    pub fn main_colors(&self) -> Option<&Value> {
        self.top_colors.as_ref()
    }

    pub fn add_axes(&mut self, ax: PlotAxes) -> AxesId {
        let id = AxesId(self.fresh());
        self.axes_list.push((id, ax));
        id
    }

    pub fn axes_list(&self) -> &[(AxesId, PlotAxes)] {
        &self.axes_list
    }

    pub fn axes(&self, id: AxesId) -> Option<&PlotAxes> {
        self.axes_list.iter().find(|(i, _)| *i == id).map(|(_, a)| a)
    }

    pub fn axes_mut(&mut self, id: AxesId) -> Option<&mut PlotAxes> {
        self.axes_list.iter_mut().find(|(i, _)| *i == id).map(|(_, a)| a)
    }

    pub fn axes_names(&self) -> Vec<String> {
        self.axes_list.iter().map(|(_, a)| a.name.clone()).collect()
    }

    pub fn remove_axes(&mut self, id: AxesId) {
        if !remove_by_id(&mut self.axes_list, id) {
            return;
        }
        orphan(&mut self.dataset_axes, id);
        orphan(&mut self.measurement_axes, id);
    }

    pub fn axes_count(&self) -> usize {
        self.axes_list.len()
    }

    pub fn add_category_axis(&mut self, ax: CategoryAxis) -> CategoryAxisId {
        let id = CategoryAxisId(self.fresh());
        self.category_axis_list.push((id, ax));
        id
    }

    pub fn get_category_axis_coll(&self) -> &[(CategoryAxisId, CategoryAxis)] {
        &self.category_axis_list
    }

    pub fn category_axis(&self, id: CategoryAxisId) -> Option<&CategoryAxis> {
        self.category_axis_list.iter().find(|(i, _)| *i == id).map(|(_, a)| a)
    }

    pub fn category_axis_mut(&mut self, id: CategoryAxisId) -> Option<&mut CategoryAxis> {
        self.category_axis_list.iter_mut().find(|(i, _)| *i == id).map(|(_, a)| a)
    }

    pub fn get_category_axis_count(&self) -> usize {
        self.category_axis_list.len()
    }

    pub fn delete_category_axis(&mut self, id: CategoryAxisId) {
        if !remove_by_id(&mut self.category_axis_list, id) {
            return;
        }
        orphan(&mut self.dataset_category_axis, id);
    }

    pub fn set_category_axis_for_dataset(&mut self, ds: DatasetId, ax: Option<CategoryAxisId>) {
        self.dataset_category_axis.insert(ds, ax);
    }

    pub fn get_category_axis_for_dataset(&self, ds: DatasetId) -> Binding<CategoryAxisId> {
        self.dataset_category_axis.get(&ds).copied()
    }

    pub fn add_dataset(&mut self, ds: Dataset) -> DatasetId {
        let id = DatasetId(self.fresh());
        self.dataset_list.push((id, ds));
        id
    }

    pub fn all_series(&self) -> &[(DatasetId, Dataset)] {
        &self.dataset_list
    }

    pub fn dataset(&self, id: DatasetId) -> Option<&Dataset> {
        self.dataset_list.iter().find(|(i, _)| *i == id).map(|(_, d)| d)
    }

    pub fn dataset_mut(&mut self, id: DatasetId) -> Option<&mut Dataset> {
        self.dataset_list.iter_mut().find(|(i, _)| *i == id).map(|(_, d)| d)
    }

    pub fn names_of_series(&self) -> Vec<String> {
        self.dataset_list.iter().map(|(_, d)| d.name.clone()).collect()
    }

    pub fn series_count(&self) -> usize {
        self.dataset_list.len()
    }

    /// Adds a measurement. A distance means something only on axes that have a length scale, so unless
    /// `skip_auto_attach`, a distance is bound to the first map or image axes there is.
    pub fn add_measurement(&mut self, ms: ConnectedPoints, skip_auto_attach: bool) -> MeasurementId {
        let id = MeasurementId(self.fresh());
        let distance = measurement_kind(&ms) == MeasurementKind::Distance;
        self.measurement_list.push((id, ms));
        if skip_auto_attach || !distance {
            return id;
        }
        let target = self.axes_list.iter().find(|(_, a)| matches!(a.axes, AnyAxes::Map(_) | AnyAxes::Image(_)));
        if let Some((target, _)) = target {
            self.measurement_axes.insert(id, Some(*target));
        }
        id
    }

    pub fn measure_list(&self) -> &[(MeasurementId, ConnectedPoints)] {
        &self.measurement_list
    }

    pub fn measurement(&self, id: MeasurementId) -> Option<&ConnectedPoints> {
        self.measurement_list.iter().find(|(i, _)| *i == id).map(|(_, m)| m)
    }

    pub fn measurement_mut(&mut self, id: MeasurementId) -> Option<&mut ConnectedPoints> {
        self.measurement_list.iter_mut().find(|(i, _)| *i == id).map(|(_, m)| m)
    }

    pub fn measures_of_kind(&self, kind: MeasurementKind) -> Vec<(MeasurementId, &ConnectedPoints)> {
        self.measurement_list.iter().filter(|(_, m)| measurement_kind(m) == kind).map(|(i, m)| (*i, m)).collect()
    }

    pub fn delete_measurement(&mut self, id: MeasurementId) {
        if !remove_by_id(&mut self.measurement_list, id) {
            return;
        }
        self.measurement_axes.remove(&id);
    }

    pub fn assign_series_axes(&mut self, ds: DatasetId, ax: Option<AxesId>) {
        self.dataset_axes.insert(ds, ax);
    }

    pub fn assign_measure_axes(&mut self, ms: MeasurementId, ax: Option<AxesId>) {
        self.measurement_axes.insert(ms, ax);
    }

    pub fn set_extraction_settings_of(&mut self, ds: DatasetId, data: Value) {
        self.auto_detection.insert(ds, data);
    }

    pub fn axes_of_series(&self, ds: DatasetId) -> Binding<AxesId> {
        self.dataset_axes.get(&ds).copied()
    }

    pub fn axes_of_measure(&self, ms: MeasurementId) -> Binding<AxesId> {
        self.measurement_axes.get(&ms).copied()
    }

    pub fn extraction_settings_of(&self, ds: DatasetId) -> Option<&Value> {
        self.auto_detection.get(&ds)
    }

    pub fn grid_settings(&self) -> Option<&Value> {
        self.grid_detection_data.as_ref()
    }

    pub fn drop_series(&mut self, id: DatasetId) {
        if !remove_by_id(&mut self.dataset_list, id) {
            return;
        }
        self.dataset_axes.remove(&id);
        self.auto_detection.remove(&id);
        self.dataset_category_axis.remove(&id);
    }

    /// Rebuilds the model from a project object. Whatever was read before a failure stays in the model; callers
    /// discard it on `Failed`. `clock` places a bare-time calibration value on today's date (and gives the zone a
    /// circular chart recorder counts its period in).
    pub fn deserialize(&mut self, data: &Value, clock: &Clock) -> DeserializeResult {
        self.reset();
        let data = Some(data);
        let Ok(wpd) = prop(data, "wpd") else { return DeserializeResult::Failed };
        if !super::plot_data_format::missing(wpd) {
            if !major_is(prop(wpd, "version").ok().flatten(), 3.0) {
                return DeserializeResult::Failed;
            }
            return match read_version3(self, wpd.expect("present"), clock) {
                Ok(true) => DeserializeResult::Version3,
                _ => DeserializeResult::Failed,
            };
        }
        let version = prop(data, "version").ok().flatten();
        if !super::plot_data_format::missing(version) {
            if !major_is(version, 4.0) {
                return DeserializeResult::Failed;
            }
            return match read_version4(self, data.expect("present"), clock) {
                Ok(doc) => DeserializeResult::Version4(doc),
                Err(_) => DeserializeResult::Failed,
            };
        }
        DeserializeResult::Failed
    }

    /// The whole model as a project file's plot data (format version [4, 2]). `doc` is the caller's document
    /// metadata: `file` and `page` entries naming an axes, dataset or measurement are written beside it, and
    /// `misc` is written when truthy.
    pub fn serialize(&self, doc: Option<&Value>) -> Json {
        serialize_plot_data(self, doc)
    }
}

/// The first element of a version marker is exactly `major`; anything that is not an object reads as no major.
fn major_is(version: Option<&Value>, major: f64) -> bool {
    let first = match version {
        Some(Value::Array(a)) => a.first(),
        Some(Value::Object(m)) => m.get("0"),
        _ => None,
    };
    matches!(first, Some(Value::Number(n)) if n.as_f64() == Some(major))
}
