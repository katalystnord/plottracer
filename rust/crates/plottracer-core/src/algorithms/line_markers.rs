//! The markers a line is drawn through, off a picture: where the data was measured, when the figure shows it. New in
//! the Rust app (a figure's own drawing says its markers, `find_lines::from_drawing`).
//!
//! A marker is wider than its line, so an opening that takes the line away leaves it; a hollow one is filled first.
//! Other things are wide too: a sharp peak, a crossing, a letter, a thick spot. A series draws ONE marker again and
//! again, clearly wider than its line, which starts or ends at one and runs straight from one to the next; anything else
//! is left out.

use super::blob_detect::{chamfer_distance, detect_blobs, for_each_component, Blob, BlobBox, BlobDetectOptions};
use super::find_lines::geom::{js, Pt};
use super::find_lines::ink::{inside_box, masked, Box, Rgb};
use super::line_style::{ink_test, paper_colour};
use super::marker_fit::{compact_blob, split_blob, template_of, typical_marker, AsBlobPixels, BlobPixels, EXPLAINED};

/// A picture, and where its lines are looked for.
#[derive(Clone, Copy)]
pub struct LinePicture<'a> {
    pub rgba: &'a [u8],
    pub width: usize,
    pub height: usize,
    pub region: Box,
    pub masks: &'a [Box],
}

/// Fewer than this many alike are no row of markers.
const LEAST: usize = 3;
/// How many times wider than its line a marker may be.
const WIDEST: f64 = 12.0;
/// A marker's area against the typical one's: opened by a disc, one with its line leaving steeply keeps a bit more.
const ALIKE: (f64, f64) = (0.6, 1.5);
/// How many times wider than the line between them its markers are, at least.
const WIDER: f64 = 2.0;
/// The share of the wide places on a line that must be its marker, and of its length that must run straight between them.
const MOSTLY: f64 = 0.6;

struct Wide(Blob);

impl Wide {
    /// Its box's (shorter side, longer side).
    fn size(&self) -> (f64, f64) {
        let b = self.0.bbox;
        let (w, h) = (b.max_x - b.min_x, b.max_y - b.min_y);
        (js::min(w, h), js::max(w, h))
    }
}

impl AsBlobPixels for Wide {
    fn blob_pixels(&self) -> BlobPixels {
        let b: BlobBox = self.0.bbox;
        BlobPixels { area: self.0.area, min_x: b.min_x, min_y: b.min_y, max_x: b.max_x, max_y: b.max_y }
    }
}

/// For each line, its markers' centers in the line's own order; empty where the line has none, or where what is wide
/// on it is not one marker repeated. The lines are all of `ink`.
pub fn markers_on_lines(p: &LinePicture, ink: Rgb, lines: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    let (w, h) = (p.width, p.height);
    let nothing = vec![Vec::new(); lines.len()];
    if w == 0 || h == 0 || p.rgba.len() < w * h * 4 || lines.is_empty() {
        return nothing;
    }
    let is_ink = ink_test(p.rgba, w, h, ink, paper_colour(p.rgba, w, h));
    let mut cells = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f64, y as f64);
            cells[y * w + x] = u8::from(inside_box(fx, fy, &p.region, 0.0) && !masked(fx, fy, p.masks) && is_ink(fx, fy));
        }
    }
    let deep = depth(&cells, w, h);
    // a line's width where it is thinnest, off its markers, takes nothing of a marker away
    let thinnest = |lines: &[Vec<Pt>]| {
        let mut v: Vec<f64> = lines.iter().flat_map(|l| between(&deep, w, h, l, &[])).collect();
        js::sort_numbers(&mut v);
        v.get(v.len() / 4).copied().unwrap_or(1.0)
    };
    let half = thinnest(lines);
    let mut out = wider_than(half, &cells, &deep, w, h, lines);
    // a bolder line than the others is one wide place from end to end by their width: again, by its own
    let mut own: Vec<f64> = lines.iter().zip(&out).filter(|(_, m)| m.is_empty()).map(|(l, _)| thinnest(std::slice::from_ref(l))).filter(|&o| o > half).collect();
    js::sort_numbers(&mut own);
    own.dedup();
    for o in own {
        let again = wider_than(o, &cells, &deep, w, h, lines);
        for ((m, new), l) in out.iter_mut().zip(again).zip(lines) {
            if m.is_empty() && thinnest(std::slice::from_ref(l)) == o {
                *m = new;
            }
        }
    }
    out
}

