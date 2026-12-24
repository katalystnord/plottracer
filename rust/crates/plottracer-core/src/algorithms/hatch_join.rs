//! Rust port of `algorithms/hatchJoin.ts`: put back together a bar that a HATCH FILL shredded.
//!
//! A hatch line is drawn in a color the filter drops, so connectivity returns dozens of fragments where the
//! figure drew one bar, none overlapping the true bar by half (a perfectly drawn bar then scores zero; the
//! hatched CHART-Synthetic corpus read 35.3% against 76.1% on real figures). It mirrors the baseline join on
//! purpose: both repair a bar the figure drew something across, with the same `same_category_extent` test.
//!
//! It may only CORROBORATE, the standing rule for every bar technique: it is gated by evidence in the fragments'
//! own geometry (regular stacking, or overlap that two separate bars cannot show) and leaves everything else
//! untouched.

use super::blob_detect::{Blob, BlobBox};
use super::category_extent::{extent_readers, same_category_extent, CategoryAxis};
use super::segment_fill::{js_max, js_min, Point2D};

/// How many pieces before a stack is evidence of a repeating pattern: two pieces have one gap, and one gap is
/// not a period (a bar cut once belongs to the baseline join).
pub const MIN_HATCH_PIECES: usize = 3;

/// The widest gap a drawn line may leave, in pixels. Measured off the ink: a hatch line is a dark band of 4 to
/// 6px; eight leaves room for a heavier hatch without reaching the gap between two separate bars.
pub const MAX_HATCH_GAP_PX: f64 = 8.0;

/// How far the spacing may wander from its own median and still be a pattern.
const PITCH_TOLERANCE: f64 = 0.35;

/// How much of the smaller box must lie inside the other before two pieces are one shape. A diagonal hatch cuts
/// a bar into strips whose boxes overlap almost entirely; two separate bars never overlap at all.
const OVERLAP_IS_ONE_SHAPE: f64 = 0.5;

/// How much of a merged shape's own box its ink must fill: the guard against chaining. Linking overlapping
/// boxes transitively welds a noisy mask together (measured: 204 bars lost over 48 PMC figures, one figure going
/// from 148 predictions to exactly its ten true bars with zero matches). A hatched bar keeps 80% or more of its
/// box; chained noise fills almost none of it.
const MIN_MERGED_FILL: f64 = 0.5;

/// The result of [`join_across_hatch`].
#[derive(Debug, Clone, PartialEq)]
pub struct HatchJoinResult {
    pub blobs: Vec<Blob>,
    /// How many shapes were rebuilt, so a card can say so.
    pub joined: usize,
}

/// Does this box straddle a declared band boundary? The outer two dividers are the axis ends, which a bar may
/// touch.
fn crosses_a_divider(b: &BlobBox, axis: CategoryAxis, dividers: Option<&[f64]>) -> bool {
    let Some(dividers) = dividers else { return false };
    if dividers.len() < 3 {
        return false;
    }
    let (lo, hi) = if axis == CategoryAxis::X { (b.min_x, b.max_x) } else { (b.min_y, b.max_y) };
    dividers[1..dividers.len() - 1].iter().any(|&d| d > lo && d < hi)
}

fn overlaps_substantially(a: &Blob, b: &Blob) -> bool {
    let w = js_min(a.bbox.max_x, b.bbox.max_x) - js_max(a.bbox.min_x, b.bbox.min_x);
    let h = js_min(a.bbox.max_y, b.bbox.max_y) - js_max(a.bbox.min_y, b.bbox.min_y);
    if w <= 0.0 || h <= 0.0 {
        return false;
    }
    let smaller = js_min(
        (a.bbox.max_x - a.bbox.min_x) * (a.bbox.max_y - a.bbox.min_y),
        (b.bbox.max_x - b.bbox.min_x) * (b.bbox.max_y - b.bbox.min_y),
    );
    smaller > 0.0 && (w * h) / smaller >= OVERLAP_IS_ONE_SHAPE
}

/// `Math.min(...xs)` / `Math.max(...xs)`.
fn min_all(xs: impl Iterator<Item = f64>) -> f64 {
    xs.fold(f64::INFINITY, js_min)
}
fn max_all(xs: impl Iterator<Item = f64>) -> f64 {
    xs.fold(f64::NEG_INFINITY, js_max)
}

fn union_box(parts: &[&Blob]) -> BlobBox {
    BlobBox {
        min_x: min_all(parts.iter().map(|b| b.bbox.min_x)),
        min_y: min_all(parts.iter().map(|b| b.bbox.min_y)),
        max_x: max_all(parts.iter().map(|b| b.bbox.max_x)),
        max_y: max_all(parts.iter().map(|b| b.bbox.max_y)),
    }
}

/// Stable sort by `key` ascending, as `Array.prototype.sort` with `(a, b) => key(a) - key(b)`. An insertion
/// sort, so a NaN key (whose comparisons the TypeScript treats as equal) cannot make it panic; only finite keys
/// are guaranteed to order the same as in every JavaScript engine.
pub(crate) fn sort_by_key_js<T: Copy>(v: &mut [T], key: impl Fn(&T) -> f64) {
    for i in 1..v.len() {
        let item = v[i];
        let k = key(&item);
        let mut j = i;
        while j > 0 && key(&v[j - 1]) - k > 0.0 {
            v[j] = v[j - 1];
            j -= 1;
        }
        v[j] = item;
    }
}

