//! Export at common X values: one X column, and beside it the Y of every series there. What was recorded are the
//! points; between two of them Y is read off the straight line that joins them in the picture (so along a log axis'
//! own scale), and past a series' ends there is none. The answer is a table of its own, never mixed into the record.

use crate::csv_export::{ExportRow, PointRole, SeriesForCsv};
use crate::table_formats::{Cell, TableSection};
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::dataset::{PixelMetadata, PixelPoint};
use plottracer_core::model::date_conversion::{date_text, MonthNames};
use plottracer_core::model::export_precision::{PixelReadableAxes, PrecisionMode};
use plottracer_core::model::export_values::{value_at_pixel, ExportValue};
use plottracer_core::model::plot_data_axes::AnyAxes;

/// Which X values an export's rows stand at.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum XValues {
    /// Every series at its own, as recorded.
    #[default]
    Recorded,
    /// Those of every exported series together.
    EverySeries,
    /// Those of this series.
    Series(usize),
    /// The multiples of a step; on a log axis so many a decade, on a date axis every so many days from the first.
    Step(f64),
}

/// More rows than this is a slip of the hand, not a table.
const MOST_ROWS: f64 = 100_000.0;
const DAY_MS: f64 = 86_400_000.0;

pub struct CommonX {
    /// The exported series that have a Y at an X, each with a row at every X.
    pub series: Vec<SeriesForCsv>,
    /// The names of those that go back in X and so have several.
    pub left_out: Vec<String>,
    /// The graphs of the figure whose X axis is another one, or that have none: they are not in this table.
    pub apart: Vec<String>,
}

/// The X axis as a place along it: pixels along it from data, straight whatever its scale.
struct Along {
    log: bool,
    sign: f64,
    per_px: f64,
}

impl Along {
    fn of(axes: &XYAxes) -> Along {
        let mut a = Along { log: axes.is_log_x(), sign: if axes.x_log_is_negative() { -1.0 } else { 1.0 }, per_px: 1.0 };
        let at = |x, y| a.scaled(axes.pixel_to_data(x, y).first().copied().unwrap_or(f64::NAN));
        let o = at(0.0, 0.0);
        a.per_px = (at(1.0, 0.0) - o).hypot(at(0.0, 1.0) - o);
        a
    }
    fn scaled(&self, x: f64) -> f64 {
        if self.log { (x * self.sign).log10() } else { x }
    }
    fn unscaled(&self, s: f64) -> f64 {
        if self.log { self.sign * 10f64.powf(s) } else { s }
    }
    fn place(&self, x: f64) -> f64 {
        self.scaled(x) / self.per_px
    }
}

/// A recorded point and its place along the X axis.
#[derive(Clone, Copy)]
struct At {
    along: f64,
    px: f64,
    py: f64,
}

/// The points from low X to high, or None for a line that goes back in X. Points merely clicked in another order are
/// put in order: that makes the line through them shorter, while it makes a loop longer.
fn as_function(points: &[At]) -> Option<Vec<At>> {
    fn forward<'a>(mut p: impl Iterator<Item = &'a At>) -> bool {
        let mut far = f64::NEG_INFINITY;
        p.all(|a| {
            let on = a.along >= far - 1.0;
            far = far.max(a.along);
            on
        })
    }
    let length = |p: &[At]| p.windows(2).map(|w| (w[1].px - w[0].px).hypot(w[1].py - w[0].py)).sum::<f64>();
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a.along.total_cmp(&b.along));
    (forward(points.iter()) || forward(points.iter().rev()) || length(&sorted) <= length(points)).then_some(sorted)
}

/// The pixel a series has at a place along X, and whether it is one of its own points.
fn pixel_at(points: &[At], along: f64) -> Option<(f64, f64, bool)> {
    let i = points.partition_point(|p| p.along < along);
    let near = [i.checked_sub(1), Some(i)].into_iter().flatten().filter_map(|k| points.get(k)).min_by(|a, b| (a.along - along).abs().total_cmp(&(b.along - along).abs()))?;
    if (near.along - along).abs() <= 0.5 {
        return Some((near.px, near.py, true));
    }
    let (a, b) = (points.get(i.checked_sub(1)?)?, points.get(i)?);
    let t = (along - a.along) / (b.along - a.along);
    Some((a.px + t * (b.px - a.px), a.py + t * (b.py - a.py), false))
}

