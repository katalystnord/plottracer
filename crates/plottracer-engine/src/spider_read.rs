//! The axes of a spider chart, read by themselves: its center, the direction and name of each, and the scale. New in 3.8.
//!
//! Three things say where they are, and each is weak alone: the grid looks the same after a turn from one axis to the
//! next (`spider_grid`), a name stands at the end of each axis, and a row of numbers leads out from the center. Cases:
//! docs/v3.8-autotrace-cases.md.

use crate::label_calibration::numbers_of;
use crate::legend_read::{lines_of, OcrWord, TextLine};
use crate::ocr_region::OcrCrop;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::algorithms::sample_pixel::PixelSource;
use plottracer_core::algorithms::spider_grid::{SpiderGrid, FEWEST, MOST};
use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SpiderAxis {
    /// Its direction, from up and on clockwise.
    pub turn: f64,
    pub name: Option<String>,
    /// How far from the center its known point is, px, and the value there where one was read.
    pub at: f64,
    pub value: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SpiderRead {
    pub x: f64,
    pub y: f64,
    /// The value at the center.
    pub center: Option<f64>,
    pub axes: Vec<SpiderAxis>,
    /// How clear the turns of its web are, against what chance strays.
    pub web: f64,
    /// How well its names stand at the ends of its axes, 0 to 1.
    pub at_ends: f64,
}

impl SpiderRead {
    /// Is the figure a spider chart, going by its web and its names? For a figure whose type was not recognized;
    /// `leaning` is how likely the classifiers found it. Three or four arms may be many things, so those need both.
    pub fn is_certain(&self, leaning: f64) -> bool {
        let named = self.axes.iter().filter(|a| a.name.is_some()).count() as f64;
        self.web >= TURNS_ENOUGH && self.at_ends >= WELL_NAMED && named >= NEARLY_ALL * self.axes.len() as f64 && (self.axes.len() > FEW || leaning >= LEANS)
    }

    /// A point this far along an axis.
    pub fn along(&self, axis: usize, far: f64) -> (f64, f64) {
        let turn = self.axes[axis].turn - PI / 2.0;
        (self.x + far * turn.cos(), self.y + far * turn.sin())
    }
}

/// A name ends no farther from its axis's end than this share of the axis.
const NAME_REACH: f64 = 0.35;
/// A name this near the outermost ring, as shares of it, is one of an axis.
const AROUND: (f64, f64) = (0.75, 1.35);
/// The turns of a grid are clear at this many times what chance strays.
const CLEAR: f64 = 30.0;
/// Where neither the turns nor the names reach this, there is no spider chart.
const TURNS_ENOUGH: f64 = 10.0;
const NAMES_ENOUGH: f64 = 0.6;
/// A figure not recognized is a spider where the names stand this well, at so many of its axes.
const WELL_NAMED: f64 = 0.8;
const NEARLY_ALL: f64 = 0.95;
/// No more axes than this are few, and then the classifiers must lean this much to a spider.
const FEW: usize = 4;
const LEANS: f64 = 0.3;

/// Numbers in a row, their values growing as they go.
struct Row {
    /// The value, the middle, and the size of each.
    numbers: Vec<(f64, IBox)>,
    /// The way they grow, px for each unit.
    step: (f64, f64),
}

pub(crate) fn middle(b: &IBox) -> (f64, f64) {
    ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0)
}