/// The markers on each of these lines, by what is wider than a line this deep in its ink.
fn wider_than(half: f64, cells: &[u8], deep: &[f64], w: usize, h: usize, lines: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    let mut cells = cells.to_vec();
    fill_hollows(&mut cells, w, h, 2.0 * half * WIDEST);
    let opened = open(&cells, w, h, half + 1.0);
    let found = detect_blobs(&opened, w, h, BlobDetectOptions { track_membership: true, max_diameter: None, min_diameter: None });
    let mut on: Vec<Vec<Wide>> = lines.iter().map(|_| Vec::new()).collect();
    for b in found {
        let b = Wide(b);
        // a line read up to its end marker stops at that marker's edge
        if let Some(i) = line_under([b.0.centroid.x, b.0.centroid.y], b.size().1 / 2.0 + half + 1.0, lines) {
            on[i].push(b);
        }
    }
    on.into_iter()
        .zip(lines)
        .map(|(mut wide, line)| {
            // against the line's own width between them: a thick spot is no marker
            let line_width = 2.0 * middle_of(&between(deep, w, h, line, &wide));
            wide.retain(|b| b.size().0 >= WIDER * line_width);
            repeated(&wide, line, w)
        })
        .collect()
}

/// The one marker repeated among a line's wide places.
fn repeated(wide: &[Wide], line: &[Pt], w: usize) -> Vec<Pt> {
    let Some(typical) = typical_marker(wide, |b| compact_blob(&b.blob_pixels(), true), LEAST) else { return Vec::new() };
    let area = typical.0.area;
    let pixels = |b: &Blob| -> Vec<i64> { b.members.iter().flatten().map(|&m| i64::from(m)).collect() };
    let template = template_of(&pixels(&typical.0), w as i64);
    let mut at: Vec<Pt> = Vec::new();
    let mut other = 0;
    for b in wide {
        let share = b.0.area / area;
        if share >= ALIKE.0 && share <= ALIKE.1 && compact_blob(&b.blob_pixels(), true) {
            at.push(middle(b));
        } else if let Some(parts) = (share > ALIKE.1).then(|| split_blob(&pixels(&b.0), w as i64, std::slice::from_ref(&template), EXPLAINED)).flatten() {
            // the parts stand at the middle of their ink; the marker's own middle is as far from it as the typical one's
            let (c, m) = (typical.0.centroid, middle(typical));
            at.extend(parts.iter().map(|p| [p.x + m[0] - c.x, p.y + m[1] - c.y]));
        } else if share >= ALIKE.0 {
            other += 1;
        }
    }
    if at.len() < LEAST || (at.len() as f64) < MOSTLY * (at.len() + other) as f64 {
        return Vec::new();
    }
    let at = in_order(at, line);
    let long = typical.size().1;
    let at_a_marker = |p: Option<&Pt>| p.is_some_and(|p| at.iter().any(|m| js::hypot(&[p[0] - m[0], p[1] - m[1]]) <= long));
    let ends_at_one = at_a_marker(line.first()) || at_a_marker(line.last());
    if !ends_at_one || straight_between(&at, line, long / 2.0 + 1.0) < MOSTLY {
        return Vec::new();
    }
    at
}

/// The share of a line's length that runs straight from one of these to the next, never further off than `slack`.
fn straight_between(at: &[Pt], line: &[Pt], slack: f64) -> f64 {
    let ways: Vec<f64> = at.iter().map(|&m| along(line, m).0).collect();
    let mut way = 0.0;
    let mut points: Vec<(f64, Pt)> = Vec::with_capacity(line.len());
    for (i, p) in line.iter().enumerate() {
        way += if i > 0 { js::hypot(&[p[0] - line[i - 1][0], p[1] - line[i - 1][1]]) } else { 0.0 };
        points.push((way, *p));
    }
    let straight = |i: &usize| {
        let chord = [at[*i], at[i + 1]];
        points.iter().filter(|p| p.0 > ways[*i] && p.0 < ways[i + 1]).all(|p| along(&chord, p.1).1 <= slack)
    };
    let covered: f64 = (0..at.len().saturating_sub(1)).filter(straight).map(|i| ways[i + 1] - ways[i]).sum();
    if way > 0.0 { covered / way } else { 0.0 }
}

