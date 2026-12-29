//! Finds the rows of a forest plot: a thin line, the interval, with a marker on it, the estimate.
//!
//! It answers with what a box answers with ([`FoundBox`]): the line's end, the marker's edge, its middle, its other
//! edge, the line's other end. So the legend, the series' colors and the recording are those of the box plot.
//!
//! The picture is read as ink and ground. The ground of a row is what most of it is, so shaded rows are ground; what runs
//! from side to side or from top to bottom is the grid, or the line of no effect, and is taken out. On a thin line, the
//! marker is where the ink is thicker, unless that is at the line's end: a cap there is small, and an arrow leaves the end
//! open, as it says that the interval goes on.

use super::box_find::FoundBox;
use super::sample_pixel::PixelSource;

type Color = [f64; 3];

/// Two colors this far apart are two.
const OTHER: f64 = 48.0;
/// The interval's line is at most this thick, px.
const THIN: usize = 6;
/// And at least this long, px.
const SHORTEST: usize = 9;
/// A marker is at most this large, px.
const LARGEST: usize = 48;
/// Ink this much of a column, or of a row, is a line of the figure.
const LINE_SHARE: f64 = 0.38;

fn far(a: Color, b: Color) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f64>().sqrt()
}

/// `v` runs along the values, `u` across them.
struct View<'a> {
    src: &'a PixelSource<'a>,
    x: usize,
    y: usize,
    wide: usize,
    high: usize,
    lying: bool,
}

impl View<'_> {
    fn at(&self, u: usize, v: usize) -> Color {
        let (x, y) = if self.lying { (self.x + v, self.y + u) } else { (self.x + u, self.y + v) };
        let i = (y * self.src.width + x) * 4;
        [0, 1, 2].map(|k| f64::from(self.src.data[i + k]))
    }
}

/// The color most of these have, by coarse steps, then its middle.
fn most(all: &mut dyn Iterator<Item = Color>) -> Color {
    let mut bins: std::collections::HashMap<[u8; 3], (usize, Color)> = std::collections::HashMap::new();
    for c in all {
        let b = bins.entry(c.map(|k| (k / 16.0) as u8)).or_insert((0, [0.0; 3]));
        b.0 += 1;
        (0..3).for_each(|k| b.1[k] += c[k]);
    }
    let best = bins.into_iter().max_by(|a, b| a.1 .0.cmp(&b.1 .0).then(a.0.cmp(&b.0)));
    best.map_or([255.0; 3], |(_, (n, sum))| sum.map(|k| k / n as f64))
}

struct Ink {
    wide: usize,
    on: Vec<bool>,
}

impl Ink {
    fn at(&self, u: usize, v: usize) -> bool {
        self.on[u * self.wide + v]
    }
}

