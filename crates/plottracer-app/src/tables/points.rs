//! The spreadsheet of points: every series side by side, one row for each reading (`SpreadsheetTable.tsx`). Its cells
//! are made as they are drawn, so ten thousand rows cost what the rows in view cost.

use super::{Body, Cell, Column, Head, Ink, Sheet, Target, RELOAD};
use crate::cell_editor::Edit;
use crate::format::{edit_seed, fmt_value, value_text};
use crate::table_actions::{NameOf, ValueOf};
use egui::Align;
use plottracer_core::model::export_precision::round_to_resolution;
use plottracer_engine::bubbles::{OnKey, SizeScale};
use plottracer_engine::shapes::ring_indices;
use std::collections::HashMap;
use plottracer_core::model::date_conversion::{date_text, MonthNames};
use plottracer_core::model::math_functions::js;
use plottracer_engine::axes_type_configs::ExportShape;
use plottracer_engine::calibration_session::CalibrationSession;
use plottracer_engine::spreadsheet_model::{build_spreadsheet_series, is_cell_editable, is_derived_at, shows_category_column, spreadsheet_max_rows, SpreadsheetSeries};

#[derive(Clone, Copy)]
enum Part {
    Category,
    /// The ring of an area the vertex is on, where a shape has several.
    Ring,
    Value(usize),
    /// An error series' offset from the reading it belongs to.
    Delta,
    Error(usize),
    /// What a bubble's width says.
    Size,
    /// What its color says: the value, or an end of its band.
    Color(usize),
}

pub(super) struct Points {
    series: Vec<SpreadsheetSeries>,
    /// Column 1 and on: whose it is, and what.
    parts: Vec<(usize, Part)>,
    /// By series: which ring each vertex is on, from 1.
    rings: Vec<(usize, HashMap<usize, usize>)>,
    /// By series: how wide each bubble is, in pixels; and what the size key makes of it.
    widths: Vec<(usize, Vec<Option<f64>>)>,
    scale: Option<SizeScale>,
    /// By series: what each bubble's color is worth by the color key.
    colors: Vec<(usize, Vec<Option<OnKey>>)>,
    /// The names along an axis of names, X and Y; an empty one is not known yet.
    names: [Option<Vec<String>>; 2],
    dates: Vec<Option<String>>,
    /// The tuple each point of the active series is in, where it has error bars.
    tuples: HashMap<usize, usize>,
    editable: bool,
    greyed: bool,
}

