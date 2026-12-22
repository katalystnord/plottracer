//! Rust port of `algorithms/markerFit.ts`: markers that run together, taken apart.
//!
//! A blob of one ink can hold several markers drawn over each other. Each series' lone marker is a template; the blob
//! is explained one marker at a time: where a template covers the most not-yet-explained ink while putting little of
//! itself on paper, a marker is placed, until no placement explains enough. Overlapping markers share pixels, so a
//! placement is scored on the whole ink for what it puts on paper and on the unexplained ink for what it adds.

use super::marker_shape::{marker_distance, marker_shape, SAME_MARKER};

/// A marker's pixels, as offsets from its center.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkerTemplate {
    pub offsets: Vec<(i64, i64)>,
}

/// `Math.round`: halves go up (toward +infinity), unlike Rust's `round`.
pub(crate) fn js_round(x: f64) -> f64 {
    let r = x.floor();
    if x - r >= 0.5 { r + 1.0 } else { r }
}

/// A template from a marker's pixels (indices into a `w`-wide image): offsets from its rounded centroid. Empty for an
/// image with no width.
pub fn template_of(pix: &[i64], w: i64) -> MarkerTemplate {
    if w <= 0 {
        return MarkerTemplate { offsets: Vec::new() };
    }
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    for &i in pix {
        sx += (i % w) as f64;
        sy += (i as f64 / w as f64).floor();
    }
    let cx = js_round(sx / pix.len() as f64) as i64;
    let cy = js_round(sy / pix.len() as f64) as i64;
    MarkerTemplate { offsets: pix.iter().map(|&i| ((i % w).saturating_sub(cx), ((i as f64 / w as f64).floor() as i64).saturating_sub(cy))).collect() }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FittedMarker {
    /// Center, image px (pixel center, +0.5 as blob centroids are).
    pub x: f64,
    pub y: f64,
    /// Which template.
    pub template: usize,
}

/// The share of a template that must land on not-yet-explained ink for a placement to count.
const MIN_GAIN: f64 = 0.35;
/// The share of a template that may land on paper.
const MAX_OFF: f64 = 0.2;

fn template_reach(t: &MarkerTemplate) -> i64 {
    t.offsets.iter().fold(0, |r, &(dx, dy)| r.max(dx.saturating_abs()).max(dy.saturating_abs()))
}

/// Whether a template holds a pixel no marker could: it is one connected blob, so none of it lies further from its
/// center than it has pixels. Such a template is damaged, and its reach would size the fit's grid.
fn has_stray(t: &MarkerTemplate) -> bool {
    template_reach(t) > t.offsets.len() as i64
}

/// The markers in one blob (pixel indices into a `w`-wide image), each one of `templates`.
pub fn fit_markers(blob: &[i64], w: i64, templates: &[MarkerTemplate]) -> Vec<FittedMarker> {
    if blob.is_empty() || templates.is_empty() || w <= 0 || templates.iter().any(has_stray) {
        return Vec::new();
    }
    // a local grid round the blob, with a margin of a template's reach, so every placement reads inside it
    let reach = templates.iter().map(template_reach).max().unwrap_or(0);
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for &i in blob {
        let (x, y) = (i % w, i / w);
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    // one connected blob spans no more pixels than it has; one that does is damaged, and would size the grid
    if max_x.saturating_sub(min_x).max(max_y.saturating_sub(min_y)) >= blob.len() as i64 {
        return Vec::new();
    }
    let (ox, oy) = (min_x - reach, min_y - reach);
    let gw = max_x - min_x + 1 + 2 * reach;
    let gh = max_y - min_y + 1 + 2 * reach;
    let mut ink = vec![false; (gw * gh) as usize];
    for &i in blob {
        ink[((i / w - oy) * gw + (i % w) - ox) as usize] = true;
    }
    let mut unexplained = ink.clone();
    let mut left = blob.len() as f64;
    let t_count = templates.len();
    let mean_off: Vec<(f64, f64)> = templates
        .iter()
        .map(|q| {
            let (a, b) = q.offsets.iter().fold((0.0, 0.0), |(a, b), &(dx, dy)| (a + dx as f64, b + dy as f64));
            (a / q.offsets.len() as f64, b / q.offsets.len() as f64)
        })
        .collect();
    let mut score = vec![f64::NEG_INFINITY; (gw * gh) as usize * t_count];
    // a placement may be centered anywhere in the blob's box (an open marker's center is on paper); its score is the
    // ink it explains less three times what it puts on paper, and it counts only when it explains enough and puts
    // little on paper
    let rescore = |score: &mut Vec<f64>, unexplained: &Vec<bool>, x0: i64, y0: i64, x1: i64, y1: i64| {
        for cy in reach.max(y0)..=(gh - 1 - reach).min(y1) {
            for cx in reach.max(x0)..=(gw - 1 - reach).min(x1) {
                for (t, tpl) in templates.iter().enumerate() {
                    let (mut gain, mut off) = (0.0f64, 0.0f64);
                    for &(dx, dy) in &tpl.offsets {
                        let j = ((cy + dy) * gw + cx + dx) as usize;
                        if !ink[j] {
                            off += 1.0;
                        } else if unexplained[j] {
                            gain += 1.0;
                        }
                    }
                    let n = tpl.offsets.len() as f64;
                    score[((cy * gw + cx) as usize) * t_count + t] =
                        if off > MAX_OFF * n || gain < MIN_GAIN * n { f64::NEG_INFINITY } else { gain - 3.0 * off };
                }
            }
        }
    };
    rescore(&mut score, &unexplained, reach, reach, gw - 1 - reach, gh - 1 - reach);
    let mut out = Vec::new();
    let smallest = templates.iter().map(|q| q.offsets.len()).min().unwrap() as f64;
    let mut guard = 0;
    while guard < 2000 && left >= 0.25 * smallest {
        let (mut bi, mut bs) = (None, f64::NEG_INFINITY);
        for (k, &s) in score.iter().enumerate() {
            if s > bs {
                bs = s;
                bi = Some(k);
            }
        }
        let Some(bi) = bi else { break };
        let t = bi % t_count;
        let c = ((bi - t) / t_count) as i64;
        let (cx, cy) = (c % gw, c / gw);
        for &(dx, dy) in &templates[t].offsets {
            let j = ((cy + dy) * gw + cx + dx) as usize;
            if unexplained[j] {
                unexplained[j] = false;
                left -= 1.0;
            }
        }
        // the center is the centroid, as a lone marker's point is: offsets are from the rounded centroid, so the
        // remainder is added back
        out.push(FittedMarker {
            x: (cx + ox) as f64 + 0.5 + mean_off[t].0,
            y: (cy + oy) as f64 + 0.5 + mean_off[t].1,
            template: t,
        });
        // only placements that overlap this one can change
        rescore(&mut score, &unexplained, cx - 2 * reach, cy - 2 * reach, cx + 2 * reach, cy + 2 * reach);
        guard += 1;
    }
    out
}

/// Markers drawn over each other span at most this many times one marker's box (measured on Adobe CHART-Synthetic's
/// scatters: at 400 every cluster is still taken apart, at 150 not). A plot frame spans thousands.
const MAX_MERGED_BOX: f64 = 400.0;

/// The share of a blob's ink its fitted markers must explain for it to be taken apart.
pub const EXPLAINED: f64 = 0.9;

/// A blob taken apart into the markers that make it, or `None` when it is not markers drawn over each other: fewer
/// than two fit, or they leave more than a tenth of its ink unexplained (a marker with an error bar or a line through
/// it, text, a line). Without that guard a speck served as the template and fitted all along a grid.
/// `explained_share` is the TypeScript's optional argument (default `EXPLAINED`).
pub fn split_blob(blob: &[i64], w: i64, templates: &[MarkerTemplate], explained_share: f64) -> Option<Vec<FittedMarker>> {
    if templates.is_empty() || blob.len() < 4 || w <= 0 || templates.iter().any(has_stray) {
        return None;
    }
    // ink spread far wider than a cluster of markers (the frame, a filled area) is not tried: the fit's cost follows
    // the blob's box
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for &i in blob {
        let x = i % w;
        let y = (i - x) / w;
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let box_of = |t: &MarkerTemplate| -> f64 {
        let r = template_reach(t);
        ((2 * r + 1) * (2 * r + 1)) as f64
    };
    let biggest = templates.iter().map(box_of).fold(f64::NEG_INFINITY, f64::max);
    let span = |lo: i64, hi: i64| hi as f64 - lo as f64 + 1.0;
    if span(min_x, max_x) * span(min_y, max_y) > MAX_MERGED_BOX * biggest {
        return None;
    }
    // a blob shaped like one of the markers is that marker drawn larger (the shape leaves size out)
    if let Some(shape) = marker_shape(blob, w) {
        let alike = templates.iter().any(|t| {
            // as the TypeScript: r is the box's side (2 * reach + 1), and the template is laid out in a (2r+1)-wide
            // image offset by r
            let r = box_of(t).sqrt() as i64;
            let pix: Vec<i64> = t.offsets.iter().map(|&(dx, dy)| (dy + r) * (2 * r + 1) + dx + r).collect();
            marker_shape(&pix, 2 * r + 1).is_some_and(|ts| marker_distance(&shape, &ts) < SAME_MARKER)
        });
        if alike {
            return None;
        }
    }
    let fit = fit_markers(blob, w, templates);
    if fit.len() < 2 {
        return None;
    }
    let mut covered = std::collections::HashSet::new();
    for q in &fit {
        let (cx, cy) = (q.x.floor() as i64, q.y.floor() as i64);
        for &(dx, dy) in &templates[q.template].offsets {
            covered.insert((cy + dy) * w + cx + dx);
        }
    }
    let explained = blob.iter().filter(|i| covered.contains(i)).count() as f64;
    if explained >= explained_share * blob.len() as f64 { Some(fit) } else { None }
}

/// A blob as the splitting reads it: its area and its box (`blob_detect`'s Blob carries the same fields).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlobPixels {
    pub area: f64,
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// Anything that can be read as `BlobPixels`; the Blob of `blob_detect` will implement this.
pub trait AsBlobPixels {
    fn blob_pixels(&self) -> BlobPixels;
}

impl AsBlobPixels for BlobPixels {
    fn blob_pixels(&self) -> BlobPixels {
        *self
    }
}

/// Whether a blob is shaped like one marker: at least 9 px, not a line (box at most 2.2 times as long as wide), and,
/// unless `fill` is false, filling a good part of its box (not a stroke of text). An open marker fills less (a ring
/// about 28%), so where the legend's marker keeps text out the fill is not asked. TypeScript default: `fill` true.
pub fn compact_blob(b: &BlobPixels, fill: bool) -> bool {
    let bw = b.max_x - b.min_x;
    let bh = b.max_y - b.min_y;
    b.area >= 9.0 && bw.max(bh) <= 2.2 * bw.min(bh) && (!fill || b.area >= 0.35 * bw * bh)
}

/// The marker a plot draws most: of the blobs `keep` passes (the TypeScript default: `compact_blob(b, true)`), the
/// commonest area in steps of 15%, the smallest of those. `None` with fewer than `least` (default 3).
pub fn typical_marker<'a, B: AsBlobPixels>(blobs: &'a [B], keep: impl Fn(&B) -> bool, least: usize) -> Option<&'a B> {
    let compact: Vec<&B> = blobs.iter().filter(|b| keep(b)).collect();
    if compact.len() < least || compact.is_empty() {
        return None;
    }
    let bin = |b: &B| js_round(b.blob_pixels().area.ln() / 1.15f64.ln());
    // insertion-ordered counts, as the TypeScript's Map
    let mut count: Vec<(f64, usize)> = Vec::new();
    for b in &compact {
        let k = bin(b);
        match count.iter_mut().find(|(c, _)| *c == k) {
            Some(e) => e.1 += 1,
            None => count.push((k, 1)),
        }
    }
    let (mut mk, mut mn) = (0.0f64, -1i64);
    for &(k, n) in &count {
        let n = n as i64;
        if n > mn || (n == mn && k < mk) {
            mn = n;
            mk = k;
        }
    }
    let mut best: Option<&B> = None;
    for b in compact.into_iter().filter(|b| bin(b) == mk) {
        if best.is_none_or(|x| b.blob_pixels().area < x.blob_pixels().area) {
            best = Some(b);
        }
    }
    best
}

/// A blob clearly bigger than one marker of this area may be several: up to 1.6 times it is one.
pub const ONE_MARKER: f64 = 1.6;
