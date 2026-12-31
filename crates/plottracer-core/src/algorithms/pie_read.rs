//! Reads a pie or donut chart: round or tilted, whole or a part of a turn, with its slices together or apart, one or several
//! on a figure. The way round is divided into the stretches of one color that explain best what is drawn from the middle to
//! the rim, so what is printed on a slice counts little; between two stretches a slice ends. Cases: docs/v3.8-pie-cases.md.

use super::pie_outline::{pie_outlines, Outline};
use super::sample_pixel::PixelSource;
use crate::model::axes::pie::{from_above, in_perspective};
use std::f64::consts::TAU;

#[derive(Debug, Clone, PartialEq)]
pub struct PieSlice {
    /// Where it starts and ends, in radians clockwise from three o'clock on the pie as it is seen from straight above; `to`
    /// is above `from`.
    pub from: f64,
    pub to: f64,
    /// Where its two edges meet the outline, in pixels.
    pub rim: [(f64, f64); 2],
    pub color: [f64; 3],
    /// How far out from its place it is drawn, as a share of the radius: 0 for most.
    pub pulled_out: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PieRead {
    pub x: f64,
    pub y: f64,
    /// Half its width, and half its height: less for a tilted pie.
    pub r: f64,
    pub b: f64,
    /// Where its slices meet: the middle of its outline, or beside it on a tilted pie drawn in perspective.
    pub tip: (f64, f64),
    /// How much of a turn it is drawn over, in radians: half of one for half a pie.
    pub sweep: f64,
    /// Clockwise, the first the one that starts nearest twelve o'clock, or where a part of a pie begins.
    pub slices: Vec<PieSlice>,
}

impl PieRead {
    /// Where the slices meet, right and down of the outline's middle, as shares of the half width and half height.
    pub fn meets(&self) -> (f64, f64) {
        ((self.tip.0 - self.x) / self.r, (self.tip.1 - self.y) / self.b)
    }

    /// Lower than it is wide.
    pub fn is_tilted(&self) -> bool {
        self.b <= TILTED * self.r
    }

    /// The direction a place is in, as the slices are measured, and how far out it is: 1 on the outline.
    pub fn place_of(&self, x: f64, y: f64) -> (f64, f64) {
        let p = ((x - self.x) / self.r, (y - self.y) / self.b);
        let (u, v) = from_above(p, self.meets());
        (v.atan2(u), p.0.hypot(p.1))
    }

    /// A place on the way from the middle to the outline, in the picture.
    pub fn at(&self, turn: f64, out: f64) -> (f64, f64) {
        let (u, v) = in_perspective((out * turn.cos(), out * turn.sin()), self.meets());
        (self.x + self.r * u, self.y + self.b * v)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PieMiss {
    /// No outline large enough.
    NoCircle,
    /// More than one pie.
    Several(usize),
    /// A circle, but no two slices in it.
    NoSlices,
    /// Slices next to each other are pulled out, so nothing says where one ends and the other begins.
    PulledApart,
}

/// A color this far from a slice's own is not of it.
const TAU_COLOR: f64 = 22.0;
/// Two of the pie's colors are at least this far apart.
const OTHER: f64 = 10.0;
/// A line between slices is at most this wide, in pixels, or this share of the radius.
const LINE: f64 = 5.0;
const LINE_OF_R: f64 = 0.03;
/// And where it comes back between most of them, this many times as wide.
const THICK: f64 = 2.5;
/// Another slice is assumed only where it explains this many pixels of the rim better than its neighbors do.
const WORTH: f64 = 1.5;
/// A pie less high than this share of its width is tilted; one a little less high than wide is on a scaled page.
const TILTED: f64 = 0.9;
/// Edges that pass the middle by less than this many pixels meet in it.
const MEETS: f64 = 1.0;
/// A gap wider than this, in radians, is where the pie is not drawn.
const OPEN: f64 = 0.5;
/// What is narrower than this many pixels at the rim is where two slices meet, and no slice.
const SLIVER: f64 = 3.0;
/// A pie is at least this wide, as a share of the picture's shorter side.
const SMALLEST: f64 = 0.08;
/// So much paper, as a share of the radius, is no print on a slice: the slice has ended before it.
const PAPER_BETWEEN: f64 = 0.06;
/// The rings a pie is looked at on, from the outside in, as shares of its radius.
const RINGS: usize = 26;

type Color = [f64; 3];

fn apart(a: Color, b: Color) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// How far a color is from the straight way between two others.
fn off(c: Color, a: Color, b: Color) -> f64 {
    let along: f64 = (0..3).map(|k| (c[k] - a[k]) * (b[k] - a[k])).sum();
    let long = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().max(1e-9);
    let t = (along / long).clamp(0.0, 1.0);
    apart(c, [0, 1, 2].map(|k| a[k] + t * (b[k] - a[k])))
}

fn at(src: &PixelSource, x: f64, y: f64) -> Option<Color> {
    let (fx, fy) = (x - 0.5, y - 0.5);
    if fx < 0.0 || fy < 0.0 || fx + 1.0 >= src.width as f64 || fy + 1.0 >= src.height as f64 {
        return None;
    }
    let (ix, iy) = (fx as usize, fy as usize);
    let (tx, ty) = (fx - ix as f64, fy - iy as f64);
    let p = |x: usize, y: usize, k: usize| f64::from(src.data[(y * src.width + x) * 4 + k]);
    Some([0, 1, 2].map(|k| (p(ix, iy, k) * (1.0 - tx) + p(ix + 1, iy, k) * tx) * (1.0 - ty) + (p(ix, iy + 1, k) * (1.0 - tx) + p(ix + 1, iy + 1, k) * tx) * ty))
}

/// The color with the least distance to all the others: the commonest one, where most agree.
fn usual(colors: &[Color]) -> Color {
    let far = |c: &Color| colors.iter().map(|o| apart(*c, *o)).sum::<f64>();
    colors.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or([255.0; 3])
}

fn middle(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    (!v.is_empty()).then(|| v[v.len() / 2])
}

/// The pie laid out flat: a color for each direction on each ring.
struct Flat<'a> {
    src: &'a PixelSource<'a>,
    o: Outline,
    /// Where the slices meet, as shares of the half width and half height beside the outline's middle.
    tip: (f64, f64),
    paper: Color,
    /// Directions all the way round, and how many of them a pixel of the rim is.
    n: usize,
    per_px: f64,
    /// Half the width of a round pie, and between that and half the height of a flat one, in pixels.
    size: f64,
    rings: Vec<f64>,
    colors: Vec<Vec<Color>>,
}

impl<'a> Flat<'a> {
    fn of(src: &'a PixelSource<'a>, o: Outline, tip: (f64, f64), paper: Color, coarse: bool) -> Self {
        let size = (o.a * o.b).sqrt();
        // coarse is enough to compare two middles by, and many times as fast
        let n = if coarse { 720 } else { ((TAU * size * 2.0).ceil() as usize).clamp(720, 7200) };
        let mut f = Flat { src, o, tip, paper, n, per_px: n as f64 / (TAU * size), size, rings: Vec::new(), colors: Vec::new() };
        // not on the rim itself, whose line and edge are no slice's color
        let out = 1.0 - (3.0 / size).clamp(0.02, 0.12);
        for k in (0..RINGS).step_by(if coarse { 2 } else { 1 }) {
            let ring = out - k as f64 * (out - 0.3) / (RINGS - 1) as f64;
            let colors: Vec<Color> = (0..n).map(|i| f.at(ring, i as f64)).collect();
            // the hole of a donut is paper all the way round
            if colors.iter().filter(|p| apart(**p, paper) > OTHER).count() * 5 > n || k < 3 {
                f.rings.push(ring);
                f.colors.push(colors);
            }
        }
        f
    }

