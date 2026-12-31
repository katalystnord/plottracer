//! The bars of a figure before any color is asked for, and, where no legend names the series, which of them are one
//! series. New in the Rust app. No bar is lost between the two: each one seen on the plot is in a series.

use plottracer_core::algorithms::bar_fill::{fill_distance, fill_of, Fill};
use plottracer_core::algorithms::detected_bars::{with_detected_bars, BarBox, DetectedBarProposal, DETECTED_BAR_SCORE};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::line_style::paper_colour;

use crate::auto_extract::{commonest_inside, SAME_INK};
use crate::legend_read::{LegendEntry, Rgb, SampleKind};

/// Where a figure's bars can be.
#[derive(Clone, Copy, Debug)]
pub struct BarPlot {
    pub area: IBox,
    /// The bars lie: their values run along X.
    pub lying: bool,
    /// Where they start, px along the value axis.
    pub baseline: Option<f64>,
    /// How far from it a bar on it may be read, px.
    pub slack: f64,
}

/// Where the detector is less sure than [`DETECTED_BAR_SCORE`] but at least this, the figure's other bars decide.
const PERHAPS: f64 = 0.2;
/// How far a bar's thickness may be from the others', as a share of theirs.
const SAME_THICKNESS: f64 = 0.25;
/// Shorter than this, px, what stands on the end of a bar is its edge.
const A_SLIVER: f64 = 5.0;
/// Shorter than this, px, a bar is mostly edge: its color is a mix of its own and its outline's or the paper's.
const TOO_SHORT: f64 = 8.0;
/// How much of the smaller of two boxes the other may cover for both to be bars.
const APART: f64 = 0.3;
/// The share of a side that is drawn, where a box filled as the paper is a white bar in its outline.
const OUTLINED: f64 = 0.7;
/// Two bars filled as the paper, or patterned on it, are one series up to this fill distance.
const ONE_PATTERN: f64 = 0.12;

/// How much of the smaller box the other covers.
pub fn overlap(a: &BarBox, b: &BarBox) -> f64 {
    let (w, h) = (a.end.x.min(b.end.x) - a.start.x.max(b.start.x), a.end.y.min(b.end.y) - a.start.y.max(b.start.y));
    let area = |b: &BarBox| (b.end.x - b.start.x) * (b.end.y - b.start.y);
    if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h / area(a).min(area(b)) }
}

impl BarPlot {
    /// (across, along the value axis), each from low to high.
    fn sides(&self, b: &BarBox) -> ((f64, f64), (f64, f64)) {
        let (x, y) = ((b.start.x.min(b.end.x), b.start.x.max(b.end.x)), (b.start.y.min(b.end.y), b.start.y.max(b.end.y)));
        if self.lying { (y, x) } else { (x, y) }
    }

    fn thickness(&self, b: &BarBox) -> f64 {
        let across = self.sides(b).0;
        across.1 - across.0
    }

    fn reaches_baseline(&self, b: &BarBox) -> bool {
        let along = self.sides(b).1;
        self.baseline.is_some_and(|at| along.0 <= at + self.slack && along.1 >= at - self.slack)
    }

    /// Its middle is on the plot; or beside it by less than its own thickness, where it stands on the baseline: the ticks
    /// that say where the plot ends say it of the values, and the first and last bar can lie half past them.
    pub fn has(&self, b: &BarBox) -> bool {
        let ((c0, c1), (v0, v1)) = self.sides(b);
        let a = &self.area;
        let (across, along) = if self.lying { ((a.y0, a.y1), (a.x0, a.x1)) } else { ((a.x0, a.x1), (a.y0, a.y1)) };
        let (c, v) = ((c0 + c1) / 2.0, (v0 + v1) / 2.0);
        if v < along.0 || v > along.1 {
            return false;
        }
        let past = (across.0 - c).max(c - across.1);
        past <= 0.0 || (past < c1 - c0 && self.reaches_baseline(b))
    }

