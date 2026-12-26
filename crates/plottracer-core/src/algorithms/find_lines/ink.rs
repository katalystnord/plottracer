//! Rust port of `algorithms/findLines/ink.ts`: where the line color IS, as coverage rather than a yes/no match.
//!
//! WHY COVERAGE AND NOT A COLOR THRESHOLD: a thin anti-aliased line is mostly edge pixels, each a MIX of the line
//! color and the paper, bg + a (c - bg). A threshold shatters such a line into specks; estimating `a` keeps it
//! whole, and the residual (how far a pixel is from any such mix) refuses other colors.
//!
//! Also here: sub-pixel line centers (Steger 1998) and their linking ALONG the line, used where lines crowd.

use super::geom::js;
use super::raster::{gaussian, grey_closing, grey_opening, Plane};
use std::collections::HashMap;

pub type Rgb = [f64; 3];

/// A rectangle in image pixels, inclusive bounds.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Box {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Coverage {
    /// Estimated coverage of the line color, clipped to 0..1.5.
    pub alpha: Vec<f64>,
    /// Distance of the pixel from the nearest paper-to-color mix.
    pub residual: Vec<f64>,
    /// |color - background|: no contrast, no reading.
    pub contrast: Vec<f64>,
}

/// The figure's channels and the paper under its lines, which depend on the figure and not on the ink: built once,
/// every ink read against them (four series' inks read separately cost three times as long).
#[derive(Clone, Debug)]
pub struct Paper {
    /// Whole numbers, as the figure has them: as f64 the channels and the paper took 48 bytes a pixel.
    pub ch: [Vec<u8>; 3],
    pub lum: f64,
    /// The paper, by the operation that removed the lines and its size. A closing only picks among the channel's values.
    pub bg: HashMap<String, [Vec<u8>; 3]>,
}

pub fn paper_of(rgba: &[u8], w: usize, h: usize) -> Paper {
    let n = w * h;
    let mut ch = [vec![0u8; n], vec![0u8; n], vec![0u8; n]];
    let mut lum = 0.0;
    for i in 0..n {
        for (k, c) in ch.iter_mut().enumerate() {
            c[i] = rgba[i * 4 + k];
        }
        lum += (f64::from(ch[0][i]) + f64::from(ch[1][i]) + f64::from(ch[2][i])) / 3.0;
    }
    Paper { ch, lum: lum / n as f64, bg: HashMap::new() }
}

/// The coverage of `colour` at every pixel, against the paper a grey closing (or, for an ink lighter than the
/// paper, an opening) of `size` leaves when the lines are removed.
pub fn ink_coverage(colour: Rgb, size: usize, paper: &mut Paper, w: usize, h: usize) -> Coverage {
    let n = w * h;
    let c_mean = (colour[0] + colour[1] + colour[2]) / 3.0;
    // lines darker than the paper vanish under a closing; lighter ones under an opening
    let closing = paper.lum > c_mean;
    let key = format!("{} {size}", if closing { "closing" } else { "opening" });
    if !paper.bg.contains_key(&key) {
        let bg = [0, 1, 2].map(|k| {
            let p = Plane { data: paper.ch[k].iter().map(|&v| f64::from(v)).collect(), width: w, height: h };
            let out = if closing { grey_closing(&p, size) } else { grey_opening(&p, size) };
            out.into_iter().map(|v| v as u8).collect()
        });
        paper.bg.insert(key.clone(), bg);
    }
    let bg = &paper.bg[&key];
    let ch = &paper.ch;
    let mut alpha = vec![0.0; n];
    let mut residual = vec![0.0; n];
    let mut contrast = vec![0.0; n];
    for i in 0..n {
        let (ch, bg) = ([0, 1, 2].map(|k| f64::from(ch[k][i])), [0, 1, 2].map(|k| f64::from(bg[k][i])));
        let (v0, v1, v2) = (colour[0] - bg[0], colour[1] - bg[1], colour[2] - bg[2]);
        let den = js::max(v0 * v0 + v1 * v1 + v2 * v2, 1.0);
        let (r0, r1, r2) = (ch[0] - bg[0], ch[1] - bg[1], ch[2] - bg[2]);
        let a = (r0 * v0 + r1 * v1 + r2 * v2) / den;
        let (e0, e1, e2) = (r0 - a * v0, r1 - a * v1, r2 - a * v2);
        alpha[i] = js::min(1.5, js::max(0.0, a));
        residual[i] = (e0 * e0 + e1 * e1 + e2 * e2).sqrt();
        contrast[i] = den.sqrt();
    }
    Coverage { alpha, residual, contrast }
}

/// [`ink_coverage`] as the TypeScript's `inkCoverage(rgba, w, h, colour)`: size 9, a paper of its own.
pub fn ink_coverage_of(rgba: &[u8], w: usize, h: usize, colour: Rgb) -> Coverage {
    ink_coverage(colour, 9, &mut paper_of(rgba, w, h), w, h)
}

