//! Reads a round pie or donut chart: its outline, and the directions its slices meet in. Along each direction from the
//! middle the commonest color is taken, so what is printed on a slice does not count; where it changes, a slice ends.
//! Cases: docs/v3.8-autotrace-cases.md.

use super::circles::{find_circles, Circle};
use super::sample_pixel::PixelSource;
use std::f64::consts::TAU;

#[derive(Debug, Clone, PartialEq)]
pub struct PieSlice {
    /// Where it starts and ends, in radians clockwise from three o'clock; `to` is above `from`.
    pub from: f64,
    pub to: f64,
    pub color: [f64; 3],
    /// It stands away from the others, and is measured between its neighbors' edges.
    pub pulled_out: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PieRead {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    /// Clockwise, the first the one that starts nearest twelve o'clock.
    pub slices: Vec<PieSlice>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PieMiss {
    /// No circle large enough: a tilted pie, half a one, or one whose slices all stand apart.
    NoCircle,
    /// More than one pie.
    Several(usize),
    /// A circle, but no two slices in it.
    NoSlices,
    /// Slices next to each other are pulled out, so nothing says where one ends and the other begins.
    PulledApart,
}

/// Two colors this far apart are two slices'.
const OTHER: f64 = 24.0;
/// And within a slice a color changes less than this from one direction to those next to it.
const CHANGE: f64 = 10.0;
/// A line between slices is at most this wide, in pixels, or this share of the radius.
const LINE: f64 = 5.0;
const LINE_OF_R: f64 = 0.03;
/// This many pixels of one color are more than an edge.
const FLAT: f64 = 2.0;
/// A pie is at least this wide, as a share of the picture's shorter side.
const LARGE: f64 = 0.3;

fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// How far a color is from the straight way between two others.
fn off(c: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let along: f64 = (0..3).map(|k| (c[k] - a[k]) * (b[k] - a[k])).sum();
    let long = (0..3).map(|k| (b[k] - a[k]).powi(2)).sum::<f64>().max(1e-9);
    let t = (along / long).clamp(0.0, 1.0);
    apart(c, [0, 1, 2].map(|k| a[k] + t * (b[k] - a[k])))
}

fn at(src: &PixelSource, x: f64, y: f64) -> Option<[f64; 3]> {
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
fn usual(colors: &[[f64; 3]]) -> [f64; 3] {
    let far = |c: &[f64; 3]| colors.iter().map(|o| apart(*c, *o)).sum::<f64>();
    colors.iter().copied().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or([255.0; 3])
}

/// A stretch of directions of one color, by their numbers; `to` is past its last, and may be past the whole turn.
#[derive(Debug, Clone, Copy)]
struct Run {
    from: usize,
    to: usize,
    color: [f64; 3],
}

/// The stretches of one color. An edge fades over `fade` directions, so each is compared with the one that far back:
/// two slices of nearly one color differ little from one direction to the next.
fn runs(colors: &[[f64; 3]], fade: usize) -> Vec<Run> {
    let n = colors.len();
    // begin where a color changes, so that no stretch is cut in two
    let Some(first) = (0..n).find(|&i| apart(colors[i], colors[(i + n - fade) % n]) > CHANGE) else {
        return vec![Run { from: 0, to: n, color: colors[0] }];
    };
    let mut out: Vec<Run> = Vec::new();
    for i in first..first + n {
        let c = colors[i % n];
        match out.last_mut() {
            Some(r) if apart(c, colors[r.from.max(i - fade) % n]) <= CHANGE => r.to = i + 1,
            _ => out.push(Run { from: i, to: i + 1, color: c }),
        }
    }
    for r in &mut out {
        r.color = colors[(r.from + (r.to - r.from) / 2) % n];
    }
    out
}

/// The stretches without those that are `printed` on a slice, whose two sides are one stretch.
fn joined(all: &[Run], printed: &[bool], n: usize) -> Vec<Run> {
    let k = all.len();
    let Some(first) = (0..k).find(|&i| !printed[i]) else { return all.to_vec() };
    let mut out: Vec<Run> = vec![all[first]];
    for i in first + 1..=first + k {
        if printed[i % k] {
            continue;
        }
        let r = Run { from: all[i % k].from + i / k * n, to: all[i % k].to + i / k * n, ..all[i % k] };
        let last = out.len() - 1;
        if !printed[(i - 1) % k] {
            out.push(r);
        } else {
            out[last].to = r.to;
        }
    }
    // the first came round again at the end: by itself, or joined to the last
    let end = out.len() - 1;
    if end > 0 && printed[(first + k - 1) % k] {
        out.remove(0);
    } else if end > 0 {
        out.pop();
    }
    out
}

/// The circle that is the pie: the largest there is.
fn outline(src: &PixelSource) -> Result<Circle, PieMiss> {
    let side = src.width.min(src.height) as f64;
    let all = find_circles(src, (0.0, 0.0, src.width as f64, src.height as f64), (side * LARGE / 2.0, side * 0.55));
    let largest = all.iter().copied().max_by(|a, b| a.r.total_cmp(&b.r)).ok_or(PieMiss::NoCircle)?;
    let others = all.iter().filter(|c| c.r > 0.6 * largest.r && (c.x - largest.x).hypot(c.y - largest.y) > c.r.max(largest.r)).count();
    if others > 0 {
        return Err(PieMiss::Several(others + 1));
    }
    Ok(largest)
}

pub fn read_pie(src: &PixelSource, paper: [f64; 3]) -> Result<PieRead, PieMiss> {
    let c = outline(src)?;
    let n = ((TAU * c.r * 2.0).ceil() as usize).clamp(720, 7200);
    let turn = |i: f64| TAU * i / n as f64;
    let ring = |share: f64| -> Vec<[f64; 3]> {
        (0..n).map(|i| at(src, c.x + share * c.r * turn(i as f64).cos(), c.y + share * c.r * turn(i as f64).sin()).unwrap_or(paper)).collect()
    };
    // the hole of a donut is paper all the way round
    let rings: Vec<Vec<[f64; 3]>> = (7..=19).map(|k| ring(f64::from(k) * 0.05)).filter(|r| r.iter().filter(|p| apart(**p, paper) > CHANGE).count() * 5 > n).collect();
    let rings = if rings.is_empty() { (7..=19).map(|k| ring(f64::from(k) * 0.05)).collect() } else { rings };
    let colors: Vec<[f64; 3]> = (0..n).map(|i| usual(&rings.iter().map(|r| r[i]).collect::<Vec<_>>())).collect();
    // a pixel, half the way out, in directions
    let pixel = n as f64 / (TAU * 0.65 * c.r);
    let wide = |r: &Run| (r.to - r.from) as f64 / pixel;
    let all = runs(&colors, (2.0 * pixel).ceil() as usize);
    let line = LINE.max(LINE_OF_R * c.r);
    // a line runs all the way out; a letter of what is printed on a slice does not
    let (count, all_out) = (all.len(), |r: &Run, slice: [f64; 3]| {
        let i = (r.from + (r.to - r.from) / 2) % n;
        rings.iter().filter(|ring| apart(ring[i], slice) > OTHER).count() * 10 >= rings.len() * 9
    });
    let narrow = |i: usize| wide(&all[i % count]) <= line;
    let mut printed = vec![false; count];
    for i in (0..count).filter(|&i| !narrow(i)) {
        // the narrow stretches from here to the next wide one: letters where it goes on in the same color
        let next = (i + 1..=i + count).find(|&j| !narrow(j)).unwrap_or(i + count);
        let between = i + 1..next;
        if apart(all[i].color, all[next % count].color) <= OTHER && !between.clone().any(|j| all_out(&all[j % count], all[i].color)) {
            between.for_each(|j| printed[j % count] = true);
        }
    }
    let all: Vec<Run> = joined(&all, &printed, n).into_iter().filter(|r| wide(r) >= 1.0).collect();
    // a narrow stretch is a line in white, black, the paper's color or one that comes back between other slices, and
    // else a slice; an edge that fades is of no one color for this long
    let flat: Vec<[f64; 3]> = all.iter().filter(|r| wide(r) >= FLAT && wide(r) <= line).map(|r| r.color).collect();
    let is_line = |c: [f64; 3]| {
        [[255.0; 3], [0.0; 3], paper].iter().any(|l| apart(*l, c) <= 2.0 * OTHER) || flat.iter().filter(|o| apart(**o, c) <= OTHER).count() >= 2
    };
    // an edge's own color, and its halo in a compressed picture, lie between the colors on its two sides
    let large = |i: usize, step: usize| (1..=all.len()).map(|d| all[(i + d * step) % all.len()]).find(|r| wide(r) > line).map(|r| r.color);
    let between = |i: usize| {
        let (Some(a), Some(b)) = (large(i, 1), large(i, all.len() - 1)) else { return true };
        [(a, b), (a, paper), (b, paper), (a, [0.0; 3]), (b, [0.0; 3])].iter().any(|(p, q)| off(all[i].color, *p, *q) <= OTHER)
    };
    let slices: Vec<Run> = (0..all.len()).filter(|&i| wide(&all[i]) > line || (wide(&all[i]) >= FLAT && !is_line(all[i].color) && !between(i))).map(|i| all[i]).collect();
    // what is paper from the middle out is the gap beside a slice pulled out, unless the slices themselves are paper
    let edge_seen = |r: &Run| {
        let of = r.from..r.to;
        let len = of.len();
        let seen = of.filter(|&i| {
            let (cos, sin) = (turn(i as f64).cos(), turn(i as f64).sin());
            let p: Vec<[f64; 3]> = (-4..=4).filter_map(|d| at(src, c.x + (c.r + f64::from(d)) * cos, c.y + (c.r + f64::from(d)) * sin)).collect();
            p.iter().any(|a| p.iter().any(|b| apart(*a, *b) > CHANGE))
        }).count();
        seen * 5 >= len * 3
    };
    #[derive(Clone, Copy, PartialEq)]
    enum Is {
        Slice,
        Out,
        Gap,
    }
    let what: Vec<Is> = slices.iter().map(|r| match (edge_seen(r), apart(r.color, paper) <= CHANGE) {
        (true, _) => Is::Slice,
        (false, false) => Is::Out,
        (false, true) => Is::Gap,
    }).collect();
    let farther_out = |i: f64| {
        let colors: Vec<[f64; 3]> = (20..=30).filter_map(|d| at(src, c.x + f64::from(d) * 0.05 * c.r * turn(i).cos(), c.y + f64::from(d) * 0.05 * c.r * turn(i).sin())).filter(|p| apart(*p, paper) > CHANGE).collect();
        (colors.len() >= 3).then(|| usual(&colors))
    };
    let k = slices.len();
    let mut found: Vec<PieSlice> = Vec::new();
    let mut i = (0..k).find(|&i| what[i] == Is::Slice).ok_or(PieMiss::NoSlices)?;
    let first = i;
    let nth = |i: usize| slices[i % k];
    let past = |i: usize| (i / k * n) as f64;
    let mut edges: Vec<f64> = Vec::new();
    while i < first + k {
        // a slice pulled out, with the gaps beside it, is one stretch between two slices that stand in place
        let mut j = i + 1;
        while what[j % k] != Is::Slice && j < first + k {
            j += 1;
        }
        let outs: Vec<usize> = (i + 1..j).filter(|&g| what[g % k] == Is::Out).collect();
        if outs.len() > 1 {
            return Err(PieMiss::PulledApart);
        }
        let (here, next) = (nth(i), nth(j));
        found.push(PieSlice { from: 0.0, to: 0.0, color: here.color, pulled_out: false });
        // a donut's slice pulled far out leaves only the gap where the others are: it is looked for farther out
        let (left, right) = (here.to as f64 + past(i), next.from as f64 + past(j));
        let color = match outs.first() {
            Some(&o) => Some(nth(o).color),
            None if j > i + 1 && (right - left) / pixel > 2.0 * line => Some(farther_out((left + right) / 2.0).ok_or(PieMiss::NoCircle)?),
            None => None,
        };
        if let Some(color) = color {
            edges.push(here.to as f64 + past(i));
            found.push(PieSlice { from: 0.0, to: 0.0, color, pulled_out: true });
            edges.push(next.from as f64 + past(j));
        } else {
            edges.push((here.to as f64 + past(i) + next.from as f64 + past(j)) / 2.0);
        }
        i = j;
    }
    if found.len() < 2 {
        return Err(PieMiss::NoSlices);
    }
    // the first direction of a run is half a step before its middle
    let edges: Vec<f64> = edges.iter().map(|e| turn(e - 0.5)).collect();
    let last = found.len() - 1;
    for (s, slice) in found.iter_mut().enumerate() {
        slice.to = edges[s];
        slice.from = if s == 0 { edges[last] - TAU } else { edges[s - 1] };
    }
    let from_top = |s: &PieSlice| {
        let d = (s.from + TAU / 4.0).rem_euclid(TAU);
        d.min(TAU - d)
    };
    let top = (0..found.len()).min_by(|&a, &b| from_top(&found[a]).total_cmp(&from_top(&found[b]))).unwrap_or(0);
    found.rotate_left(top);
    Ok(PieRead { x: c.x, y: c.y, r: c.r, slices: found })
}