    /// Whether a shape the detector does not vouch for is one more of these bars: as thick as they are, apart from them,
    /// and on the baseline or on the end of one of them, as the next piece of its stack.
    pub fn is_one_more(&self, b: &BarBox, bars: &[BarBox]) -> bool {
        let mut thick: Vec<f64> = bars.iter().map(|b| self.thickness(b)).collect();
        thick.sort_by(f64::total_cmp);
        let Some(usual) = thick.get(thick.len() / 2) else { return false };
        if (self.thickness(b) - usual).abs() > SAME_THICKNESS * usual || bars.iter().any(|o| overlap(o, b) > APART) {
            return false;
        }
        let (across, along) = self.sides(b);
        let next_to = |o: &BarBox| {
            let (c, v) = self.sides(o);
            let shared = across.1.min(c.1) - across.0.max(c.0);
            shared >= (1.0 - SAME_THICKNESS) * usual && ((along.0 - v.1).abs() <= self.slack || (v.0 - along.1).abs() <= self.slack)
        };
        let joins = bars.iter().any(next_to);
        // a sliver on the end of a bar is that bar's edge
        if along.1 - along.0 < A_SLIVER { self.reaches_baseline(b) && !joins } else { self.reaches_baseline(b) || joins }
    }

    /// The bars on the plot, each once: those the detector is sure of, and with them those it is not that are one more
    /// of the same.
    pub fn bars(&self, detected: &[DetectedBarProposal]) -> Vec<BarBox> {
        let mut bars = with_detected_bars(&[], detected, |_| true, |b| self.has(b), |b| *b);
        let raised: Vec<DetectedBarProposal> = detected.iter().filter(|d| (PERHAPS..DETECTED_BAR_SCORE).contains(&d.score)).map(|d| DetectedBarProposal { score: d.score + DETECTED_BAR_SCORE, ..*d }).collect();
        let mut perhaps = with_detected_bars(&[], &raised, |_| true, |b| self.has(b), |b| *b);
        // a piece of a stack may stand on one that is itself found here
        while let Some(i) = perhaps.iter().position(|b| self.is_one_more(b, &bars)) {
            bars.push(perhaps.remove(i));
        }
        bars
    }
}

/// One series of a figure with no legend: how it is drawn, and its bars.
#[derive(Clone, Debug)]
pub struct BarGroup {
    /// None for bars filled as the paper is, in their outline.
    pub color: Option<Rgb>,
    fill: Option<Fill>,
    pub bars: Vec<BarBox>,
}

/// The inks a series of white bars may show its points in: the first that no other series has.
const FOR_WHITE: [Rgb; 6] = [[0.0; 3], [128.0; 3], [200.0, 0.0, 0.0], [0.0, 90.0, 200.0], [0.0, 140.0, 60.0], [170.0, 0.0, 170.0]];

/// The groups as Auto-extract asks for its series: no two in one color.
pub fn group_entries(groups: &[BarGroup]) -> Vec<LegendEntry> {
    let mut used: Vec<Rgb> = groups.iter().filter_map(|g| g.color).collect();
    let mut out = Vec::new();
    for g in groups {
        let color = g.color.unwrap_or_else(|| {
            let free = FOR_WHITE.iter().find(|c| used.iter().all(|u| apart(u, c) >= SAME_INK)).copied().unwrap_or([0.0; 3]);
            used.push(free);
            free
        });
        out.push(LegendEntry { name: String::new(), colour: Some(color), sample: Some(SampleKind::Swatch), text_box: box_of(&g.bars[0]), sample_box: None });
    }
    out
}

fn box_of(b: &BarBox) -> IBox {
    IBox { x0: b.start.x, y0: b.start.y, x1: b.end.x, y1: b.end.y }
}