    fn turn(&self, i: f64) -> f64 {
        TAU * i / self.n as f64
    }

    fn at(&self, ring: f64, i: f64) -> Color {
        let (x, y) = self.place(ring, self.turn(i));
        at(self.src, x, y).unwrap_or(self.paper)
    }

    /// Where a place of the pie seen from straight above is in the picture.
    fn place(&self, ring: f64, turn: f64) -> (f64, f64) {
        let (u, v) = in_perspective((ring * turn.cos(), ring * turn.sin()), self.tip);
        (self.o.x + self.o.a * u, self.o.y + self.o.b * v)
    }

    /// The colors the pie is drawn in, those with the most of it first: the ones that lie in patches of one color.
    fn palette(&self) -> Vec<Color> {
        let mut bins: std::collections::HashMap<[i32; 3], (f64, Color)> = std::collections::HashMap::new();
        for (k, ring) in self.rings.iter().enumerate() {
            // two pixels along this ring
            let step = ((2.0 * self.per_px / ring) as usize).max(1);
            for i in (0..self.n).step_by((step / 2).max(1)) {
                let c = self.colors[k][i];
                let beside = self.colors[k][(i + step) % self.n];
                if apart(c, beside) > 6.0 {
                    continue;
                }
                let bin = bins.entry(c.map(|v| (v / 6.0).round() as i32)).or_insert((0.0, [0.0; 3]));
                bin.0 += ring * (step / 2).max(1) as f64;
                (0..3).for_each(|j| bin.1[j] += c[j] * ring * (step / 2).max(1) as f64);
            }
        }
        let mut all: Vec<(f64, Color)> = bins.into_values().map(|(w, c)| (w, c.map(|v| v / w))).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)));
        // what lies beside a stronger one is the same color, a little off in a compressed picture
        let mut out: Vec<(f64, Color)> = Vec::new();
        for (w, c) in all {
            match out.iter_mut().find(|o| apart(o.1, c) <= OTHER) {
                Some(o) => o.0 += w,
                None => out.push((w, c)),
            }
        }
        // a slice two pixels wide at the rim has this much
        let least = 2.0 * self.per_px * self.rings.iter().sum::<f64>() * 0.4;
        out.retain(|o| o.0 >= least);
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.truncate(48);
        out.into_iter().map(|o| o.1).collect()
    }
}

/// A stretch of directions of one color, by their numbers; `to` is past its last, and may be past the whole turn.
#[derive(Debug, Clone, Copy)]
struct Run {
    from: usize,
    to: usize,
    color: Color,
    /// A box with a label was taken out of it, whose sides are no lines between slices.
    labelled: bool,
}

impl Run {
    fn mid(&self) -> f64 {
        (self.from + self.to - 1) as f64 / 2.0
    }
}

