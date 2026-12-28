//! [Automatic axis detection] on a heatmap: its corners, its axes' kinds, its counts and its color key, each off the
//! figure. New in the Rust app. What is found goes into the calibration's own steps, as clicks and typed values would.
//!
//! The key's strip is found FROM ITS LABELS: the numbers stand in a row along it, so the strip is the nearest band of
//! lines beside that row which run through the same changing colors. The labels then give its values as they give an
//! axis's (labels lead).

use crate::axis_detection::{category_centres_from_labels, ends, CategorySide};
use crate::data_area::DataArea;
use crate::drawing_placement::PlacedText;
use crate::heatmap_refusals::strip_refusal_sentence;
use crate::label_calibration::{read_axes_as_printed, read_axes_from_labels, AxesFromLabels, AxisFromLabels, NO_ONE_SCALE};
use crate::picture_axes::{crop_texts, crops_of, ink_box, median, scale_of, stroke, CropRead, Detection, LabelCrop, Picture, DETECTION_AT};
use crate::printed_power::powers_in_line;
use plottracer_core::algorithms::color_bands::bands_of;
use plottracer_core::algorithms::color_bar::{color_distance, check_strip_samples, medoid_color, sample_any_color_bar, strip_from_corners, ColorBarRefusal, Point2D, MIN_RAMP_SPREAD};
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::find_lines::from_drawing::PlacedDrawing;
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::grid_detect::{detect_dividers, propose_all_dividers, DetectDividersOptions, PlotBox, ScanAxis};
use plottracer_core::model::export_precision::round_to_resolution;

/// A color key as read: two opposite corners of its strip, and two of its printed values where they stand on it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeyFromLabels {
    pub corners: [(f64, f64); 2],
    /// (px, py, value)
    pub values: [(f64, f64, f64); 2],
    pub log: bool,
    /// On a key drawn in bands, the numbers printed at the edges of its bands: where along the key, and the number.
    pub edges: Vec<(f64, f64)>,
}

fn is_key_label(cls: &str) -> bool {
    cls == "key_tick_label"
}