fn high(b: &IBox) -> f64 {
    b.y1 - b.y0
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

impl Row {
    fn find(numbers: &[(f64, IBox)]) -> Option<Row> {
        let mut best: Option<(usize, Row)> = None;
        for (i, a) in numbers.iter().enumerate() {
            for b in &numbers[i + 1..] {
                let ((ax, ay), (bx, by)) = (middle(&a.1), middle(&b.1));
                let apart = (bx - ax).hypot(by - ay);
                if a.0 == b.0 || apart < 0.8 * high(&a.1) {
                    continue;
                }
                let step = ((bx - ax) / (b.0 - a.0), (by - ay) / (b.0 - a.0));
                let one = step.0.hypot(step.1);
                let u = (step.0 / one, step.1 / one);
                let on: Vec<(f64, IBox)> = numbers
                    .iter()
                    .filter(|(v, b)| {
                        let (x, y) = middle(b);
                        let e = (x - ax - step.0 * (v - a.0), y - ay - step.1 * (v - a.0));
                        (e.0 * u.0 + e.1 * u.1).abs() <= 0.35 * high(b) + 1.0 && (e.0 * u.1 - e.1 * u.0).abs() <= 0.6 * high(b) + 2.0
                    })
                    .copied()
                    .collect();
                let values = on.iter().map(|n| n.0.to_bits()).collect::<BTreeSet<_>>().len();
                if values >= 3 && best.as_ref().is_none_or(|b| values > b.0) {
                    best = Some((values, Row { numbers: on, step }));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn way(&self) -> (f64, f64) {
        let one = self.step.0.hypot(self.step.1);
        (self.step.0 / one, self.step.1 / one)
    }

    fn upright(&self) -> bool {
        self.way().1 < -0.97
    }

    fn least(&self) -> &(f64, IBox) {
        self.numbers.iter().min_by(|a, b| a.0.total_cmp(&b.0)).expect("three numbers or more")
    }

    /// Beside an upright axis its numbers end this far across.
    fn right_edge(&self) -> f64 {
        median(self.numbers.iter().map(|n| n.1.x1).collect())
    }

    fn size(&self) -> f64 {
        median(self.numbers.iter().map(|n| high(&n.1)).collect())
    }

    /// Does the row lead out from this point? From 0 to 1.
    fn leads_from(&self, x: f64, y: f64) -> f64 {
        let u = self.way();
        let along: Vec<f64> = self.numbers.iter().map(|n| (middle(&n.1).0 - x) * u.0 + (middle(&n.1).1 - y) * u.1).collect();
        let (far, near) = (along.iter().copied().fold(f64::MIN, f64::max), along.iter().copied().fold(f64::MAX, f64::min));
        if far <= 0.0 || near < -0.12 * far {
            return 0.0;
        }
        let (px, py) = middle(&self.numbers[0].1);
        let mut beside = ((x - px) * u.1 - (y - py) * u.0).abs();
        if self.upright() {
            beside = beside.min((x - self.right_edge() - 0.5 * self.size()).abs());
        }
        (-(beside / (0.12 * far)).powi(2)).exp()
    }
}

/// The words of the figure that are names: those beside and under each other are one.
pub(crate) fn names_of(words: &[OcrWord]) -> Vec<(IBox, String)> {
    let join = |a: &IBox, b: &IBox| IBox { x0: a.x0.min(b.x0), y0: a.y0.min(b.y0), x1: a.x1.max(b.x1), y1: a.y1.max(b.y1) };
    let mut of: Vec<(IBox, f64, Vec<OcrWord>)> = words.iter().filter(|w| w.text.chars().any(char::is_alphabetic)).map(|w| (w.bbox, high(&w.bbox), vec![w.clone()])).collect();
    let one = |a: &(IBox, f64, Vec<OcrWord>), b: &(IBox, f64, Vec<OcrWord>)| {
        let (small, large) = (a.1.min(b.1), a.1.max(b.1));
        let across = a.0.x1.min(b.0.x1) - a.0.x0.max(b.0.x0);
        let down = a.0.y1.min(b.0.y1) - a.0.y0.max(b.0.y0);
        (down > 0.5 * small && across > -0.9 * large) || (across > 0.3 * (a.0.x1 - a.0.x0).min(b.0.x1 - b.0.x0) && down > -0.75 * small && large < 1.8 * small)
    };
    while let Some((i, j)) = (0..of.len()).flat_map(|i| (i + 1..of.len()).map(move |j| (i, j))).find(|(i, j)| one(&of[*i], &of[*j])) {
        let b = of.remove(j);
        let a = &mut of[i];
        a.0 = join(&a.0, &b.0);
        a.1 = a.1.min(b.1);
        a.2.extend(b.2);
    }
    of.into_iter()
        .map(|(b, _, words)| {
            // a number that belongs to the name stands in its box: "Statement 3"
            let mut lines = lines_of(words.iter().map(|w| TextLine { text: w.text.clone(), r#box: w.bbox, size: high(&w.bbox) }).collect());
            lines.sort_by(|a, b| a.r#box.y0.total_cmp(&b.r#box.y0));
            (b, lines.into_iter().map(|l| l.text).collect::<Vec<_>>().join(" "))
        })
        .collect()
}

/// Numbers written right after a word belong to it: "Statement 3".
fn with_its_number(words: &[OcrWord]) -> (Vec<OcrWord>, Vec<OcrWord>) {
    let is_name = |w: &OcrWord| w.text.chars().any(char::is_alphabetic);
    let (mut names, numbers): (Vec<OcrWord>, Vec<OcrWord>) = words.iter().cloned().partition(is_name);
    let mut free = Vec::new();
    for n in numbers {
        let its = names.iter_mut().find(|w| {
            let gap = n.bbox.x0 - w.bbox.x1;
            let level = w.bbox.y1.min(n.bbox.y1) - w.bbox.y0.max(n.bbox.y0);
            (-0.2 * high(&n.bbox)..0.6 * high(&n.bbox)).contains(&gap) && level > 0.6 * high(&n.bbox).min(high(&w.bbox))
        });
        match its {
            Some(w) => {
                w.text = format!("{} {}", w.text, n.text);
                w.bbox = IBox { x1: n.bbox.x1, y0: w.bbox.y0.min(n.bbox.y0), y1: w.bbox.y1.max(n.bbox.y1), ..w.bbox };
            }
            None => free.push(n),
        }
    }
    (names, free)
}

/// How well names stand at the ends of `n` axes of this length, from 0 to 1, and which name is each axis's.
fn names_at_ends(names: &[(IBox, String)], x: f64, y: f64, n: usize, first: f64, long: f64) -> (f64, Vec<Option<usize>>) {
    let away = |b: &IBox, px: f64, py: f64| (b.x0 - px).max(px - b.x1).max(0.0).hypot((b.y0 - py).max(py - b.y1).max(0.0)) / long;
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for i in 0..n {
        let turn = first + TAU * i as f64 / n as f64 - PI / 2.0;
        let (px, py) = (x + long * turn.cos(), y + long * turn.sin());
        pairs.extend(names.iter().enumerate().map(|(k, (b, _))| (away(b, px, py), i, k)).filter(|p| p.0 <= NAME_REACH));
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut of = vec![None; n];
    let mut taken = vec![false; names.len()];
    let mut fit = 0.0;
    for (d, i, k) in pairs {
        if of[i].is_none() && !taken[k] {
            of[i] = Some(k);
            taken[k] = true;
            fit += (-(d / 0.18).powi(2)).exp();
        }
    }
    let around = names.iter().filter(|(b, _)| (AROUND.0..AROUND.1).contains(&away(b, x, y))).count();
    let used = taken.iter().filter(|t| **t).count();
    (2.0 * fit / (n + around.max(used)) as f64, of)
}

/// A number may stand off its ring by so many times its height.
const OFF_ITS_RING: f64 = 1.3;

/// 15, 2, 25, 3 in even steps are 1.5, 2, 2.5, 3: a point is easily lost, and the numbers without one tell.
fn with_its_point(numbers: Vec<(f64, IBox)>) -> Vec<(f64, IBox)> {
    let Some(row) = Row::find(&numbers) else { return numbers };
    let (v0, b0) = row.numbers[0];
    let there = |v: f64, b: &IBox| {
        let ((x, y), (x0, y0)) = (middle(b), middle(&b0));
        (x - x0 - row.step.0 * (v - v0)).abs() < high(b) && (y - y0 - row.step.1 * (v - v0)).abs() < 0.35 * high(b) + 1.0
    };
    let on = |n: &(f64, IBox)| row.numbers.iter().any(|r| r == n);
    let without = numbers.iter().filter(|n| !on(n) && n.0 != 0.0 && there(10.0 * n.0, &n.1)).map(|n| n.0.to_bits()).collect::<BTreeSet<_>>().len();
    // one alone may be a number that lost a zero
    if without < 2 || row.numbers.iter().any(|n| n.0.fract() != 0.0 || (n.0 != 0.0 && n.0.abs() < 10.0)) {
        return numbers;
    }
    numbers.iter().map(|n| if on(n) { (n.0 / 10.0, n.1) } else { *n }).collect()
}

/// The rings under the numbers of a row: how far each value is from the center, as `at + value * one`.
fn scale_on_rings(rings: &[f64], row: &[(f64, f64)], size: f64, off: f64) -> Option<(f64, f64)> {
    let (low, high) = (row.iter().min_by(|a, b| a.0.total_cmp(&b.0))?, row.iter().max_by(|a, b| a.0.total_cmp(&b.0))?);
    let there = |r: f64| {
        let i = r.round();
        if i < 0.0 { 0.0 } else { rings.get(i as usize).copied().unwrap_or(0.0) }
    };
    // none at the center itself, where everything meets
    let hub = 0.08 * high.1;
    let mut best: Option<(f64, f64, f64)> = None;
    // by less than half the way to the next ring
    let apart = (high.1 - low.1) / (high.0 - low.0) * step_of(row.iter().map(|n| n.0));
    let steps = (off.min(0.4 * apart) / 0.5).ceil() as i64;
    for i in -steps..=steps {
        for j in -steps..=steps {
            let (a, b) = (low.1 + 0.5 * i as f64, high.1 + 0.5 * j as f64);
            // numbers all stand off their rings alike
            if ((i - j).abs() as f64) * 0.5 > 0.25 * size + 1.5 {
                continue;
            }
            let one = (b - a) / (high.0 - low.0);
            let at = a - one * low.0;
            let on: Vec<f64> = row.iter().map(|n| at + one * n.0).filter(|r| *r > hub).map(there).collect();
            let fit = on.iter().sum::<f64>() / on.len().max(1) as f64 - 0.002 * (i - j).abs() as f64 - 0.0005 * (i + j).abs() as f64;
            if best.is_none_or(|b| fit > b.0) {
                best = Some((fit, at, one));
            }
        }
    }
    best.filter(|b| b.0 > 0.25).map(|b| (b.1, b.2))
}

/// The value at the center: the scale's own, or the round one it is a hair from.
fn round_center(v: f64, step: f64) -> f64 {
    let half = step / 2.0;
    let near = (v / half).round() * half;
    let v = if (v - near).abs() < 0.12 * step { near } else { v };
    let digits = (3.0 - step.abs().log10().floor()).clamp(0.0, 12.0) as i32;
    (v * 10f64.powi(digits)).round() / 10f64.powi(digits) + 0.0
}

/// The smallest step between the values read.
fn step_of(values: impl Iterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = values.collect();
    v.sort_by(f64::total_cmp);
    v.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.0).fold(f64::INFINITY, f64::min)
}

/// How far from the center the rings of the web are, and whether they have corners. Two are farther apart than `near`.
fn web_rings(grid: &SpiderGrid, read: &SpiderRead, near: usize) -> (Vec<usize>, bool) {
    let longest = read.axes.iter().map(|a| a.at).fold(0.0, f64::max) * 1.25;
    let rings = [Some((read.axes.len(), 0.0)), None]
        .map(|c| {
            let v = grid.rings(read.x, read.y, c);
            let mut at: Vec<usize> = Vec::new();
            for r in near.max(4)..v.len().min(longest as usize) {
                if v[r] > 0.3 && (r - near..=(r + near).min(v.len() - 1)).all(|q| v[q] < v[r] || (v[q] == v[r] && q >= r)) {
                    at.push(r);
                }
            }
            (at.iter().map(|r| v[*r]).sum::<f64>(), at)
        });
    let [(cornered, with), (round, without)] = rings;
    if cornered >= round { (with, true) } else { (without, false) }
}

/// Where a number is looked for, and which side of it is fixed: its digits end at the axis, or begin there, or stand
/// around the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumberPlace {
    pub r#box: IBox,
    /// 1 at its right side, 0 at its left, a half in the middle.
    pub fixed: f64,
}

impl NumberPlace {
    /// The number read here, with the box of its digits. A speck beside it may come out as a line of its own.
    pub fn number(&self, text: &str) -> Option<OcrWord> {
        let lines = || text.lines().map(str::trim);
        let one = lines().filter(|l| numbers_of(&[OcrWord { text: (*l).into(), bbox: self.r#box }]).len() == 1).max_by_key(|l| l.len())?;
        let b = self.r#box;
        // the place is 1.4 times as high as its digits, and a digit is 0.6 times as wide as it is high
        let digits = (b.y1 - b.y0) / 1.4;
        let wide = (0.6 * digits * one.chars().count() as f64).min(b.x1 - b.x0);
        let x0 = b.x0 + self.fixed * (b.x1 - b.x0 - wide);
        Some(OcrWord { text: one.into(), bbox: IBox { x0, x1: x0 + wide, ..b } })
    }
}

/// Where the numbers beside the upright axis stand if each ring has one, to be read one by one: a number that touches its
/// ring is not found as text. Left of the axis first, then right of it; the center has one too. What is no stronger than the grid is
/// taken away, and each is cut to the ink left.
pub fn number_places(src: &PixelSource, read: &SpiderRead, words: &[OcrWord]) -> Vec<Vec<(NumberPlace, OcrCrop)>> {
    let (_, free) = with_its_number(words);
    let numbers = numbers_of(&free);
    let sized = |b: Vec<f64>| (!b.is_empty()).then(|| median(b));
    let Some(high) = sized(numbers.iter().map(|n| high(&n.1)).collect()).or_else(|| sized(words.iter().map(|w| 0.85 * high(&w.bbox)).collect())) else { return Vec::new() };
    // a number with something of the web read into it is too high: numbers are no larger than the names
    let names: Vec<f64> = words.iter().filter(|w| w.text.chars().any(char::is_alphabetic)).map(|w| w.bbox.y1 - w.bbox.y0).collect();
    let high = sized(names).map_or(high, |n| high.min(n));
    let grid = SpiderGrid::of(src);
    let (at, corners) = web_rings(&grid, read, (0.6 * high).max(2.0) as usize);
    if at.len() < 2 {
        return Vec::new();
    }
    // nor do they reach from one ring to the next
    let apart = median(at.windows(2).map(|w| (w[1] - w[0]) as f64).collect());
    let high = high.min(0.85 * apart);
    let wide = 3.2 * high;
    let paper = paper_colour(src.data, src.width, src.height);
    let over = 1.25 * strength_of_rings(src, read, &at, corners, paper) + 10.0;
    let text = text_color(src, if free.is_empty() { words } else { &free }, paper);
    let is_text = |x: usize, y: usize| {
        // between the paper and the text's color: a series drawn across a number is not
        let i = (y * src.width + x) * 4;
        let (to, here): ([f64; 3], [f64; 3]) = (std::array::from_fn(|k| text[k] - paper[k]), std::array::from_fn(|k| f64::from(src.data[i + k]) - paper[k]));
        let t = (0..3).map(|k| to[k] * here[k]).sum::<f64>() / to.iter().map(|v| v * v).sum::<f64>().max(1.0);
        strength(src, x, y, paper) > over && (0..3).all(|k| (here[k] - t * to[k]).abs() < 24.0)
    };
    let upright = read.axes[0].turn == 0.0;
    // the way of each row, how far beside the axis it stands, how far off its rings, and the side that is fixed
    let mut rows: Vec<((f64, f64), f64, f64, f64)> = Vec::new();
    if upright {
        rows.extend([((0.0, -1.0), -0.15 * high - wide / 2.0, 0.0, 1.0), ((0.0, -1.0), 0.15 * high + wide / 2.0, 0.0, 0.0)]);
    }
    // the way of a number that was read, where that is not up: the others stand on it too
    let far = at.last().map_or(0.0, |r| *r as f64);
    for (_, b) in &numbers {
        let (dx, dy) = (middle(b).0 - read.x, middle(b).1 - read.y);
        let long = dx.hypot(dy);
        let share = if corners { between_axes(dx.atan2(-dy) - read.axes[0].turn, read.axes.len()) } else { 1.0 };
        let off = at.iter().map(|r| long - *r as f64 * share).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0);
        if (0.3 * far..1.2 * far).contains(&(long / share)) && (dy > 0.0 || dx.abs() > 0.17 * long) {
            rows.push(((dx / long * share, dy / long * share), 0.0, off / share, 0.5));
        }
    }
    rows.into_iter()
        .map(|(way, aside, off, fixed)| {
            std::iter::once(0.0)
                .chain(at.iter().map(|r| *r as f64))
                .filter_map(|r| {
                    let (x, y) = (read.x + (r + off) * way.0 + aside, read.y + (r + off) * way.1);
                    let place = IBox { x0: (x - wide / 2.0).max(0.0), y0: (y - 0.7 * high).max(0.0), x1: (x + wide / 2.0).min(src.width as f64), y1: (y + 0.7 * high).min(src.height as f64) };
                    // the number stands level with its ring, wherever its ink begins and ends
                    ink_alone(src, &place, paper, &is_text).map(|crop| (NumberPlace { r#box: place, fixed }, crop))
                })
                .collect()
        })
        .collect()
}

fn strength(src: &PixelSource, x: usize, y: usize, paper: [f64; 3]) -> f64 {
    let i = (y * src.width + x) * 4;
    (0..3).map(|k| (f64::from(src.data[i + k]) - paper[k]).abs()).fold(0.0, f64::max)
}

/// How much the ink of the rings differs from the paper: the middle one of many places on them.
fn strength_of_rings(src: &PixelSource, read: &SpiderRead, at: &[usize], corners: bool, paper: [f64; 3]) -> f64 {
    let one = TAU / read.axes.len() as f64;
    let mut all = Vec::new();
    for r in at {
        for k in 0..90 {
            let turn = TAU * f64::from(k) / 90.0;
            let g = if corners { (one / 2.0).cos() / (turn.rem_euclid(one) - one / 2.0).cos() } else { 1.0 };
            let (x, y) = (read.x + *r as f64 * g * turn.sin(), read.y - *r as f64 * g * turn.cos());
            if x < 1.0 || y < 1.0 || x + 2.0 > src.width as f64 || y + 2.0 > src.height as f64 {
                continue;
            }
            let near = (0..9).map(|i| strength(src, x.round() as usize + i % 3 - 1, y.round() as usize + i / 3 - 1, paper)).fold(0.0, f64::max);
            all.push(near);
        }
    }
    median(all)
}

/// The color of the words: of each its strongest pixel, and of those the middle one.
fn text_color(src: &PixelSource, words: &[OcrWord], paper: [f64; 3]) -> [f64; 3] {
    let strongest = |b: &IBox| {
        let (x1, y1) = ((b.x1.ceil() as usize).min(src.width), (b.y1.ceil() as usize).min(src.height));
        (b.y0.max(0.0) as usize..y1).flat_map(|y| (b.x0.max(0.0) as usize..x1).map(move |x| (x, y))).max_by(|a, c| strength(src, a.0, a.1, paper).total_cmp(&strength(src, c.0, c.1, paper)))
    };
    let found: Vec<(usize, usize)> = words.iter().filter_map(|w| strongest(&w.bbox)).collect();
    std::array::from_fn(|k| median(found.iter().map(|(x, y)| f64::from(src.data[(y * src.width + x) * 4 + k])).collect()))
}

/// A piece of the picture with only the ink that is text on it, cut to that, with some paper around it.
fn ink_alone(src: &PixelSource, b: &IBox, paper: [f64; 3], is_text: &dyn Fn(usize, usize) -> bool) -> Option<OcrCrop> {
    let (x0, y0, x1, y1) = (b.x0 as usize, b.y0 as usize, (b.x1.ceil() as usize).min(src.width), (b.y1.ceil() as usize).min(src.height));
    let ink: Vec<(usize, usize)> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| is_text(*x, *y)).collect();
    let span = |v: &mut dyn Iterator<Item = usize>| v.fold(None, |s: Option<(usize, usize)>, v| Some(s.map_or((v, v), |s| (s.0.min(v), s.1.max(v)))));
    let (left, right) = span(&mut ink.iter().map(|p| p.0))?;
    let (top, bottom) = span(&mut ink.iter().map(|p| p.1))?;
    if ((bottom - top) as f64) < 0.3 * high(b) {
        return None;
    }
    let edge = (0.25 * high(b)).ceil() as usize;
    let (w, h) = (right - left + 1 + 2 * edge, bottom - top + 1 + 2 * edge);
    let plain = [paper[0] as u8, paper[1] as u8, paper[2] as u8, 255];
    let mut data: Vec<u8> = plain.iter().copied().cycle().take(w * h * 4).collect();
    let soft = |x: usize, y: usize| {
        // the soft edge of a digit is part of it, a line that touches it is not
        (y.saturating_sub(1)..(y + 2).min(src.height)).any(|yy| (x.saturating_sub(1)..(x + 2).min(src.width)).any(|xx| is_text(xx, yy)))
    };
    for y in top.saturating_sub(1)..(bottom + 2).min(src.height) {
        for x in left.saturating_sub(1)..(right + 2).min(src.width) {
            if soft(x, y) {
                let to = ((y + edge - top) * w + x + edge - left) * 4;
                data[to..to + 4].copy_from_slice(&src.data[(y * src.width + x) * 4..][..4]);
            }
        }
    }
    Some(OcrCrop { data, width: w, height: h })
}

/// The scale again, with what was read at those places among the words.
pub fn rescale(src: &PixelSource, read: &mut SpiderRead, words: &[OcrWord]) {
    let numbers = numbers_of(&with_its_number(words).1);
    let numbers = with_its_point(numbers);
    let grid = SpiderGrid::of(src);
    let row = Row::find(&numbers);
    // every ring was looked at, so the next one is no answer
    let size = row.as_ref().map_or(0.0, Row::size);
    let (at, _) = web_rings(&grid, read, (0.4 * size).max(2.0) as usize);
    let apart = median(at.windows(2).map(|w| (w[1] - w[0]) as f64).collect());
    set_scale(read, &grid, row.as_ref(), &numbers, (0.4 * apart).min(OFF_ITS_RING * size));
}

/// The axes of the spider chart on this picture, from its pixels and the words read on it; None where there is none.
pub fn read_spider(src: &PixelSource, words: &[OcrWord]) -> Option<SpiderRead> {
    let grid = SpiderGrid::of(src);
    let (named, free) = with_its_number(words);
    let names = names_of(&named);
    let numbers = numbers_of(&free);
    let row = Row::find(&numbers);
    let mut centers: Vec<(f64, f64)> = grid.centers();
    centers.truncate(50);
    if let Some(r) = row.as_ref().filter(|r| r.upright()) {
        let (_, y) = middle(&r.least().1);
        centers.extend([0.25, 0.5, 0.75, 1.0].map(|o| (r.right_edge() + o * r.size(), y)));
    }
    let side = src.width.min(src.height) as f64;
    // the score, the center, the number of axes, the first one's direction, how long they are, the turns and the names
    let mut best: Option<(f64, (f64, f64), usize, f64, f64, f64, f64)> = None;
    for &(x, y) in &centers {
        let around = grid.around(x, y);
        let own: Vec<f64> = (0..=MOST).map(|n| if n < FEWEST { 0.0 } else { around.repeats(n) }).collect();
        let leads = row.as_ref().map_or(0.0, |r| r.leads_from(x, y));
        for n in FEWEST..=MOST {
            // a grid of twelve axes has all the turns of one of six, and may show those only
            let turns = (FEWEST..=n).filter(|q| n % q == 0).map(|q| own[q]).fold(f64::MIN, f64::max);
            for first in [0.0, PI / 2.0] {
                let (mut at_ends, mut long) = (0.0, 0.3 * side);
                for k in 0..24 {
                    let l = side * 0.12 * 5f64.powf(f64::from(k) / 23.0);
                    let s = names_at_ends(&names, x, y, n, first, l).0;
                    if s > at_ends {
                        (at_ends, long) = (s, l);
                    }
                }
                let score = at_ends + (turns / CLEAR).min(1.0) + 0.7 * leads;
                if best.is_none_or(|b| score > b.0) {
                    best = Some((score, (x, y), n, first, long, turns, at_ends));
                }
            }
        }
    }
    let (_, (x, y), n, first, long, turns, at_ends) = best?;
    if turns < TURNS_ENOUGH && at_ends < NAMES_ENOUGH {
        return None;
    }
    let (mut x, mut y) = (x, y);
    if turns > 5.0 {
        let around = grid.around(x, y);
        let q = (FEWEST..=n).filter(|q| n % q == 0).max_by(|a, b| around.repeats(*a).total_cmp(&around.repeats(*b))).unwrap_or(n);
        // a center one ring off has many of the turns too: the best of those near it
        (x, y) = std::iter::once((x, y))
            .chain(centers.iter().copied().filter(|c| (c.0 - x).hypot(c.1 - y) < 0.2 * long))
            .take(4)
            .map(|c| grid.sharpened(q, c.0, c.1))
            .max_by(|a, b| grid.around(a.0, a.1).turned(q).total_cmp(&grid.around(b.0, b.1).turned(q)))
            .unwrap_or((x, y));
    }
    let (_, of) = names_at_ends(&names, x, y, n, first, long);
    let mut axes: Vec<SpiderAxis> = of
        .iter()
        .enumerate()
        .map(|(i, k)| SpiderAxis { turn: (first + TAU * i as f64 / n as f64) % TAU, name: k.map(|k| names[k].1.clone()), at: long, value: None })
        .collect();
    // axes are counted from the one nearest up
    let start = (0..n).min_by(|a, b| up(axes[*a].turn).total_cmp(&up(axes[*b].turn))).unwrap_or(0);
    axes.rotate_left(start);
    let mut out = SpiderRead { x, y, center: None, axes, web: turns, at_ends };
    set_scale(&mut out, &grid, row.as_ref(), &numbers, OFF_ITS_RING * row.as_ref().map_or(0.0, Row::size));
    Some(out)
}

/// How far a direction is from up, either way.
fn up(turn: f64) -> f64 {
    turn.min(TAU - turn + 1e-6)
}

/// A ring with corners runs closer to the center between two axes than at them: by this share, in this direction from the
/// first axis. Beside an axis it is that axis's own: its numbers stand a little aside.
fn between_axes(turn: f64, n: usize) -> f64 {
    let one = TAU / n as f64;
    let t = turn.rem_euclid(one);
    if t.min(one - t) < BESIDE_AXIS { 1.0 } else { (one / 2.0).cos() / (t - one / 2.0).cos() }
}
/// Radians: some ten degrees.
const BESIDE_AXIS: f64 = 0.17;

fn set_scale(out: &mut SpiderRead, grid: &SpiderGrid, row: Option<&Row>, numbers: &[(f64, IBox)], off: f64) {
    let (x, y, n) = (out.x, out.y, out.axes.len());
    if let Some(r) = row.filter(|r| r.leads_from(x, y) > 0.2) {
        let u = r.way();
        let at: Vec<(f64, f64)> = r.numbers.iter().map(|(v, b)| (*v, (middle(b).0 - x) * u.0 + (middle(b).1 - y) * u.1)).collect();
        // the rings go through the numbers' places, whichever shape they have
        let first = out.axes[0].turn;
        // a round web has no share to take: which of the two it is, the whole of its rings tells
        let turn = r.numbers.iter().map(|q| (middle(&q.1).0 - x, middle(&q.1).1 - y)).max_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1))).map_or(0.0, |(dx, dy)| dx.atan2(-dy));
        let share = match between_axes(turn - first, n) {
            s if s < 1.0 && !web_rings(grid, out, (0.6 * r.size()).max(2.0) as usize).1 => 1.0,
            s => s,
        };
        let fits = [Some((n, first)), None].map(|c| {
            let rings = grid.rings(x, y, c);
            let at: Vec<(f64, f64)> = at.iter().map(|(v, r)| (*v, if c.is_some() { r / share } else { *r })).collect();
            let s = scale_on_rings(&rings, &at, r.size(), off);
            let fit = s.map_or(0.0, |(a, one)| at.iter().map(|n| rings.get((a + one * n.0).max(0.0).round() as usize).copied().unwrap_or(0.0)).sum::<f64>());
            (fit, s)
        });
        let ringed = if fits[0].0 >= fits[1].0 { fits[0].1 } else { fits[1].1 };
        let (a, one) = ringed.unwrap_or_else(|| line_through(&at));
        let step = step_of(at.iter().map(|n| n.0));
        let far = at.iter().map(|n| n.0).fold(f64::MIN, f64::max);
        if one > 0.0 && a + one * far > 0.0 {
            out.center = Some(round_center(-a / one, step));
            for axis in &mut out.axes {
                axis.at = a + one * far;
                axis.value = Some(far);
            }
            return;
        }
    }
    each_its_own(out, numbers);
}

/// The straight line through value and distance: distance = a + one * value.
fn line_through(at: &[(f64, f64)]) -> (f64, f64) {
    let n = at.len() as f64;
    let (mv, mr) = (at.iter().map(|p| p.0).sum::<f64>() / n, at.iter().map(|p| p.1).sum::<f64>() / n);
    let one = at.iter().map(|p| (p.0 - mv) * (p.1 - mr)).sum::<f64>() / at.iter().map(|p| (p.0 - mv).powi(2)).sum::<f64>();
    (mr - one * mv, one)
}

/// Each axis with numbers of its own: two or more beside most of them, which all make the center zero, and one or more
/// beside the rest.
fn each_its_own(out: &mut SpiderRead, numbers: &[(f64, IBox)]) {
    let n = out.axes.len();
    let mut of: Vec<Vec<(f64, f64)>> = vec![Vec::new(); n];
    for (v, b) in numbers {
        let (px, py) = (middle(b).0 - out.x, middle(b).1 - out.y);
        let from_up = px.atan2(-py);
        let apart = |t: f64| ((from_up - t + PI).rem_euclid(TAU) - PI).abs();
        let i = (0..n).min_by(|a, b| apart(out.axes[*a].turn).total_cmp(&apart(out.axes[*b].turn))).unwrap_or(0);
        let (far, off) = (px.hypot(py), apart(out.axes[i].turn));
        if off < PI / 2.0 && far * off.sin() < 2.0 * high(b) + (b.x1 - b.x0) / 2.0 && far > (2.5 * high(b)).max(0.2 * out.axes[i].at) && far < 1.3 * out.axes[i].at {
            of[i].push((*v, far * off.cos()));
        }
    }
    let lines: Vec<Option<(f64, f64, f64)>> = of
        .iter()
        .map(|at| {
            let far = at.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0))?;
            let step = step_of(at.iter().map(|p| p.0));
            if !step.is_finite() {
                return None;
            }
            let (a, one) = line_through(at);
            let straight = at.iter().all(|p| (a + one * p.0 - p.1).abs() < 0.05 * far.1);
            (one > 0.0 && straight).then(|| (-a / one / step, a + one * far.0, far.0))
        })
        .collect();
    let own: Vec<&(f64, f64, f64)> = lines.iter().flatten().collect();
    // the center of every one of them is zero, to a fifth of its step
    if own.len() * 3 < n * 2 || own.iter().any(|l| l.0.abs() > 0.2) {
        return;
    }
    let ends: Option<Vec<(f64, f64)>> = lines
        .iter()
        .zip(&of)
        .map(|(line, at)| match (line, at.as_slice()) {
            (Some(l), _) => Some((l.1, l.2)),
            (None, [(v, far)]) if *v > 0.0 => Some((*far, *v)),
            _ => None,
        })
        .collect();
    let Some(ends) = ends else { return };
    out.center = Some(0.0);
    for (axis, (far, v)) in out.axes.iter_mut().zip(ends) {
        axis.at = far;
        axis.value = Some(v);
    }
}