/// The stretches of one color that explain the whole way round best, a new one costing as much as `WORTH` pixels it does
/// not explain. What is printed on a slice hides a part of a direction, and never enough of it to be worth a stretch.
fn stretches(flat: &Flat, palette: &[Color]) -> (Vec<Run>, Vec<Color>, f64) {
    let (n, k) = (flat.n, palette.len());
    let all: f64 = flat.rings.iter().sum();
    let mut cost = vec![0.0f32; n * k];
    for (ring, colors) in flat.rings.iter().zip(&flat.colors) {
        for (i, c) in colors.iter().enumerate() {
            for (p, own) in palette.iter().enumerate() {
                cost[i * k + p] += (ring / all * (apart(*c, *own) / TAU_COLOR).powi(2).min(1.0)) as f32;
            }
        }
    }
    let best = |i: usize| (0..k).min_by(|&a, &b| cost[i * k + a].total_cmp(&cost[i * k + b])).unwrap_or(0);
    // begin where it is plainest what is there
    let first = (0..n).min_by(|&a, &b| cost[a * k + best(a)].total_cmp(&cost[b * k + best(b)])).unwrap_or(0);
    let own = best(first);
    let new = (WORTH * flat.per_px) as f32;
    let mut sum = vec![f32::INFINITY; k];
    sum[own] = 0.0;
    let mut from = vec![0u8; n * k];
    for i in 1..n {
        let least = (0..k).min_by(|&a, &b| sum[a].total_cmp(&sum[b])).unwrap_or(0);
        let mut next = vec![0.0f32; k];
        for p in 0..k {
            let (s, f) = if sum[least] + new < sum[p] { (sum[least] + new, least) } else { (sum[p], p) };
            next[p] = s + cost[(first + i) % n * k + p];
            from[i * k + p] = f as u8;
        }
        sum = next;
    }
    let mut p = (0..k).min_by(|&a, &b| (sum[a] + if a == own { 0.0 } else { new }).total_cmp(&(sum[b] + if b == own { 0.0 } else { new }))).unwrap_or(0);
    let unexplained = f64::from(sum[p]) / n as f64;
    let mut is = vec![0usize; n];
    for i in (0..n).rev() {
        is[i] = p;
        p = from[i * k + p] as usize;
    }
    let mut out: Vec<Run> = Vec::new();
    let mut last = usize::MAX;
    for (i, p) in is.iter().enumerate() {
        if *p == last {
            if let Some(r) = out.last_mut() {
                r.to += 1;
            }
        } else {
            out.push(Run { from: first + i, to: first + i + 1, color: palette[*p], labelled: false });
            last = *p;
        }
    }
    // the one it began in is cut in two
    if out.len() > 1 && last == own {
        let end = out.pop().map_or(0, |r| r.to - r.from);
        out[0].from = out[0].from + n - end;
        out[0].to += n;
        out.rotate_left(1);
    }
    // where no color explains what is there for a pixel and a half, the commonest one there is missing
    let mut missing: Vec<Color> = Vec::new();
    let mut from = None;
    for i in 0..=n {
        let odd = i < n && cost[(first + i) % n * k + is[i]] > 0.5;
        match (odd, from) {
            (true, None) => from = Some(i),
            (false, Some(f)) => {
                if (i - f) as f64 >= SLIVER * flat.per_px {
                    let mid = (first + (f + i) / 2) % n;
                    let c = usual(&flat.colors.iter().map(|r| r[mid]).collect::<Vec<_>>());
                    let there = flat.colors.iter().filter(|r| apart(r[mid], c) <= TAU_COLOR).count() * 2 > flat.colors.len();
                    if there && palette.iter().chain(&missing).all(|p| apart(*p, c) > OTHER) {
                        missing.push(c);
                    }
                }
                from = None;
            }
            _ => {}
        }
    }
    (out, missing, unexplained)
}

