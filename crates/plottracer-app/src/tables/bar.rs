//! The bar family's table: one row for each category, the series side by side (`BarTable.tsx`), and what it has to say
//! about bars that stop short of the baseline or share one category.

use super::points::title;
use super::{errors_of, Body, Cell, Column, Head, Ink, Sheet, Target, RELOAD};
use crate::cell_editor::Edit;
use crate::format::{edit_seed, fmt_value, value_text};
use crate::table_actions::{NameOf, ValueOf};
use crate::workspace::Workspace;
use egui::Align;
use plottracer_core::model::display_precision::{make_display_rounder, DisplayRounder};
use plottracer_core::model::math_functions::js;
use plottracer_engine::calibration_session::{BarCategoryColumn, BarCategoryTable, CalibrationSession, TableMark};
use plottracer_engine::spreadsheet_model::SpreadsheetSession;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn sheet(s: &CalibrationSession, greyed: bool) -> Sheet {
    let table = s.get_bar_category_table();
    let rounder = make_display_rounder(SpreadsheetSession::axes(s));
    let active = s.get_active_dataset_index();
    let noun = s.tuple_noun();
    let stacked = s.get_config().id == "stacked";
    let errors: Vec<_> = table.columns.iter().map(|c| errors_of(s, c.series_index)).collect();
    let two = table.columns.iter().zip(&errors).any(|(c, e)| c.value_columns.len() > 1 || !e.0.is_empty());
    let short: BTreeSet<(usize, usize)> = table.advisory.iter().map(|((si, ci, _), _)| (*si, *ci)).collect();

    let tall = if two { 2 } else { 1 };
    let mut columns = vec![
        Column { min: 0.0, align: Align::Max, pad: (0.0, 10.0), rule: false, title: "#".into() },
        Column { min: 120.0, align: Align::Min, pad: (0.0, 16.0), rule: false, title: "Category".into() },
    ];
    let mut names = vec![Head { ink: Ink::Legend, tall, ..Head::new(0, "#", Align::Max) }, Head { tall, ..Head::new(1, "Category", Align::Min) }];
    let mut subs = Vec::new();
    for (c, e) in table.columns.iter().zip(&errors) {
        let on = c.series_index == active;
        let first = columns.len();
        for (i, label) in c.value_columns.iter().chain(&e.0).enumerate() {
            subs.push(Head::new(columns.len(), label.clone(), Align::Max).light());
            let value = i < c.value_columns.len();
            columns.push(Column {
                min: if on && value { 64.0 } else { 0.0 },
                align: Align::Max,
                pad: (if value { 10.0 } else { 0.0 }, 16.0),
                rule: i == 0,
                title: format!("{} {label}", c.series_name),
            });
        }
        // a series that has none of the type's slots has no columns, and a heading needs one to stand over
        if columns.len() == first {
            continue;
        }
        names.push(Head { span: columns.len() - first, ink: if on { Ink::Primary } else { Ink::Normal }, ..Head::new(first, c.series_name.clone(), Align::Max) });
    }

    let rows: Vec<Vec<Cell>> = (0..table.category_names.len())
        .map(|ci| {
            let stored = table.category_raw_names.get(ci).map_or("", String::as_str);
            let mut row = vec![
                Cell::text((ci + 1).to_string()).ink(Ink::Legend),
                Cell::name(NameOf::Category(ci), stored, format!("Category {}", ci + 1), "Double-click to name this category, as the figure prints it"),
            ];
            for (c, e) in table.columns.iter().zip(&errors) {
                let on = c.series_index == active;
                let tuple = c.tuple_indices.get(ci).copied().flatten();
                let cells = c.cells.get(ci).map_or(&[][..], Vec::as_slice);
                let empty = cells.iter().all(|v| v.is_none());
                // a bar with one corner: a click asks for the other
                let missing = tuple.filter(|_| on && empty).and_then(|t| {
                    let slot = s.get_dataset().tuple_points(t as i64)?.iter().position(|v| v.is_none())?;
                    Some(Target::Slot { series: c.series_index, tuple: Some(t), slot })
                });
                let target = match (&missing, tuple) {
                    (Some(m), _) => m.clone(),
                    (None, Some(tuple)) => Target::Tuple { series: c.series_index, tuple },
                    (None, None) => Target::Series(c.series_index),
                };
                let tip: Option<String> = if missing.is_some() {
                    Some("Click to fill this bar's missing corner next".into())
                } else if short.contains(&(c.series_index, ci)) {
                    Some(format!("This {noun} does not reach the baseline it is measured from - see the note below the table"))
                } else if empty {
                    Some(format!("{} has no {} {noun}", c.series_name, table.category_names[ci]))
                } else {
                    on.then(|| "Click to select this bar on the figure".into())
                };
                let last = c.value_columns.len().saturating_sub(1);
                // any number of outliers stand in one category
                if let Some(all) = c.outliers.get(ci).filter(|o| o.len() > 1) {
                    let text: Vec<String> = all.iter().map(|v| fmt_value(rounder.at_data(&[*v], 0))).collect();
                    let mut cell = Cell::text(text.join("; "));
                    cell.target = target.clone();
                    cell.tip = Some(format!("{} outliers. Each is a point on the figure: drag it there to move it.", all.len()).into());
                    row.push(cell);
                    continue;
                }
                for i in 0..c.value_columns.len() {
                    let mut cell = match cells.get(i).copied().flatten() {
                        None => Cell::text("-").ink(Ink::Legend),
                        Some(v) => {
                            let supplied = on && c.supplied.get(ci).and_then(|r| r.get(i)) == Some(&true);
                            // a printed number has the digits it is printed with
                            let shown = if i == last && c.printed.get(ci) == Some(&true) { v } else { rounder.at_data(&[v], 0) };
                            let mut cell = Cell::text(value_text(fmt_value(shown), supplied));
                            if let (true, Some(t)) = (on, tuple) {
                                if let Some(pixel) = s.value_point_index_for(t as i64, i as i64, None).and_then(|p| usize::try_from(p).ok()) {
                                    if greyed {
                                        cell.tip = Some(RELOAD.into());
                                    } else {
                                        let at = if stacked && i == 1 { ValueOf::StackedHeight { series: c.series_index, tuple: t } } else { ValueOf::Point { pixel, dim: 0 } };
                                        cell.edit = Some(Edit::Value { at, seed: edit_seed(v) });
                                        cell.tip = Some(title("Double-click to edit - moves that corner along the value axis", supplied));
                                    }
                                }
                                if i == last {
                                    cell.remove = Some((c.series_index, t));
                                }
                            }
                            cell
                        }
                    };
                    cell.target = target.clone();
                    cell.tip = cell.tip.or_else(|| tip.clone().map(Into::into));
                    row.push(cell);
                }
                for k in 0..e.0.len() {
                    let v = tuple.and_then(|t| e.1.get(t)).and_then(|r| r.get(k).copied().flatten());
                    let cell = tuple.map_or_else(Cell::default, |t| super::error_cell(s, c.series_index, t, k, v, greyed));
                    row.push(cell.ink(Ink::Secondary).target(match tuple {
                        Some(tuple) if on => Target::Tuple { series: c.series_index, tuple },
                        _ => Target::Nothing,
                    }));
                }
            }
            row
        })
        .collect();
    let mut heads = vec![names];
    if two {
        heads.push(subs);
    }
    // the rows are the declared categories: it is empty while no bar has been read
    let empty = table.columns.iter().all(|c| c.tuple_indices.iter().all(|t| t.is_none()));
    Sheet { id: "bar", columns, heads, rows: rows.len(), boxed: false, empty, body: Body::Cells(rows) }
}

