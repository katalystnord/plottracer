//! The triangle of a ternary diagram, from its pixels: a level side, and two equally steep ones that meet above it or
//! under it. The gridlines inside make smaller triangles, so the largest that is really drawn is the answer.

use crate::algorithms::sample_pixel::PixelSource;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Triangle {
    pub left: (f64, f64),
    pub right: (f64, f64),
    /// Where the steep sides meet: above the level side, or under it.
    pub tip: (f64, f64),
    /// The share of the least drawn side that is drawn.
    pub drawn: f64,
}

/// A line differs this much from what is on both its sides.
const DIFFERS: u8 = 25;
/// The level side is at least this share of the picture's smaller side.
const LEAST: f64 = 0.15;
/// Markers may cover a side for this share of the picture.
const COVERED: f64 = 0.06;
/// The height of the triangle, as shares of its level side: an equilateral one has 0.87.
const HEIGHT: (f64, f64) = (0.6, 1.1);
/// So much of every side is drawn.
const DRAWN: f64 = 0.72;

struct Lines<'a> {
    src: &'a PixelSource<'a>,
    /// How far to a side of a line one looks.
    aside: usize,
    level: Vec<bool>,
    steep: Vec<bool>,
}

fn differ(src: &PixelSource, a: usize, b: usize) -> bool {
    (0..3).any(|k| src.data[a * 4 + k].abs_diff(src.data[b * 4 + k]) >= DIFFERS)
}

impl<'a> Lines<'a> {
    fn of(src: &'a PixelSource<'a>) -> Self {
        let (w, h) = (src.width, src.height);
        let aside = 3 + w.min(h) / 400;
        let (mut level, mut steep) = (vec![false; w * h], vec![false; w * h]);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                level[i] = y >= aside && y + aside < h && differ(src, i, i - aside * w) && differ(src, i, i + aside * w);
                steep[i] = x >= aside && x + aside < w && differ(src, i, i - aside) && differ(src, i, i + aside);
            }
        }
        Lines { src, aside, level, steep }
    }

    /// The level lines: their row, and where they begin and end.
    fn rows(&self) -> Vec<(usize, usize, usize)> {
        let (w, h) = (self.src.width, self.src.height);
        let side = w.min(h) as f64;
        let (gap, least) = ((COVERED * side).max(6.0) as usize, (LEAST * side) as usize);
        let mut all: Vec<(usize, usize, usize, usize)> = Vec::new();
        for y in 0..h {
            let row = &self.level[y * w..(y + 1) * w];
            let mut run: Option<(usize, usize, usize)> = None;
            for x in (0..w).filter(|x| row[*x]).chain(std::iter::once(usize::MAX)) {
                match &mut run {
                    Some((_, last, n)) if x != usize::MAX && x - *last <= gap => (*last, *n) = (x, *n + 1),
                    _ => {
                        if let Some((from, to, n)) = run.filter(|r| r.1 - r.0 >= least && r.2 as f64 >= 0.6 * (r.1 - r.0) as f64) {
                            all.push((y, from, to, n));
                        }
                        run = (x != usize::MAX).then_some((x, x, 1));
                    }
                }
            }
        }
        // of a thick line's rows, the fullest
        all.sort_by_key(|r| std::cmp::Reverse(r.3));
        let mut out: Vec<(usize, usize, usize, usize)> = Vec::new();
        for r in all {
            if !out.iter().any(|q| q.0.abs_diff(r.0) <= self.aside && r.1 < q.2 && q.1 < r.2) {
                out.push(r);
            }
        }
        out.into_iter().map(|r| (r.0, r.1, r.2)).collect()
    }

    /// The share of the way between two points that a steep line, or a level one, is drawn on.
    fn drawn(&self, a: (f64, f64), b: (f64, f64), level: bool, near: i64) -> f64 {
        let (w, h) = (self.src.width as i64, self.src.height as i64);
        let n = 64;
        let on = (0..n)
            .filter(|i| {
                let t = 0.03 + 0.94 * f64::from(*i) / f64::from(n - 1);
                let (x, y) = ((a.0 + t * (b.0 - a.0)).round() as i64, (a.1 + t * (b.1 - a.1)).round() as i64);
                (-near..=near).any(|d| {
                    let (x, y) = if level { (x, y + d) } else { (x + d, y) };
                    x >= 0 && y >= 0 && x < w && y < h && if level { self.level[(y * w + x) as usize] } else { self.steep[(y * w + x) as usize] }
                })
            })
            .count();
        on as f64 / f64::from(n)
    }

    fn sides(&self, t: &Triangle, near: i64) -> [f64; 3] {
        [self.drawn(t.left, t.tip, false, near), self.drawn(t.right, t.tip, false, near), self.drawn(t.left, t.right, true, near)]
    }
}

