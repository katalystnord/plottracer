//! The tables with one row for each box, slice or bin (`TupleTable.tsx`, `HistogramBinsTable.tsx`).

use super::{capitalized, errors_of, Body, Cell, Column, Head, Ink, Sheet, Target};
use crate::cell_editor::Edit;
use crate::format::{edit_seed, fmt_value};
use crate::table_actions::{NameOf, ValueOf};
use egui::Align;
use plottracer_core::model::display_precision::make_display_rounder;
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::spreadsheet_model::SpreadsheetSession;

/// Plain columns, one heading over each, and the last one for the cross.
fn plain(titles: Vec<(String, Ink, f32)>) -> (Vec<Column>, Vec<Head>) {
    let mut columns = Vec::new();
    let mut head = Vec::new();
    for (i, (t, ink, min)) in titles.into_iter().enumerate() {
        head.push(Head { ink, ..Head::new(i, t.clone(), Align::Min) });
        columns.push(Column { min, align: Align::Min, pad: (0.0, 16.0), rule: false, title: t });
    }
    columns.push(Column { min: 0.0, align: Align::Min, pad: (0.0, 4.0), rule: false, title: "Delete".into() });
    (columns, head)
}

fn finish(id: &'static str, titles: Vec<(String, Ink, f32)>, mut rows: Vec<Vec<Cell>>, series: usize) -> Sheet {
    let (columns, head) = plain(titles);
    for (t, row) in rows.iter_mut().enumerate() {
        let target = Target::Tuple { series, tuple: t };
        for c in row.iter_mut().filter(|c| c.edit.is_none()) {
            c.target = target.clone();
        }
        row.push(Cell { remove: Some((series, t)), target, ..Cell::default() });
    }
    Sheet { id, columns, heads: vec![head], rows: rows.len(), boxed: false, empty: rows.is_empty(), body: Body::Cells(rows) }
}

pub(super) fn sheet(s: &CalibrationSession, greyed: bool) -> Sheet {
    let config = s.get_config();
    let series = s.get_active_dataset_index();
    let rounder = make_display_rounder(SpreadsheetSession::axes(s));
    let rows = s.get_tuple_rows(None);
    let slots = s.get_slot_names(None);
    let noun = s.tuple_noun();
    let (error_labels, errors) = errors_of(s, series);
    // a row has a value or two ends, never both; a column is shown where some row fills it
    let derived = config.derived_tuple_value.as_ref().filter(|_| rows.iter().any(|r| r.derived.is_some()));
    let ends = config.interval_slots.filter(|_| rows.iter().any(|r| r.interval.is_some()));

    let mut titles = vec![("#".to_string(), Ink::Normal, 0.0), ("Category".to_string(), Ink::Normal, 100.0)];
    let mut say = |t: &str| titles.push((t.to_string(), Ink::Normal, 0.0));
    if let Some((lo, hi)) = &ends {
        say(lo);
        say(hi);
    }
    match (&derived, &ends) {
        (Some(d), _) => say(d.label),
        (None, None) => slots.iter().for_each(|n| say(n)),
        _ => {}
    }
    error_labels.iter().for_each(|l| say(l));

    let number = |v: Option<f64>| Cell::text(v.map_or("-".to_string(), |v| fmt_value(rounder.at_data(&[v], 0))));
    let cells = rows
        .iter()
        .map(|r| {
            let t = r.tuple_index;
            let mut row = vec![
                Cell::text((t + 1).to_string()),
                Cell::name(NameOf::Tuple(t), &r.label, format!("{} {}", capitalized(noun), t + 1), format!("Double-click to name this {noun}, as the figure prints it")),
            ];
            if ends.is_some() {
                row.push(number(r.interval.map(|i| i.0)));
                row.push(number(r.interval.map(|i| i.1)));
            }
            match (&derived, &ends) {
                (Some(_), _) => {
                    let mut cell = match r.derived.filter(|_| r.as_printed) {
                        Some(v) => Cell::text(fmt_value(v)),
                        None => number(r.derived),
                    };
                    if let (Some(v), "pie", false) = (r.derived, config.axes_kind.as_str(), greyed) {
                        cell.edit = Some(Edit::Value { at: ValueOf::Slice { tuple: t }, seed: edit_seed(v) });
                        cell.target = Target::Tuple { series, tuple: t };
                        cell.tip = Some("Double-click to type the value".into());
                    }
                    row.push(cell);
                }
                // the type's own slots: the caps have columns of their own
                (None, None) => {
                    for i in 0..slots.len() {
                        let data = r.points.get(i).and_then(|p| p.as_ref()).and_then(|p| p.data.as_ref());
                        row.push(Cell::text(data.map_or("-".to_string(), |d| fmt_value(rounder.at_data(d, 0)))));
                    }
                }
                _ => {}
            }
            for c in 0..error_labels.len() {
                row.push(super::error_cell(s, series, t, c, errors.get(t).and_then(|v| v.get(c).copied().flatten()), false));
            }
            row
        })
        .collect();
    finish("tuples", titles, cells, series)
}

pub(super) fn bins(s: &CalibrationSession) -> Sheet {
    let series = s.get_active_dataset_index();
    let rounder = make_display_rounder(SpreadsheetSession::axes(s));
    let bins = s.get_histogram_bins();
    let (error_labels, errors) = errors_of(s, series);
    let mut titles: Vec<(String, Ink, f32)> = ["#", "Bin start", "Bin end"].map(|t| (t.to_string(), Ink::Normal, 0.0)).into();
    titles.push(("Value".into(), Ink::Primary, 0.0));
    titles.extend(error_labels.iter().map(|l| (l.clone(), Ink::Normal, 0.0)));
    let cells = (0..s.get_dataset().tuples_snapshot().len())
        .map(|t| {
            // which edge a lone corner is, the second one decides: until then nothing is named
            let of = |f: &dyn Fn(&plottracer_core::algorithms::histogram::HistogramBin) -> f64| {
                Cell::text(bins.get(t).and_then(|b| b.as_ref()).map_or("-".to_string(), |b| fmt_value(f(b))))
            };
            let mut row = vec![
                Cell::text((t + 1).to_string()),
                of(&|b| rounder.at_data(&[b.bin_start, b.value], 0)),
                of(&|b| rounder.scalar_at_data(b.bin_end, &[b.bin_start, b.value], 0)),
                of(&|b| rounder.at_data(&[b.bin_start, b.value], 1)).ink(Ink::Primary),
            ];
            for c in 0..error_labels.len() {
                row.push(super::error_cell(s, series, t, c, errors.get(t).and_then(|v| v.get(c).copied().flatten()), false));
            }
            row
        })
        .collect();
    finish("bins", titles, cells, series)
}