impl Flat<'_> {
    /// The stretches without the labels printed in a box of their own: a slice reaches the rim, and between two stretches of
    /// one color what does not is printed on it.
    fn without_labels(&self, mut runs: Vec<Run>) -> Vec<Run> {
        let last = self.last_rings();
        // a box may give more than one: its own color and that of the letters on it
        let mut i = 0;
        while runs.len() > 2 && i < runs.len() {
            let k = runs.len();
            let a = runs[(i + k - 1) % k];
            let on = (1..=3.min(k - 2)).find(|m| {
                let b = runs[(i + m) % k];
                let wide = (0..*m).map(|j| runs[(i + j) % k]).map(|r| (r.to - r.from) as f64 / self.per_px).sum::<f64>();
                // a line is no box
                wide > THICK * LINE.max(LINE_OF_R * self.size) && apart(a.color, b.color) <= TAU_COLOR && (0..*m).all(|j| {
                    let r = runs[(i + j) % k];
                    let own = (r.from..r.to).filter(|j| last.iter().any(|ring| {
                        let c = self.at(*ring, *j as f64);
                        let d = apart(c, a.color).min(apart(c, b.color));
                        // between the box's color and a line's it is the blur of a narrow slice's own rim
                        d <= TAU_COLOR && d < 0.4 * apart(c, r.color) && [self.paper, [0.0; 3], [255.0; 3]].iter().all(|l| off(c, r.color, *l) > TAU_COLOR)
                    })).count();
                    apart(a.color, r.color) > 2.0 * TAU_COLOR && apart(self.paper, r.color) > OTHER && own * 3 > (r.to - r.from) * 2
                })
            });
            let Some(m) = on else {
                i += 1;
                continue;
            };
            runs.rotate_left((i + k - 1) % k);
            runs[0].to = runs[0].from + runs[..=m].iter().map(|r| r.to - r.from).sum::<usize>();
            runs[0].labelled = true;
            runs.drain(1..=m);
            i = 0;
        }
        // from the top again, as they came
        if let Some(first) = (0..runs.len()).min_by_key(|&i| runs[i].from) {
            runs.rotate_left(first);
        }
        runs
    }

    /// Just inside the rim, where a slice has its own color also when a box printed on it comes near.
    fn last_rings(&self) -> [f64; 2] {
        [1.5, 2.5].map(|px| 1.0 - (px / self.size).clamp(0.01, 0.05))
    }

    /// Lines from the middle out within a stretch: two slices of one color with a line between them.
    fn split(&self, r: &Run) -> Vec<Run> {
        let long = r.to - r.from;
        let margin = (2.0 * self.per_px).ceil() as usize;
        let line = (LINE.max(LINE_OF_R * self.size) * self.per_px).ceil() as usize;
        let mut lines: Vec<(usize, usize)> = Vec::new();
        if long > 4 * margin {
            // as wide as a pixel is on each ring: a line is no wider on an inner one, where it covers more directions
            let share = |i: usize, w: f64, other: bool| {
                let there = self.rings.iter().enumerate().filter(|(k, ring)| {
                    let w = (w * self.per_px / **ring).round() as usize;
                    (i - w..=i + w).any(|j| (apart(self.colors[*k][j % self.n], r.color) > TAU_COLOR) == other)
                }).count();
                there as f64 / self.rings.len() as f64
            };
            // and beside it is the slice again, where a letter has another beside it
            let side = (LINE.max(LINE_OF_R * self.size) * 1.2 * self.per_px).ceil() as usize;
            let on = |i: usize| share(i, 0.5, true) >= 0.95 && [i - side, i + side].iter().all(|j| *j < r.from + self.n || *j >= r.to + self.n || share(*j, 0.0, false) > 0.7);
            // it runs all the way out, where the side of a box with a label does not
            let last = self.last_rings();
            let out_to_rim = |i: usize| last.iter().any(|ring| (-1..=1).any(|d| apart(self.at(*ring, i as f64 + f64::from(d) * self.per_px), r.color) > TAU_COLOR));
            for i in (r.from + margin..r.to - margin).filter(|&i| on(i + self.n) && out_to_rim(i)) {
                match lines.last_mut() {
                    Some(l) if i <= l.1 + margin => l.1 = i,
                    _ => lines.push((i, i)),
                }
            }
        }
        let mut out = vec![*r];
        let mut begins_at_line = false;
        for (a, b) in lines.into_iter().filter(|l| l.1 - l.0 <= line) {
            let end = out.len() - 1;
            // at its beginning or its end it is the line beside it
            if a - out[end].from < 2 * margin {
                out[end].from = b + 1;
                begins_at_line = true;
                continue;
            }
            if r.to - b < 2 * margin {
                out[end].to = a;
                begins_at_line = true;
                continue;
            }
            out[end].to = a;
            out.push(Run { from: b + 1, to: r.to, color: r.color, labelled: false });
        }
        // a stretch all the way round begins nowhere, but where that is on a line
        if long == self.n && out.len() > 1 && !begins_at_line {
            let first = out.remove(0);
            let end = out.len() - 1;
            out[end].to = first.to + self.n;
        }
        out
    }

    /// Where the rim is drawn: an edge within a few pixels of it, on most of a stretch.
    fn rim_seen(&self, r: &Run) -> bool {
        // of a narrow one the middle: beside a gap the rim of the next slice begins
        let third = (r.to - r.from) / 3;
        let r = Run { from: r.from + third, to: r.to - third, ..*r };
        let seen = (r.from..r.to).filter(|&i| {
            let p: Vec<Color> = (-4..=4).map(|d| self.at(1.0 + f64::from(d) / self.size, i as f64)).collect();
            p.iter().any(|a| p.iter().any(|b| apart(*a, *b) > TAU_COLOR))
        }).count();
        seen * 5 >= (r.to - r.from) * 3
    }

    /// How far out from its place a slice is drawn, as a share of the radius: 0 for one in its place.
    fn pulled(&self, r: &Run) -> f64 {
        let half = self.turn((r.to - r.from) as f64) / 2.0;
        let step = 0.5 / self.size;
        let mut outs = Vec::new();
        for k in -4..=4 {
            let beside = f64::from(k) / 8.0;
            let i = r.mid() + beside * (r.to - r.from) as f64;
            let own = |out: f64| apart(self.at(out, i), r.color) <= TAU_COLOR;
            // from the last of its color out to the paper: its line lies between, and the rim is the line's middle. What has
            // its color beyond a stretch of paper is a title or a legend
            let mut bare = 0.0;
            let mut on_paper = |out: f64| {
                bare = if apart(self.at(out, i), self.paper) <= OTHER && !own(out) { bare + step } else { 0.0 };
                bare > PAPER_BETWEEN
            };
            let Some(last) = (0..).map(|d| 0.8 + f64::from(d) * step).take_while(|out| *out < 1.6 && !on_paper(*out)).scan(0, |off, out| {
                // a name printed across it ends sooner than the slice does
                *off = if own(out) { 0 } else { *off + 1 };
                Some((out, *off))
            }).filter(|(_, off)| *off == 0).last().map(|p| p.0) else { continue };
            let paper = (1..14).map(|d| last + f64::from(d) * step).find(|out| apart(self.at(*out, i), self.paper) <= OTHER).unwrap_or(last);
            let rim = (last + paper) / 2.0;
            // the rim is round its own tip: rim = e cos + root(1 - (e sin)^2)
            let (sin, cos) = (beside * 2.0 * half).sin_cos();
            let e = (1..4).fold(rim - 1.0, |e: f64, _| (rim - (1.0 - (e * sin).powi(2)).max(0.0).sqrt()) / cos.max(0.2));
            outs.push(e);
        }
        let e = middle(outs).unwrap_or(0.0);
        if apart(r.color, self.paper) > OTHER && e > (2.5 / self.size).max(0.02) && e < 0.6 { e } else { 0.0 }
    }

    /// The direction of the edge between two slices, each drawn as far `out` from its place as it says, and how far beside
    /// the middle it passes, as a share of the radius.
    fn edge(&self, a: &Run, b: &Run, out: [f64; 2]) -> (f64, f64) {
        let pulled = out.map(|e| e > 0.0);
        let b = if b.from + self.n / 2 < a.to { Run { from: b.from + self.n, to: b.to + self.n, ..*b } } else { *b };
        let nominal = (a.to as f64 - 1.0 + b.from as f64) / 2.0;
        let half = (b.from as f64 - a.to as f64 + 1.0).max(0.0) / 2.0;
        // half of a stretch is its own, so that the edge at its other side is not taken for this one
        let room = [a, &b].map(|r| (r.to - r.from) as f64 / 2.0);
        let mut places: Vec<(f64, f64)> = Vec::new();
        for ring in &self.rings {
            // a gap is as wide on every ring, and so covers more directions on an inner one
            let half = half * (0.65 / ring).max(1.0);
            let reach = half + 4.0 * self.per_px / ring;
            let step = self.per_px / ring / 4.0;
            let cross = |own: Color, from: f64, way: f64, most: f64| -> Option<f64> {
                let mut last = apart(self.at(*ring, from), own);
                if last > TAU_COLOR / 2.0 {
                    return None;
                }
                // half way to the color it changes into
                let mut far = 0.0f64;
                let seen: Vec<(f64, f64)> = (1..).map(|k| f64::from(k) * step).take_while(|d| *d <= most).map(|d| {
                    let v = apart(self.at(*ring, from + way * d), own);
                    far = far.max(v);
                    (d, v)
                }).collect();
                // the first flat after the change is what it changes into: a line, a gap or the other slice
                let mut top = 0.0f64;
                for w in seen.windows(4) {
                    if w[0].1 > OTHER && (w[3].1 - w[0].1).abs() < 0.08 * w[0].1 {
                        top = w[0].1;
                        break;
                    }
                }
                let half = if top > 0.0 { top } else { far } / 2.0;
                if half < 3.0 {
                    return None;
                }
                for (d, v) in seen {
                    if v >= half {
                        return Some(from + way * (d - step * (v - half) / (v - last).max(1e-9)));
                    }
                    last = v;
                }
                None
            };
            let (la, lb) = (reach.min(room[0] + half), reach.min(room[1] + half));
            let (p, q) = (cross(a.color, nominal - la, 1.0, la + reach), cross(b.color, nominal + lb, -1.0, lb + reach));
            // the edge of a slice pulled out runs to its own tip, which lies out along its middle
            let tip = |r: &Run, e: f64| (e * (self.turn((r.to - r.from) as f64) / 2.0).sin() / ring).clamp(-1.0, 1.0).asin() / TAU * self.n as f64;
            // beside one in its place, whose edge runs to the pie's middle, that is the one to go by
            let place = match (pulled, p, q) {
                ([false, true], Some(p), _) => p,
                ([true, false], _, Some(q)) => q,
                ([false, false], Some(p), Some(q)) => (p + q) / 2.0,
                ([true, true], Some(p), Some(q)) => (p + tip(a, out[0]) + q - tip(&b, out[1])) / 2.0,
                _ => continue,
            };
            places.push((1.0 / ring, place));
        }
        if places.len() < 5 {
            return (nominal, 0.0);
        }
        // a middle that is off shows in the edge turning from the inside out: place = direction + beside / ring
        let mut slopes = Vec::new();
        for (i, p) in places.iter().enumerate() {
            slopes.extend(places[..i].iter().filter(|q| (q.0 - p.0).abs() > 0.15).map(|q| (p.1 - q.1) / (p.0 - q.0)));
        }
        let beside = self.turn(middle(slopes).unwrap_or(0.0));
        (middle(places.iter().map(|p| p.1).collect()).unwrap_or(nominal), beside)
    }
}

