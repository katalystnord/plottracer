//! Rust port of `algorithms/ruleJoin.ts`: put back together a datum that a RULE THE FIGURE DRAWS cut in two.
//!
//! It lives beside `hatch_join` because they are one problem: the figure drew something across a bar in a color
//! the filter drops. And it is a SPAN's problem, not a bar's: a bar stands on the origin, so a rule abuts its
//! near end and cannot halve it; only a datum with ends on both sides (a floating bar) gets severed. On Bar it
//! would have joined the two same-colored bars of a diverging chart into one reading that never existed.
//!
//! The gate is the rule the figure draws across the plot, passed in, not the category axis: on a span whose
//! category axis sits at -15 the join aimed there missed the zero rule by 198px and silently stopped firing.

use super::blob_detect::{Blob, BlobBox};
use super::category_extent::{extent_readers, same_category_extent, CategoryAxis};
use super::segment_fill::{js_max, js_min, Point2D};

/// Where a rule runs across the plot, in image pixels along the VALUE axis. The tolerance is the rule's own
/// thickness (it has anti-aliased shoulders), not a reading resolution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeveringRule {
    pub at_pixel: f64,
    pub tolerance_px: f64,
}

/// Join the bars severed by the rule. A pair is joined when the two shapes lie on OPPOSITE sides of the rule,
/// BOTH reach it within its tolerance (so the gap between them is the rule, not a gap the figure drew), and
/// their category extents coincide. It cannot fire on a stack: only a stack's bottom segment touches the rule.
///
/// The first match below wins and both pieces are then spent: a bar has one piece on each side. Untouched blobs
/// keep their order; the joined pairs follow.
pub fn join_across_rule(blobs: &[Blob], category_axis: CategoryAxis, rule: SeveringRule) -> (Vec<Blob>, usize) {
    let r = extent_readers(category_axis);
    let (at, tol) = (rule.at_pixel, rule.tolerance_px);
    let above = |b: &Blob| r.value_hi(b) <= at && at - r.value_hi(b) <= tol;
    let below = |b: &Blob| r.value_lo(b) >= at && r.value_lo(b) - at <= tol;

    let mut taken = vec![false; blobs.len()];
    let mut out = Vec::new();
    let mut joined = 0;
    for (i, a) in blobs.iter().enumerate() {
        if taken[i] || !above(a) {
            continue;
        }
        let found = blobs
            .iter()
            .enumerate()
            .position(|(k, b)| k != i && !taken[k] && below(b) && same_category_extent(a, b, category_axis));
        let Some(j) = found else { continue };
        let b = &blobs[j];
        taken[i] = true;
        taken[j] = true;
        joined += 1;
        let area = a.area + b.area;
        let members = match (&a.members, &b.members) {
            (Some(ma), Some(mb)) => Some(ma.iter().chain(mb.iter()).copied().collect()),
            _ => None,
        };
        out.push(Blob {
            // Recomputed, not inherited: the area-weighted mean of the two centroids IS the union's centroid, and
            // a diameter describing one half would misreport the joined shape to the size filters.
            centroid: Point2D {
                x: (a.centroid.x * a.area + b.centroid.x * b.area) / area,
                y: (a.centroid.y * a.area + b.centroid.y * b.area) / area,
            },
            area,
            diameter: 2.0 * (area / std::f64::consts::PI).sqrt(),
            bbox: BlobBox {
                min_x: js_min(a.bbox.min_x, b.bbox.min_x),
                min_y: js_min(a.bbox.min_y, b.bbox.min_y),
                max_x: js_max(a.bbox.max_x, b.bbox.max_x),
                max_y: js_max(a.bbox.max_y, b.bbox.max_y),
            },
            members,
        });
    }
    let mut result: Vec<Blob> = blobs.iter().enumerate().filter(|(i, _)| !taken[*i]).map(|(_, b)| b.clone()).collect();
    result.extend(out);
    (result, joined)
}