/// What is said under a bar table.
#[derive(Default)]
pub struct Notes {
    pub off_baseline: Option<String>,
    pub crowded: Option<String>,
    /// For each reading that could not be shown, the two that compete and their neighbors.
    pub conflicts: Vec<Sheet>,
}

pub fn notes(w: &mut Workspace) -> Notes {
    if w.session.get_config().output_panel != Some(plottracer_engine::axes_type_configs::OutputPanel::Bar) {
        return Notes::default();
    }
    w.session.quiet().read_with_last_calibration(|s| {
        let table = s.get_bar_category_table();
        let noun = s.tuple_noun();
        let rounder = make_display_rounder(SpreadsheetSession::axes(s));
        let mut notes = Notes::default();
        if !table.advisory.is_empty() {
            let marks: Vec<TableMark> = table.advisory.iter().map(|a| a.0).collect();
            notes.off_baseline = Some(off_baseline_message(&marks, &table.category_names, noun));
        }
        if !table.crowded.is_empty() {
            if crowded_is_systematic(&table.crowded, table.category_names.len()) {
                let doubled = table.crowded.iter().map(|c| c.1).collect::<BTreeSet<_>>().len();
                notes.crowded = Some(format!("{doubled} of the categories hold a second {noun} that is not shown above. If you traced two colors into one series, add a series and trace the second color into that instead - the extra readings are real, they just belong in a series of their own."));
            } else {
                notes.crowded = Some(crowded_message(&table.crowded, &table.category_names, noun));
                notes.conflicts = table.crowded.iter().filter_map(|c| conflict(*c, &table, &rounder)).collect();
            }
        }
        notes
    })
}

/// The categories of these marks, each once: " (Day 3, Day 7)".
fn where_of(marks: &[TableMark], names: &[String]) -> String {
    let mut seen: Vec<String> = Vec::new();
    for m in marks {
        let n = names.get(m.1).cloned().unwrap_or_else(|| format!("#{}", m.1 + 1));
        if !n.is_empty() && !seen.contains(&n) {
            seen.push(n);
        }
    }
    if seen.is_empty() { String::new() } else { format!(" ({})", seen.join(", ")) }
}

