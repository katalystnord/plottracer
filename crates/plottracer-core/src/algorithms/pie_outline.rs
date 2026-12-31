//! The outlines of the pies on a figure: circles, and upright ellipses, which a tilted pie and a picture scaled more one
//! way than the other have. An outline is grown from a smooth piece of edge: the ellipse through the piece says where the
//! rest of it should be, and what is found there says it better. Cases: docs/v3.8-pie-cases.md.

use super::circles::{edges, EdgePoint};
use super::sample_pixel::PixelSource;
use std::f64::consts::TAU;

/// An upright ellipse: its middle, and half its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    pub x: f64,
    pub y: f64,
    pub a: f64,
    pub b: f64,
    /// How much of the way round it an edge was seen, 0 to 1.
    pub seen: f64,
    /// The longest piece of the way round that is seen, from and to, in radians clockwise from three o'clock.
    pub longest: (f64, f64),
}

/// This much of a whole outline has to be seen.
pub const WHOLE: f64 = 0.6;
/// A smooth piece of edge this long, in pixels, can be a part of an outline.
const PIECE: usize = 14;
/// The longest pieces are the ones tried.
const PIECES: usize = 160;
/// And of these many, two together, where none was enough by itself.
const PAIRED: usize = 24;
/// A pie flatter than this is not looked for.
const FLATTEST: f64 = 0.25;
/// This much of an outline is enough to look for the rest of it.
const SHARE: f64 = 1.0 / 6.0;
/// Half a pie shows this much of it in one piece.
const HALF: f64 = 0.44;
/// This much out of round is a round pie on a scaled page.
const ROUND: f64 = 0.012;

pub(super) struct EdgeMap {
    pub edges: Vec<EdgePoint>,
    at: Vec<u32>,
    w: usize,
    h: usize,
}

impl EdgeMap {
    pub fn of(src: &PixelSource) -> Self {
        let (w, h) = (src.width, src.height);
        let edges = edges(src, (0, 0, w, h));
        let mut at = vec![0u32; w * h];
        for (i, e) in edges.iter().enumerate() {
            at[(e.y.max(0.0) as usize).min(h - 1) * w + (e.x.max(0.0) as usize).min(w - 1)] = i as u32 + 1;
        }
        EdgeMap { edges, at, w, h }
    }

