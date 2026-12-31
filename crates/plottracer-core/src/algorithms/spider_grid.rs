//! Where the center of a spider chart is and how often its grid repeats around it. New in 3.8.
//!
//! The grid of a chart with n axes looks the same after a turn of one n-th, whether its rings are round or have corners
//! and whether or not its axes are drawn; the lines of the data do not. So the center is where the picture lies best over
//! itself turned, and a number of axes is judged by what is there at (nearly) every one of its turns, less what chance
//! puts there: a round ring is there at every angle, and says nothing of the number. Cases:
//! docs/v3.8-autotrace-cases.md.

use super::sample_pixel::PixelSource;
use std::f64::consts::{PI, TAU};

/// The longest side the picture is looked at in, px.
const LOOK: f64 = 480.0;
/// The picture padded for the comparison with itself turned.
const PAD: usize = 1024;
/// Angles looked along.
const ANGLES: usize = 720;
/// The most and fewest axes.
pub const MOST: usize = 30;
pub const FEWEST: usize = 3;
/// Nearer the center than this, in looked-at px, every line meets every other.
const HUB: usize = 6;
/// A center is sharpened by no more than this, in looked-at px.
const REACH: f64 = 16.0;

/// How much each pixel is one of a line, from 0 to 1.
struct Marks {
    v: Vec<f32>,
    w: usize,
    h: usize,
}

impl Marks {
    /// A line differs from what is `side` px away on both its sides, the same way; the edge of an area, and what lies
    /// beside a strong line, do not.
    fn of(rgb: &[[f32; 3]], w: usize, h: usize, side: usize) -> Marks {
        let mut v = vec![0f32; w * h];
        let d = side as isize;
        for y in 0..h {
            for x in 0..w {
                let here = rgb[y * w + x];
                let mut most = 0f32;
                for (dx, dy) in [(d, 0), (0, d), (d * 2 / 3, d * 2 / 3), (d * 2 / 3, -(d * 2 / 3))] {
                    let at = |s: isize| {
                        let x = (x as isize + s * dx).clamp(0, w as isize - 1) as usize;
                        let y = (y as isize + s * dy).clamp(0, h as isize - 1) as usize;
                        rgb[y * w + x]
                    };
                    let (a, b) = (at(1), at(-1));
                    for k in 0..3 {
                        let (p, q) = (here[k] - a[k], here[k] - b[k]);
                        if p * q > 0.0 {
                            most = most.max(p.abs().min(q.abs()));
                        }
                    }
                }
                v[y * w + x] = ((most - 6.0) / 12.0).clamp(0.0, 1.0);
            }
        }
        Marks { v, w, h }
    }

    fn at(&self, x: f64, y: f64) -> f32 {
        let (fx, fy) = (x.floor(), y.floor());
        if !(fx >= 0.0 && fy >= 0.0 && fx + 1.0 < self.w as f64 && fy + 1.0 < self.h as f64) {
            return 0.0;
        }
        let (i, tx, ty) = (fy as usize * self.w + fx as usize, (x - fx) as f32, (y - fy) as f32);
        let v = &self.v;
        (v[i] * (1.0 - tx) + v[i + 1] * tx) * (1.0 - ty) + (v[i + self.w] * (1.0 - tx) + v[i + self.w + 1] * tx) * ty
    }

    fn widened(&self) -> Marks {
        let mut v = self.v.clone();
        for y in 0..self.h {
            for x in 0..self.w {
                for yy in y.saturating_sub(1)..(y + 2).min(self.h) {
                    for xx in x.saturating_sub(1)..(x + 2).min(self.w) {
                        v[y * self.w + x] = v[y * self.w + x].max(self.v[yy * self.w + xx]);
                    }
                }
            }
        }
        Marks { v, w: self.w, h: self.h }
    }
}

/// The picture looked at for a spider's grid.
pub struct SpiderGrid {
    small: Marks,
    wide: Marks,
    full: Marks,
    /// Looked-at pixels for each pixel of the picture.
    scale: f64,
}

/// What lies around one point, by angle and distance.
pub struct Around {
    /// `there[a * reach + r]`, angle 0 up and on clockwise.
    there: Vec<bool>,
    reach: usize,
    /// The share of the angles with something, by distance.
    share: Vec<f64>,
}