/// A number without the dust of its arithmetic: 0.30000000000000004 is 0.3.
fn clean(v: f64) -> f64 {
    format!("{v:.12e}").parse().unwrap_or(v)
}

/// A step that gives about ten rows or more over the figure's X axis, of the kind people use: 1, 2 or 5 times ten to
/// some power; one a decade on a log axis.
pub fn usual_step(axes: &XYAxes, low: f64, high: f64) -> f64 {
    if axes.is_log_x() {
        return 1.0;
    }
    let span = (high - low).abs() / if axes.is_date(0) { DAY_MS } else { 1.0 };
    if !(span > 0.0 && span.is_finite()) {
        return 1.0;
    }
    let ten = 10f64.powf((span / 10.0).log10().floor());
    clean([5.0, 2.0, 1.0].into_iter().map(|k| k * ten).find(|s| span / s >= 10.0).unwrap_or(ten))
}

/// The exported series of one graph, as recorded, and the axes they are read on.
pub struct OnAxes<'a> {
    pub axes: &'a XYAxes,
    pub rows: Vec<SeriesForCsv>,
}

/// Whether two graphs of a figure have one X axis: it reads the same, within half a pixel, wherever the second has a
/// point.
pub fn same_x_axis(a: &XYAxes, b: &OnAxes) -> bool {
    let (one, two) = (Along::of(a), Along::of(b.axes));
    let x = |axes: &XYAxes, r: &ExportRow| axes.pixel_to_data(r.px, r.py).first().copied().unwrap_or(f64::NAN);
    one.log == two.log && a.is_date(0) == b.axes.is_date(0) && b.rows.iter().flat_map(|s| &s.rows).all(|r| (one.place(x(a, r)) - one.place(x(b.axes, r))).abs() <= 0.5)
}