fn apart(a: &Rgb, b: &Rgb) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// Whether at least three sides of a box are drawn: what lies between two gridlines or two bars has two.
fn outlined(rgba: &[u8], width: usize, height: usize, paper: &Rgb, b: &BarBox) -> bool {
    let inked = |x: f64, y: f64| {
        let (x, y) = (x.round(), y.round());
        if x < 0.0 || y < 0.0 || x >= width as f64 || y >= height as f64 {
            return false;
        }
        let i = (y as usize * width + x as usize) * 4;
        apart(&[f64::from(rgba[i]), f64::from(rgba[i + 1]), f64::from(rgba[i + 2])], paper) >= SAME_INK
    };
    let share = |from: f64, to: f64, at: &dyn Fn(f64, f64) -> bool| {
        let n = (to - from).max(1.0) as usize;
        let on = (0..n).filter(|&t| (-3..=3).any(|d| at(from + t as f64, f64::from(d)))).count();
        on as f64 / n as f64
    };
    let sides = [
        share(b.start.x, b.end.x, &|x, d| inked(x, b.start.y + d)),
        share(b.start.x, b.end.x, &|x, d| inked(x, b.end.y + d)),
        share(b.start.y, b.end.y, &|y, d| inked(b.start.x + d, y)),
        share(b.start.y, b.end.y, &|y, d| inked(b.end.x + d, y)),
    ];
    sides.iter().filter(|s| **s >= OUTLINED).count() >= 3
}

/// The series of the bars where no legend says: those of one color are one, and so are those left white in an outline or
/// patterned on white alike. One too short to show its color is of the series nearest in it. In the order the bars stand.
pub fn bar_groups(bars: &[BarBox], lying: bool, rgba: &[u8], width: usize, height: usize) -> Vec<BarGroup> {
    let paper = paper_colour(rgba, width, height);
    let mut bars = bars.to_vec();
    bars.sort_by(|a, b| a.start.x.total_cmp(&b.start.x).then(a.start.y.total_cmp(&b.start.y)));
    let long = |b: &BarBox| if lying { b.end.x - b.start.x } else { b.end.y - b.start.y };
    let (bars, short): (Vec<BarBox>, Vec<BarBox>) = bars.into_iter().partition(|b| long(b) >= TOO_SHORT);
    let mut groups: Vec<BarGroup> = Vec::new();
    // where all of them are short, they are all there is to go by
    let (bars, short) = if bars.is_empty() { (short, bars) } else { (bars, short) };
    for b in bars {
        let of = box_of(&b);
        let Some(color) = commonest_inside(&of, rgba, width, height) else { continue };
        let white = apart(&color, &paper) < SAME_INK;
        if white && !outlined(rgba, width, height, &paper, &b) {
            continue;
        }
        let fill = fill_of(rgba, width, height, &of).filter(|_| white);
        let off = |g: &BarGroup| match (white, &g.color) {
            (false, Some(c)) => apart(c, &color) / SAME_INK,
            // too thin to tell its pattern, it is as the others are
            (true, None) => fill.as_ref().zip(g.fill.as_ref()).map_or(0.0, |(f, o)| fill_distance(f, o) / ONE_PATTERN),
            _ => f64::INFINITY,
        };
        let near = groups.iter_mut().map(|g| (off(g), g)).filter(|g| g.0 < 1.0).min_by(|a, b| a.0.total_cmp(&b.0));
        match near {
            Some((_, g)) => {
                g.bars.push(b);
                g.fill = g.fill.or(fill);
            }
            None => groups.push(BarGroup { color: (!white).then_some(color), fill, bars: vec![b] }),
        }
    }
    for b in short {
        let Some(c) = commonest_inside(&box_of(&b), rgba, width, height) else { continue };
        let off = |g: &BarGroup| apart(g.color.as_ref().unwrap_or(&paper), &c);
        if let Some(g) = groups.iter_mut().min_by(|a, b| off(a).total_cmp(&off(b))) {
            g.bars.push(b);
        }
    }
    groups
}

/// Which of the groups a further bar is of.
pub fn group_of(b: &BarBox, groups: &[BarGroup], rgba: &[u8], width: usize, height: usize) -> Option<usize> {
    let c = commonest_inside(&box_of(b), rgba, width, height)?;
    let near = groups.iter().enumerate().filter_map(|(i, g)| Some((apart(g.color.as_ref()?, &c), i))).filter(|g| g.0 < SAME_INK);
    near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|g| g.1)
}