/// A pie less than this large beside the largest is something else.
const BESIDE: f64 = 0.5;

/// Every pie on the figure, by rows from the top left. What cannot be read of one is no pie where others can.
pub fn read_pies(src: &PixelSource, paper: Color) -> Result<Vec<PieRead>, PieMiss> {
    let side = src.width.min(src.height) as f64;
    let (mut all, apart) = pie_outlines(src, (side * SMALLEST / 2.0).max(12.0));
    let largest = all.iter().map(|o| o[0].a).fold(0.0, f64::max);
    all.retain(|o| o[0].a >= BESIDE * largest);
    all.sort_by(|p, q| ((p[0].y / largest).round(), p[0].x).partial_cmp(&((q[0].y / largest).round(), q[0].x)).unwrap_or(std::cmp::Ordering::Equal));
    // of a single one it could also be that its slices all stand apart
    match (all.len(), apart) {
        (0, Some(o)) => all.push(vec![o]),
        (1, Some(o)) => all[0].push(o),
        _ => {}
    }
    let mut why = PieMiss::NoCircle;
    let mut out = Vec::new();
    for ways in all {
        // of the outlines it could have, a tilted one has the one that explains best what is drawn, as the others take in the
        // wall under its top; a round one the one whose middle the edges run to
        let tilted = ways[0].b <= TILTED * ways[0].a;
        let ways = if tilted && ways.len() > 1 {
            let left: Vec<f64> = ways.iter().map(|o| unexplained(src, paper, o)).collect();
            (0..ways.len()).min_by(|&a, &b| left[a].total_cmp(&left[b])).map(|i| vec![ways[i]]).unwrap_or_default()
        } else {
            ways
        };
        let mut best: Option<Tried> = None;
        for o in ways {
            match slices(src, paper, &o) {
                Ok(t) => {
                    if best.as_ref().is_none_or(|b| t.drift < 0.8 * b.drift) {
                        best = Some(t);
                    }
                }
                Err(e) => why = e,
            }
            if best.as_ref().is_some_and(|b| b.drift < 0.3) {
                break;
            }
        }
        out.extend(best.map(|b| b.pie));
    }
    if out.is_empty() { Err(why) } else { Ok(out) }
}

/// The pie of a figure that has one.
pub fn read_pie(src: &PixelSource, paper: Color) -> Result<PieRead, PieMiss> {
    let mut all = read_pies(src, paper)?;
    if all.len() > 1 {
        return Err(PieMiss::Several(all.len()));
    }
    all.pop().ok_or(PieMiss::NoCircle)
}

/// One pie read about the middle of an outline.
struct Tried {
    pie: PieRead,
    /// By how many pixels its slices' edges pass beside that middle.
    drift: f64,
}

/// The way round divided into stretches of one color.
fn divided(flat: &Flat) -> (Vec<Run>, Vec<Color>, f64) {
    let mut palette = flat.palette();
    if palette.iter().all(|c| apart(*c, flat.paper) > OTHER) {
        palette.push(flat.paper);
    }
    let mut found = stretches(flat, &palette);
    for _ in 0..2 {
        if found.1.is_empty() {
            break;
        }
        palette.append(&mut found.1);
        found = stretches(flat, &palette);
    }
    found
}