pub(super) fn sheet(s: &CalibrationSession, greyed: bool) -> Sheet {
    let config = s.get_config();
    let mut series = build_spreadsheet_series(&s.spreadsheet_points(), &s.sheet_dataset_infos(), s);
    let contour = s.get_export_shape() == ExportShape::Contour;
    let level = |i: usize| s.get_contour_level(i as i64).map(|l| l.value);
    if contour {
        // the lines of one level stand together, those without one last
        series.sort_by(|a, b| {
            let key = |x: &SpreadsheetSeries| level(x.index).unwrap_or(f64::INFINITY);
            level(a.index).is_none().cmp(&level(b.index).is_none()).then(key(a).total_cmp(&key(b))).then(a.index.cmp(&b.index))
        });
    }
    let labels = s.get_table_value_labels();
    let category = shows_category_column(config.axes_kind.as_str(), s.has_slots());
    let kind = config.axes_kind.as_str();
    let editable = is_cell_editable(kind, config.output_panel.map(|p| p.as_str()), true, false, s.has_slots());

    let number = Column { min: 0.0, align: Align::Max, pad: (8.0, 8.0), rule: false, title: "#".into() };
    let mut columns = vec![number];
    let mut parts = Vec::new();
    let scale = s.size_scale();
    let mut widths: Vec<(usize, Vec<Option<f64>>)> = Vec::new();
    let mut colors: Vec<(usize, Vec<Option<OnKey>>)> = Vec::new();
    let names_on = [0, 1].map(|axis| s.names_along(axis).map(|n| (0..n).map(|i| s.axis_name(axis, i).to_string()).collect::<Vec<_>>()));
    let mut ring_numbers: Vec<(usize, HashMap<usize, usize>)> = Vec::new();
    let (mut groups, mut names, mut subs): (Vec<Head>, Vec<Head>, Vec<Head>) = Default::default();
    let mut corner = Head { tall: 2, ..Head::new(0, "#", Align::Max) };
    corner.ink = Ink::Legend;
    names.push(corner);
    for (k, x) in series.iter().enumerate() {
        let first = columns.len();
        let mut add = |part: Part, label: &str| {
            let col = columns.len();
            columns.push(Column {
                min: match part {
                    Part::Value(_) if x.active && editable => 56.0,
                    Part::Category if x.active => 90.0,
                    _ => 0.0,
                },
                align: Align::Min,
                pad: (8.0, 8.0),
                rule: col == first,
                title: format!("{} {label}", x.name),
            });
            parts.push((k, part));
            subs.push(Head::new(col, label, Align::Min).light());
        };
        if category {
            add(Part::Category, "Category");
        }
        let rings = if s.records_shapes() { s.all_series().get(x.index).map(ring_indices).unwrap_or_default() } else { Vec::new() };
        if rings.len() > 1 {
            add(Part::Ring, "Ring");
            ring_numbers.push((x.index, rings.into_iter().enumerate().flat_map(|(n, (_, at))| at.into_iter().map(move |i| (i, n + 1))).collect()));
        }
        if x.deltas.is_empty() {
            for (d, label) in labels.iter().enumerate() {
                add(Part::Value(d), label);
            }
        } else {
            add(Part::Delta, "\u{394}");
        }
        if s.records_bubbles() {
            add(Part::Size, if scale.is_some() { "Size" } else { "Diameter (px)" });
            widths.push((x.index, (0..s.all_series().get(x.index).map_or(0, |d| d.get_count())).map(|i| s.bubble_diameter(x.index as i64, i as i64)).collect()));
            for (k, label) in s.color_value_labels().iter().enumerate() {
                add(Part::Color(k), label);
            }
            colors.push((x.index, (0..s.all_series().get(x.index).map_or(0, |d| d.get_count())).map(|i| s.bubble_value(x.index as i64, i as i64)).collect()));
        }
        for (e, c) in x.error_columns.iter().enumerate() {
            add(Part::Error(e), &c.label);
        }
        let span = columns.len() - first;
        names.push(Head {
            span,
            ink: if x.active { Ink::Primary } else { Ink::Normal },
            swatch: Some(x.color),
            series: Some(x.index),
            ..Head::new(first, x.name.clone(), Align::Min)
        });
        if contour {
            let text = level(x.index).map_or("Level not set".to_string(), |v| format!("Level {}", js::number_to_string(v)));
            match groups.last_mut() {
                Some(g) if g.text == text => g.span += span,
                _ => groups.push(Head { span, ink: Ink::Secondary, ..Head::new(first, text, Align::Min) }),
            }
        }
    }
    let mut heads = vec![names, subs];
    if contour {
        heads.insert(0, groups);
    }
    let rows = spreadsheet_max_rows(&series);
    let tuples = series.iter().filter(|x| x.active && !x.error_columns.is_empty()).flat_map(|_| s.get_dataset().tuples_snapshot().iter().enumerate());
    let tuples = tuples.flat_map(|(t, own)| own.iter().flatten().flatten().filter_map(move |p| Some((usize::try_from(*p).ok()?, t)))).collect();
    let points = Points { tuples, series, parts, rings: ring_numbers, widths, scale, colors, names: names_on, dates: s.get_table_date_formats(), editable, greyed };
    Sheet { id: "points", columns, heads, rows, boxed: true, empty: rows == 0, body: Body::Points(points) }
}

impl Points {
    fn active(&self) -> Option<&SpreadsheetSeries> {
        self.series.iter().find(|s| s.active)
    }

    pub(super) fn has_derived(&self) -> bool {
        self.series.iter().any(|s| (0..s.roles.len()).any(|r| is_derived_at(&s.roles, r)))
    }

    pub(super) fn has_supplied(&self) -> bool {
        self.series.iter().any(|s| s.supplied.iter().any(|d| !d.is_empty()))
    }

    /// The row's own reading in the series worked on; beyond its end there is none.
    pub(super) fn row_target(&self, row: usize) -> Target {
        let Some(s) = self.active() else { return Target::Nothing };
        match s.pixel_indices.get(row) {
            Some(&pixel) => Target::Point { series: s.index, pixel, derived: is_derived_at(&s.roles, row) },
            None => Target::Series(s.index),
        }
    }

    /// A plain number in the cell: its bits, and whether it stands in brackets. That is all its text depends on.
    pub(super) fn number(&self, row: usize, col: usize) -> Option<(u64, bool)> {
        let &(k, Part::Value(dim)) = self.parts.get(col.checked_sub(1)?)? else { return None };
        if self.dates.get(dim).is_some_and(|d| d.is_some()) || self.names.get(dim).is_some_and(Option::is_some) {
            return None;
        }
        let s = &self.series[k];
        let raw = *s.values.get(row)?.as_ref()?.get(dim)?;
        let shown = s.display.get(row).and_then(|v| v.as_ref()).and_then(|v| v.get(dim)).copied().unwrap_or(raw);
        Some((shown.to_bits(), s.supplied.get(row).is_some_and(|d| d.contains(&dim))))
    }