fn least(s: [f64; 3]) -> f64 {
    s[0].min(s[1]).min(s[2])
}

/// The largest triangle drawn on the picture with a level side; None where there is none. A level line may run on into
/// the tick or the number beside a corner, so its ends do not say where the corners are: the steep sides do.
pub fn find_triangle(src: &PixelSource) -> Option<Triangle> {
    let lines = Lines::of(src);
    let mut best: Option<(f64, Triangle)> = None;
    let mut rows = lines.rows();
    rows.sort_by_key(|r| std::cmp::Reverse(r.2 - r.1));
    let shortest = LEAST * src.width.min(src.height) as f64;
    for (y, from, to) in rows {
        let wide = (to - from) as f64;
        for up in [-1.0, 1.0] {
            let room = if up < 0.0 { y as f64 } else { (src.height - 1 - y) as f64 };
            let high = (HEIGHT.1 * wide).min(room);
            // how far a steep side goes sideways for one pixel up; one step moves its upper end by two pixels
            let (mut lean, last) = (0.5 / HEIGHT.1, 0.5 / HEIGHT.0);
            while lean <= last {
                let feet = |way: f64| -> Vec<f64> {
                    let short = 0.5 * shortest / lean;
                    (from.saturating_sub(4)..=to + 4)
                        .map(|x| x as f64)
                        .filter(|x| lines.drawn((*x, y as f64), (x + way * lean * short.min(high), y as f64 + up * short.min(high)), false, 1) >= DRAWN)
                        .collect()
                };
                let left = feet(1.0);
                let right = if left.is_empty() { Vec::new() } else { feet(-1.0) };
                for l in &left {
                    for r in right.iter().rev() {
                        let across = r - l;
                        let tip = ((l + r) / 2.0, y as f64 + up * 0.5 * across / lean);
                        // a smaller one than was found is a gridline's
                        if across < shortest || best.as_ref().is_some_and(|b| across <= b.0) {
                            break;
                        }
                        if tip.1 < 0.0 || tip.1 >= src.height as f64 {
                            continue;
                        }
                        let mut t = Triangle { left: (*l, y as f64), right: (*r, y as f64), tip, drawn: 0.0 };
                        t.drawn = least(lines.sides(&t, 1));
                        let size = across * (0.5 + 0.5 * t.drawn);
                        if t.drawn >= DRAWN && best.as_ref().is_none_or(|b| size > b.0) {
                            best = Some((size, t));
                        }
                    }
                }
                lean += 2.0 / high.max(shortest);
            }
        }
    }
    best.map(|(_, t)| sharpened(&lines, t))
}