/// The one line a marker sits on: the closest, within `reach`.
pub fn line_under(marker: Pt, reach: f64, lines: &[Vec<Pt>]) -> Option<usize> {
    let near = lines.iter().enumerate().map(|(i, l)| (i, along(l, marker).1)).filter(|(_, d)| *d <= reach);
    near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

/// Points in the order a line passes them.
pub fn in_order(points: Vec<Pt>, line: &[Pt]) -> Vec<Pt> {
    let mut order: Vec<(f64, Pt)> = points.into_iter().map(|c| (along(line, c).0, c)).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    order.into_iter().map(|x| x.1).collect()
}

/// The middle of a marker's box: where a triangle's data lies too, which the middle of its ink does not say.
fn middle(b: &Wide) -> Pt {
    let b = b.0.bbox;
    [(b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0]
}

/// How deep each pixel of ink lies in it, px.
fn depth(cells: &[u8], w: usize, h: usize) -> Vec<f64> {
    let outside: Vec<u8> = cells.iter().map(|&c| u8::from(c == 0)).collect();
    chamfer_distance(&outside, w, h).into_iter().map(|d| if d.is_finite() { d / 3.0 } else { 0.0 }).collect()
}

/// How deep a line runs in its ink, half its width, at each of its points on ink and off these wide places.
fn between(deep: &[f64], w: usize, h: usize, line: &[Pt], wide: &[Wide]) -> Vec<f64> {
    let on = |p: &Pt| wide.iter().any(|b| p[0] >= b.0.bbox.min_x - 1.0 && p[0] <= b.0.bbox.max_x + 1.0 && p[1] >= b.0.bbox.min_y - 1.0 && p[1] <= b.0.bbox.max_y + 1.0);
    let at = |p: &Pt| {
        // a line's point may lie beside the middle of its ink
        let (x, y) = (p[0].floor() as i64, p[1].floor() as i64);
        let near = (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)));
        near.filter(|&(x, y)| x >= 0 && y >= 0 && x < w as i64 && y < h as i64).map(|(x, y)| deep[y as usize * w + x as usize]).fold(0.0, f64::max)
    };
    line.iter().filter(|p| !on(p)).map(at).filter(|&d| d > 0.0).collect()
}

/// The middle one, or 1 of none: a line all of whose points are on markers says nothing of its width.
fn middle_of(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    js::sort_numbers(&mut v);
    v.get(v.len() / 2).copied().unwrap_or(1.0)
}

/// Where on a line a point is closest: (the way there from its start, the distance).
fn along(line: &[Pt], c: Pt) -> (f64, f64) {
    let mut best = (0.0, line.first().map_or(f64::INFINITY, |p| js::hypot(&[p[0] - c[0], p[1] - c[1]])));
    let mut way = 0.0;
    for s in line.windows(2) {
        let d = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
        let long = js::hypot(&d);
        if long > 0.0 {
            let t = (((c[0] - s[0][0]) * d[0] + (c[1] - s[0][1]) * d[1]) / (long * long)).clamp(0.0, 1.0);
            let off = js::hypot(&[s[0][0] + t * d[0] - c[0], s[0][1] + t * d[1] - c[1]]);
            if off < best.1 {
                best = (way + t * long, off);
            }
        }
        way += long;
    }
    best
}

/// Paper shut in by ink and no wider than a marker is the inside of a hollow one.
fn fill_hollows(cells: &mut [u8], w: usize, h: usize, widest: f64) {
    let paper: Vec<u8> = cells.iter().map(|&c| u8::from(c == 0)).collect();
    let mut inside: Vec<usize> = Vec::new();
    for_each_component(&paper, w, h, |group| {
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        for &i in group {
            (x0, y0, x1, y1) = (x0.min(i % w), y0.min(i / w), x1.max(i % w), y1.max(i / w));
        }
        let shut = x0 > 0 && y0 > 0 && x1 + 1 < w && y1 + 1 < h;
        if shut && ((x1 - x0) as f64) < widest && ((y1 - y0) as f64) < widest {
            inside.extend(group);
        }
    });
    inside.into_iter().for_each(|i| cells[i] = 1);
}

/// What is left of the ink when everything a disc of this radius does not fit in is taken away.
fn open(cells: &[u8], w: usize, h: usize, radius: f64) -> Vec<u8> {
    let outside: Vec<u8> = cells.iter().map(|&c| u8::from(c == 0)).collect();
    let deep: Vec<u8> = chamfer_distance(&outside, w, h).iter().zip(cells).map(|(&d, &c)| u8::from(c != 0 && d > 3.0 * radius)).collect();
    chamfer_distance(&deep, w, h).iter().zip(cells).map(|(&d, &c)| u8::from(c != 0 && d <= 3.0 * radius)).collect()
}