/// What is drawn, without the grid, and with what a closed outline holds counted as ink.
fn ink_of(view: &View) -> Ink {
    let (w, h) = (view.wide, view.high);
    let mut on = vec![false; w * h];
    let mut last = [255.0; 3];
    for u in 0..h {
        // the rows around it have their say, so that a long line in this one is not its ground
        let ground = most(&mut (u.saturating_sub(4)..(u + 5).min(h)).flat_map(|r| (0..w).step_by(3).map(move |v| (r, v))).map(|(r, v)| view.at(r, v)));
        // the edge of a shaded row: the ground is that of either side
        for v in 0..w {
            let c = view.at(u, v);
            on[u * w + v] = far(c, ground) > OTHER && far(c, last) > OTHER / 2.0;
        }
        last = ground;
    }
    // the grid across: a row that is ink from side to side, in the color it has where nothing else is
    for u in 0..h {
        let n = (0..w).filter(|v| on[u * w + v]).count();
        let sides = [0..w / 12 + 1, w - w / 12 - 1..w].map(|r| { let l = r.len(); r.filter(|v| on[u * w + v]).count() as f64 / l as f64 });
        if n as f64 > 0.8 * w as f64 && sides.iter().all(|s| *s > 0.8) {
            let line = most(&mut (0..w / 12 + 1).chain(w - w / 12 - 1..w).map(|v| view.at(u, v)));
            (0..w).for_each(|v| on[u * w + v] &= far(view.at(u, v), line) > OTHER);
        }
    }
    // the lines from top to bottom: what crosses them stays
    let share: Vec<f64> = (0..w).map(|v| (0..h).filter(|u| on[u * w + v]).count() as f64 / h as f64).collect();
    let mut v = 0;
    while v < w {
        let from = v;
        while v < w && share[v] > LINE_SHARE {
            v += 1;
        }
        if v > from {
            // the line's soft edge goes with it
            let (a, b) = (from.saturating_sub(1), (v + 1).min(w));
            if b - a <= THIN + 2 {
                for u in 0..h {
                    let beside = a > 0 && b < w && on[u * w + a - 1] && on[u * w + b];
                    (a..b).for_each(|k| on[u * w + k] = beside);
                }
            }
        }
        v += 1;
    }
    // what a closed outline holds
    let mut seen = on.clone();
    for start in 0..w * h {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut all, mut i) = (vec![start], 0);
        let (mut a, mut b) = ((usize::MAX, usize::MAX), (0, 0));
        while i < all.len() {
            let (u, v) = (all[i] / w, all[i] % w);
            i += 1;
            a = (a.0.min(u), a.1.min(v));
            b = (b.0.max(u), b.1.max(v));
            for (n, ok) in [(all[i - 1].wrapping_sub(1), v > 0), (all[i - 1] + 1, v + 1 < w), (all[i - 1].wrapping_sub(w), u > 0), (all[i - 1] + w, u + 1 < h)] {
                if ok && !seen[n] {
                    seen[n] = true;
                    all.push(n);
                }
            }
        }
        let inside = a.0 > 0 && a.1 > 0 && b.0 + 1 < h && b.1 + 1 < w;
        if inside && b.0 - a.0 < LARGEST && b.1 - a.1 < LARGEST {
            all.iter().for_each(|&p| on[p] = true);
        }
    }
    Ink { wide: w, on }
}

/// A thin level line: the rows it is seen on, and its two ends.
#[derive(Clone, Copy)]
struct Stem {
    rows: (usize, usize),
    ends: (usize, usize),
}

fn stems(ink: &Ink, high: usize) -> Vec<Stem> {
    let mut open: Vec<Stem> = Vec::new();
    let mut done: Vec<Stem> = Vec::new();
    for u in 0..high {
        let mut v = 0;
        while v < ink.wide {
            if !ink.at(u, v) {
                v += 1;
                continue;
            }
            let from = v;
            while v < ink.wide && ink.at(u, v) {
                v += 1;
            }
            let run = (from, v - 1);
            if run.1 - run.0 + 1 < SHORTEST {
                continue;
            }
            match open.iter_mut().find(|s| s.rows.1 + 1 == u && s.ends.0.abs_diff(run.0) <= 2 && s.ends.1.abs_diff(run.1) <= 2) {
                Some(s) => {
                    s.rows.1 = u;
                    s.ends = (s.ends.0.min(run.0), s.ends.1.max(run.1));
                }
                None => open.push(Stem { rows: (u, u), ends: run }),
            }
        }
        done.extend(open.iter().filter(|s| s.rows.1 < u));
        open.retain(|s| s.rows.1 == u);
    }
    done.extend(open);
    done.retain(|s| s.rows.1 - s.rows.0 < THIN);
    done
}

/// A part of the ink that hangs together: its rows, its columns, how many pixels.
struct Blob {
    u: (usize, usize),
    v: (usize, usize),
    n: usize,
    /// How far it reaches at each column.
    tall: Vec<usize>,
}

impl Blob {
    fn sides(&self) -> (f64, f64) {
        ((self.u.1 - self.u.0 + 1) as f64, (self.v.1 - self.v.0 + 1) as f64)
    }

    fn full(&self) -> f64 {
        self.n as f64 / (self.sides().0 * self.sides().1)
    }

    /// A diamond longer than it is high: the pooled estimate, with its interval from point to point.
    fn pointed(&self) -> bool {
        let ((tall, long), top) = (self.sides(), self.tall.iter().copied().max().unwrap_or(0));
        long > 1.5 * tall && tall >= 5.0 && tall < LARGEST as f64 && (0.4..0.66).contains(&self.full()) && self.tall[0] * 3 <= top && self.tall[self.tall.len() - 1] * 3 <= top
    }

