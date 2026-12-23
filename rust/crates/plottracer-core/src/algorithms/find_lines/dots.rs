//! Rust port of `algorithms/findLines/dots.ts`: DOTTED LINES.
//!
//! A dotted line is a row of dots, each about one line width across, at a regular spacing (matplotlib's ':' 2.65
//! line widths apart, ggplot2's "dotted" and R's lty "13" 4). A dot is too small for a centerline with a
//! direction, so the dash-gap pairing never reaches it, and every dot used to be filed as label ink.
//!
//! So dots are chained by their own evidence: blobs no bigger than a dot, each linked to the next at the same
//! spacing and in the same direction, a row of at least six. Text does not make such a row; a marker is bigger
//! than a dot. The chain is one line: the dots are its measured points, the spaces between them are bridged,
//! exactly as a dash gap is.

use super::geom::{js, norm, sub, Pt};
use super::lines::{FoundLine, PointRole};
use super::raster::label;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub c: Pt,
    /// Its pixels, as indices into the plane.
    pub pix: Vec<usize>,
}

const MIN_DOTS: usize = 6;
/// How much the spacing may vary along a chain (its coefficient of variation).
const MAX_SPACING_CV: f64 = 0.35;
/// The sharpest turn from one link to the next, radians: a curve bends gently from dot to dot.
const MAX_TURN: f64 = (40.0 * std::f64::consts::PI) / 180.0;

