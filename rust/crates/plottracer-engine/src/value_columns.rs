//! Rust port of `engine/valueColumns.ts`: the names and the values of a datum's VALUE columns, decided in one
//! place so the results table and every export file read the same columns.
//!
//! The order of the questions is the decision: a RESHAPED dataset (its slots no longer the type's own) answers from
//! its slots whatever the type says; an INTERVAL record's two ends are its values; a DERIVED record gives the value
//! it stands for (more than one where the figure says so, as a stacked bar's base and height); otherwise the
//! datum's own slots are its values (a box plot's five).
//!
//! Seam: the TypeScript takes any object with the four fields it reads; here that is the graph type's whole
//! [`AxesTypeConfig`], whose derived functions take the core crate's [`AnyAxes`].

use plottracer_core::model::plot_data_axes::AnyAxes;

use crate::axes_type_configs::{AxesTypeConfig, DataPointView, TupleContext};

/// True when the dataset's slots are no longer the type's own (a different count than its default slots).
pub fn is_reshaped(config: &AxesTypeConfig, slot_names: &[String]) -> bool {
    config.default_slots.as_ref().is_some_and(|d| slot_names.len() != d.len())
}

/// The value column names, in order. `axes` lets a type name more than one derived column (a stacked bar).
pub fn value_column_names(config: &AxesTypeConfig, slot_names: &[String], axes: Option<&AnyAxes>) -> Vec<String> {
    if is_reshaped(config, slot_names) {
        return slot_names.to_vec();
    }
    if let Some((a, b)) = config.interval_slots {
        return vec![a.to_string(), b.to_string()];
    }
    if let Some(derived) = &config.derived_tuple_value {
        if let Some(names) = axes.and_then(|a| config.derived_names_for(a)) {
            return names.into_iter().map(str::to_string).collect();
        }
        return vec![derived.label.to_string()];
    }
    slot_names.to_vec()
}

/// The value cells for one datum's points, one per name [`value_column_names`] gives. None is an empty cell.
pub fn value_cells(
    config: &AxesTypeConfig,
    points: &[Option<DataPointView>],
    axes: &AnyAxes,
    slot_names: Option<&[String]>,
    apex: Option<(f64, f64)>,
    stack_base: Option<f64>,
) -> Vec<Option<f64>> {
    let own_slots = || points.iter().map(|p| p.as_ref().and_then(|p| p.data.as_ref()).and_then(|d| d.first().copied())).collect();
    if slot_names.is_some_and(|s| is_reshaped(config, s)) {
        return own_slots();
    }
    if config.interval_slots.is_some() {
        let interval = config.derived_interval(points, axes).flatten();
        return vec![interval.map(|i| i.0), interval.map(|i| i.1)];
    }
    if config.derived_tuple_value.is_some() {
        let ctx = TupleContext { apex, stack_base };
        if let Some(cells) = config.derived_cells_for(points, axes, Some(&ctx)) {
            return cells;
        }
        return vec![config.derived_compute(points, axes, &ctx)];
    }
    own_slots()
}