    /// A marker with nothing on it.
    fn compact(&self) -> bool {
        let (tall, long) = self.sides();
        self.full() > 0.45 && long < 1.25 * tall && tall < 1.25 * long && tall < LARGEST as f64
    }
}

fn blobs(ink: &Ink, high: usize, used: &[bool]) -> Vec<Blob> {
    let w = ink.wide;
    let mut seen: Vec<bool> = ink.on.iter().zip(used).map(|(on, used)| !on || *used).collect();
    let mut out = Vec::new();
    for start in 0..w * high {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut all, mut i) = (vec![start], 0);
        while i < all.len() {
            let (u, v) = (all[i] / w, all[i] % w);
            i += 1;
            for a in u.saturating_sub(1)..(u + 2).min(high) {
                for b in v.saturating_sub(1)..(v + 2).min(w) {
                    if !seen[a * w + b] {
                        seen[a * w + b] = true;
                        all.push(a * w + b);
                    }
                }
            }
        }
        let span = |f: &dyn Fn(usize) -> usize| (all.iter().map(|p| f(*p)).min().unwrap_or(0), all.iter().map(|p| f(*p)).max().unwrap_or(0));
        let (u, v) = (span(&|p| p / w), span(&|p| p % w));
        let mut tall = vec![0; v.1 - v.0 + 1];
        all.iter().for_each(|p| tall[p % w - v.0] += 1);
        out.push(Blob { u, v, n: all.len(), tall });
    }
    out
}

