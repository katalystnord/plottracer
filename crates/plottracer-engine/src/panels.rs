//! A picture with several plots in it, side by side or stacked: where each of them is, so that it can be split into a
//! figure for each.
//!
//! The detector names one plot for most such pictures, however many there are, so it is not asked about the whole:
//!
//! 1. `pieces` cuts the picture along its empty gaps, the widest first, into parts that could each hold a plot;
//! 2. the detector looks at every piece (the caller's);
//! 3. `panels` keeps the pieces that hold a plot with numbers along it, divides one that holds several, and gives a
//!    title or a legend that was cut off back to the plot it stands beside.
//!
//! Measured 2026-12-31 on 53 published figures with several parts and 30 single charts, some of which the rules were
//! chosen on: every plot found on 30 of the 39 with several plots, one single chart divided. So it is an offer to be
//! looked at, never done unasked.

use crate::picture_axes::{Detection, Picture, DETECTION_AT};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;

/// How far a color channel is from the background's before the pixel counts as drawn.
const DRAWN: u8 = 40;
/// The smallest part of the picture's width and height that can hold a plot of its own.
const LEAST_PLOT: (f64, f64) = (0.16, 0.12);
/// The narrowest gap that divides, of the width and the height, and in pixels.
const LEAST_GAP: (f64, f64) = (0.005, 0.006);
const LEAST_GAP_PX: f64 = 3.0;
/// Halvings in a row.
const DEEPEST: usize = 10;
/// Round a piece, for the detector to see where it ends.
pub const PIECE_MARGIN: f64 = 6.0;
/// Fewer numbers than this along its sides, and it is a photograph or a drawing.
const LEAST_LABELS: usize = 3;
/// What belongs to a plot is taken along from this score on.
const PART_AT: f64 = 0.4;
/// What was cut off a plot is no farther from it than this part of the picture, and smaller than this part of the plot.
const BESIDE: f64 = 0.06;
const CUT_OFF: f64 = 0.4;

const PARTS: [&str; 10] = ["x_tick_label", "y_tick_label", "x_title", "y_title", "chart_title", "legend_area", "legend_label", "x_tick", "y_tick", "bar"];

fn area(b: &IBox) -> f64 {
    (b.x1 - b.x0).max(0.0) * (b.y1 - b.y0).max(0.0)
}

fn shared(a: &IBox, b: &IBox) -> f64 {
    area(&IBox { x0: a.x0.max(b.x0), y0: a.y0.max(b.y0), x1: a.x1.min(b.x1), y1: a.y1.min(b.y1) })
}

fn apart(a: &IBox, b: &IBox) -> f64 {
    (a.x0 - b.x1).max(b.x0 - a.x1).max(0.0) + (a.y0 - b.y1).max(b.y0 - a.y1).max(0.0)
}

fn both(a: &IBox, b: &IBox) -> IBox {
    IBox { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) }
}

fn nearest(b: &IBox, to: &[IBox]) -> Option<usize> {
    (0..to.len()).min_by(|i, j| apart(b, &to[*i]).total_cmp(&apart(b, &to[*j])))
}

struct Ink {
    drawn: Vec<bool>,
    width: usize,
    height: usize,
}

impl Ink {
    /// What differs from the color most of the picture's edge has.
    fn of(src: Picture) -> Ink {
        let (w, h) = (src.width, src.height);
        let edge = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
        let mut at_edge: [Vec<u8>; 3] = Default::default();
        for (x, y) in edge {
            for (k, v) in at_edge.iter_mut().enumerate() {
                v.push(src.data[(y * w + x) * 4 + k]);
            }
        }
        let ground = at_edge.map(|mut v| {
            v.sort_unstable();
            v[v.len() / 2]
        });
        let drawn = src.data.chunks_exact(4).take(w * h).map(|p| (0..3).any(|k| p[k].abs_diff(ground[k]) > DRAWN)).collect();
        Ink { drawn, width: w, height: h }
    }

    /// Whether anything is drawn in each column, and in each row, of a part (`x0..x1`, `y0..y1`).
    fn profiles(&self, [x0, y0, x1, y1]: [usize; 4]) -> (Vec<bool>, Vec<bool>) {
        let (mut columns, mut rows) = (vec![false; x1 - x0], vec![false; y1 - y0]);
        for y in y0..y1 {
            for (x, drawn) in self.drawn[y * self.width + x0..y * self.width + x1].iter().enumerate() {
                if *drawn {
                    columns[x] = true;
                    rows[y - y0] = true;
                }
            }
        }
        (columns, rows)
    }

