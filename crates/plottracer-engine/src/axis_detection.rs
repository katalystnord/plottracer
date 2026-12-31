//! Rust port of `engine/axisDetection.ts`: which calibration points [Automatic axis detection] places from a read of
//! the figure's labels, and with which numbers.
//!
//! Every point that can be detected is placed, each on a labelled tick with the number printed there. The origin is
//! shared only when the corner where the axes meet is labelled on both axes; otherwise X1 and Y1 are two points,
//! each on its own first labelled tick, so no number is worked out from a scale. The outermost labelled ticks are
//! used, for the widest span.

use crate::data_area::DataArea;
use crate::label_calibration::{AxesFromLabels, AxisFromLabels, LabelPair};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointKey {
    X1,
    X2,
    Y1,
    Y2,
}

impl PointKey {
    pub fn as_str(self) -> &'static str {
        match self {
            PointKey::X1 => "x1",
            PointKey::X2 => "x2",
            PointKey::Y1 => "y1",
            PointKey::Y2 => "y2",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectedPoint {
    pub key: PointKey,
    pub px: f64,
    pub py: f64,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetectedCalibration {
    /// In walk order; only the points that could be read.
    pub points: Vec<DetectedPoint>,
    /// X1 and Y1 are one point, the labelled corner.
    pub shared_origin: bool,
    pub log_x: bool,
    pub log_y: bool,
}

/// Two points closer than this, in pixels, are the same tick: the corner, labelled on both axes.
const SAME_POINT_PX: f64 = 3.0;

fn log_of(a: &AxisFromLabels) -> bool {
    a.outcome.as_ref().is_ok_and(|r| r.log)
}

/// The first and last pair: along X from the left, along Y from the bottom (pixels grow downwards).
pub(crate) fn ends(a: &AxisFromLabels) -> Option<(LabelPair, LabelPair)> {
    if !a.ok() || a.pairs.len() < 2 {
        return None;
    }
    let mut sorted = a.pairs.clone();
    let along_x = a.axis == 'x';
    js::sort_by(&mut sorted, |p, q| if along_x { p.tick[0] - q.tick[0] } else { q.tick[1] - p.tick[1] });
    let last = sorted.len() - 1;
    Some((sorted[0].clone(), sorted[last].clone()))
}

/// The break of an axis and the two points past it, (px, py, value) each: the numbers furthest apart.
pub type BreakPoints = ((f64, f64), [(f64, f64, f64); 2]);

pub fn break_points(a: &AxisFromLabels) -> Option<BreakPoints> {
    let past = a.past.as_ref()?;
    let (p, q) = (past.pairs.first()?, past.pairs.last()?);
    Some(((past.at[0], past.at[1]), [(p.tick[0], p.tick[1], p.value), (q.tick[0], q.tick[1], q.value)]))
}

/// None when neither axis could be read: nothing to place, and the caller warns.
pub fn calibration_from_labels(read: &AxesFromLabels) -> Option<DetectedCalibration> {
    let x = ends(&read.x);
    let y = ends(&read.y);
    if x.is_none() && y.is_none() {
        return None;
    }
    let shared_origin = match (&x, &y) {
        (Some(x), Some(y)) => js::hypot2(x.0.tick[0] - y.0.tick[0], x.0.tick[1] - y.0.tick[1]) <= SAME_POINT_PX,
        _ => false,
    };
    let mut points = Vec::new();
    if let Some((a, b)) = &x {
        points.push(DetectedPoint { key: PointKey::X1, px: a.tick[0], py: a.tick[1], value: a.value });
        points.push(DetectedPoint { key: PointKey::X2, px: b.tick[0], py: b.tick[1], value: b.value });
    }
    if let Some((a, b)) = &y {
        // the shared corner is one pixel: Y1 sits exactly where X1 does
        let at = if shared_origin { x.as_ref().unwrap().0.tick } else { a.tick };
        points.push(DetectedPoint { key: PointKey::Y1, px: at[0], py: at[1], value: a.value });
        points.push(DetectedPoint { key: PointKey::Y2, px: b.tick[0], py: b.tick[1], value: b.value });
    }
    Some(DetectedCalibration { points, shared_origin, log_x: log_of(&read.x), log_y: log_of(&read.y) })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CategorySide {
    Bottom,
    Left,
}

fn along(b: &IBox, side: CategorySide) -> (f64, f64) {
    match side {
        CategorySide::Bottom => (b.x0, b.x1),
        CategorySide::Left => (b.y0, b.y1),
    }
}

/// The categories along a bar chart's category axis, from the boxes of the labels printed beside it: each label is
/// centered on its category, so the centers of the labels in the row nearest the axis are the categories' centers,
/// in order along the axis (upright: left to right; horizontal: bottom to top). Words of one label are joined first.
pub fn category_centres_from_labels(labels: &[IBox], frame: &DataArea, side: CategorySide) -> Vec<f64> {
    let Some((row, size)) = category_row(labels, frame, side) else { return Vec::new() };
    let mut runs: Vec<(f64, f64)> = row.iter().map(|b| along(b, side)).collect();
    js::sort_by(&mut runs, |a, b| a.0 - b.0);
    // words of one label: a gap smaller than half a label's size
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for r in runs {
        match merged.last_mut() {
            Some(last) if r.0 - last.1 < size / 2.0 => last.1 = js::max(last.1, r.1),
            _ => merged.push(r),
        }
    }
    let mut centres: Vec<f64> = merged.iter().map(|(a, b)| (a + b) / 2.0).collect();
    if side == CategorySide::Left {
        centres.reverse();
    }
    centres
}

/// How far a name may stand from its even place, as a part of the distance between two.
const EVEN: f64 = 0.12;
/// Names clear of each other whose middles are this even are printed level.
const LEVEL: f64 = 0.03;

/// Names beside a figure, one box each, where they are evenly spaced: the places of the first and the last along the
/// axis, and how many there are, those the detector missed between them counted too. A name is placed by its middle or,
/// printed at a slant, by the end nearest the axis. Close rows and slanted names are not joined for being near.
fn evenly_named(labels: &[IBox], frame: &DataArea, side: CategorySide) -> Option<(f64, f64, usize)> {
    let below = side == CategorySide::Bottom;
    let height = |b: &IBox| b.y1 - b.y0;
    let out = |b: &IBox| if below { b.y0 - (frame.y + frame.height) } else { frame.x - b.x1 };
    let (lo, hi) = if below { (frame.x, frame.x + frame.width) } else { (frame.y, frame.y + frame.height) };
    let along = |b: &IBox| if below { (b.x0, b.x1) } else { (b.y0, b.y1) };
    let area = |x0: f64, y0: f64, x1: f64, y1: f64| js::max(0.0, x1 - x0) * js::max(0.0, y1 - y0);
    // the detector can box one name twice
    let same = |a: &IBox, b: &IBox| {
        let both = area(js::max(a.x0, b.x0), js::max(a.y0, b.y0), js::min(a.x1, b.x1), js::min(a.y1, b.y1));
        both > 0.7 * (area(a.x0, a.y0, a.x1, a.y1) + area(b.x0, b.y0, b.x1, b.y1) - both)
    };
    let mut beside: Vec<&IBox> = Vec::new();
    for b in labels.iter().filter(|b| along(b).1 > lo && along(b).0 < hi && out(b) >= -height(b) / 4.0) {
        if !beside.iter().any(|k| same(k, b)) {
            beside.push(b);
        }
    }
    let nearest = js::min_of(beside.iter().map(|b| out(b)));
    let row: Vec<(f64, f64)> = beside.into_iter().filter(|b| out(b) - nearest <= height(b)).map(along).collect();
    if row.len() < 3 {
        return None;
    }
    let by: [fn(&(f64, f64)) -> f64; 3] = [|b| (b.0 + b.1) / 2.0, |b| b.1, |b| b.0];
    let [middles, far, near] = by.map(|at| {
        let mut p: Vec<f64> = row.iter().map(at).collect();
        js::sort_numbers(&mut p);
        let mut gaps: Vec<f64> = p.windows(2).map(|w| w[1] - w[0]).collect();
        js::sort_numbers(&mut gaps);
        let (first, last) = (p[0], p[p.len() - 1]);
        let nth = |step: f64, x: f64| ((x - first) / step).round();
        let steps = nth(gaps[gaps.len() / 2], last);
        let step = (last - first) / steps;
        let each = p.windows(2).all(|w| nth(step, w[1]) > nth(step, w[0]));
        let off = p.iter().map(|x| (x - first - step * nth(step, *x)).abs()).fold(0.0, f64::max) / step;
        (if each { off } else { f64::INFINITY }, first, last, steps)
    });
    let end = if far.0 <= near.0 { far } else { near };
    // the middles, unless an end is clearly more even; rows are never slanted
    let mut sides = row.clone();
    js::sort_by(&mut sides, |a, b| a.0 - b.0);
    let level = middles.0 <= LEVEL && sides.windows(2).all(|w| w[1].0 >= w[0].1);
    let (off, first, last, steps) = if below && !level && end.0 < middles.0 / 2.0 { end } else { middles };
    (off <= EVEN).then(|| if below { (first, last, steps as usize + 1) } else { (last, first, steps as usize + 1) })
}

/// The first and the last category and how many there are, from the names. Names that lie over each other, slanted or in
/// close rows, are one each where they are evenly spaced; else the words that stand near each other are one name.
fn named_categories(labels: &[IBox], frame: &DataArea, side: CategorySide) -> Option<(f64, f64, usize)> {
    let centres = category_centres_from_labels(labels, frame, side);
    let joined = || (centres.len() >= 2).then(|| (centres[0], centres[centres.len() - 1], centres.len()));
    match evenly_named(labels, frame, side) {
        // "Day 1", "Day 2": words in pairs, evenly spaced once they are joined; words of one name never lie over each other
        Some(each) if centres.len() < each.2 && centres.len() >= 3 && evenly_apart(&centres) && !lie_over(labels, frame, side) => joined(),
        Some(each) => Some(each),
        None => joined(),
    }
}

/// Whether names in the row lie over each other along the axis, as slanted ones do.
fn lie_over(labels: &[IBox], frame: &DataArea, side: CategorySide) -> bool {
    let Some((row, _)) = category_row(labels, frame, side) else { return false };
    let mut at: Vec<(f64, f64)> = row.iter().map(|b| along(b, side)).collect();
    js::sort_by(&mut at, |a, b| a.0 - b.0);
    at.windows(2).any(|w| w[1].0 < w[0].1)
}

fn evenly_apart(at: &[f64]) -> bool {
    let step = (at[at.len() - 1] - at[0]) / (at.len() - 1) as f64;
    at.iter().enumerate().all(|(i, x)| (x - at[0] - step * i as f64).abs() <= EVEN * step.abs())
}

/// The data area without what lies past the bars' foot, where names or a table were taken into it.
fn to_the_bars_foot(frame: &DataArea, bars: &[IBox], side: CategorySide) -> Option<DataArea> {
    let mut feet: Vec<f64> = bars.iter().map(|b| if side == CategorySide::Bottom { b.y1 } else { b.x0 }).collect();
    js::sort_numbers(&mut feet);
    let foot = *feet.get(feet.len() / 2)?;
    Some(match side {
        CategorySide::Bottom => DataArea { height: foot - frame.y, ..*frame },
        CategorySide::Left => DataArea { x: foot, width: frame.x + frame.width - foot, ..*frame },
    })
}

/// The categories as the bars themselves stand: each column of bars, or each group of them where narrow gaps and wide
/// ones take turns. None where they do not stand evenly.
fn categories_of_bars(bars: &[IBox], side: CategorySide) -> Option<(f64, f64, usize)> {
    let mut sides: Vec<(f64, f64)> = bars.iter().map(|b| along(b, side)).collect();
    js::sort_by(&mut sides, |a, b| a.0 - b.0);
    // the parts of a pile, and bars with others before them
    let mut columns: Vec<(f64, f64)> = Vec::new();
    for s in sides {
        match columns.last_mut() {
            Some(c) if c.1 - s.0 > (s.1 - s.0).min(c.1 - c.0) / 2.0 => c.1 = c.1.max(s.1),
            _ => columns.push(s),
        }
    }
    let gaps: Vec<f64> = columns.windows(2).map(|w| w[1].0 - w[0].1).collect();
    let widest = gaps.iter().copied().fold(0.0, f64::max);
    let mut widths: Vec<f64> = columns.iter().map(|c| c.1 - c.0).collect();
    js::sort_numbers(&mut widths);
    // bars of one group stand close
    if gaps.iter().any(|g| *g < widest / 2.0 && *g > widths[widths.len() / 2] / 2.0) {
        return None;
    }
    let mut groups: Vec<(f64, f64)> = Vec::new();
    for (i, c) in columns.iter().enumerate() {
        match groups.last_mut() {
            Some(g) if gaps[i - 1] < widest / 2.0 => g.1 = c.1,
            _ => groups.push(*c),
        }
    }
    let mut centres: Vec<f64> = groups.iter().map(|g| (g.0 + g.1) / 2.0).collect();
    if centres.len() < 2 || !evenly_apart(&centres) {
        return None;
    }
    if side == CategorySide::Left {
        centres.reverse();
    }
    Some((centres[0], centres[centres.len() - 1], centres.len()))
}

/// The labels in the row nearest the category axis, and the labels' size (their median height): without an axis
/// title further out or the value axis's numbers.
fn category_row(labels: &[IBox], frame: &DataArea, side: CategorySide) -> Option<(Vec<IBox>, f64)> {
    let (lo, hi) = match side {
        CategorySide::Bottom => (frame.x, frame.x + frame.width),
        CategorySide::Left => (frame.y, frame.y + frame.height),
    };
    let span = hi - lo;
    let out = |b: &IBox| match side {
        CategorySide::Bottom => b.y0 - (frame.y + frame.height),
        CategorySide::Left => frame.x - b.x1,
    };
    // a label's height is its font size whichever side it is on
    let height = |b: &IBox| b.y1 - b.y0;
    let centre = |b: &IBox| {
        let (a, c) = along(b, side);
        (a + c) / 2.0
    };
    let beside: Vec<IBox> = labels
        .iter()
        .copied()
        .filter(|b| {
            let c = centre(b);
            c >= lo - 0.02 * span && c <= hi + 0.02 * span && out(b) >= -height(b) / 4.0
        })
        .collect();
    if beside.is_empty() {
        return None;
    }
    let mut sizes: Vec<f64> = beside.iter().map(height).collect();
    js::sort_numbers(&mut sizes);
    let size = sizes[sizes.len() / 2];
    let nearest = js::min_of(beside.iter().map(out));
    Some((beside.into_iter().filter(|b| out(b) <= nearest + 0.75 * size).collect(), size))
}

/// The box round the row of category labels, with a margin of a quarter of a label's height: where the categories'
/// names are read from after Calibrate. None when no label stands beside the axis.
pub fn category_label_row(labels: &[IBox], frame: &DataArea, side: CategorySide) -> Option<DataArea> {
    let (row, size) = category_row(labels, frame, side)?;
    let m = size / 4.0;
    let x0 = js::min_of(row.iter().map(|b| b.x0)) - m;
    let y0 = js::min_of(row.iter().map(|b| b.y0)) - m;
    let x1 = js::max_of(row.iter().map(|b| b.x1)) + m;
    let y1 = js::max_of(row.iter().map(|b| b.y1)) + m;
    // the margin stops at other print, such as the first number of the value axis
    let mut b = IBox { x0, y0, x1, y1 };
    for o in labels.iter().filter(|o| !row.contains(o) && o.x0 < x1 && o.x1 > x0 && o.y0 < y1 && o.y1 > y0) {
        if o.y1 <= y0 + 2.0 * m {
            b.y0 = js::max(b.y0, js::min(o.y1, y0 + m));
        } else if o.y0 >= y1 - 2.0 * m {
            b.y1 = js::min(b.y1, js::max(o.y0, y1 - m));
        } else if o.x1 <= x0 + 2.0 * m {
            b.x0 = js::max(b.x0, js::min(o.x1, x0 + m));
        } else if o.x0 >= x1 - 2.0 * m {
            b.x1 = js::min(b.x1, js::max(o.x0, x1 - m));
        }
    }
    let IBox { x0, y0, x1, y1 } = b;
    Some(DataArea { x: x0, y: y0, width: x1 - x0, height: y1 - y0 })
}

/// The names along one axis of a figure: where the first and the last stand, and how many there are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectedNames {
    pub first: (f64, f64),
    pub last: (f64, f64),
    pub count: usize,
}

/// Which axes have names in place of numbers, X and then Y: print beside the axis that makes no scale. A number among
/// many names is a name (LY-441), or a misread one.
pub fn names_beside_axes(read: &AxesFromLabels) -> [Option<DetectedNames>; 2] {
    let (Some(frame), labels) = (read.data_area, read.tick_labels.clone().unwrap_or_default()) else { return [None, None] };
    let one = |a: &AxisFromLabels, side: CategorySide| {
        let centres = category_centres_from_labels(&labels, &frame, side);
        let at = |c: f64| if side == CategorySide::Left { (frame.x, c) } else { (c, frame.y + frame.height) };
        let even = evenly_named(&labels, &frame, side).filter(|(.., count)| !a.ok() && a.pairs.len() * 3 <= *count);
        if let Some((first, last, count)) = even {
            return Some(DetectedNames { first: at(first), last: at(last), count });
        }
        if a.ok() || centres.len() < 2 || a.pairs.len() * 3 > centres.len() {
            return None;
        }
        // a label the detector missed leaves a gap, which the spacing still counts
        let mut gaps: Vec<f64> = centres.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        js::sort_numbers(&mut gaps);
        let step = gaps[gaps.len() / 2];
        let count = 1 + gaps.iter().map(|g| (g / step).round().max(1.0) as usize).sum::<usize>();
        Some(DetectedNames { first: at(centres[0]), last: at(centres[centres.len() - 1]), count })
    };
    [one(&read.x, CategorySide::Bottom), one(&read.y, CategorySide::Left)]
}

/// The two points an axis of numbers is calibrated by: (px, py, value) each.
pub fn axis_ends(a: &AxisFromLabels) -> Option<((f64, f64, f64), (f64, f64, f64))> {
    let (p, q) = ends(a)?;
    Some(((p.tick[0], p.tick[1], p.value), (q.tick[0], q.tick[1], q.value)))
}

/// Cat 1 and Cat n on the first and last category's tick marks, the count, and the box round the row of names: None
/// where the bars said where the categories are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectedCategories {
    pub first: (f64, f64),
    pub last: (f64, f64),
    pub count: usize,
    pub names: Option<DataArea>,
}

/// What [Automatic axis detection] places on a bar-family figure.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectedBarCalibration {
    /// The value axis's two points: (px, py, value).
    pub value: Vec<(f64, f64, f64)>,
    /// None when fewer than two categories were found.
    pub categories: Option<DetectedCategories>,
    pub log: bool,
    /// The numbers were read along the axis the categories should run on, and none along the value axis: the bars
    /// look to run the other way from the Horizontal bars option, so nothing was placed.
    pub other_way_round: bool,
}

/// None when neither axis could be read: nothing to place, and the caller warns.
pub fn bar_calibration_from_labels(read: &AxesFromLabels, category_labels: &[IBox], frame: Option<&DataArea>, horizontal: bool) -> Option<DetectedBarCalibration> {
    let (value_axis, category_axis) = if horizontal { (&read.x, &read.y) } else { (&read.y, &read.x) };
    if category_axis.ok() && !value_axis.ok() {
        return Some(DetectedBarCalibration { value: Vec::new(), categories: None, log: false, other_way_round: true });
    }
    let value: Vec<(f64, f64, f64)> = match ends(value_axis) {
        Some((a, b)) => vec![(a.tick[0], a.tick[1], a.value), (b.tick[0], b.tick[1], b.value)],
        None => Vec::new(),
    };
    let mut categories = None;
    if let Some(frame) = frame {
        let side = if horizontal { CategorySide::Left } else { CategorySide::Bottom };
        let at = |c: f64| if horizontal { (frame.x, c) } else { (c, frame.y + frame.height) };
        let named = |frame: &DataArea| {
            let (first, last, count) = named_categories(category_labels, frame, side)?;
            Some(DetectedCategories { first: at(first), last: at(last), count, names: Some(category_label_row(category_labels, frame, side)?) })
        };
        categories = named(frame).or_else(|| named(&to_the_bars_foot(frame, &read.bars, side)?)).or_else(|| {
            let (first, last, count) = categories_of_bars(&read.bars, side)?;
            Some(DetectedCategories { first: at(first), last: at(last), count, names: None })
        });
    }
    if value.is_empty() && categories.is_none() {
        return None;
    }
    Some(DetectedBarCalibration { value, categories, log: log_of(value_axis), other_way_round: false })
}