/// How strongly the three sides are drawn on exactly this triangle: what they differ from their surroundings.
fn strength(lines: &Lines, t: &Triangle) -> f64 {
    let src = lines.src;
    let at = |x: f64, y: f64| -> [f64; 3] {
        let (x, y) = (x.clamp(0.0, src.width as f64 - 1.001), y.clamp(0.0, src.height as f64 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f64, y - j as f64);
        std::array::from_fn(|k| {
            let p = |a: usize, b: usize| f64::from(src.data[((j + b) * src.width + i + a) * 4 + k]);
            (p(0, 0) * (1.0 - u) + p(1, 0) * u) * (1.0 - v) + (p(0, 1) * (1.0 - u) + p(1, 1) * u) * v
        })
    };
    let far = lines.aside as f64;
    [(t.left, t.tip), (t.right, t.tip), (t.left, t.right)]
        .iter()
        .map(|(a, b)| {
            let long = (b.0 - a.0).hypot(b.1 - a.1);
            let n = ((b.1 - a.1) / long, -(b.0 - a.0) / long);
            (0..80)
                .map(|i| {
                    let q = 0.03 + 0.94 * f64::from(i) / 79.0;
                    let (x, y) = (a.0 + q * (b.0 - a.0), a.1 + q * (b.1 - a.1));
                    let (here, one, other) = (at(x, y), at(x + far * n.0, y + far * n.1), at(x - far * n.0, y - far * n.1));
                    let from = |p: [f64; 3]| (0..3).map(|k| (here[k] - p[k]).abs()).fold(0.0, f64::max);
                    from(one).min(from(other)).min(80.0)
                })
                .sum::<f64>()
        })
        .sum()
}

fn sharpened(lines: &Lines, mut t: Triangle) -> Triangle {
    let mut now = strength(lines, &t);
    for step in [2.0, 1.0, 0.5, 0.25] {
        for _ in 0..12 {
            let before = now;
            for k in 0..5 {
                for d in [-step, step] {
                    let mut q = t;
                    match k {
                        0 => q.left.0 += d,
                        1 => q.right.0 += d,
                        2 => q.tip.0 += d,
                        3 => q.tip.1 += d,
                        _ => (q.left.1, q.right.1) = (q.left.1 + d, q.right.1 + d),
                    }
                    let s = strength(lines, &q);
                    if s > now {
                        (now, t) = (s, q);
                    }
                }
            }
            if now <= before {
                break;
            }
        }
    }
    t
}

/// A gridline is drawn on this much of its way from side to side: a dotted one on half.
const GRID_DRAWN: f64 = 0.5;

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f64::max)
}

/// Is a color paper, ink, or something between the two?
fn is_mix(here: [f64; 3], paper: [f64; 3], ink: [f64; 3]) -> bool {
    let way: [f64; 3] = std::array::from_fn(|k| ink[k] - paper[k]);
    let t = (0..3).map(|k| (here[k] - paper[k]) * way[k]).sum::<f64>() / way.iter().map(|w| w * w).sum::<f64>().max(1.0);
    let t = t.clamp(0.0, 1.35);
    far(here, std::array::from_fn(|k| paper[k] + t * way[k])) < 24.0
}

/// So many pixels to either way along a line, what is beside it is taken from.
const BESIDE_ALONG: usize = 18;