/// How much of what is drawn is left unexplained by slices that meet in the middle of the outline.
fn unexplained(src: &PixelSource, paper: Color, o: &Outline) -> f64 {
    divided(&Flat::of(src, *o, (0.0, 0.0), paper, true)).2
}

impl Flat<'_> {
    /// The straight line between two slices, followed from the rim inward: its normal and how far from the middle it runs, on
    /// the outline drawn round with radius 1.
    fn line_between(&self, a: &Run, b: &Run) -> Option<((f64, f64), f64)> {
        let start = if b.from < a.to.saturating_sub(self.n / 2) { b.from + self.n } else { b.from };
        let mut turn = self.turn((a.to as f64 - 1.0 + start as f64) / 2.0);
        let reach = 6.0 + (start as f64 - a.to as f64).max(0.0) / self.per_px / 2.0;
        let mut points: Vec<(f64, f64)> = Vec::new();
        for k in 0..40 {
            let ring = 0.94 - 0.02 * f64::from(k);
            if let [.., p, _, _, _, q] = points[..] {
                // where the last of it points to
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let by = (q.0.hypot(q.1) - ring) / dx.hypot(dy).max(1e-9);
                turn = (q.1 + by * dy).atan2(q.0 + by * dx);
            }
            let step = 0.5 / self.size / ring;
            let many = (2.0 * reach) as i32;
            // to which of the two each place belongs, and what is neither says nothing
            let side: Vec<f64> = (-many..=many).map(|j| {
                let t = turn + f64::from(j) * step;
                let (x, y) = self.place(ring, t);
                let c = at(self.src, x, y).unwrap_or(self.paper);
                let (p, q) = (apart(c, a.color), apart(c, b.color));
                if p.min(q) > 2.0 * TAU_COLOR { 0.0 } else { (q - p).clamp(-TAU_COLOR, TAU_COLOR) / TAU_COLOR }
            }).collect();
            let mut is: f64 = -side.iter().sum::<f64>();
            let mut best = (f64::MIN, 0, 0);
            for (j, s) in side.iter().enumerate() {
                is += 2.0 * s;
                if is > best.0 + 1e-9 {
                    best = (is, j, j);
                } else if is > best.0 - 0.2 && j == best.2 + 1 {
                    best.2 = j;
                }
            }
            if best.0 > f64::from(many) {
                let t = turn + ((best.1 + best.2) as f64 / 2.0 + 0.5 - f64::from(many)) * step;
                points.push((ring * t.cos(), ring * t.sin()));
            }
        }
        self.line_through(&points)
    }

    /// The straight line most of these places lie on: its normal, and how far from the middle it runs.
    fn line_through(&self, points: &[(f64, f64)]) -> Option<((f64, f64), f64)> {
        let near = 1.0 / self.size;
        let mut found: Option<(usize, (f64, f64), f64)> = None;
        for (i, p) in points.iter().enumerate() {
            for q in points[..i].iter().filter(|q| (q.0 - p.0).hypot(q.1 - p.1) > 0.25) {
                let long = (q.0 - p.0).hypot(q.1 - p.1);
                let normal = ((p.1 - q.1) / long, (q.0 - p.0) / long);
                let off = normal.0 * p.0 + normal.1 * p.1;
                let on = points.iter().filter(|r| (normal.0 * r.0 + normal.1 * r.1 - off).abs() < near).count();
                if found.is_none_or(|f| on > f.0) {
                    found = Some((on, normal, off));
                }
            }
        }
        found.filter(|f| f.0 >= 12).map(|f| (f.1, f.2))
    }

    /// A strip of one color followed from the rim inward: its two sides on each ring, as places on the outline drawn round
    /// with radius 1.
    fn sides(&self, r: &Run) -> Vec<[(f64, f64); 2]> {
        let mut out: Vec<[(f64, f64); 2]> = Vec::new();
        let (mut turn, mut wide) = (self.turn(r.mid()), self.turn((r.to - r.from) as f64));
        for k in 0..32 {
            let ring = 0.94 - 0.02 * f64::from(k);
            if let [.., p, _, _, q] = out[..] {
                let mid = |s: [(f64, f64); 2]| ((s[0].0 + s[1].0) / 2.0, (s[0].1 + s[1].1) / 2.0);
                let (p, q) = (mid(p), mid(q));
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let by = (q.0.hypot(q.1) - ring) / dx.hypot(dy).max(1e-9);
                turn = (q.1 + by * dy).atan2(q.0 + by * dx);
            }
            let step = 0.25 / self.size / ring;
            let own = |j: i32| apart(self.at(ring, (turn + f64::from(j) * step) / TAU * self.n as f64), r.color) <= 2.0 * TAU_COLOR;
            let most = (1.5 * wide / step) as i32;
            let Some(start) = (0..=most / 2).flat_map(|j| [j, -j]).find(|&j| own(j)) else { continue };
            let end = |way: i32| (1..=most).take_while(|j| own(start + way * j)).last().unwrap_or(0);
            let (a, b) = (start - end(-1), start + end(1));
            wide = (f64::from(b - a) * step).max(4.0 * step);
            let place = |j: i32| { let t = turn + f64::from(j) * step; (ring * t.cos(), ring * t.sin()) };
            out.push([place(a), place(b)]);
        }
        out
    }

    /// What stays as wide all the way in is no slice, which narrows toward the middle: it is the side wall of a slice of a
    /// tilted pie, seen where the next slice stands apart from it.
    fn is_wall(&self, r: &Run) -> bool {
        if self.o.b > TILTED * self.o.a || self.turn((r.to - r.from) as f64) > 0.35 || apart(r.color, self.paper) <= OTHER {
            return false;
        }
        let wide: Vec<f64> = self.sides(r).iter().map(|s| (s[0].0 - s[1].0).hypot(s[0].1 - s[1].1)).collect();
        if wide.len() < 15 {
            return false;
        }
        let third = wide.len() / 3;
        let (out, inner) = (middle(wide[..third].to_vec()), middle(wide[wide.len() - third..].to_vec()));
        out.zip(inner).is_some_and(|(o, i)| i > 0.75 * o)
    }

    /// Where the slices of a tilted pie meet. In perspective that is above the middle of its outline, or below it where it is
    /// seen from under.
    fn meeting(&self) -> f64 {
        let runs = self.without_labels(divided(self).0);
        let wide: Vec<&Run> = runs.iter().filter(|r| (r.to - r.from) as f64 / self.per_px > LINE.max(LINE_OF_R * self.size) && !self.is_wall(r)).collect();
        let k = wide.len();
        let lines: Vec<((f64, f64), f64)> = (0..k).filter(|_| k > 1).map(|i| (wide[i], wide[(i + 1) % k]))
            .filter(|(a, b)| [a.color, b.color].iter().all(|c| apart(*c, self.paper) > OTHER) && apart(a.color, b.color) > OTHER)
            .filter_map(|(a, b)| self.line_between(a, b)).collect();
        // where slices stand apart: the middle of what is seen between them
        let gaps = runs.iter().filter(|r| self.is_wall(r)).filter_map(|r| {
            let mid: Vec<(f64, f64)> = self.sides(r).iter().map(|s| ((s[0].0 + s[1].0) / 2.0, (s[0].1 + s[1].1) / 2.0)).collect();
            self.line_through(&mid)
        });
        let lines: Vec<((f64, f64), f64)> = lines.into_iter().chain(gaps).collect();
        // the more level a line, the more it says about how high they meet
        let mut each: Vec<(f64, f64)> = lines.iter().filter(|l| l.0.1.abs() > 0.1).map(|l| (l.1 / l.0.1, l.0.1.abs())).collect();
        each.sort_by(|a, b| a.0.total_cmp(&b.0));
        let half = each.iter().map(|e| e.1).sum::<f64>() / 2.0;
        let mut sum = 0.0;
        let tip = each.iter().find(|e| { sum += e.1; sum >= half }).map_or(0.0, |e| e.0);
        let beside = |tip: f64| lines.iter().map(|l| (l.0.1 * tip - l.1).abs()).sum::<f64>() / lines.len().max(1) as f64 * self.size;
        if tip.abs() < 0.6 && beside(0.0) > MEETS && beside(tip) < 0.5 * beside(0.0) { tip } else { 0.0 }
    }
}