impl SpiderGrid {
    pub fn of(src: &PixelSource) -> SpiderGrid {
        let (w, h) = (src.width, src.height);
        let rgb: Vec<[f32; 3]> = src.data.chunks_exact(4).take(w * h).map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]).collect();
        let scale = (LOOK / w.max(h).max(1) as f64).min(1.0);
        let full = Marks::of(&rgb, w, h, (3.0 / scale).round() as usize);
        let (sw, sh) = (((w as f64 * scale).round() as usize).max(1), ((h as f64 * scale).round() as usize).max(1));
        let small = if scale < 1.0 { shrunk(&rgb, w, h, sw, sh) } else { rgb };
        let small = Marks::of(&small, sw, sh, 3);
        SpiderGrid { wide: small.widened(), small, full, scale }
    }

    /// Points the picture turns about best, the best first, in the picture's px.
    pub fn centers(&self) -> Vec<(f64, f64)> {
        let (w, h) = (self.small.w, self.small.h);
        let (mx, my) = (w as f64 / 2.0, h as f64 / 2.0);
        let mut own = Plane::of(&self.small);
        own.transform(false);
        let mut found: Vec<(f32, f64, f64)> = Vec::new();
        // half a turn is one for every even number; for an odd one the turn nearest to it
        let numbers: Vec<usize> = std::iter::once(2).chain((FEWEST..MOST).step_by(2)).collect();
        let turn_of = |n: usize| (TAU * (n / 2) as f64 / n as f64).sin_cos();
        // two at a time: one in the real half and one in the imaginary
        let overs = numbers.chunks(2).flat_map(|two| {
            let mut p = Plane { v: vec![(0.0, 0.0); PAD * PAD] };
            for (k, n) in two.iter().enumerate() {
                let (s, c) = turn_of(*n);
                for y in 0..h {
                    for x in 0..w {
                        let (dx, dy) = (x as f64 - mx, y as f64 - my);
                        let v = self.small.at(c * dx - s * dy + mx, s * dx + c * dy + my);
                        let to = &mut p.v[y * PAD + x];
                        *if k == 0 { &mut to.0 } else { &mut to.1 } = v;
                    }
                }
            }
            p.transform(false);
            for (p, o) in p.v.iter_mut().zip(&own.v) {
                // own times the turned one's conjugate
                *p = (o.0 * p.0 + o.1 * p.1, o.1 * p.0 - o.0 * p.1);
            }
            p.transform(true);
            let halves: [Vec<f32>; 2] = [p.v.iter().map(|c| c.0).collect(), p.v.iter().map(|c| -c.1).collect()];
            two.iter().copied().zip(halves).collect::<Vec<_>>()
        });
        for (n, over) in overs {
            let (s, c) = turn_of(n);
            let mut over = above_its_surroundings(&over);
            for _ in 0..if n == 2 { 12 } else { 3 } {
                let i = (0..over.len()).max_by(|a, b| over[*a].total_cmp(&over[*b])).unwrap_or(0);
                let signed = |v: usize| if v < PAD / 2 { v as f64 } else { v as f64 - PAD as f64 };
                let (sx, sy) = (signed(i % PAD), signed(i / PAD));
                // the center is m - (I - Q)^-1 Q s, for the turn Q and the shift s
                let (qx, qy) = (c * sx - s * sy, s * sx + c * sy);
                let det = (1.0 - c) * (1.0 - c) + s * s;
                let (x, y) = (mx - ((1.0 - c) * qx - s * qy) / det, my - (s * qx + (1.0 - c) * qy) / det);
                if x > 0.0 && y > 0.0 && x < w as f64 && y < h as f64 {
                    found.push((over[i], x, y));
                }
                for dy in 0..13 {
                    for dx in 0..13 {
                        over[(i / PAD + PAD + dy - 6) % PAD * PAD + (i % PAD + PAD + dx - 6) % PAD] = f32::NEG_INFINITY;
                    }
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<(f64, f64)> = Vec::new();
        for (_, x, y) in found {
            if out.iter().all(|(a, b)| (a - x).abs() >= 2.0 || (b - y).abs() >= 2.0) {
                out.push((x, y));
            }
        }
        out.into_iter().map(|(x, y)| (x / self.scale, y / self.scale)).collect()
    }

    /// What lies around a point of the picture.
    pub fn around(&self, x: f64, y: f64) -> Around {
        self.around_looked(x * self.scale, y * self.scale)
    }

    fn around_looked(&self, x: f64, y: f64) -> Around {
        let reach = (self.wide.w.max(self.wide.h)).min(400) - HUB.min(self.wide.w.max(self.wide.h) - 1);
        let mut one = vec![false; ANGLES * reach];
        for a in 0..ANGLES {
            let (s, c) = (TAU * a as f64 / ANGLES as f64 - PI / 2.0).sin_cos();
            for r in 0..reach {
                let d = (r + HUB) as f64;
                one[a * reach + r] = self.wide.at(x + d * c, y + d * s) > 0.35;
            }
        }
        // an angle to each side: turns do not fall on whole angles
        let there: Vec<bool> = (0..ANGLES * reach)
            .map(|i| {
                let (a, r) = (i / reach, i % reach);
                one[i] || one[(a + 1) % ANGLES * reach + r] || one[(a + ANGLES - 1) % ANGLES * reach + r]
            })
            .collect();
        let share = (0..reach).map(|r| (0..ANGLES).filter(|a| there[a * reach + r]).count() as f64 / ANGLES as f64).collect();
        Around { there, reach, share }
    }

    /// The center moved to where a grid of `n` axes is there most.
    pub fn sharpened(&self, n: usize, x: f64, y: f64) -> (f64, f64) {
        let start = (x * self.scale, y * self.scale);
        let (mut at, mut step) = (start, 2.0);
        let mut best = self.around_looked(at.0, at.1).turned(n);
        while step > 0.2 {
            let mut to = None;
            for (i, j) in [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
                let p: (f64, f64) = (at.0 + i * step, at.1 + j * step);
                if (p.0 - start.0).hypot(p.1 - start.1) > REACH {
                    continue;
                }
                let v = self.around_looked(p.0, p.1).turned(n);
                if v > best + 1e-9 {
                    best = v;
                    to = Some(p);
                }
            }
            match to {
                Some(p) => at = p,
                None => step /= 2.0,
            }
        }
        (at.0 / self.scale, at.1 / self.scale)
    }

    /// The share of the angles at which a ring is there, by its radius in the picture's px along the axes: round rings,
    /// or with a corner on each of `n` axes, the first at `first` from up.
    pub fn rings(&self, x: f64, y: f64, corners: Option<(usize, f64)>) -> Vec<f64> {
        let reach = x.max(self.full.w as f64 - x).max(y.max(self.full.h as f64 - y)).max(1.0) as usize;
        let mut out = vec![0.0; reach];
        for a in 0..ANGLES {
            let turn = TAU * a as f64 / ANGLES as f64;
            let g = corners.map_or(1.0, |(n, first)| {
                let one = TAU / n as f64;
                (one / 2.0).cos() / ((turn - first).rem_euclid(one) - one / 2.0).cos()
            });
            let (s, c) = (turn - PI / 2.0).sin_cos();
            for (r, o) in out.iter_mut().enumerate() {
                *o += f64::from(self.full.at(x + r as f64 * g * c, y + r as f64 * g * s)) / ANGLES as f64;
            }
        }
        out
    }
}

impl Around {
    /// How much is there at (nearly) every one of `n` turns beyond what chance puts there, by how far chance strays.
    pub fn repeats(&self, n: usize) -> f64 {
        let (mut more, mut strays) = (0.0, 0.05);
        let (hits, need, m) = self.at_every_turn(n);
        for (h, p) in hits.iter().zip(&self.share) {
            let luck = at_least(n, need, *p);
            more += h - luck;
            strays += luck * (1.0 - luck) / m as f64;
        }
        more / strays.sqrt()
    }

    /// How much is there at (nearly) every one of `n` turns, round rings too: it is most about the grid's own center.
    pub fn turned(&self, n: usize) -> f64 {
        self.at_every_turn(n).0.iter().sum()
    }

    /// For each distance the share of the directions in which something is there at `need` or more of the `n` turns;
    /// `need`; and how many directions were looked in.
    fn at_every_turn(&self, n: usize) -> (Vec<f64>, usize, usize) {
        let missing = match n {
            0..5 => 0,
            5..8 => 1,
            _ => n / 4,
        };
        let need = n - missing;
        let m = ((ANGLES as f64 / n as f64 / 2.0).round() as usize).max(12);
        let turns: Vec<usize> = (0..m * n).map(|i| (((i / n) as f64 / m as f64 + (i % n) as f64) * ANGLES as f64 / n as f64).round() as usize % ANGLES).collect();
        let mut hits = vec![0u32; self.reach];
        let mut count = vec![0u8; self.reach];
        for one in turns.chunks_exact(n) {
            count.fill(0);
            for a in one {
                for (c, t) in count.iter_mut().zip(&self.there[a * self.reach..][..self.reach]) {
                    *c += u8::from(*t);
                }
            }
            for (h, c) in hits.iter_mut().zip(&count) {
                *h += u32::from(usize::from(*c) >= need);
            }
        }
        (hits.into_iter().map(|h| f64::from(h) / m as f64).collect(), need, m)
    }
}

/// The chance of `need` or more of `n`, each with chance `p`.
fn at_least(n: usize, need: usize, p: f64) -> f64 {
    let mut ways = 1.0;
    let mut sum = 0.0;
    for j in (need..=n).rev() {
        sum += ways * p.powi(j as i32) * (1.0 - p).powi((n - j) as i32);
        ways *= j as f64 / (n - j + 1) as f64;
    }
    sum.min(1.0)
}

/// Each pixel the mean of those it covers.
fn shrunk(rgb: &[[f32; 3]], w: usize, h: usize, sw: usize, sh: usize) -> Vec<[f32; 3]> {
    let span = |i: usize, to: usize, from: usize| {
        let (a, b) = (i as f64 * from as f64 / to as f64, (i + 1) as f64 * from as f64 / to as f64);
        (a.floor() as usize..(b.ceil() as usize).min(from)).map(move |j| (j, ((b.min(j as f64 + 1.0)) - a.max(j as f64)) as f32)).filter(|(_, s)| *s > 0.0)
    };
    let across: Vec<Vec<(usize, f32)>> = (0..sw).map(|x| span(x, sw, w).collect()).collect();
    let mut out = Vec::with_capacity(sw * sh);
    for y in 0..sh {
        let rows: Vec<(usize, f32)> = span(y, sh, h).collect();
        for cols in &across {
            let (mut sum, mut all) = ([0f32; 3], 0f32);
            for (j, a) in &rows {
                for (i, b) in cols {
                    let share = a * b;
                    all += share;
                    (0..3).for_each(|k| sum[k] += share * rgb[j * w + i][k]);
                }
            }
            out.push(sum.map(|v| v / all.max(1e-9)));
        }
    }
    out
}

/// A picture padded to a square of PAD, for its Fourier transform.
struct Plane {
    v: Vec<(f32, f32)>,
}

impl Plane {
    fn of(m: &Marks) -> Plane {
        let mut v = vec![(0.0, 0.0); PAD * PAD];
        for y in 0..m.h {
            for x in 0..m.w {
                v[y * PAD + x].0 = m.v[y * m.w + x];
            }
        }
        Plane { v }
    }

    fn transform(&mut self, back: bool) {
        let turns: Vec<(f32, f32)> = (0..PAD / 2)
            .map(|k| {
                let (s, c) = (TAU * k as f64 / PAD as f64).sin_cos();
                (c as f32, if back { s as f32 } else { -s as f32 })
            })
            .collect();
        for _ in 0..2 {
            self.v.chunks_exact_mut(PAD).for_each(|row| transform_row(row, &turns));
            for y in 0..PAD {
                for x in 0..y {
                    self.v.swap(y * PAD + x, x * PAD + y);
                }
            }
        }
    }
}

/// How far each value is above the mean of the nine by nine around it.
fn above_its_surroundings(v: &[f32]) -> Vec<f32> {
    let mean = |v: &[f32]| -> Vec<f32> {
        let mut out = vec![0f32; PAD * PAD];
        for y in 0..PAD {
            let row = &v[y * PAD..][..PAD];
            let mut sum: f64 = (0..9).map(|k| f64::from(row[(PAD + k - 4) % PAD])).sum();
            for x in 0..PAD {
                out[x * PAD + y] = (sum / 9.0) as f32;
                sum += f64::from(row[(x + 5) % PAD]) - f64::from(row[(x + PAD - 4) % PAD]);
            }
        }
        out
    };
    let around = mean(&mean(v));
    v.iter().zip(&around).map(|(a, b)| a - b).collect()
}

fn transform_row(row: &mut [(f32, f32)], turns: &[(f32, f32)]) {
    let n = row.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            row.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        let step = n / (2 * half);
        for part in row.chunks_exact_mut(2 * half) {
            let (a, b) = part.split_at_mut(half);
            for (k, (a, b)) in a.iter_mut().zip(b).enumerate() {
                let t = turns[k * step];
                let m = (b.0 * t.0 - b.1 * t.1, b.0 * t.1 + b.1 * t.0);
                *b = (a.0 - m.0, a.1 - m.1);
                *a = (a.0 + m.0, a.1 + m.1);
            }
        }
        half *= 2;
    }
}