fn crowded_message(marks: &[TableMark], names: &[String], noun: &str) -> String {
    let n = marks.len();
    let one = n == 1;
    format!(
        "{n} more {noun}{} fall{} in a category that already has one{}, so {} not shown above. Check the category count, or whether a {noun} sits outside the marked axis.",
        if one { "" } else { "s" },
        if one { "s" } else { "" },
        where_of(marks, names),
        if one { "it is" } else { "they are" }
    )
}

fn off_baseline_message(marks: &[TableMark], names: &[String], noun: &str) -> String {
    let n = marks.len();
    let one = n == 1;
    format!(
        "{n} {noun}{}{} {} not reach the baseline. {} value is still measured from it, like every other {noun}'s - check whether the near corner was clicked short of the baseline, and if {} float, the figure is a Span chart, where both ends are reported as Min and Max.",
        if one { "" } else { "s" },
        where_of(marks, names),
        if one { "does" } else { "do" },
        if one { "Its" } else { "Their" },
        if one { format!("this {noun} really does") } else { "these really do".into() }
    )
}

/// A whole second series traced into one, rather than a stray reading or two: half its categories hold two.
fn crowded_is_systematic(marks: &[TableMark], categories: usize) -> bool {
    let mut per: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for m in marks {
        per.entry(m.0).or_default().insert(m.1);
    }
    categories > 0 && per.values().any(|c| c.len() >= 2 && c.len() * 2 >= categories)
}

/// Both readings that want one place, with the categories beside them as evidence for which is right.
fn conflict((series, category, tuple): TableMark, table: &BarCategoryTable, rounder: &DisplayRounder) -> Option<Sheet> {
    let c: &BarCategoryColumn = table.columns.iter().find(|c| c.series_index == series)?;
    let held = c.tuple_indices.get(category).copied().flatten();
    let reading = |i: usize| {
        let shown: Vec<String> = c.cells.get(i).into_iter().flatten().flatten().map(|v| js::number_to_string(rounder.at_data(&[*v], 0))).collect();
        if shown.is_empty() { "-".to_string() } else { shown.join(" to ") }
    };
    let name = |i: usize| table.category_names.get(i).cloned().unwrap_or_default();
    let prefix = if table.columns.len() > 1 { format!("{}, ", c.series_name) } else { String::new() };
    let pair: Vec<usize> = held.into_iter().chain([tuple]).collect();
    let context = |i: usize| vec![Cell::text(name(i)).ink(Ink::Faint), Cell::text(reading(i)).ink(Ink::Faint), Cell::default(), Cell::default()];
    let candidate = |value: String, note: &str, t: usize| {
        let target = Target::Tuples { series, tuples: pair.clone() };
        let cell = |text: String| Cell::text(text).target(target.clone()).tip("Click to select both bars on the figure");
        vec![cell(name(category)), cell(value), cell(format!("{prefix}{note}")).ink(Ink::Legend), Cell { remove: Some((series, t)), ..cell(String::new()) }]
    };
    let mut rows = Vec::new();
    if category > 0 {
        rows.push(context(category - 1));
    }
    if let Some(h) = held {
        rows.push(candidate(reading(category), "in the table above", h));
    }
    rows.push(candidate("not read".into(), "not shown above", tuple));
    if category + 1 < table.category_names.len() {
        rows.push(context(category + 1));
    }
    let col = |title: &str, align, pad| Column { min: 0.0, align, pad: (0.0, pad), rule: false, title: title.into() };
    let columns = vec![col("Category", Align::Max, 10.0), col("Reading", Align::Min, 16.0), col("Where", Align::Min, 8.0), col("Delete", Align::Min, 4.0)];
    Some(Sheet { id: "conflict", columns, heads: Vec::new(), rows: rows.len(), boxed: false, empty: false, body: Body::Cells(rows) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn one_stray_bar_is_said_in_the_singular() {
        let t = crowded_message(&[(0, 1, 4)], &names(&["Day 3", "Day 7"]), "bar");
        assert_eq!(t, "1 more bar falls in a category that already has one (Day 7), so it is not shown above. Check the category count, or whether a bar sits outside the marked axis.");
    }

    #[test]
    fn bars_short_of_the_baseline_keep_their_value_and_are_named() {
        let t = off_baseline_message(&[(0, 0, 0), (0, 1, 1), (1, 1, 0)], &names(&["A", "B"]), "bar");
        assert!(t.starts_with("3 bars (A, B) do not reach the baseline. Their value is still measured from it"), "{t}");
        assert!(t.contains("if these really do float, the figure is a Span chart"), "{t}");
    }

    #[test]
    fn two_strays_in_two_series_are_not_a_second_series() {
        assert!(!crowded_is_systematic(&[(0, 0, 4), (1, 1, 4)], 4));
        assert!(crowded_is_systematic(&[(0, 0, 4), (0, 1, 5)], 4));
        assert!(!crowded_is_systematic(&[(0, 0, 4), (0, 1, 5)], 5));
    }
}
