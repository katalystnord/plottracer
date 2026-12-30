//! Where the pieces of one line are apart and its ink is drawn between them, the ink is followed: a straight step over a
//! line that swings there would record what nobody drew. Cases: docs/v3.8-broken-line-cases.md.

use super::find_lines::geom::Pt;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Ink is followed over a break in it no wider than twice this, px.
const NEAR: isize = 2;
/// A step beside the ink costs as much as this many in it.
const BESIDE: u32 = 4;
/// Ink this near a straight step, px, is what the step goes along: a dash, a dot.
const ON_IT: f64 = 6.0;
/// A gap narrower than this, px, is only a gap.
const NARROW: f64 = 10.0;

/// What is drawn between two pieces of a line.
#[derive(Debug, Clone, PartialEq)]
pub enum Between {
    /// The line itself: its way from the one to the other, without its two ends.
    Drawn(Vec<Pt>),
    /// Nothing, or parts of it that lie on a straight step.
    Nothing,
    /// Ink of this line that lies elsewhere and does not join the two.
    Elsewhere,
}

/// A part of the picture, px, the far edges past it.
#[derive(Debug, Clone, Copy)]
pub struct Part {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

/// The cheapest ways from a pixel through the ink, to every pixel that can be reached.
struct Ways {
    part: Part,
    cost: Vec<u32>,
    from: Vec<u32>,
}

impl Ways {
    fn new(ink: &dyn Fn(f64, f64) -> bool, part: Part, start: Pt) -> Option<Ways> {
        let (w, h) = (part.x1.checked_sub(part.x0)?, part.y1.checked_sub(part.y0)?);
        let at = |p: Pt| {
            let (x, y) = (p[0].round() as isize - part.x0 as isize, p[1].round() as isize - part.y0 as isize);
            (x >= 0 && y >= 0 && x < w as isize && y < h as isize).then(|| y as usize * w + x as usize)
        };
        let start = at(start)?;
        let drawn: Vec<bool> = (0..w * h).map(|i| ink((part.x0 + i % w) as f64, (part.y0 + i / w) as f64)).collect();
        let mut step = vec![0; w * h];
        for i in (0..w * h).filter(|&i| drawn[i]) {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            for (u, v) in (-NEAR..=NEAR).flat_map(|v| (-NEAR..=NEAR).map(move |u| (x + u, y + v))).filter(|&(u, v)| u >= 0 && v >= 0 && u < w as isize && v < h as isize) {
                let q = v as usize * w + u as usize;
                step[q] = if drawn[q] { 1 } else { BESIDE };
            }
        }
        let mut ways = Ways { part, cost: vec![u32::MAX; w * h], from: vec![u32::MAX; w * h] };
        ways.cost[start] = 0;
        let mut next = BinaryHeap::from([(Reverse(0), start)]);
        while let Some((Reverse(cost), i)) = next.pop() {
            if cost > ways.cost[i] {
                continue;
            }
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)] {
                let (u, v) = (x + dx, y + dy);
                if u < 0 || v < 0 || u >= w as isize || v >= h as isize {
                    continue;
                }
                let q = v as usize * w + u as usize;
                // ten to a step across, fourteen to a slanting one
                let cost = cost + step[q] * if dx == 0 || dy == 0 { 10 } else { 14 };
                if step[q] > 0 && cost < ways.cost[q] {
                    ways.cost[q] = cost;
                    ways.from[q] = i as u32;
                    next.push((Reverse(cost), q));
                }
            }
        }
        Some(ways)
    }

    fn width(&self) -> usize {
        self.part.x1 - self.part.x0
    }

    /// The way to a pixel of the part, from the start.
    fn to(&self, mut i: usize) -> Vec<Pt> {
        let mut way = Vec::new();
        loop {
            way.push([(self.part.x0 + i % self.width()) as f64, (self.part.y0 + i / self.width()) as f64]);
            if self.from[i] == u32::MAX {
                way.reverse();
                return way;
            }
            i = self.from[i] as usize;
        }
    }
}

/// What the ink of a line says of the gap from `a` to `b`, two ends of its pieces, `a` the left one. `plot`: where it may go.
pub fn between(ink: &dyn Fn(f64, f64) -> bool, plot: Part, a: Pt, b: Pt) -> Between {
    let (left, right) = (a[0].min(b[0]), a[0].max(b[0]));
    let part = Part { x0: plot.x0.max((left - NARROW).max(0.0) as usize), x1: plot.x1.min((right + NARROW) as usize + 1), ..plot };
    let ways = Ways::new(ink, part, a);
    if let Some(w) = &ways {
        let (x, y) = (b[0].round() - part.x0 as f64, b[1].round() - part.y0 as f64);
        if x >= 0.0 && y >= 0.0 && (x as usize) < w.width() && (y as usize) < part.y1 - part.y0 {
            let i = y as usize * w.width() + x as usize;
            if w.cost[i] != u32::MAX {
                let way = w.to(i);
                return Between::Drawn(way.get(1..way.len().saturating_sub(1)).unwrap_or_default().to_vec());
            }
        }
    }
    if right - left < NARROW {
        return Between::Nothing;
    }
    let (mut on, mut off, mut all) = (0, 0, 0);
    for x in (left + 3.0) as usize..(right - 2.0) as usize {
        let y = a[1] + (b[1] - a[1]) * (x as f64 - a[0]) / (b[0] - a[0]);
        let mut rows = (part.y0..part.y1).filter(|&v| ink(x as f64, v as f64)).peekable();
        all += 1;
        if rows.peek().is_some() {
            if rows.any(|v| (v as f64 - y).abs() <= ON_IT) { on += 1 } else { off += 1 }
        }
    }
    if off * 2 > all && on * 4 < off { Between::Elsewhere } else { Between::Nothing }
}

/// The line past its end: its way on from `end` to the furthest its ink goes to the left, or to the right. Empty where that is
/// no further than a few pixels.
pub fn past(ink: &dyn Fn(f64, f64) -> bool, plot: Part, end: Pt, left: bool) -> Vec<Pt> {
    let x = end[0].round().max(0.0) as usize;
    let part = if left { Part { x1: plot.x1.min(x + 4), ..plot } } else { Part { x0: plot.x0.max(x.saturating_sub(3)), ..plot } };
    let Some(ways) = Ways::new(ink, part, end) else { return Vec::new() };
    let column = |i: usize| (part.x0 + i % ways.width()) as f64;
    let reached = (0..ways.cost.len()).filter(|&i| ways.cost[i] != u32::MAX && ink(column(i), (part.y0 + i / ways.width()) as f64));
    let furthest = reached.min_by(|&i, &j| if left { column(i).total_cmp(&column(j)) } else { column(j).total_cmp(&column(i)) }.then(ways.cost[i].cmp(&ways.cost[j])));
    match furthest {
        Some(i) if (column(i) - end[0]).abs() >= NARROW => ways.to(i)[1..].to_vec(),
        _ => Vec::new(),
    }
}