    pub(super) fn cell(&self, row: usize, col: usize) -> Cell {
        let Some(&(k, part)) = col.checked_sub(1).and_then(|c| self.parts.get(c)) else {
            return Cell::text((row + 1).to_string()).ink(Ink::Legend).target(self.row_target(row));
        };
        let s = &self.series[k];
        let beside = |text: String| Cell::text(text).target(self.row_target(row));
        let Some(&pixel) = s.pixel_indices.get(row) else {
            return match part {
                Part::Value(_) => Cell::default(),
                _ => beside(String::new()),
            };
        };
        match part {
            Part::Category => {
                let stored = s.labels.get(row).map_or("", String::as_str);
                if s.active {
                    Cell::name(NameOf::Point(pixel), stored, "name\u{2026}".into(), "Double-click to name this category, as the figure prints it")
                } else {
                    beside(stored.to_string())
                }
            }
            Part::Ring => beside(self.rings.iter().find(|r| r.0 == s.index).and_then(|r| r.1.get(&pixel)).map_or(String::new(), usize::to_string)),
            Part::Delta => beside(s.deltas.get(row).copied().flatten().map_or(String::new(), |d| format!("{}{}", if d > 0.0 { "+" } else { "" }, fmt_value(d)))),
            Part::Error(e) => {
                let mut cell = beside(super::error_text(s.error_values.get(row).and_then(|r| r.get(e).copied().flatten())));
                if let Some(&tuple) = self.tuples.get(&pixel).filter(|_| s.active) {
                    let shown = s.error_values.get(row).and_then(|r| r.get(e).copied().flatten());
                    let ready = super::error_edit(tuple, e, shown, self.greyed);
                    (cell.edit, cell.tip) = (ready.edit, ready.tip);
                }
                cell
            }
            Part::Value(dim) => self.value(s, row, pixel, dim),
            Part::Color(end) => {
                let shown = match self.colors.iter().find(|c| c.0 == s.index).and_then(|c| c.1.get(pixel).copied().flatten()) {
                    None => return beside("-".into()).ink(Ink::Legend).tip("This bubble's color is not on the color key, or is there more than once"),
                    Some(OnKey::Value(v, half)) => round_to_resolution(v, half),
                    Some(OnKey::Band(low, high)) => if end == 0 { low } else { high },
                };
                let mut cell = beside(fmt_value(shown));
                if s.active && self.editable && !self.greyed {
                    cell.edit = Some(Edit::Value { at: ValueOf::BubbleColor { pixel }, seed: edit_seed(shown) });
                    return cell.tip("Read off the color key. Double-click to edit - the bubble takes the color the key has there");
                }
                cell
            }
            Part::Size => {
                let Some(d) = self.widths.iter().find(|w| w.0 == s.index).and_then(|w| w.1.get(pixel).copied().flatten()) else {
                    return beside("-".into()).ink(Ink::Legend).tip("No bubble was seen where this point is: drag from one side of it to the other with Place points");
                };
                let (value, shown) = self.scale.map_or((d, (d * 10.0).round() / 10.0), |k| (k.size(d), k.shown(d)));
                let mut cell = beside(fmt_value(shown));
                if s.active && self.editable && !self.greyed {
                    cell.edit = Some(Edit::Value { at: ValueOf::Bubble { pixel }, seed: edit_seed(value) });
                    return cell.tip(if self.scale.is_some() { format!("{} px wide. Double-click to edit - makes the bubble as wide as that size is drawn", fmt_value((d * 10.0).round() / 10.0)) } else { "Double-click to edit. Mark the size key (Legend) to read sizes".into() });
                }
                cell
            }
        }
    }

    fn value(&self, s: &SpreadsheetSeries, row: usize, pixel: usize, dim: usize) -> Cell {
        let derived = is_derived_at(&s.roles, row);
        let raw = s.values.get(row).and_then(|v| v.as_ref()).and_then(|v| v.get(dim)).copied();
        let target = Target::Value { series: s.index, pixel, derived };
        let Some(raw) = raw else { return Cell::default().target(target) };
        if let Some(names) = self.names.get(dim).and_then(|n| n.as_ref()) {
            let i = (raw.round().max(1.0) as usize).min(names.len()) - 1;
            let tip = "Double-click to name this place on the axis, as the figure prints it. Drag the bubble on the figure to move it to another";
            return Cell::name(NameOf::Axis { axis: dim, index: i }, &names[i], (i + 1).to_string(), tip);
        }
        if let Some(format) = self.dates.get(dim).and_then(|d| d.as_ref()) {
            let c = Cell::text(date_text(raw, format, &MonthNames::ENGLISH)).target(target);
            return if derived { c.ink(Ink::Derived) } else { c };
        }
        let shown = s.display.get(row).and_then(|v| v.as_ref()).and_then(|v| v.get(dim)).copied().unwrap_or(raw);
        let supplied = s.supplied.get(row).is_some_and(|d| d.contains(&dim));
        let mut cell = Cell::text(value_text(fmt_value(shown), supplied)).target(target);
        if derived {
            return cell.ink(Ink::Derived).tip("Derived by the spline from your guide points - move an anchor to change it");
        }
        if self.editable && s.active {
            if self.greyed {
                return cell.tip(RELOAD);
            }
            cell.edit = Some(Edit::Value { at: ValueOf::Point { pixel, dim }, seed: edit_seed(raw) });
            return cell.tip(title("Double-click to edit - moves the point on the canvas", supplied));
        }
        cell
    }
}

/// A typed value says so on hover, and how to take it back.
pub(super) fn title(base: &'static str, supplied: bool) -> std::borrow::Cow<'static, str> {
    if supplied { format!("You entered this value - Ctrl+Z takes it back. {base}").into() } else { base.into() }
}