/// Every row of a forest plot inside the area (x, y, width, height), from the first. `lying`: the values run across, as
/// they do on nearly every one.
pub fn find_intervals(src: &PixelSource, area: (f64, f64, f64, f64), lying: bool) -> Vec<FoundBox> {
    let side = |from: f64, length: f64, most: usize| {
        let a = (from.max(0.0).round() as usize).min(most);
        (a, ((from + length).max(0.0).round() as usize).min(most).saturating_sub(a))
    };
    let ((x, w), (y, h)) = (side(area.0, area.2, src.width), side(area.1, area.3, src.height));
    let view = View { src, x, y, wide: if lying { w } else { h }, high: if lying { h } else { w }, lying };
    if view.wide < 2 * SHORTEST || view.high < SHORTEST {
        return Vec::new();
    }
    let (across, along) = if lying { (y as f64, x as f64) } else { (x as f64, y as f64) };
    let ink = ink_of(&view);
    let color = |u: (usize, usize), v: (usize, usize)| most(&mut (u.0..=u.1).flat_map(|a| (v.0..=v.1).map(move |b| (a, b))).filter(|(a, b)| ink.at(*a, *b)).map(|(a, b)| view.at(a, b)));
    let mut used = vec![false; ink.on.len()];
    let mut found: Vec<FoundBox> = Vec::new();
    let mut sizes: Vec<f64> = Vec::new();
    // a shape by itself has level edges too: those are no lines
    let whole = blobs(&ink, view.high, &used);
    let alone: Vec<&Blob> = whole.iter().filter(|b| b.pointed() || b.compact()).collect();
    let all = stems(&ink, view.high);
    for s in &all {
        let within = |b: &&&Blob| b.u.0 <= s.rows.0 && b.u.1 >= s.rows.1 && b.v.0 <= s.ends.0 && b.v.1 >= s.ends.1;
        if alone.iter().any(|b| within(&b)) {
            continue;
        }
        let middle = (s.rows.0 + s.rows.1) / 2;
        let thick = s.rows.1 - s.rows.0 + 1;
        let reach = |v: usize| {
            let (mut a, mut b) = (middle, middle);
            while a > 0 && middle - a < LARGEST && ink.at(a - 1, v) {
                a -= 1;
            }
            while b + 1 < view.high && b - middle < LARGEST && ink.at(b + 1, v) {
                b += 1;
            }
            (a, b)
        };
        // a line stands free over some of its length, where the slice of a disc does not
        let clear = |u: Option<usize>, v: usize| u.is_none_or(|u| u >= view.high || !ink.at(u, v));
        if (s.ends.0..=s.ends.1).filter(|&v| clear(s.rows.0.checked_sub(1), v) && clear(Some(s.rows.1 + 1), v)).count() < 4 {
            continue;
        }
        // where the ink is thicker than the line
        let mut parts: Vec<(usize, usize, usize)> = Vec::new();
        for v in s.ends.0..=s.ends.1 {
            let (a, b) = reach(v);
            let more = (b - a + 1).saturating_sub(thick);
            if more < 3 || (s.rows.0.saturating_sub(a)).min(b.saturating_sub(s.rows.1)) == 0 {
                continue;
            }
            match parts.last_mut() {
                Some(p) if v - p.1 <= 2 => {
                    p.1 = v;
                    p.2 += more;
                }
                _ => parts.push((v, v, more)),
            }
        }
        let at_end = |p: &(usize, usize, usize)| (p.0 <= s.ends.0 + 2, p.1 + 2 >= s.ends.1);
        let marker = parts.iter().filter(|p| at_end(p) == (false, false) && p.1 - p.0 < LARGEST).max_by_key(|p| p.2).copied();
        let Some(marker) = marker else { continue };
        // an arrow is longer than a cap, and thins out toward one side
        let arrow = |end: usize| {
            parts.iter().filter(|p| **p != marker && if end == 0 { p.0 <= s.ends.0 + 6 } else { p.1 + 6 >= s.ends.1 }).any(|p| {
                let tall = |v: usize| { let (a, b) = reach(v); b - a };
                p.1 - p.0 >= 2 && tall(p.0).abs_diff(tall(p.1)) >= 2
            })
        };
        let (from, to) = (marker.0..=marker.1).map(reach).fold((middle, middle), |k, r| (k.0.min(r.0), k.1.max(r.1)));
        for u in from..=to {
            (marker.0..=marker.1).for_each(|v| used[u * ink.wide + v] = true);
        }
        for v in s.ends.0..=s.ends.1 {
            let (a, b) = reach(v);
            (a..=b).for_each(|u| used[u * ink.wide + v] = true);
        }
        sizes.push((to - from + 1) as f64);
        let line = if marker.0 > s.ends.0 + 2 { color(s.rows, (s.ends.0, marker.0 - 1)) } else { color(s.rows, (marker.1 + 1, s.ends.1)) };
        let p = |v: usize| along + v as f64;
        found.push(FoundBox {
            across: (across + from as f64, across + to as f64),
            marks: [(!arrow(0)).then(|| p(s.ends.0)), Some(p(marker.0)), Some(along + (marker.0 + marker.1) as f64 / 2.0), Some(p(marker.1)), (!arrow(1)).then(|| p(s.ends.1))],
            fill: color((from, to), (marker.0, marker.1)),
            line,
        });
    }
    // markers whose interval is not seen past them, as large as the others; and wide diamonds, whose points are the ends
    sizes.sort_by(f64::total_cmp);
    let usual = sizes.get(sizes.len() / 2).copied();
    let left: Vec<Blob> = blobs(&ink, view.high, &used).into_iter().filter(|b| b.u.1 - b.u.0 >= 4 && b.v.1 - b.v.0 >= 4).collect();
    for b in &left {
        let ((tall, long), full) = (b.sides(), b.full());
        let top = b.tall.iter().copied().max().unwrap_or(0);
        let peak: Vec<usize> = (0..b.tall.len()).filter(|k| b.tall[*k] + 1 >= top).collect();
        let peak = b.v.0 as f64 + (peak[0] + peak[peak.len() - 1]) as f64 / 2.0;
        let pointed = b.pointed() && usual.is_some();
        let marker = usual.is_some_and(|u| tall > 0.6 * u && tall < 1.7 * u) && long < 1.7 * tall && tall < 1.7 * long && full > 0.45;
        if !pointed && !marker {
            continue;
        }
        let ends = pointed.then_some((along + b.v.0 as f64, along + b.v.1 as f64));
        let fill = color(b.u, b.v);
        found.push(FoundBox {
            across: (across + b.u.0 as f64, across + b.u.1 as f64),
            marks: [ends.map(|e| e.0), Some(along + b.v.0 as f64), Some(along + if pointed { peak } else { (b.v.0 + b.v.1) as f64 / 2.0 }), Some(along + b.v.1 as f64), ends.map(|e| e.1)],
            fill,
            line: fill,
        });
    }
    found.sort_by(|a, b| (a.across.0 + a.across.1).total_cmp(&(b.across.0 + b.across.1)).then(a.marks[2].unwrap_or(0.0).total_cmp(&b.marks[2].unwrap_or(0.0))));
    found
}