    fn get(&self, x: i64, y: i64) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return None;
        }
        (self.at[y as usize * self.w + x as usize] as usize).checked_sub(1)
    }

    /// The edge nearest a place along a direction, no farther than `within`, that faces along it.
    pub fn facing(&self, x: f64, y: f64, n: (f64, f64), within: f64) -> Option<usize> {
        let reach = within.ceil() as i64;
        let mut best: Option<(f64, usize)> = None;
        let mut last = (i64::MIN, i64::MIN);
        for k in -2 * reach..=2 * reach {
            let d = k as f64 / 2.0;
            let cell = ((x + d * n.0).floor() as i64, (y + d * n.1).floor() as i64);
            if cell == last {
                continue;
            }
            last = cell;
            // the thinned edge can stand a pixel to the side
            for (sx, sy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                let Some(i) = self.get(cell.0 + sx, cell.1 + sy) else { continue };
                let e = &self.edges[i];
                let off = ((e.x - x) * n.0 + (e.y - y) * n.1).abs();
                if off <= within && (e.dx * n.0 + e.dy * n.1).abs() > 0.93 && best.is_none_or(|b| off < b.0) {
                    best = Some((off, i));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// The smooth pieces of edge, each from one end to the other, the longest first.
    fn pieces(&self) -> Vec<Vec<usize>> {
        let mut used = vec![false; self.edges.len()];
        let mut out = Vec::new();
        for first in 0..self.edges.len() {
            if used[first] {
                continue;
            }
            used[first] = true;
            let mut piece = std::collections::VecDeque::from([first]);
            for front in [false, true] {
                let mut from = first;
                loop {
                    let e = &self.edges[from];
                    let (x, y) = (e.x.floor() as i64, e.y.floor() as i64);
                    let next = (-2..=2i64).flat_map(|j| (-2..=2i64).map(move |i| (i, j))).filter_map(|(i, j)| self.get(x + i, y + j)).filter(|&i| {
                        let o = &self.edges[i];
                        !used[i] && (o.dx * e.dx + o.dy * e.dy).abs() > 0.9 && ((o.x - e.x) * e.dx + (o.y - e.y) * e.dy).abs() < 1.0
                    }).min_by(|&p, &q| {
                        let d = |i: usize| (self.edges[i].x - e.x).hypot(self.edges[i].y - e.y);
                        d(p).total_cmp(&d(q))
                    });
                    let Some(i) = next else { break };
                    used[i] = true;
                    if front { piece.push_front(i) } else { piece.push_back(i) }
                    from = i;
                }
            }
            if piece.len() >= PIECE {
                out.push(piece.into_iter().collect::<Vec<_>>());
            }
        }
        out.sort_by_key(|p| std::cmp::Reverse(p.len()));
        out
    }
}

/// Solves n equations in n unknowns, `m` with the right side last.
fn solved<const N: usize>(mut m: [[f64; 5]; N]) -> Option<[f64; N]> {
    for i in 0..N {
        let p = (i..N).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
        m.swap(i, p);
        if m[i][i].abs() < 1e-12 {
            return None;
        }
        for r in 0..N {
            if r != i {
                let f = m[r][i] / m[i][i];
                let row = m[i];
                (i..5).for_each(|c| m[r][c] -= f * row[c]);
            }
        }
    }
    Some(std::array::from_fn(|i| m[i][4] / m[i][i]))
}

type Frame = (f64, f64, f64, f64);

/// The circle or the upright ellipse through points, by algebra: a beginning for `nearest`.
fn through(points: &[(f64, f64)], round: bool) -> Option<Frame> {
    let n = points.len() as f64;
    let (mx, my) = points.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let size = points.iter().map(|p| (p.0 - mx).hypot(p.1 - my)).sum::<f64>() / n;
    if !(size > 0.0) {
        return None;
    }
    let mut m = [[0.0; 5]; 4];
    for p in points {
        let (x, y) = ((p.0 - mx) / size, (p.1 - my) / size);
        // x² + c y² + d x + e y + f = 0, c being 1 for a circle
        let (row, right) = if round { ([0.0, x, y, 1.0], -x * x - y * y) } else { ([y * y, x, y, 1.0], -x * x) };
        for i in 0..4 {
            (0..4).for_each(|j| m[i][j] += row[i] * row[j]);
            m[i][4] += row[i] * right;
        }
    }
    let (c, d, e, f) = if round {
        let s = solved::<3>([1, 2, 3].map(|i| [m[i][1], m[i][2], m[i][3], 0.0, m[i][4]]))?;
        (1.0, s[0], s[1], s[2])
    } else {
        let s = solved::<4>(m)?;
        (s[0], s[1], s[2], s[3])
    };
    if c <= 0.0 {
        return None;
    }
    let (x, y) = (-d / 2.0, -e / (2.0 * c));
    let aa = x * x + c * y * y - f;
    (aa > 0.0).then(|| (mx + x * size, my + y * size, aa.sqrt() * size, (aa / c).sqrt() * size))
}

/// The same, with the least distance to the points, a little better with each turn.
fn nearest(points: &[(f64, f64)], from: Frame, round: bool) -> Option<Frame> {
    let mut f = from;
    if round {
        let r = (f.2 + f.3) / 2.0;
        f = (f.0, f.1, r, r);
    }
    for _ in 0..4 {
        let mut m = [[0.0; 5]; 4];
        let of = |p: &(f64, f64)| {
            let (u, v) = ((p.0 - f.0) / f.2, (p.1 - f.1) / f.3);
            let steep = 2.0 * (u / f.2).hypot(v / f.3);
            (u, v, steep, (u * u + v * v - 1.0) / steep)
        };
        // what is far off is a slice pulled out or a letter
        let mut offs: Vec<f64> = points.iter().map(|p| of(p).3.abs()).filter(|d| d.is_finite()).collect();
        if offs.len() < 6 {
            return None;
        }
        offs.sort_by(f64::total_cmp);
        let limit = (3.0 * offs[offs.len() / 2]).max(0.4);
        for p in points {
            let (u, v, steep, off) = of(p);
            if !off.is_finite() || off.abs() > limit {
                continue;
            }
            let (da, db) = (-2.0 * u * u / f.2 / steep, -2.0 * v * v / f.3 / steep);
            let row = [-2.0 * u / f.2 / steep, -2.0 * v / f.3 / steep, if round { da + db } else { da }, if round { 0.0 } else { db }];
            for i in 0..4 {
                (0..4).for_each(|j| m[i][j] += row[i] * row[j]);
                m[i][4] -= row[i] * off;
            }
        }
        let by = if round {
            let s = solved::<3>([0, 1, 2].map(|i| [m[i][0], m[i][1], m[i][2], 0.0, m[i][4]]))?;
            [s[0], s[1], s[2], s[2]]
        } else {
            solved::<4>(m)?
        };
        f = (f.0 + by[0], f.1 + by[1], f.2 + by[2], f.3 + by[3]);
        if !(f.2 > 3.0 && f.3 > 3.0) {
            return None;
        }
    }
    Some(f)
}

/// The edges on an ellipse, by step of the way round.
fn along(map: &EdgeMap, f: Frame, steps: usize, within: f64) -> Vec<Option<usize>> {
    (0..steps).map(|k| {
        let t = TAU * k as f64 / steps as f64;
        let (cos, sin) = (t.cos(), t.sin());
        let n = (cos / f.2, sin / f.3);
        let len = n.0.hypot(n.1);
        map.facing(f.0 + f.2 * cos, f.1 + f.3 * sin, (n.0 / len, n.1 / len), within)
    }).collect()
}

/// The longest piece that is there, gaps of a few steps in it allowed, as step numbers from and to.
fn longest(has: &[bool]) -> (usize, usize) {
    let n = has.len();
    let gap = (n / 60).max(1);
    if !has.contains(&false) {
        return (0, n);
    }
    let (mut best, mut from, mut last) = ((0, 0), None::<usize>, 0);
    for i in 0..2 * n {
        if has[i % n] {
            if from.is_none() || i - last > gap + 1 {
                from = Some(i);
            }
            last = i;
            let f = from.unwrap_or(i);
            if i + 1 - f > best.1 - best.0 && i + 1 - f <= n {
                best = (f, i + 1);
            }
        }
    }
    best
}

/// `share`: how much of the way round has to be there for it to go on.
fn grown(map: &EdgeMap, from: Frame, round: bool, least: f64, share: f64) -> Option<Outline> {
    let mut f = from;
    let most = map.w.max(map.h) as f64;
    let fits = |f: Frame| f.2 >= least && f.3 >= FLATTEST * f.2 && f.3 >= least * FLATTEST && f.2 <= 0.75 * most && f.3 <= 0.75 * most && f.3 <= 1.6 * f.2
        && f.0 > 0.0 && f.1 > 0.0 && f.0 < map.w as f64 && f.1 < map.h as f64;
    for within in [0.04, 0.03, 0.02, 0.0, 0.0] {
        if !fits(f) {
            return None;
        }
        let near = (within * f.2.min(f.3)).max(1.5);
        let steps = ((TAU * f.2.max(f.3) / 3.0) as usize).clamp(60, 720);
        let of: Vec<(f64, f64)> = along(map, f, steps, near).into_iter().flatten().map(|i| (map.edges[i].x, map.edges[i].y)).collect();
        if (of.len() as f64) < share * steps as f64 {
            return None;
        }
        f = nearest(&of, f, round)?;
    }
    if !fits(f) {
        return None;
    }
    let steps = ((TAU * f.2.max(f.3) / 2.0) as usize).clamp(60, 720);
    let has: Vec<bool> = along(map, f, steps, 1.6).into_iter().map(|e| e.is_some()).collect();
    let seen = has.iter().filter(|h| **h).count() as f64 / steps as f64;
    let l = longest(&has);
    let turn = |i: usize| TAU * i as f64 / steps as f64;
    Some(Outline { x: f.0, y: f.1, a: f.2, b: f.3, seen, longest: (turn(l.0), turn(l.1)) })
}

fn inside(o: &Outline, x: f64, y: f64) -> f64 {
    ((x - o.x) / o.a).hypot((y - o.y) / o.b)
}

/// Every outline on the figure at least `least` pixels from its middle to its side, those seen best first; of one inside
/// another round the same middle, the outer. After each come others it could be: the wall under a tilted pie's top runs on
/// from the top's own outline. `enough` says of one seen in part whether it is an outline.
pub(super) fn find_outlines(map: &EdgeMap, least: f64, enough: impl Fn(&Outline) -> bool) -> Vec<Vec<Outline>> {
    let pieces: Vec<Vec<usize>> = map.pieces().into_iter().take(PIECES).collect();
    let mut found: Vec<Outline> = Vec::new();
    let of_known = |found: &[Outline], points: &[(f64, f64)]| found.iter().any(|o| o.seen > 0.9 && points.iter().filter(|p| (inside(o, p.0, p.1) - 1.0).abs() * o.b < 2.0).count() * 10 > points.len() * 9);
    let tried = |points: &[(f64, f64)], found: &mut Vec<Outline>| {
        for round in [true, false] {
            let Some(f) = through(points, round) else { continue };
            let Some(mut o) = grown(map, f, round, least, SHARE) else { continue };
            // one a little out of round, begun as a circle, shows best as what it is
            if round && o.seen > 0.3 {
                if let Some(e) = grown(map, (o.x, o.y, o.a, o.b), false, least, SHARE).filter(|e| (e.a / e.b - 1.0).abs() > ROUND && e.seen > o.seen) {
                    o = e;
                }
            }
            if enough(&o) {
                found.push(o);
            }
        }
    };
    let at = |i: &usize| (map.edges[*i].x, map.edges[*i].y);
    for p in &pieces {
        let points: Vec<(f64, f64)> = p.iter().map(at).collect();
        if of_known(&found, &points) {
            continue;
        }
        tried(&points, &mut found);
        // a piece that runs on from the outline into something else
        if points.len() > 60 {
            let third = points.len() / 3;
            [&points[..2 * third], &points[third..]].iter().for_each(|part| tried(part, &mut found));
        }
    }
    // a flat one is told by two pieces far better than by one
    for (i, p) in pieces.iter().take(if found.is_empty() { PAIRED } else { 0 }).enumerate() {
        for q in pieces.iter().take(i) {
            let points: Vec<(f64, f64)> = p.iter().chain(q).map(at).collect();
            if !of_known(&found, &points[..p.len()]) && !of_known(&found, &points[p.len()..]) {
                tried(&points, &mut found);
            }
        }
    }
    let same = |a: &Outline, b: &Outline| (a.x - b.x).hypot(a.y - b.y) < 0.12 * a.a.max(b.a);
    found.sort_by(|p, q| q.seen.total_cmp(&p.seen));
    // two that cross, each seen all the way round, are the circles of a Venn diagram: a pie hides what is behind it
    let crosses = |a: &Outline, b: &Outline| {
        let off = (a.x - b.x).hypot(a.y - b.y);
        a.seen > 0.9 && b.seen > 0.9 && !same(a, b) && off > 1.05 * (a.a - b.a).abs() && off < 0.95 * (a.a + b.a) && a.b > 0.9 * a.a && b.b > 0.9 * b.a
    };
    let crossed: Vec<Outline> = found.iter().filter(|a| found.iter().any(|b| crosses(a, b))).copied().collect();
    let apart = |a: &Outline, b: &Outline| ((a.x - b.x) / (a.a + b.a)).hypot((a.y - b.y) / (a.b + b.b)) > 0.93;
    // nor is what was grown round both of them
    found.retain(|f| crossed.iter().all(|c| apart(f, c)));
    let mut out: Vec<Outline> = Vec::new();
    for o in &found {
        // round the same middle the outer one is the pie's, and the inner its hole; the wall under a tilted one's top is
        // as wide as the top, and seen in part
        if let Some(k) = out.iter().position(|k| same(k, o)) {
            if o.a > 1.08 * out[k].a && o.b > 1.08 * out[k].b && (o.seen > WHOLE || o.seen > 0.85 * out[k].seen) {
                out[k] = *o;
            }
            continue;
        }
        if out.iter().all(|k| apart(k, o)) {
            out.push(*o);
        }
    }
    out.into_iter().map(|o| {
        let mut own = vec![o];
        for f in found.iter().filter(|f| same(f, &o) && f.a > 0.8 * o.a && f.a < 1.25 * o.a && f.b > 0.6 * o.b && f.b < 1.6 * o.b) {
            let differs = |k: &Outline| (k.x - f.x).hypot(k.y - f.y) + (k.a - f.a).abs() + (k.b - f.b).abs() > 3.0;
            if own.len() < 5 && own.iter().all(differs) {
                own.push(*f);
            }
        }
        own
    }).collect()
}

/// A pie whose slices all stand apart: each has a rim of its own, a part of a circle as large as the others', its middle a
/// little out from the pie's in the slice's own direction. All of them together say where the pie's middle is.
fn drawn_apart(map: &EdgeMap, least: f64) -> Option<Outline> {
    let mut arcs: Vec<Outline> = Vec::new();
    for p in map.pieces().into_iter().take(PIECES) {
        let points: Vec<(f64, f64)> = p.iter().map(|&i| (map.edges[i].x, map.edges[i].y)).collect();
        // its own points alone: grown on, it would take in the slices beside it
        let Some((x, y, r, _)) = through(&points, true).and_then(|f| nearest(&points, f, true)) else { continue };
        if r < least || r > 0.75 * map.w.max(map.h) as f64 || points.iter().filter(|p| ((p.0 - x).hypot(p.1 - y) - r).abs() < 1.0).count() * 10 < points.len() * 9 {
            continue;
        }
        let turn = |p: (f64, f64)| (p.1 - y).atan2(p.0 - x);
        let long: f64 = points.windows(2).map(|w| (turn(w[1]) - turn(w[0]) + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0).sum();
        let from = turn(points[0]) + long.min(0.0);
        let o = Outline { x, y, a: r, b: r, seen: long.abs() / TAU, longest: (from, from + long.abs()) };
        let long = o.longest.1 - o.longest.0;
        if long > 0.4 && long * o.a > 20.0 && !arcs.iter().any(|k| (k.x - o.x).hypot(k.y - o.y) < 0.02 * o.a && (k.a - o.a).abs() < 0.03 * o.a) {
            arcs.push(o);
        }
    }
    let mut best: Option<(f64, Outline)> = None;
    for one in &arcs {
        let same: Vec<&Outline> = arcs.iter().filter(|o| (o.a - one.a).abs() < 0.05 * one.a && (o.x - one.x).hypot(o.y - one.y) < 0.7 * one.a).collect();
        let round: f64 = same.iter().map(|o| o.longest.1 - o.longest.0).sum();
        // together they go most of the way round, and no more than once
        if same.len() < 2 || !(0.5 * TAU..1.05 * TAU).contains(&round) || best.as_ref().is_some_and(|b| b.0 >= round) {
            continue;
        }
        // where the middle is and how far out they are drawn, each arc weighing as much as it is long
        let mut m = [[0.0; 5]; 3];
        for o in &same {
            let mid = (o.longest.0 + o.longest.1) / 2.0;
            for (row, right) in [([1.0, 0.0, mid.cos()], o.x), ([0.0, 1.0, mid.sin()], o.y)] {
                let w = o.longest.1 - o.longest.0;
                for i in 0..3 {
                    (0..3).for_each(|j| m[i][j] += w * row[i] * row[j]);
                    m[i][4] += w * row[i] * right;
                }
            }
        }
        let Some([x, y, out]) = solved::<3>(m.map(|r| [r[0], r[1], r[2], 0.0, r[4]])) else { continue };
        let r = same.iter().map(|o| o.a * (o.longest.1 - o.longest.0)).sum::<f64>() / round;
        if out > 0.01 * r && out < 0.5 * r {
            best = Some((round, Outline { x, y, a: r, b: r, seen: round / TAU, longest: (0.0, round) }));
        }
    }
    best.map(|b| b.1)
}

/// The outlines of the pies on a figure: those seen most of the way round, or a part of one where there is none. Beside a
/// single one that is not seen all round, what it would be with all its slices drawn apart: which it is shows in its slices.
pub fn pie_outlines(src: &PixelSource, least: f64) -> (Vec<Vec<Outline>>, Option<Outline>) {
    if src.width < 8 || src.height < 8 {
        return (Vec::new(), None);
    }
    let map = EdgeMap::of(src);
    let whole = find_outlines(&map, least, |o| o.seen >= WHOLE);
    let apart = if whole.len() > 1 { None } else { drawn_apart(&map, least) };
    if !whole.is_empty() || apart.is_some() {
        return (whole, apart);
    }
    (find_outlines(&map, least, |o| o.longest.1 - o.longest.0 >= HALF * TAU), None)
}