/// Take out the sides and the gridlines of a triangle, which run along its sides: each line is filled with what is
/// beside it, and what lies on it in another color stays.
pub fn without_its_lines(rgba: &mut [u8], width: usize, height: usize, corners: &[(f64, f64); 3]) {
    let whole = rgba.to_vec();
    let at = |x: f64, y: f64| -> Option<[f64; 3]> {
        let (x, y) = (x.round(), y.round());
        (x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64).then(|| {
            let i = (y as usize * width + x as usize) * 4;
            [whole[i], whole[i + 1], whole[i + 2]].map(f64::from)
        })
    };
    let beside = 3.0 + (width.min(height) / 400) as f64;
    for i in 0..3 {
        let (a, b, c) = (corners[i], corners[(i + 1) % 3], corners[(i + 2) % 3]);
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        let u = ((b.0 - a.0) / long, (b.1 - a.1) / long);
        let s = if (c.0 - a.0) * u.1 - (c.1 - a.1) * u.0 > 0.0 { 1.0 } else { -1.0 };
        let n = (s * u.1, -s * u.0);
        let high = (c.0 - a.0) * n.0 + (c.1 - a.1) * n.1;
        // at every distance from the side: how much of the way across is a line, and in which colors
        let across = |d: f64| {
            let t = (d / high).clamp(0.0, 1.0);
            let from = (a.0 + t * (c.0 - a.0), a.1 + t * (c.1 - a.1));
            (from, long * (1.0 - t))
        };
        let steps = (high * 0.94 * 2.0) as usize + 4;
        let row: Vec<(f64, f64, [f64; 3])> = (0..steps)
            .map(|k| {
                let d = k as f64 / 2.0 - 2.0;
                let (from, l) = across(d);
                let count = ((l / 2.0) as usize).max(8);
                let ink: Vec<Option<[f64; 3]>> = (0..count)
                    .map(|j| {
                        let q = (0.02 + 0.96 * j as f64 / (count - 1) as f64) * l;
                        let (x, y) = (from.0 + q * u.0 + (d - d.clamp(0.0, high)) * n.0, from.1 + q * u.1 + (d - d.clamp(0.0, high)) * n.1);
                        let here = at(x, y)?;
                        let sides = [at(x + beside * n.0, y + beside * n.1)?, at(x - beside * n.0, y - beside * n.1)?];
                        sides.iter().all(|s| far(here, *s) >= 12.0).then_some(here)
                    })
                    .collect();
                // the gaps of a dotted line are its own
                let on = (0..count).filter(|j| ink[j.saturating_sub(2)..(j + 3).min(count)].iter().any(Option::is_some)).count();
                let color = std::array::from_fn(|k| {
                    let mut v: Vec<f64> = ink.iter().flatten().map(|c| c[k]).collect();
                    v.sort_by(f64::total_cmp);
                    v.get(v.len() / 2).copied().unwrap_or(0.0)
                });
                (d, on as f64 / count as f64, color)
            })
            .collect();
        for (k, (d, on, color)) in row.iter().enumerate() {
            if *on < GRID_DRAWN || row[k.saturating_sub(3)..(k + 4).min(row.len())].iter().any(|r| r.1 > *on) {
                continue;
            }
            let (from, l) = across(*d);
            // what is beside it, on either side: where another line crosses, what is beside that one
            let papers: Vec<[Option<[f64; 3]>; 2]> = (0..=l as usize)
                .map(|j| {
                    [1.0, -1.0].map(|s| {
                        let near: Vec<[f64; 3]> = (j.saturating_sub(BESIDE_ALONG)..=(j + BESIDE_ALONG).min(l as usize))
                            .filter_map(|q| at(from.0 + q as f64 * u.0 + s * beside * n.0, from.1 + q as f64 * u.1 + s * beside * n.1))
                            .collect();
                        (!near.is_empty()).then(|| {
                            std::array::from_fn(|k| {
                                let mut v: Vec<f64> = near.iter().map(|c| c[k]).collect();
                                v.sort_by(f64::total_cmp);
                                v[v.len() / 2]
                            })
                        })
                    })
                })
                .collect();
            for j in 0..=(2.0 * l) as usize {
                let q = j as f64 / 2.0;
                let base = (from.0 + q * u.0, from.1 + q * u.1);
                let paper = papers[(j / 2).min(papers.len() - 1)];
                // a marker stands on the line here: it keeps what runs under it
                let covered = [1.0, -1.0].iter().zip(&paper).any(|(s, p)| {
                    let (Some(p), Some(q)) = (p, at(base.0 + s * beside * n.0, base.1 + s * beside * n.1)) else { return false };
                    !is_mix(q, *p, *color)
                });
                if covered {
                    continue;
                }
                for m in -(2.0 * (beside - 1.0)) as i64..=(2.0 * (beside - 1.0)) as i64 {
                    let o = m as f64 / 2.0;
                    let (x, y) = (base.0 + o * n.0, base.1 + o * n.1);
                    let Some(here) = at(x, y) else { continue };
                    // a mix of the line's color and what is on that side of it
                    let Some(side) = paper[usize::from(o < 0.0)].or(paper[0]).or(paper[1]) else { continue };
                    if far(side, *color) < 8.0 {
                        continue;
                    }
                    if is_mix(here, side, *color) {
                        let i = (y.round() as usize * width + x.round() as usize) * 4;
                        (0..3).for_each(|k| rgba[i + k] = side[k].round() as u8);
                    }
                }
            }
        }
    }
}