/// Rebuild hatched bars from their fragments. `dividers` are the user's declared band boundaries along the
/// category axis, ascending: a rebuilt bar may not cross one, since one category holds one bar of a color and a
/// cluster spanning a divider is two bars being welded together.
///
/// Two shapes of evidence, because a hatch comes in two shapes: a DIAGONAL hatch leaves strips whose boxes
/// overlap (merged when the union is mostly ink and crosses no divider), and a HORIZONTAL one leaves slabs that
/// stack with small regular gaps (merged when three or more share the category extent, every gap is small and
/// the pitch is steady). Merged shapes come first, then the untouched blobs in their order.
pub fn join_across_hatch(blobs: &[Blob], category_axis: CategoryAxis, dividers: Option<&[f64]>) -> HatchJoinResult {
    let r = extent_readers(category_axis);
    let mut taken = vec![false; blobs.len()];
    let mut out: Vec<Blob> = Vec::new();
    let mut joined = 0;

    let merge = |indices: &[usize], taken: &mut Vec<bool>, out: &mut Vec<Blob>, joined: &mut usize| {
        for &k in indices {
            taken[k] = true;
        }
        *joined += 1;
        let parts: Vec<&Blob> = indices.iter().map(|&k| &blobs[k]).collect();
        // The area is the ink we saw, not the box we span: the gaps are the figure's own hatch lines.
        let area = parts.iter().fold(0.0, |n, b| n + b.area);
        let members = if parts.iter().all(|b| b.members.is_some()) {
            Some(parts.iter().flat_map(|b| b.members.as_ref().unwrap().iter().copied()).collect())
        } else {
            None
        };
        out.push(Blob {
            centroid: Point2D {
                x: parts.iter().fold(0.0, |n, b| n + b.centroid.x * b.area) / area,
                y: parts.iter().fold(0.0, |n, b| n + b.centroid.y * b.area) / area,
            },
            area,
            diameter: 2.0 * (area / std::f64::consts::PI).sqrt(),
            bbox: union_box(&parts),
            members,
        });
    };

    // Diagonal: everything reachable from a seed by substantially overlapping boxes. The same set whichever of its
    // members is the seed, so each is looked at once: a white bar's color is the page and the inside of every letter,
    // and starting a refused set over from each of its thousands took minutes.
    let mut seen = vec![false; blobs.len()];
    for i in 0..blobs.len() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let mut cluster = vec![i];
        let mut queue = vec![i];
        while let Some(c) = queue.pop() {
            let cur = &blobs[c];
            for (k, b) in blobs.iter().enumerate() {
                if seen[k] || !overlaps_substantially(cur, b) {
                    continue;
                }
                seen[k] = true;
                cluster.push(k);
                queue.push(k);
            }
        }
        if cluster.len() < 2 {
            continue;
        }
        let parts: Vec<&Blob> = cluster.iter().map(|&k| &blobs[k]).collect();
        let bx = union_box(&parts);
        let box_area = (bx.max_x - bx.min_x) * (bx.max_y - bx.min_y);
        let ink = parts.iter().fold(0.0, |n, b| n + b.area);
        if !(box_area > 0.0) || ink / box_area < MIN_MERGED_FILL {
            continue;
        }
        if crosses_a_divider(&bx, category_axis, dividers) {
            continue;
        }
        merge(&cluster, &mut taken, &mut out, &mut joined);
    }

    // Horizontal: a regular stack sharing one category extent.
    for i in 0..blobs.len() {
        if taken[i] {
            continue;
        }
        let seed = &blobs[i];
        let mut group: Vec<usize> = (0..blobs.len())
            .filter(|&k| !taken[k] && (k == i || same_category_extent(seed, &blobs[k], category_axis)))
            .collect();
        sort_by_key_js(&mut group, |&k| r.value_lo(&blobs[k]));
        if group.len() < MIN_HATCH_PIECES {
            continue;
        }
        let mut gaps = Vec::new();
        let mut pitches = Vec::new();
        for n in 1..group.len() {
            let (prev, cur) = (&blobs[group[n - 1]], &blobs[group[n]]);
            gaps.push(r.value_lo(cur) - r.value_hi(prev));
            pitches.push(r.value_lo(cur) - r.value_lo(prev));
        }
        if gaps.iter().any(|&g| g < 0.0 || g > MAX_HATCH_GAP_PX) {
            continue;
        }
        let mut sorted = pitches.clone();
        sort_by_key_js(&mut sorted, |&p| p);
        let median = sorted[sorted.len() / 2];
        if !(median > 0.0) {
            continue;
        }
        if pitches.iter().any(|&p| (p - median).abs() / median > PITCH_TOLERANCE) {
            continue;
        }
        merge(&group, &mut taken, &mut out, &mut joined);
    }

    for (i, b) in blobs.iter().enumerate() {
        if !taken[i] {
            out.push(b.clone());
        }
    }
    HatchJoinResult { blobs: out, joined }
}