/// `graphs`: those with one X axis. `wanted` names a series by its place among all of theirs.
pub fn at_common_x(graphs: &[OnAxes], wanted: XValues, precision: PrecisionMode) -> Result<CommonX, String> {
    let Some(axes) = graphs.first().map(|g| g.axes) else { return Err("There are no points to export yet.".into()) };
    let any: Vec<AnyAxes> = graphs.iter().map(|g| AnyAxes::XY(g.axes.clone())).collect();
    let rows: Vec<(usize, &SeriesForCsv)> = graphs.iter().enumerate().flat_map(|(g, o)| o.rows.iter().map(move |s| (g, s))).collect();
    let scale = Along::of(axes);
    let place = |r: &ExportRow| {
        let along = scale.place(axes.pixel_to_data(r.px, r.py).first().copied().unwrap_or(f64::NAN));
        along.is_finite().then_some(At { along, px: r.px, py: r.py })
    };
    let points: Vec<Vec<At>> = rows.iter().map(|(_, s)| s.rows.iter().filter_map(place).collect()).collect();
    let (mut lines, mut left_out) = (Vec::new(), Vec::new());
    for ((g, s), p) in rows.iter().zip(&points).filter(|(_, p)| !p.is_empty()) {
        match as_function(p) {
            Some(f) => lines.push(((*g, *s), f)),
            None => left_out.push(s.name.clone()),
        }
    }
    if lines.is_empty() {
        return Err(if left_out.is_empty() { "There are no points to export yet.".into() } else { format!("{} in X, so there is no single Y at an X. Export the points as recorded.", go_back(&left_out)) });
    }
    // where the rows stand: a place along X, and its value when it is not to be read off the figure
    let stops: Vec<(f64, Option<f64>)> = match wanted {
        XValues::Step(step) => {
            if !(step > 0.0 && step.is_finite()) {
                return Err("The step between X values has to be a number above 0.".into());
            }
            // a log axis' step is so many a decade
            let step = if scale.log { 1.0 / step } else if axes.is_date(0) { step * DAY_MS } else { step };
            // days are counted from the first midnight, not from 1970
            let low_x = lines.iter().map(|(_, p)| p[0].along - 0.5).fold(f64::INFINITY, f64::min) * scale.per_px;
            let from = if axes.is_date(0) { (low_x / DAY_MS).ceil() * DAY_MS } else { 0.0 };
            let low = (low_x - from) / step;
            let high = (lines.iter().map(|(_, p)| p[p.len() - 1].along + 0.5).fold(f64::NEG_INFINITY, f64::max) * scale.per_px - from) / step;
            let (first, last) = (low.ceil(), high.floor());
            if last - first >= MOST_ROWS {
                return Err("That step makes more than 100,000 rows. Choose a wider one.".into());
            }
            if last < first {
                return Err("No multiple of that step lies within the points. Choose a smaller one.".into());
            }
            (0..=(last - first) as usize).map(|k| from + (first + k as f64) * step).map(|s| (s / scale.per_px, Some(clean(scale.unscaled(s))))).collect()
        }
        _ => {
            let mut all: Vec<f64> = match wanted {
                XValues::Series(i) => points.get(i).into_iter().flatten().map(|p| p.along).collect(),
                _ => lines.iter().flat_map(|(_, p)| p.iter().map(|p| p.along)).collect(),
            };
            all.sort_by(f64::total_cmp);
            // within half a pixel is one and the same X
            let mut stops: Vec<f64> = Vec::new();
            for a in all {
                if stops.last().is_none_or(|l| a - l > 0.5) {
                    stops.push(a);
                }
            }
            stops.into_iter().map(|a| (a, None)).collect()
        }
    };
    if stops.is_empty() {
        return Err("The series whose X values were asked for has no points.".into());
    }
    let (ox, oy) = (lines[0].1[0].px, lines[0].1[0].py);
    let y_there = axes.pixel_to_data(ox, oy).get(1).copied().unwrap_or(f64::NAN);
    let read = |g: usize, px: f64, py: f64, d: usize| value_at_pixel(&any[g], &PixelPoint { x: px, y: py, metadata: PixelMetadata::default() }, precision, &MonthNames::ENGLISH).into_iter().nth(d).unwrap_or(ExportValue::Null);
    let xs: Vec<ExportValue> = stops
        .iter()
        .map(|&(along, value)| match value {
            Some(v) => match axes.typed_date_format(0).filter(|_| axes.is_date(0)) {
                Some(f) => ExportValue::Text(date_text(v, &f, &MonthNames::ENGLISH)),
                None => ExportValue::Num(v),
            },
            None => {
                let (px, py) = axes.data_to_pixel(scale.unscaled(along * scale.per_px), y_there);
                read(0, px, py, 0)
            }
        })
        .collect();
    let series = lines
        .into_iter()
        .map(|((g, s), line)| SeriesForCsv {
            name: s.name.clone(),
            relation: s.relation.clone(),
            rows: stops
                .iter()
                .zip(&xs)
                .map(|(&(along, _), x)| match pixel_at(&line, along) {
                    Some((px, py, own)) => ExportRow { px, py, values: vec![x.clone(), read(g, px, py, 1)], role: (!own).then_some(PointRole::Interpolated), supplied: None },
                    None => ExportRow { px: f64::NAN, py: f64::NAN, values: vec![x.clone(), ExportValue::Null], role: None, supplied: None },
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    Ok(CommonX { series, left_out, apart: Vec::new() })
}

/// Why some graphs of the figure are not in the table; None when all are.
pub fn apart_note(c: &CommonX) -> Option<String> {
    let quoted: Vec<String> = c.apart.iter().map(|n| format!("\u{201c}{n}\u{201d}")).collect();
    let (last, rest) = quoted.split_last()?;
    Some(if rest.is_empty() { format!("{last} does not have this X axis, so it is not in this table.") } else { format!("{} and {last} do not have this X axis, so they are not in this table.", rest.join(", ")) })
}

/// "“Loop” goes back", "“A” and “B” go back".
pub fn go_back(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("\u{201c}{n}\u{201d}")).collect();
    match quoted.split_last() {
        Some((one, [])) => format!("{one} goes back"),
        Some((last, rest)) => format!("{} and {last} go back", rest.join(", ")),
        None => String::new(),
    }
}

/// X once, then a column for each series.
pub fn common_x_section(c: &CommonX, fields: &[String]) -> TableSection {
    let field = |i: usize, or: &str| fields.get(i).cloned().unwrap_or_else(|| or.into());
    let mut header = vec![Cell::Text(field(0, "X"))];
    header.extend(c.series.iter().map(|s| Cell::Text(format!("{} {}", crate::csv_export::series_column_prefix(s), field(1, "Y")))));
    let cell = |v: Option<&ExportValue>| crate::csv_export::export_cell(v);
    let rows = (0..c.series.first().map_or(0, |s| s.rows.len()))
        .map(|i| std::iter::once(cell(c.series[0].rows[i].values.first())).chain(c.series.iter().map(|s| cell(s.rows[i].values.get(1)))).collect())
        .collect();
    TableSection { title: None, header, rows }
}