/// The same detections with a color key's numbers named as such. The detector takes those of a key beside another one, as
/// on a bubble chart, for a legend's: they are a color key's when they stand beside a strip of changing color.
pub fn with_key_labels(dets: &[Detection], src: Picture) -> Vec<Detection> {
    let mut dets = dets.to_vec();
    if dets.iter().filter(|d| is_key_label(&d.cls) && d.score >= DETECTION_AT).count() >= 2 {
        return dets;
    }
    let legend: Vec<(usize, IBox)> = (0..dets.len())
        .filter(|&i| dets[i].cls == "legend_label" && dets[i].score >= DETECTION_AT)
        .map(|i| (i, ink_box(src.data, src.width, src.height, &dets[i].r#box)))
        .collect();
    for across in [false, true] {
        let along = |b: &IBox| if across { middle(b).0 } else { middle(b).1 };
        let mut line = legend.clone();
        line.sort_by(|a, b| along(&a.1).total_cmp(&along(&b.1)));
        for two in line.windows(2) {
            let pair = [two[0].1, two[1].1];
            if label_row(&pair).1 != across {
                continue;
            }
            let Ok(strip) = find_strip(src, &pair, across) else { continue };
            let (from, to) = if across { (strip.x0, strip.x1) } else { (strip.y0, strip.y1) };
            // the outermost numbers stand at the strip's very ends
            let at_strip = |b: &IBox| {
                let half = if across { b.x1 - b.x0 } else { b.y1 - b.y0 } / 2.0;
                along(b) >= from - half && along(b) <= to + half
            };
            let row = |b: &IBox| label_row(&[pair[0], *b]) .0.len() == 2 && label_row(&[pair[0], *b]).1 == across;
            for (i, b) in &line {
                if *b == pair[0] || at_strip(b) && row(b) {
                    dets[*i].cls = "key_tick_label".into();
                }
            }
            return dets;
        }
    }
    dets
}

/// The key's label crops to read, in the order `key_from_labels` expects their reads.
pub fn key_crops(dets: &[Detection], width: f64, height: f64) -> Vec<LabelCrop> {
    crops_of(dets, width, height, is_key_label)
}

/// The color key beside its printed values. None when the figure shows no key labels at all; a sentence when it does
/// and the key could still not be read.
pub fn key_from_labels(dets: &[Detection], crops: &[LabelCrop], reads: &[Vec<CropRead>], src: Picture) -> Option<Result<KeyFromLabels, String>> {
    let boxes: Vec<IBox> = dets.iter().filter(|d| is_key_label(&d.cls) && d.score >= DETECTION_AT).map(|d| ink_box(src.data, src.width, src.height, &d.r#box)).collect();
    if boxes.len() < 2 {
        return None;
    }
    let (row, across) = label_row(&boxes);
    let strip = match find_strip(src, &row, across) {
        Ok(s) => s,
        Err(why) => return Some(Err(why.into())),
    };
    let texts: Vec<PlacedText> = crop_texts(crops, reads)
        .into_iter()
        .map(|t| {
            let b = ink_box(src.data, src.width, src.height, &t.r#box);
            PlacedText { size: b.y1 - b.y0, r#box: b, ..t }
        })
        .collect();
    let texts = powers_in_line(texts);
    let heights: Vec<f64> = texts.iter().map(|t| t.size).collect();
    let px_per_pt = if heights.is_empty() { 1.2 } else { median(&heights) / 9.0 };
    let h = 2.0 * px_per_pt;
    let shapes = texts
        .iter()
        .map(|t| {
            let (cx, cy) = middle(&t.r#box);
            // on the strip's edge facing the labels
            if across {
                let edge = if cy > strip.y1 { strip.y1 } else { strip.y0 };
                stroke([cx, edge - h], [cx, edge + h])
            } else {
                let edge = if cx > strip.x1 { strip.x1 } else { strip.x0 };
                stroke([edge - h, cy], [edge + h, cy])
            }
        })
        .collect();
    let drawing = PlacedDrawing { shapes, text: texts.iter().map(|t| t.r#box).collect(), px_per_pt };
    let along = |read: AxesFromLabels| if across { read.x } else { read.y };
    // the bands of a key may be of any worth, so a number that does not go on evenly from its neighbors is no misread
    let printed = along(read_axes_as_printed(&drawing, &texts, src.width as f64, src.height as f64));
    let edges = printed_edges(src, &strip, &printed, across);
    let axis = if edges.is_empty() { along(read_axes_from_labels(&drawing, &texts, src.width as f64, src.height as f64)) } else { printed };
    let axis = &axis;
    // bands of unequal worth fit no one scale: the numbers at their edges are the key's then
    let by_edges = || {
        if axis.outcome.as_ref().is_err_and(|why| why != NO_ONE_SCALE) {
            return None;
        }
        let mut p: Vec<_> = axis.pairs.clone();
        p.sort_by(|a, b| if across { a.tick[0].total_cmp(&b.tick[0]) } else { b.tick[1].total_cmp(&a.tick[1]) });
        (edges.len() >= 2 && edges.len() == p.len()).then(|| (p[0].clone(), p[p.len() - 1].clone()))
    };
    let Some((a, b)) = ends(axis).or_else(by_edges) else { return Some(Err("The numbers along the color key could not be read.".into())) };
    let (mx, my) = middle(&strip);
    let on = |tick: [f64; 2]| if across { (tick[0], my) } else { (mx, tick[1]) };
    let at = |p: &crate::label_calibration::LabelPair| {
        let (x, y) = on(p.tick);
        (x, y, p.value)
    };
    Some(Ok(KeyFromLabels {
        corners: [(strip.x0, strip.y1), (strip.x1, strip.y0)],
        values: [at(&a), at(&b)],
        log: axis.outcome.as_ref().is_ok_and(|r| r.log),
        edges,
    }))
}

/// How far a number may stand from the edge it is printed at, as a part of the narrowest band, and in pixels.
const AT_EDGE: (f64, f64) = (0.15, 2.0);

/// The numbers printed at the edges of a banded key's bands; none for a ramp, or where they do not run in order.
fn printed_edges(src: Picture, strip: &IBox, axis: &AxisFromLabels, across: bool) -> Vec<(f64, f64)> {
    let corner = |x: f64, y: f64| Point2D { x: x.min(src.width as f64 - 1.0), y: y.min(src.height as f64 - 1.0) };
    let Some((from, to, thickness)) = strip_from_corners(corner(strip.x0, strip.y0), corner(strip.x1, strip.y1)) else { return Vec::new() };
    let Ok(sampled) = sample_any_color_bar(src.data, src.width, src.height, from, to, Some(thickness)) else { return Vec::new() };
    let Some(bands) = bands_of(&sampled.samples) else { return Vec::new() };
    let long = if across { to.x - from.x } else { to.y - from.y };
    let near = bands.iter().map(|b| b.to - b.from).fold(f64::INFINITY, f64::min).mul_add(AT_EDGE.0, 0.0).max(AT_EDGE.1 / long.abs());
    let mut found: Vec<(f64, f64)> = Vec::new();
    for t in bands.first().map(|b| b.from).into_iter().chain(bands.iter().map(|b| b.to)) {
        let away = |p: &crate::label_calibration::LabelPair| ((if across { p.tick[0] - from.x } else { p.tick[1] - from.y }) / long - t).abs();
        if let Some(p) = axis.pairs.iter().min_by(|a, b| away(a).total_cmp(&away(b))).filter(|p| away(p) <= near) {
            found.push((t, p.value));
        }
    }
    let up = found.windows(2).all(|w| w[1].1 > w[0].1) || found.windows(2).all(|w| w[1].1 < w[0].1);
    if up { found } else { Vec::new() }
}

fn middle(b: &IBox) -> (f64, f64) {
    ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0)
}

/// The labels of one key, and whether they run across: the longest line of labels, a stray one beside it left out.
fn label_row(boxes: &[IBox]) -> (Vec<IBox>, bool) {
    let hs: Vec<f64> = boxes.iter().map(|b| b.y1 - b.y0).collect();
    let near = median(&hs).max(4.0);
    let line = |across: bool| -> Vec<IBox> {
        boxes
            .iter()
            .map(|one| {
                // labels up a side share an edge, not a middle: "0" and "-0.25" are not equally wide
                let with = |b: &IBox| {
                    if across { (middle(b).1 - middle(one).1).abs() < near } else { (b.x0 - one.x0).abs() < near || (b.x1 - one.x1).abs() < near }
                };
                boxes.iter().copied().filter(with).collect::<Vec<_>>()
            })
            .max_by_key(Vec::len)
            .unwrap_or_default()
    };
    let (x, y) = (line(true), line(false));
    if x.len() >= y.len() { (x, true) } else { (y, false) }
}

/// Colors compared along each line.
const SAMPLES: usize = 48;
/// Two neighboring lines belong to one strip when three quarters of their colors agree to within this (a JPEG's own
/// noise; a tick drawn into the strip touches few of them).
const SAME_LINE: f64 = 14.0;
/// A strip is at least this thick, px.
const THINNEST: usize = 3;
/// A step along the strip larger than this leaves it: its frame, or the paper.
const LEAVES: f64 = 30.0;

/// A strip's frame is at most this thick, px.
const FRAME: i64 = 5;

/// The figure's paper: the color its corners agree on.
fn paper_of(src: Picture) -> Rgb {
    let (r, b) = (src.width.saturating_sub(2), src.height.saturating_sub(2));
    let corners = [(1, 1), (r, 1), (1, b), (r, b)].map(|(x, y)| {
        let i = (y.min(src.height - 1) * src.width + x.min(src.width - 1)) * 4;
        [src.data[i] as f64, src.data[i + 1] as f64, src.data[i + 2] as f64]
    });
    medoid_color(&corners).unwrap_or([255.0; 3])
}

/// The strip beside a row of labels: the nearest run of like lines whose colors make a ramp.
fn find_strip(src: Picture, row: &[IBox], across: bool) -> Result<IBox, &'static str> {
    const NONE: &str = "The color key\u{2019}s strip was not found beside its numbers.";
    let (w, h) = (src.width as i64, src.height as i64);
    let pixel = |x: i64, y: i64| -> Option<Rgb> {
        (x >= 0 && y >= 0 && x < w && y < h).then(|| {
            let i = ((y * w + x) * 4) as usize;
            [src.data[i] as f64, src.data[i + 1] as f64, src.data[i + 2] as f64]
        })
    };
    let along = |b: &IBox| if across { middle(b).0 } else { middle(b).1 };
    let first = js::min_of(row.iter().map(along));
    let last = js::max_of(row.iter().map(along));
    // clear of the strip's ends, where the outermost labels often stand
    let inset = js::max(3.0, 0.02 * (last - first));
    let (a, b) = (first + inset, last - inset);
    if !(b - a >= 8.0) {
        return Err(NONE);
    }
    let line = |at: i64| -> Option<Vec<Rgb>> {
        (0..SAMPLES)
            .map(|k| {
                let t = (a + (b - a) * k as f64 / (SAMPLES - 1) as f64).round() as i64;
                if across { pixel(t, at) } else { pixel(at, t) }
            })
            .collect()
    };
    let alike = |p: &[Rgb], q: &[Rgb]| {
        let mut d: Vec<f64> = p.iter().zip(q).map(|(&p, &q)| color_distance(p, q)).collect();
        d.sort_by(f64::total_cmp);
        d[d.len() * 3 / 4] <= SAME_LINE
    };
    let paper = paper_of(src);
    let changing = |p: &[Rgb]| {
        // a line of print, or of the figure's paper, is mostly paper
        if p.iter().filter(|&&c| color_distance(c, paper) < SAME_LINE).count() * 2 > p.len() {
            return false;
        }
        let span = |c: usize| p.iter().map(|v| v[c]).fold(f64::MIN, f64::max) - p.iter().map(|v| v[c]).fold(f64::MAX, f64::min);
        (span(0).powi(2) + span(1).powi(2) + span(2).powi(2)).sqrt() >= MIN_RAMP_SPREAD
    };
    let (near, far) = if across {
        (js::min_of(row.iter().map(|b| b.y0)), js::max_of(row.iter().map(|b| b.y1)))
    } else {
        (js::min_of(row.iter().map(|b| b.x0)), js::max_of(row.iter().map(|b| b.x1)))
    };
    let mut best: Option<(i64, IBox)> = None;
    let mut banded = false;
    for (start, step) in [(near.floor() as i64 - 1, -1i64), (far.ceil() as i64, 1)] {
        let mut run: Vec<i64> = Vec::new();
        let mut was: Option<Vec<Rgb>> = None;
        let mut at = start;
        loop {
            let now = line(at);
            let goes_on = match (&was, &now) {
                (Some(p), Some(q)) => changing(q) && alike(p, q),
                _ => false,
            };
            if !goes_on {
                if run.len() >= THINNEST {
                    match strip_of(src, &pixel, &run, (a, b), across) {
                        Ok(found) => {
                            let away = (run[0] - start).abs();
                            if best.as_ref().is_none_or(|b| away < b.0) {
                                best = Some((away, found));
                            }
                            break;
                        }
                        Err(ColorBarRefusal::Discrete) => banded = true,
                        Err(_) => {}
                    }
                }
                run.clear();
            }
            let Some(now) = now else { break };
            if changing(&now) {
                run.push(at);
            }
            was = Some(now);
            at += step;
        }
    }
    match best {
        Some((_, strip)) => Ok(strip),
        None if banded => Err(strip_refusal_sentence(ColorBarRefusal::Discrete)),
        None => Err(NONE),
    }
}

/// The run of like lines as a box: followed along to where its colors stop, and judged by the key's own reader.
fn strip_of(src: Picture, pixel: &dyn Fn(i64, i64) -> Option<Rgb>, run: &[i64], (a, b): (f64, f64), across: bool) -> Result<IBox, ColorBarRefusal> {
    let (lo, hi) = (*run.iter().min().unwrap(), *run.iter().max().unwrap());
    // its middle half, clear of a frame's soft edge and of ticks drawn into it
    let quarter = (hi - lo) / 4;
    let color = |t: i64| {
        let seen: Option<Vec<Rgb>> = (lo + quarter..=hi - quarter).map(|c| if across { pixel(t, c) } else { pixel(c, t) }).collect();
        medoid_color(&seen?)
    };
    let paper = paper_of(src);
    // a band's edge is a jump too: one that leaves the strip has the figure's paper just behind it
    let leaves = |t: i64, step: i64| (1..=FRAME).any(|k| color(t + step * k).is_none_or(|c| color_distance(c, paper) < SAME_LINE));
    // a band of the paper's own color is still in the strip while the frame runs on along both its sides
    let framed = |t: i64| {
        let line = |mut across_at: std::ops::RangeInclusive<i64>| across_at.any(|c| (if across { pixel(t, c) } else { pixel(c, t) }).is_some_and(|c| color_distance(c, paper) > LEAVES));
        line(lo - FRAME..=lo - 1) && line(hi + 1..=hi + FRAME)
    };
    let leaves = |t: i64, step: i64| leaves(t, step) && !framed(t + step * (FRAME + 2));
    let end = |from: f64, step: i64| {
        let mut t = from.round() as i64;
        let mut was = color(t);
        while let (Some(p), Some(q)) = (was, color(t + step)) {
            if color_distance(p, q) > LEAVES && leaves(t, step) {
                break;
            }
            t += step;
            was = Some(q);
        }
        t
    };
    // a ramp that ends in the paper's own color, with no frame, runs on into the paper: it ends where it was last seen
    let seen_to = |from: f64, to: i64, step: i64| {
        let mut t = to;
        // with a frame round it, it ends there, whatever its color
        if color(to + step).is_some_and(|c| color_distance(c, paper) > LEAVES) {
            return t;
        }
        while (from.round() as i64 - t) * step < 0 && color(t).is_none_or(|c| color_distance(c, paper) < 4.0) {
            t -= step;
        }
        t
    };
    let (first, last) = (seen_to(a, end(a, -1), -1), seen_to(b, end(b, 1), 1));
    let (first, last, lo, hi) = (first as f64, last as f64 + 1.0, lo as f64, hi as f64 + 1.0);
    let strip = if across { IBox { x0: first, y0: lo, x1: last, y1: hi } } else { IBox { x0: lo, y0: first, x1: hi, y1: last } };
    let inside = |x: f64, y: f64| Point2D { x: x.min(src.width as f64 - 1.0), y: y.min(src.height as f64 - 1.0) };
    let (from, to, thickness) = strip_from_corners(inside(strip.x0, strip.y0), inside(strip.x1, strip.y1)).ok_or(ColorBarRefusal::NotALine)?;
    let sampled = sample_any_color_bar(src.data, src.width, src.height, from, to, Some(thickness))?;
    match check_strip_samples(&sampled.samples).filter(|_| bands_of(&sampled.samples).is_none()) {
        Some(why) => Err(why),
        None => Ok(strip),
    }
}

/// One of a heatmap's two axes, as far as it was read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeatmapAxis {
    /// The values at the axis's two ends, unless its numbers did not fit one scale.
    Values { ends: Option<(f64, f64)>, log: bool },
    Categories,
}

/// What [Automatic axis detection] places on a heatmap, besides its key.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectedHeatmap {
    /// The outer edges of the cells.
    pub corners: IBox,
    pub x: HeatmapAxis,
    pub y: HeatmapAxis,
    /// None where they could not be counted.
    pub columns: Option<usize>,
    pub rows: Option<usize>,
}

/// None when the figure's own frame was not found.
pub fn heatmap_from_labels(read: &AxesFromLabels, src: Picture) -> Option<DetectedHeatmap> {
    let corners = outer_edges(src, &read.data_area?);
    let frame = DataArea { x: corners.x0, y: corners.y0, width: corners.x1 - corners.x0, height: corners.y1 - corners.y0 };
    let labels = read.tick_labels.clone().unwrap_or_default();
    let (across, up) = (drawn_bands(src, &corners, ScanAxis::X), drawn_bands(src, &corners, ScanAxis::Y));
    let drawn = across.zip(up).filter(|(x, y)| cells_are_flat(src, &corners, x, y)).map(|(x, y)| (x.len() - 1, y.len() - 1));
    let one = |a: &AxisFromLabels, side: CategorySide, drawn: Option<usize>| {
        let centres = category_centres_from_labels(&labels, &frame, side);
        let (from, to) = if side == CategorySide::Bottom { (corners.x0, corners.x1) } else { (corners.y1, corners.y0) };
        // a number among many names is a name (LY-441), or a misread one: it makes no scale
        let names = !a.ok() && a.pairs.len() * 3 <= centres.len();
        if names && centres.len() >= 2 {
            return (HeatmapAxis::Categories, named_bands(&centres, from, to).or(drawn.filter(|&n| n == centres.len())));
        }
        let log = a.outcome.as_ref().is_ok_and(|r| r.log);
        if let Some((n, lo, hi)) = centred_values(a, from, to) {
            return (HeatmapAxis::Values { ends: Some((lo, hi)), log }, Some(n));
        }
        (HeatmapAxis::Values { ends: value_at(a, from, to).zip(value_at(a, to, from)), log }, drawn)
    };
    let ((x, columns), (y, rows)) = (one(&read.x, CategorySide::Bottom, drawn.map(|d| d.0)), one(&read.y, CategorySide::Left, drawn.map(|d| d.1)));
    Some(DetectedHeatmap { corners, x, y, columns, rows })
}

/// A number printed under the middle of every cell: the cells are the numbers, and the outer edges lie half a step
/// beyond the first and the last. (cells, value at `from`, value at `to`)
fn centred_values(a: &AxisFromLabels, from: f64, to: f64) -> Option<(usize, f64, f64)> {
    if a.pairs.len() < 3 || a.outcome.as_ref().map_or(true, |r| r.log) {
        return None;
    }
    let k = usize::from(a.axis == 'y');
    let mut at: Vec<(f64, f64)> = a.pairs.iter().map(|p| (p.tick[k], p.value)).collect();
    at.sort_by(|p, q| (p.0 - from).abs().total_cmp(&(q.0 - from).abs()));
    let centres: Vec<f64> = at.iter().map(|p| p.0).collect();
    let n = named_bands(&centres, from, to).filter(|&n| n == at.len())?;
    let step = (at[n - 1].1 - at[0].1) / (n - 1) as f64;
    let even = at.iter().enumerate().all(|(i, p)| (at[0].1 + step * i as f64 - p.1).abs() < 0.01 * step.abs());
    let tidy = |v: f64| round_to_resolution(v, step.abs() * 1e-3);
    even.then(|| (n, tidy(at[0].1 - step / 2.0), tidy(at[n - 1].1 + step / 2.0)))
}

/// How far from a corner a printed number still says the corner's own value: px, and a part of the axis's length.
const AT_THE_CORNER: (f64, f64) = (2.0, 0.006);

/// An axis's value at one end of the cells: the number printed there, else its scale's, to the figure's resolution.
fn value_at(a: &AxisFromLabels, at: f64, other: f64) -> Option<f64> {
    if !a.ok() {
        return None;
    }
    let k = usize::from(a.axis == 'y');
    if let Some(p) = a.pairs.iter().find(|p| (p.tick[k] - at).abs() <= js::max(AT_THE_CORNER.0, AT_THE_CORNER.1 * (at - other).abs())) {
        return Some(p.value);
    }
    let scale = scale_of(a)?;
    Some(round_to_resolution(scale(at), (scale(at + 0.5) - scale(at)).abs())).filter(|v| v.is_finite())
}

/// How many bands, from the middles of their names: evenly spaced, each name in the middle of a band. A name the
/// detector missed leaves a gap the spacing still counts.
fn named_bands(centres: &[f64], from: f64, to: f64) -> Option<usize> {
    let gaps: Vec<f64> = centres.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let n = js::round((to - from).abs() / median(&gaps));
    if !(n >= centres.len() as f64) || !n.is_finite() {
        return None;
    }
    let band = (to - from) / n;
    let fits = centres.iter().all(|c| {
        let t = (c - from) / band;
        (t - t.floor() - 0.5).abs() <= 0.25
    });
    fits.then_some(n as usize)
}

fn box_of(b: &IBox) -> PlotBox {
    let p = |x: f64, y: f64| Point2D { x, y };
    [p(b.x0, b.y1), p(b.x1, b.y1), p(b.x0, b.y0), p(b.x1, b.y0)]
}

/// The bands the figure draws, as fractions of the axis: looked for along two different sets of lines, and only where
/// the two agree on how many there are.
fn drawn_bands(src: Picture, corners: &IBox, axis: ScanAxis) -> Option<Vec<f64>> {
    let find = |lines: f64| {
        let options = DetectDividersOptions { cross_samples: Some(lines), ..Default::default() };
        propose_all_dividers(&detect_dividers(src.data, src.width, src.height, &box_of(corners), axis, &options).candidates)
    };
    let bands = find(24.0);
    (bands.len() > 2 && bands.len() == find(37.0).len()).then_some(bands)
}

/// A heatmap's cell is one color: where most of the found cells are not, the boundaries are something else's (a
/// photograph's, a filled contour's), and nothing was counted.
fn cells_are_flat(src: Picture, c: &IBox, xs: &[f64], ys: &[f64]) -> bool {
    let at = |fx: f64, fy: f64| -> Rgb {
        let x = (c.x0 + (c.x1 - c.x0) * fx).clamp(0.0, src.width as f64 - 1.0) as usize;
        let y = (c.y1 - (c.y1 - c.y0) * fy).clamp(0.0, src.height as f64 - 1.0) as usize;
        let i = (y * src.width + x) * 4;
        [src.data[i] as f64, src.data[i + 1] as f64, src.data[i + 2] as f64]
    };
    let within = |d: &[f64], t: f64| d[0] + (d[1] - d[0]) * t;
    let (mut flat, mut all) = (0, 0);
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let seen: Vec<Rgb> = [0.2, 0.35, 0.5, 0.65, 0.8].iter().flat_map(|&u| [0.2, 0.35, 0.5, 0.65, 0.8].map(|v| at(within(x, u), within(y, v)))).collect();
            let Some(one) = medoid_color(&seen) else { continue };
            all += 1;
            // a number printed in the cell covers part of it
            flat += usize::from(seen.iter().filter(|&&s| color_distance(s, one) < SAME_LINE).count() * 5 >= seen.len() * 3);
        }
    }
    flat * 5 >= all * 4
}

/// How far the detector's plot area may lie from the edge of the cells, px.
const EDGE_REACH: f64 = 12.0;

/// The cells' outer edges: from outside inward, the first line of pixels that is no longer paper for most of its
/// length. An edge with no paper beside it stays where the detector put it.
fn outer_edges(src: Picture, area: &DataArea) -> IBox {
    let (w, h) = (src.width as f64, src.height as f64);
    let pixel = |x: f64, y: f64| -> Option<Rgb> {
        (x >= 0.0 && y >= 0.0 && x < w && y < h).then(|| {
            let i = (y as usize * src.width + x as usize) * 4;
            [src.data[i] as f64, src.data[i + 1] as f64, src.data[i + 2] as f64]
        })
    };
    let (x0, y0, x1, y1) = (area.x, area.y, area.x + area.width, area.y + area.height);
    let edge = |at: f64, inward: f64, lo: f64, hi: f64, upright: bool| {
        let line = |t: f64| -> Option<Vec<Rgb>> {
            (0..64)
                .map(|k| {
                    let s = (lo + (hi - lo) * (k as f64 + 0.5) / 64.0).floor();
                    if upright { pixel(t, s) } else { pixel(s, t) }
                })
                .collect()
        };
        let start = at.floor() - inward * EDGE_REACH;
        let mut paper: Option<Rgb> = None;
        for i in 0..=(2.0 * EDGE_REACH) as usize {
            let t = start + inward * i as f64;
            let Some(seen) = line(t) else { continue };
            let Some(ground) = paper else {
                let c = medoid_color(&seen);
                // paper is one color along nearly all of its length, whatever ticks or labels cross it
                paper = c.filter(|&c| seen.iter().filter(|&&s| color_distance(s, c) < 12.0).count() >= 40);
                paper?;
                continue;
            };
            if seen.iter().filter(|&&s| color_distance(s, ground) >= 12.0).count() > 32 {
                // a drawn frame is one color all along; the cells end at its middle
                let frame = medoid_color(&seen);
                let of_frame = |line: Vec<Rgb>| frame.is_some_and(|f| line.iter().filter(|&&s| color_distance(s, f) < 40.0).count() >= 56);
                let thick = (0..8).take_while(|&k| line(t + inward * k as f64).is_some_and(of_frame)).count();
                let half = if thick < 8 { thick as f64 / 2.0 } else { 0.0 };
                return Some(if inward > 0.0 { t + half } else { t + 1.0 - half });
            }
        }
        None
    };
    IBox {
        x0: edge(x0, 1.0, y0, y1, true).unwrap_or(x0),
        y0: edge(y0, 1.0, x0, x1, false).unwrap_or(y0),
        x1: edge(x1, -1.0, y0, y1, true).unwrap_or(x1),
        y1: edge(y1, -1.0, x0, x1, false).unwrap_or(y1),
    }
}