/// Pixels inside `b`, `inset` px in from its edges (the frame and ticks stay out).
pub fn inside_box(x: f64, y: f64, b: &Box, inset: f64) -> bool {
    y >= b.y0.ceil() + inset && y <= b.y1.floor() - inset && x >= b.x0.ceil() + inset && x <= b.x1.floor() - inset
}

/// True where a user mask (a region marked "not data", such as a legend) covers.
pub fn masked(x: f64, y: f64, masks: &[Box]) -> bool {
    masks.iter().any(|m| y >= js::max(0.0, m.y0.trunc()) && y <= m.y1.ceil() && x >= js::max(0.0, m.x0.trunc()) && x <= m.x1.ceil())
}

/// The line's ink: coverage above `thr`, a real mix of the line color, inside the box.
///
/// The residual allowed shrinks with the coverage: a pixel half covered by ANOTHER color is only half as far from
/// a paper-to-color blend as that color's solid pixels, so a fixed tolerance let the anti-aliased edges of a purple
/// line pass as faint red ink. The full tolerance holds down to 0.7 coverage and shrinks below it.
pub fn line_mask(cov: &Coverage, w: usize, h: usize, b: &Box, masks: &[Box], thr: f64, res_tol: f64, inset: f64) -> Vec<u8> {
    let mut m = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if cov.alpha[i] > thr
                && cov.residual[i] < res_tol * js::min(1.0, cov.alpha[i] / 0.7)
                && cov.contrast[i] > 40.0
                && inside_box(x as f64, y as f64, b, inset)
                && !masked(x as f64, y as f64, masks)
            {
                m[i] = 1;
            }
        }
    }
    m
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct RidgePoints {
    /// Sub-pixel centers.
    pub px: Vec<f64>,
    pub py: Vec<f64>,
    /// Unit direction ALONG the line at each center.
    pub dx: Vec<f64>,
    pub dy: Vec<f64>,
    pub count: usize,
}

/// Sub-pixel centers at ridges of the smoothed coverage: the normal is the Hessian's most negative eigenvector,
/// the center where the first derivative along it crosses zero inside the pixel.
#[allow(clippy::too_many_arguments)]
pub fn ridge_points(cov: &Coverage, w: usize, h: usize, b: &Box, sigma: f64, thr: f64, inset: f64, amin: f64, res_tol: f64) -> RidgePoints {
    let n = w * h;
    let a: Vec<f64> = (0..n).map(|i| if cov.residual[i] < res_tol && cov.contrast[i] > 40.0 { cov.alpha[i] } else { 0.0 }).collect();
    let p = Plane { data: a, width: w, height: h };
    let g = gaussian(&p, sigma, 0, 0);
    let gy = gaussian(&p, sigma, 1, 0);
    let gx = gaussian(&p, sigma, 0, 1);
    let gyy = gaussian(&p, sigma, 2, 0);
    let gxx = gaussian(&p, sigma, 0, 2);
    let gxy = gaussian(&p, sigma, 1, 1);
    let mut rp = RidgePoints::default();
    for y in 0..h {
        for x in 0..w {
            let (xf, yf) = (x as f64, y as f64);
            if !(xf >= b.x0 + inset && xf <= b.x1 - inset && yf >= b.y0 + inset && yf <= b.y1 - inset) {
                continue;
            }
            let i = y * w + x;
            let (cxx, cyy, cxy) = (gxx[i], gyy[i], gxy[i]);
            let disc = (((cxx - cyy) / 2.0).powi(2) + cxy * cxy).sqrt();
            let lam = (cxx + cyy) / 2.0 - disc;
            if !(lam < -thr) || !(g[i] > amin) {
                continue;
            }
            let (mut nx, mut ny) = (cxy, lam - cxx);
            if js::hypot2(nx, ny) < 1e-9 {
                nx = lam - cyy;
                ny = cxy;
            }
            let mut nn = js::hypot2(nx, ny);
            if nn < 1e-12 {
                nn = 1.0;
            }
            nx /= nn;
            ny /= nn;
            let num = gx[i] * nx + gy[i] * ny;
            let mut den = cxx * nx * nx + 2.0 * cxy * nx * ny + cyy * ny * ny;
            if den.abs() < 1e-12 {
                den = -1e-12;
            }
            let t = -num / den;
            let (ox, oy) = (t * nx, t * ny);
            if ox.abs() > 0.5 || oy.abs() > 0.5 {
                continue;
            }
            rp.px.push(xf + ox);
            rp.py.push(yf + oy);
            rp.dx.push(-ny);
            rp.dy.push(nx);
        }
    }
    rp.count = rp.px.len();
    rp
}

/// [`ridge_points`] with the TypeScript's defaults.
pub fn ridge_points_default(cov: &Coverage, w: usize, h: usize, b: &Box) -> RidgePoints {
    ridge_points(cov, w, h, b, 0.7, 0.03, 3.0, 0.12, 70.0)
}