    fn cut(&self, part: [usize; 4], halvings: usize, out: &mut Vec<IBox>) {
        let (columns, rows) = self.profiles(part);
        let ends = |v: &[bool]| Some((v.iter().position(|d| *d)?, v.iter().rposition(|d| *d)? + 1));
        let (Some((cx0, cx1)), Some((cy0, cy1))) = (ends(&columns), ends(&rows)) else { return };
        let [px, py, ..] = part;
        let [x0, y0, x1, y1] = [px + cx0, py + cy0, px + cx1, py + cy1];
        let (w, h) = (self.width as f64, self.height as f64);
        let across = widest_gap(&columns[cx0..cx1], LEAST_PLOT.0 * w, LEAST_GAP.0 * w).map(|(size, at)| (size / w, at, true));
        let down = widest_gap(&rows[cy0..cy1], LEAST_PLOT.1 * h, LEAST_GAP.1 * h).map(|(size, at)| (size / h, at, false));
        let widest = match (across, down) {
            (Some(a), Some(d)) => Some(if d.0 > a.0 { d } else { a }),
            (a, d) => a.or(d),
        };
        match widest.filter(|_| halvings < DEEPEST) {
            None => out.push(IBox { x0: x0 as f64, y0: y0 as f64, x1: x1 as f64, y1: y1 as f64 }),
            Some((_, at, true)) => {
                self.cut([x0, y0, x0 + at, y1], halvings + 1, out);
                self.cut([x0 + at, y0, x1, y1], halvings + 1, out);
            }
            Some((_, at, false)) => {
                self.cut([x0, y0, x1, y0 + at], halvings + 1, out);
                self.cut([x0, y0 + at, x1, y1], halvings + 1, out);
            }
        }
    }
}

/// The widest empty run with room for a plot on both sides: its size and its middle.
fn widest_gap(drawn: &[bool], room: f64, least: f64) -> Option<(f64, usize)> {
    let mut best: Option<(f64, usize)> = None;
    let mut from = None;
    for (i, d) in drawn.iter().enumerate() {
        if !d {
            from.get_or_insert(i);
        } else if let Some(a) = from.take() {
            let size = (i - a) as f64;
            let fits = size >= least.max(LEAST_GAP_PX) && a as f64 >= room && (drawn.len() - i) as f64 >= room;
            if fits && best.is_none_or(|b| size > b.0) {
                best = Some((size, (a + i) / 2));
            }
        }
    }
    best
}

/// The picture cut along its empty gaps, into parts that could each hold a plot. One when there is nothing to cut.
pub fn pieces(src: Picture) -> Vec<IBox> {
    let mut out = Vec::new();
    if src.width > 0 && src.height > 0 && src.data.len() >= src.width * src.height * 4 {
        Ink::of(src).cut([0, 0, src.width, src.height], 0, &mut out);
    }
    out
}

/// What to show the detector of a piece: a little more than what is drawn.
pub fn piece_view(piece: &IBox, width: f64, height: f64) -> IBox {
    let m = PIECE_MARGIN;
    IBox { x0: (piece.x0 - m).max(0.0), y0: (piece.y0 - m).max(0.0), x1: (piece.x1 + m).min(width), y1: (piece.y1 + m).min(height) }
}

/// The plots of a picture, each with its labels, names and legend, row by row. `seen` is what the detector found in
/// each piece, in the picture's own pixels. Fewer than two: nothing to split.
pub fn panels(pieces: &[IBox], seen: &[Vec<Detection>], width: f64, height: f64) -> Vec<IBox> {
    let (mut plots, mut cut_off) = (Vec::new(), Vec::new());
    for (piece, dets) in pieces.iter().zip(seen) {
        let areas = plot_areas(dets);
        if areas.is_empty() {
            cut_off.push(*piece);
        }
        let mut frames = areas.clone();
        let mut labels = vec![0; areas.len()];
        for d in dets.iter().filter(|d| d.score >= PART_AT && PARTS.contains(&d.cls.as_str())) {
            if let Some(i) = nearest(&d.r#box, &areas) {
                frames[i] = both(&frames[i], &d.r#box);
                labels[i] += usize::from(d.cls.ends_with("tick_label"));
            }
        }
        let read = (0..areas.len()).filter(|i| labels[*i] >= LEAST_LABELS);
        if areas.len() == 1 {
            plots.extend(read.map(|_| *piece));
        } else {
            plots.extend(read.map(|i| frames[i]));
        }
    }
    let mut out = plots.clone();
    for b in &cut_off {
        let Some(i) = nearest(b, &plots) else { break };
        if apart(b, &plots[i]) >= BESIDE * width.max(height) || area(b) >= CUT_OFF * area(&plots[i]) {
            continue;
        }
        let whole = both(&out[i], b);
        // what stands between two plots belongs to neither for sure
        if plots.iter().enumerate().all(|(k, p)| k == i || shared(&whole, p) <= 0.02 * area(p)) {
            out[i] = whole;
        }
    }
    by_rows(out)
}

/// The plot areas in a piece, the surest first. One that lies in another is an inset, and part of it.
fn plot_areas(dets: &[Detection]) -> Vec<IBox> {
    let mut found: Vec<&Detection> = dets.iter().filter(|d| d.cls == "plot_area" && d.score >= DETECTION_AT).collect();
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut out: Vec<IBox> = Vec::new();
    for d in found {
        if out.iter().all(|o| shared(o, &d.r#box) < 0.5 * area(o).min(area(&d.r#box))) {
            out.push(d.r#box);
        }
    }
    out
}

/// As they are read: from the top row down, each from the left. Those of a row overlap by half their height.
fn by_rows(mut all: Vec<IBox>) -> Vec<IBox> {
    all.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let mut rows: Vec<Vec<IBox>> = Vec::new();
    for b in all {
        let first = rows.last().map(|r| r[0]);
        let beside = first.is_some_and(|f| f.y1.min(b.y1) - f.y0.max(b.y0) >= 0.5 * (f.y1 - f.y0).min(b.y1 - b.y0));
        match rows.last_mut().filter(|_| beside) {
            Some(r) => r.push(b),
            None => rows.push(vec![b]),
        }
    }
    for r in &mut rows {
        r.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    }
    rows.concat()
}
