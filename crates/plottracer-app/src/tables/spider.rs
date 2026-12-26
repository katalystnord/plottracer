//! The spider's table: one row for each axis, one column for each series (`SpiderTable.tsx`).

use super::points::title;
use super::{Body, Cell, Column, Head, Ink, Sheet, Target, RELOAD};
use crate::cell_editor::Edit;
use crate::format::{edit_seed, fmt_value, value_text};
use crate::table_actions::{NameOf, ValueOf};
use egui::Align;
use plottracer_core::model::display_precision::make_display_rounder;
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::spreadsheet_model::SpreadsheetSession;

pub(super) fn sheet(s: &CalibrationSession, greyed: bool) -> Sheet {
    let table = s.get_spider_table();
    let rounder = make_display_rounder(SpreadsheetSession::axes(s));
    let active = s.get_active_dataset_index();
    let tuples = s.get_dataset().tuples_snapshot().len();
    let mut columns = vec![
        Column { min: 0.0, align: Align::Max, pad: (0.0, 10.0), rule: false, title: "#".into() },
        Column { min: 150.0, align: Align::Min, pad: (0.0, 16.0), rule: false, title: "Category".into() },
    ];
    let mut head = vec![Head { ink: Ink::Legend, ..Head::new(0, "#", Align::Max) }, Head::new(1, "Category", Align::Min)];
    for c in &table.columns {
        let on = c.series_index == active;
        head.push(Head { ink: if on { Ink::Primary } else { Ink::Normal }, ..Head::new(columns.len(), c.label.clone(), Align::Max) });
        columns.push(Column { min: if on { 64.0 } else { 0.0 }, align: Align::Max, pad: (10.0, 16.0), rule: true, title: c.label.clone() });
    }
    let rows: Vec<Vec<Cell>> = table
        .axis_names
        .iter()
        .enumerate()
        .map(|(a, axis)| {
            let stored = table.axis_raw_names.get(a).map_or("", String::as_str);
            let mut row = vec![
                Cell::text((a + 1).to_string()).ink(Ink::Legend),
                Cell::name(NameOf::Spoke(a), stored, format!("Axis {}", a + 1), "Double-click to name this axis, as the figure prints it"),
            ];
            for c in &table.columns {
                let point = c.point_indices.get(a).copied().flatten().and_then(|p| usize::try_from(p).ok());
                let (Some(pixel), value) = (point, c.values.get(a).copied().flatten()) else {
                    // a profile past the last one is a new one
                    let tuple = (c.profile_index < tuples).then_some(c.profile_index);
                    row.push(Cell::text("-").ink(Ink::Legend).target(Target::Slot { series: c.series_index, tuple, slot: a }).tip(format!("Click to fill {axis} next")));
                    continue;
                };
                let target = Target::Point { series: c.series_index, pixel, derived: false };
                let Some(value) = value else {
                    row.push(Cell::text("-").ink(Ink::Legend).target(target));
                    continue;
                };
                let supplied = c.supplied.get(a) == Some(&true);
                // each spoke has a scale of its own, so the rounding asks for the spoke first
                let shown = rounder.scalar_at_data(value, &[a as f64, value], 0);
                let mut cell = Cell::text(value_text(fmt_value(shown), supplied)).target(target);
                cell.tip = Some("Click to select this point".into());
                if c.series_index == active {
                    if greyed {
                        cell.tip = Some(RELOAD.into());
                    } else {
                        cell.edit = Some(Edit::Value { at: ValueOf::Point { pixel, dim: 0 }, seed: edit_seed(value) });
                        cell.tip = Some(title("Double-click to edit - moves the point along its own axis", supplied));
                    }
                }
                row.push(cell);
            }
            row
        })
        .collect();
    // its rows come from the calibration: it is empty while no axis has a reading
    let empty = !table.columns.iter().any(|c| c.values.iter().any(|v| v.is_some()));
    Sheet { id: "spider", columns, heads: vec![head], rows: rows.len(), boxed: false, empty, body: Body::Cells(rows) }
}