/// Points within `r` of each other, through a grid of cells `r` wide; each pair once, in the order the TypeScript
/// finds them.
pub fn neighbour_pairs(px: &[f64], py: &[f64], r: f64) -> Vec<(usize, usize)> {
    let cell_of = |i: usize| ((px[i] / r).floor() as i64, (py[i] / r).floor() as i64);
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for i in 0..px.len() {
        cells.entry(cell_of(i)).or_default().push(i);
    }
    let mut out = Vec::new();
    for i in 0..px.len() {
        let (cx, cy) = cell_of(i);
        for ddy in -1..=1 {
            for ddx in -1..=1 {
                let Some(c) = cells.get(&(cx + ddx, cy + ddy)) else { continue };
                for &j in c {
                    if j <= i {
                        continue;
                    }
                    if js::hypot2(px[j] - px[i], py[j] - py[i]) <= r {
                        out.push((i, j));
                    }
                }
            }
        }
    }
    out
}

/// The first nonzero (and not NaN) of a comparator chain, as JavaScript's `a || b || ...` on numbers.
pub(crate) fn chain(cs: &[f64]) -> f64 {
    for &c in cs {
        if c != 0.0 && !c.is_nan() {
            return c;
        }
    }
    *cs.last().unwrap_or(&0.0)
}

/// Link centers ALONG their direction only: each point has a front and a back slot, and a neighbor BESIDE the
/// line (lateral offset over `max_lat`) is never linked, which is what keeps two lines 1.3 px apart as two lines.
pub fn ridge_chains(rp: &RidgePoints, radius: f64, max_lat: f64, max_turn_deg: f64) -> Vec<Vec<usize>> {
    let (px, py, dx, dy, n) = (&rp.px, &rp.py, &rp.dx, &rp.dy, rp.count);
    let ct = js::cos((max_turn_deg * std::f64::consts::PI) / 180.0);
    let mut slot = vec![-1i64; n * 2];
    let mut cands: Vec<(f64, usize, usize, usize, usize)> = Vec::new();
    for (i, j) in neighbour_pairs(px, py, radius) {
        let (vx, vy) = (px[j] - px[i], py[j] - py[i]);
        let d = js::hypot2(vx, vy);
        if d < 0.3 {
            continue;
        }
        let (ux, uy) = (vx / d, vy / d);
        let c = (dx[i] * dx[j] + dy[i] * dy[j]).abs();
        if c < ct {
            continue;
        }
        let lat_i = (vx * dy[i] - vy * dx[i]).abs();
        let lat_j = (vx * dy[j] - vy * dx[j]).abs();
        if js::max(lat_i, lat_j) > max_lat {
            continue;
        }
        let si = if ux * dx[i] + uy * dy[i] > 0.0 { 0 } else { 1 };
        let sj = if -ux * dx[j] - uy * dy[j] > 0.0 { 0 } else { 1 };
        cands.push((d + 2.0 * js::max(lat_i, lat_j) + 2.0 * (1.0 - c), i, si, j, sj));
    }
    js::sort_by(&mut cands, |a, b| {
        chain(&[a.0 - b.0, a.1 as f64 - b.1 as f64, a.2 as f64 - b.2 as f64, a.3 as f64 - b.3 as f64, a.4 as f64 - b.4 as f64])
    });
    for &(_, i, si, j, sj) in &cands {
        if slot[i * 2 + si] >= 0 || slot[j * 2 + sj] >= 0 {
            continue;
        }
        slot[i * 2 + si] = j as i64;
        slot[j * 2 + sj] = i as i64;
    }
    let mut seen = vec![false; n];
    let mut chains: Vec<Vec<usize>> = Vec::new();
    let walk = |seen: &mut Vec<bool>, start: usize, first: i64| -> Vec<usize> {
        let mut c = vec![start];
        let (mut prev, mut cur) = (start as i64, first);
        while cur >= 0 && !seen[cur as usize] {
            let cu = cur as usize;
            seen[cu] = true;
            c.push(cu);
            let (a, b) = (slot[cu * 2], slot[cu * 2 + 1]);
            let nx = if a >= 0 && a != prev { a } else if b >= 0 && b != prev { b } else { -1 };
            prev = cur;
            cur = nx;
        }
        c
    };
    for s in 0..n {
        if seen[s] || (slot[s * 2] >= 0 && slot[s * 2 + 1] >= 0) {
            continue;
        }
        seen[s] = true;
        let nb = if slot[s * 2] >= 0 { slot[s * 2] } else { slot[s * 2 + 1] };
        chains.push(if nb >= 0 { walk(&mut seen, s, nb) } else { vec![s] });
    }
    for s in 0..n {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let mut c = walk(&mut seen, s, slot[s * 2]);
        c.push(s);
        chains.push(c);
    }
    chains
}

/// [`ridge_chains`] with the TypeScript's defaults.
pub fn ridge_chains_default(rp: &RidgePoints) -> Vec<Vec<usize>> {
    ridge_chains(rp, 2.2, 0.75, 35.0)
}