/// The blobs of the ink no bigger than a dot of a line `lw` wide, standing on paper, whose center `in_box`
/// accepts. A blob keeps at most the pixels a dot can have; one with more has a side too long and is dropped.
pub fn find_dots(mask: &[u8], w: usize, h: usize, lw: f64, in_box: &dyn Fn(Pt) -> bool, on_paper: &mut dyn FnMut(&[usize]) -> bool) -> Vec<Dot> {
    let (labels, count) = label(mask, w, h, true);
    let mut min_x = vec![f64::INFINITY; count + 1];
    let mut max_x = vec![f64::NEG_INFINITY; count + 1];
    let mut min_y = vec![f64::INFINITY; count + 1];
    let mut max_y = vec![f64::NEG_INFINITY; count + 1];
    let mut pix: Vec<Vec<usize>> = vec![Vec::new(); count + 1];
    let most = 1.6 * lw + 3.0;
    let cap = most.floor().powi(2) + 1.0;
    for i in 0..w * h {
        let l = labels[i] as usize;
        if l == 0 {
            continue;
        }
        let (x, y) = ((i % w) as f64, (i / w) as f64);
        if x < min_x[l] {
            min_x[l] = x;
        }
        if x > max_x[l] {
            max_x[l] = x;
        }
        if y < min_y[l] {
            min_y[l] = y;
        }
        if y > max_y[l] {
            max_y[l] = y;
        }
        if (pix[l].len() as f64) < cap {
            pix[l].push(i);
        }
    }
    let mut out = Vec::new();
    for l in 1..=count {
        let (wd, ht) = (max_x[l] - min_x[l] + 1.0, max_y[l] - min_y[l] + 1.0);
        if wd > most || ht > most {
            continue;
        }
        let (mut sx, mut sy) = (0.0, 0.0);
        for &i in &pix[l] {
            sx += (i % w) as f64;
            sy += (i / w) as f64;
        }
        let c = [sx / pix[l].len() as f64, sy / pix[l].len() as f64];
        if in_box(c) && on_paper(&pix[l]) {
            out.push(Dot { c, pix: pix[l].clone() });
        }
    }
    out
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    js::sort_numbers(&mut s);
    let n = s.len();
    if n == 0 {
        return f64::NAN;
    }
    if n % 2 == 1 { s[(n - 1) / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

fn find(root: &mut [usize], i: usize) -> usize {
    if root[i] == i {
        return i;
    }
    let r = find(root, root[i]);
    root[i] = r;
    r
}

/// The rows of dots: each a list of dot indices in order along it.
pub fn chain_dots(dots: &[Dot], lw: f64) -> Vec<Vec<usize>> {
    let n = dots.len();
    let (near, far) = (1.2 * lw, 7.0 * lw + 4.0);
    // candidate links, shortest first, found through a grid so a page of dots stays fast
    let cell = far;
    let cell_of = |c: Pt| ((c[0] / cell).floor() as i64, (c[1] / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, d) in dots.iter().enumerate() {
        grid.entry(cell_of(d.c)).or_default().push(i);
    }
    let mut cand: Vec<(usize, usize, f64)> = Vec::new();
    for (i, d) in dots.iter().enumerate() {
        let (gx, gy) = cell_of(d.c);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(list) = grid.get(&(gx + dx, gy + dy)) else { continue };
                for &j in list {
                    if j <= i {
                        continue;
                    }
                    let dd = norm(sub(dots[j].c, d.c));
                    if dd >= near && dd <= far {
                        cand.push((i, j, dd));
                    }
                }
            }
        }
    }
    js::sort_by(&mut cand, |x, y| x.2 - y.2);
    let mut links: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut root: Vec<usize> = (0..n).collect();
    // a link continues the one already at a dot only if it carries on in about the same direction, at about the
    // same spacing: that is what tells a row of dots from dots that merely lie near each other
    let fits = |links: &[Vec<usize>], at: usize, to: usize, d: f64| -> bool {
        for &o in &links[at] {
            let (u, v) = (sub(dots[o].c, dots[at].c), sub(dots[to].c, dots[at].c));
            let cos = (u[0] * v[0] + u[1] * v[1]) / (norm(u) * norm(v));
            if cos > -js::cos(MAX_TURN) {
                return false;
            }
            let r = d / norm(u);
            if r < 0.6 || r > 1.67 {
                return false;
            }
        }
        true
    };
    for &(a, b, d) in &cand {
        if links[a].len() >= 2 || links[b].len() >= 2 {
            continue;
        }
        if find(&mut root, a) == find(&mut root, b) {
            continue;
        }
        if !fits(&links, a, b, d) || !fits(&links, b, a, d) {
            continue;
        }
        links[a].push(b);
        links[b].push(a);
        let (ra, rb) = (find(&mut root, a), find(&mut root, b));
        root[ra] = rb;
    }
    let mut seen = vec![false; n];
    let mut chains: Vec<Vec<usize>> = Vec::new();
    for s in 0..n {
        if seen[s] || links[s].len() != 1 {
            continue;
        }
        let mut chain = vec![s];
        seen[s] = true;
        let (mut prev, mut cur): (Option<usize>, usize) = (None, s);
        loop {
            let Some(&next) = links[cur].iter().find(|&&o| Some(o) != prev) else { break };
            if seen[next] {
                break;
            }
            chain.push(next);
            seen[next] = true;
            prev = Some(cur);
            cur = next;
        }
        if chain.len() < MIN_DOTS {
            continue;
        }
        let gaps: Vec<f64> = (1..chain.len()).map(|i| norm(sub(dots[chain[i]].c, dots[chain[i - 1]].c))).collect();
        let m = gaps.iter().fold(0.0, |s, g| s + g) / gaps.len() as f64;
        let sd = (gaps.iter().fold(0.0, |s, g| s + (g - m).powi(2)) / gaps.len() as f64).sqrt();
        if sd / m > MAX_SPACING_CV {
            continue;
        }
        chains.push(chain);
    }
    join_chains(chains, dots)
}

/// Rows broken where another line crosses and swallows a dot or two: ends that point at each other, at the rows'
/// own spacing, are one row.
fn join_chains(chains: Vec<Vec<usize>>, dots: &[Dot]) -> Vec<Vec<usize>> {
    let pitch = |ch: &[usize]| median(&(1..ch.len()).map(|i| norm(sub(dots[ch[i]].c, dots[ch[i - 1]].c))).collect::<Vec<_>>());
    let dir = |ch: &[usize], end: u8| -> Pt {
        let p: Vec<usize> = if end == 1 { ch.to_vec() } else { ch.iter().rev().copied().collect() };
        let a = dots[p[p.len().saturating_sub(4)]].c;
        let b = dots[p[p.len() - 1]].c;
        let v = sub(b, a);
        let l0 = norm(v);
        let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
        [v[0] / l, v[1] / l]
    };
    let end_pt = |ch: &[usize], end: u8| -> Pt { dots[if end == 1 { ch[ch.len() - 1] } else { ch[0] }].c };
    let mut list = chains;
    loop {
        let mut best: Option<(usize, u8, usize, u8, f64)> = None;
        for i in 0..list.len() {
            crate::given_up::check();
            for j in i + 1..list.len() {
                let (pi, pj) = (pitch(&list[i]), pitch(&list[j]));
                if js::max(pi, pj) / js::min(pi, pj) > 1.3 {
                    continue;
                }
                for ei in [0u8, 1] {
                    for ej in [0u8, 1] {
                        let (a, b) = (end_pt(&list[i], ei), end_pt(&list[j], ej));
                        let g = sub(b, a);
                        let l = norm(g);
                        if l > 6.0 * js::max(pi, pj) || l < 1e-6 {
                            continue;
                        }
                        let gh = [g[0] / l, g[1] / l];
                        let (ta, tb) = (dir(&list[i], ei), dir(&list[j], ej));
                        let (ca, cb) = (ta[0] * gh[0] + ta[1] * gh[1], -(tb[0] * gh[0] + tb[1] * gh[1]));
                        if ca < 0.9 || cb < 0.9 {
                            continue;
                        }
                        let cost = 2.0 - ca - cb + l / (6.0 * js::max(pi, pj));
                        if best.is_none_or(|b| cost < b.4) {
                            best = Some((i, ei, j, ej, cost));
                        }
                    }
                }
            }
        }
        let Some((bi, bei, bj, bej, _)) = best else { break };
        let a: Vec<usize> = if bei == 1 { list[bi].clone() } else { list[bi].iter().rev().copied().collect() };
        let b: Vec<usize> = if bej == 0 { list[bj].clone() } else { list[bj].iter().rev().copied().collect() };
        list = list.into_iter().enumerate().filter(|(k, _)| *k != bi && *k != bj).map(|(_, c)| c).collect();
        let mut joined = a;
        joined.extend(b);
        list.push(joined);
    }
    list
}

/// A row of dots as a found line: the dots measured, the spaces between them bridged, one pixel apart.
pub fn chain_to_line(chain: &[usize], dots: &[Dot]) -> FoundLine {
    let mut points = Vec::new();
    let mut roles = Vec::new();
    let mut gaps = Vec::new();
    for (i, &k) in chain.iter().enumerate() {
        let c = dots[k].c;
        points.push(c);
        roles.push(PointRole::Measured);
        let Some(&next) = chain.get(i + 1) else { continue };
        let d = dots[next].c;
        let l = norm(sub(d, c));
        let mut s = 1.0;
        while s < l {
            points.push([c[0] + ((d[0] - c[0]) * s) / l, c[1] + ((d[1] - c[1]) * s) / l]);
            roles.push(PointRole::Bridged);
            s += 1.0;
        }
        gaps.push((c, d));
    }
    FoundLine { points, roles, closed: false, gaps }
}