fn slices(src: &PixelSource, paper: Color, o: &Outline) -> Result<Tried, PieMiss> {
    let tip = if o.b > TILTED * o.a { 0.0 } else { Flat::of(src, *o, (0.0, 0.0), paper, false).meeting() };
    tried(src, paper, o, (0.0, tip))
}

fn tried(src: &PixelSource, paper: Color, o: &Outline, tip: (f64, f64)) -> Result<Tried, PieMiss> {
    let flat = Flat::of(src, *o, tip, paper, false);
    let divided = divided(&flat);
    let n = flat.n;
    // a line covers more directions the nearer it comes to the middle: its width is what it is half the way out
    let half_out = flat.rings.iter().sum::<f64>() / flat.rings.len() as f64;
    let px = |r: &Run| (r.to - r.from) as f64 / flat.per_px * half_out;
    let line = LINE.max(LINE_OF_R * flat.size);
    let runs: Vec<Run> = flat.without_labels(divided.0).iter().flat_map(|r| if r.labelled { vec![*r] } else { flat.split(r) }).collect();
    // the lines between slices: one color that comes back between wide ones
    let wide: Vec<usize> = (0..runs.len()).filter(|&i| px(&runs[i]) > line).collect();
    let narrow: Vec<bool> = runs.iter().map(|r| px(r) <= line).collect();
    let mut lines: Vec<(Color, usize)> = vec![(paper, 0)];
    for i in (0..runs.len()).filter(|&i| px(&runs[i]) <= THICK * line) {
        match lines.iter_mut().find(|l| apart(l.0, runs[i].color) <= TAU_COLOR) {
            Some(l) => l.1 += 1,
            None => lines.push((runs[i].color, 1)),
        }
    }
    let is_line = |c: Color| {
        let dull = [[255.0; 3], [0.0; 3], paper].iter().any(|l| apart(*l, c) <= 2.0 * TAU_COLOR);
        lines.iter().any(|l| apart(l.0, c) <= TAU_COLOR && (l.1 >= 2 || (dull && l.1 * 3 >= wide.len())))
    };
    let k = runs.len();
    #[derive(Clone, Copy, PartialEq)]
    enum Is {
        Slice,
        Between,
    }
    // a slice of a donut pulled far out leaves only a gap where the others are: it is looked for farther out
    let farther_out = |r: &Run| {
        let there: Vec<Color> = (10..=30).map(|d| flat.at(f64::from(d) * 0.05, r.mid())).filter(|c| apart(*c, paper) > TAU_COLOR).collect();
        let c = usual(&there);
        (there.iter().filter(|o| apart(**o, c) <= TAU_COLOR).count() >= 3).then_some(c)
    };
    let mut runs = runs;
    for i in 0..k {
        if px(&runs[i]) > 2.0 * line && apart(runs[i].color, paper) <= OTHER && !flat.rim_seen(&runs[i]) {
            if let Some(c) = farther_out(&runs[i]) {
                runs[i].color = c;
            }
        }
    }
    let runs = runs;
    let beside = |i: usize, step: usize| runs[(i + step) % k].color;
    // where a slice is pulled out two lines and a gap lie side by side
    let thick = |r: &Run| px(r) <= THICK * line && lines.iter().any(|l| l.1 >= 3 && apart(l.0, r.color) <= TAU_COLOR);
    let what: Vec<Is> = (0..k).map(|i| {
        let r = &runs[i];
        if thick(r) || flat.is_wall(r) {
            return Is::Between;
        }
        let gap = px(r) <= 3.0 * line && [1, k - 1].iter().any(|s| flat.pulled(&runs[(i + s) % k]) > 0.0 || flat.pulled(&runs[(i + 2 * s) % k]) > 0.0);
        if apart(r.color, paper) <= OTHER && (gap || !flat.rim_seen(r)) {
            return Is::Between;
        }
        // the blur of an edge lies between the colors beside it, or between one of them and the line's
        let blurred = || {
            let (a, b) = (beside(i, 1), beside(i, k - 1));
            px(r) < SLIVER && [(a, b), (a, paper), (b, paper), (a, [0.0; 3]), (b, [0.0; 3])].iter().any(|(p, q)| off(r.color, *p, *q) <= TAU_COLOR)
        };
        if (r.to - r.from) as f64 / flat.per_px < SLIVER || narrow[i] && (is_line(r.color) || blurred()) {
            return Is::Between;
        }
        Is::Slice
    }).collect();
    // half a pie and a gauge leave a part of the way round open, with nothing farther out
    let open = (0..k).filter(|&i| what[i] == Is::Between && apart(runs[i].color, paper) <= OTHER && flat.turn((runs[i].to - runs[i].from) as f64) > OPEN && [1, k - 1].iter().all(|s| flat.pulled(&runs[(i + s) % k]) == 0.0))
        .max_by_key(|&i| runs[i].to - runs[i].from).map(|i| runs[i]);
    let mut kept: Vec<Run> = (0..k).filter(|&i| what[i] == Is::Slice).map(|i| runs[i]).collect();
    if kept.len() < 2 {
        return Err(PieMiss::NoSlices);
    }
    // a color that changes little by little is one slice's, shaded: between two slices there is an edge
    let mut i = 0;
    while i < kept.len() && kept.len() > 1 {
        let next = (i + 1) % kept.len();
        let (a, b) = (kept[i], kept[next]);
        let start = if b.from < a.from { b.from + n } else { b.from };
        let touching = start <= a.to + 1;
        if touching && apart(a.color, b.color) < 2.0 * TAU_COLOR {
            let w = 1.5 * flat.per_px;
            let steps: Vec<f64> = flat.rings.iter().map(|ring| apart(flat.at(*ring, a.to as f64 - w / ring), flat.at(*ring, a.to as f64 + w / ring))).collect();
            if middle(steps).is_some_and(|s| s < 0.5 * apart(a.color, b.color)) {
                kept[i].to = start + (b.to - b.from);
                if b.to - b.from > a.to - a.from {
                    kept[i].color = b.color;
                }
                kept.remove(next);
                if next < i {
                    i -= 1;
                }
                continue;
            }
        }
        i += 1;
    }
    if kept.len() < 2 {
        return Err(PieMiss::NoSlices);
    }
    let last_before = |kept: &[Run]| open.and_then(|o| (0..kept.len()).min_by_key(|&i| (o.from % n + n - kept[i].to % n) % n));
    let mut edges: Vec<f64>;
    let mut drift: f64;
    loop {
        let k = kept.len();
        let outs: Vec<f64> = kept.iter().map(|r| flat.pulled(r)).collect();
        let of: Vec<(f64, f64)> = (0..k).map(|i| flat.edge(&kept[i], &kept[(i + 1) % k], [outs[i], outs[(i + 1) % k]])).collect();
        edges = of.iter().map(|e| flat.turn(e.0).rem_euclid(TAU)).collect();
        drift = of.iter().map(|e| e.1.abs()).sum::<f64>() / k as f64 * flat.size;
        // its two edges are one: a gap or a line that was taken for a slice
        let last = last_before(&kept);
        let beside_open = |i: usize| last.is_some_and(|l| i == l || i == (l + 1) % k);
        let none = (0..k).filter(|&i| !beside_open(i)).find(|&i| {
            let seen = flat.turn((kept[i].to - kept[i].from) as f64);
            let wide = seen + (edges[i] - edges[(i + k - 1) % k] - seen + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            wide * flat.size < 0.7 * SLIVER && seen < 0.4 * TAU
        });
        match none {
            Some(i) if k > 2 => drop(kept.remove(i)),
            Some(_) => return Err(PieMiss::NoSlices),
            None => break,
        }
    }
    let k = kept.len();
    // the two sides of what is open are the first slice's beginning and the last one's end
    let ends = open.and_then(|o| {
        let last = last_before(&kept)?;
        let gap = [&kept[last], &kept[(last + 1) % k]];
        let from = flat.turn(flat.edge(&o, gap[1], [1.0, 0.0]).0).rem_euclid(TAU);
        Some((last, flat.turn(flat.edge(gap[0], &o, [0.0, 1.0]).0).rem_euclid(TAU), from))
    });
    let mut found: Vec<PieSlice> = (0..k).map(|i| {
        let (mut from, mut end) = (edges[(i + k - 1) % k], edges[i]);
        if let Some((last, to, start)) = ends {
            end = if i == last { to } else { end };
            from = if i == (last + 1) % k { start } else { from };
        }
        let to = from + (end - from).rem_euclid(TAU);
        PieSlice { from, to, rim: [flat.place(1.0, from), flat.place(1.0, to)], color: kept[i].color, pulled_out: flat.pulled(&kept[i]) }
    }).collect();
    let from_top = |s: &PieSlice| {
        let d = (s.from + TAU / 4.0).rem_euclid(TAU);
        d.min(TAU - d)
    };
    let top = (0..k).min_by(|&a, &b| from_top(&found[a]).total_cmp(&from_top(&found[b]))).unwrap_or(0);
    found.rotate_left(ends.map_or(top, |e| (e.0 + 1) % k));
    let sweep = if ends.is_some() { found.iter().map(|s| s.to - s.from).sum() } else { TAU };
    Ok(Tried { pie: PieRead { x: o.x, y: o.y, r: o.a, b: o.b, tip: (o.x + tip.0 * o.a, o.y + tip.1 * o.b), sweep, slices: found }, drift })
}
