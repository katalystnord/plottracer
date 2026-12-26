//! Rust port of `algorithms/gridDetect.ts`: finding a heatmap's cell boundaries in the ink.
//!
//! An ASSIST: it proposes, it never sweeps. Candidates come back with the evidence for each, and the user
//! accepts, moves or ignores them; a wrong divider is visible on screen the instant it is drawn.
//!
//! A boundary is a position where the color changes consistently all the way ACROSS the figure, which covers a
//! printed rule and a bare color discontinuity alike; a change in only part of a column is data. A drawn rule
//! produces a change at each of its edges, so peaks within a few pixels merge at their weighted center.
//!
//! The count is a check, never a target: nothing here relaxes a threshold until the count comes out right
//! (the approach that won the bar metric by erasing short bars).

use super::color_bar::{color_distance, Point2D};
use super::color_filter::{js_max, Rgb};
use super::sample_pixel::{can_walk, js_round};

/// The plot box as four image-pixel corners, `[origin, along_x, along_y, opposite]`: the projections of
/// (xMin, yMin), (xMax, yMin), (xMin, yMax), (xMax, yMax). Four, because a scanned figure is rotated.
pub type PlotBox = [Point2D; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanAxis {
    X,
    Y,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DetectDividersOptions {
    /// How many lines to sample across the figure at each position. Default 24.
    pub cross_samples: Option<f64>,
    /// Peaks closer than this (as a fraction of the axis) are one boundary, a drawn rule's two edges. Default
    /// 8 px: a 2.5 pt border at 100 dpi puts its edges 4.3 to 5 px apart. Two genuine boundaries closer than
    /// this merge, and the cell between them has nothing to read anyway.
    pub merge_within: Option<f64>,
    /// How big a color change counts as a boundary, in RGB units. Default 8, twice the noise floor; a FLOOR,
    /// since below it a boundary would be invented rather than found.
    pub min_strength: Option<f64>,
}

const DEFAULT_CROSS_SAMPLES: f64 = 24.0;
const DEFAULT_MIN_STRENGTH: f64 = 8.0;
const DEFAULT_MERGE_PX: f64 = 8.0;

/// One proposed boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DividerCandidate {
    /// Along the axis, 0 at the box's origin edge and 1 at the far one.
    pub position: f64,
    /// The color change measured there, so the user can see why it was proposed.
    pub strength: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetectDividersResult {
    /// Every peak found, strongest first.
    pub candidates: Vec<DividerCandidate>,
    /// The change profile, one entry per pixel step, kept so a caller can draw it: a user who sees the peaks can
    /// tell a missed divider from one that was never there.
    pub profile: Vec<f64>,
}

/// Scan across the plot box and propose INTERIOR cell boundaries along one axis (`X` walks from the origin
/// toward `along_x`). The box's own edges are boundaries by construction and are not proposed.
pub fn detect_dividers(
    src: &[u8],
    width: usize,
    height: usize,
    plot_box: &PlotBox,
    axis: ScanAxis,
    options: &DetectDividersOptions,
) -> DetectDividersResult {
    let cross_samples = js_max(2.0, js_round(options.cross_samples.unwrap_or(DEFAULT_CROSS_SAMPLES)));
    let min_strength = options.min_strength.unwrap_or(DEFAULT_MIN_STRENGTH);
    let steps = steps_along(plot_box, axis);
    if steps < 2.0 || !can_walk(steps, width, height) || !can_walk(cross_samples, width, height) {
        return DetectDividersResult { candidates: vec![], profile: vec![] };
    }
    let merge_within = options.merge_within.unwrap_or(DEFAULT_MERGE_PX / steps);

    // One color per position per cross line; the median across lines keeps a stray pixel (a gridline the other
    // way, a label overhanging the box) from registering as a change.
    let mut previous: Option<Vec<Option<Rgb>>> = None;
    let mut profile = Vec::new();
    let mut i = 0.0;
    while i <= steps {
        let u = i / steps;
        let mut line = Vec::new();
        let mut k = 0.0;
        while k < cross_samples {
            let v = (k + 0.5) / cross_samples;
            let p = match axis {
                ScanAxis::X => point_in_box(plot_box, u, v),
                ScanAxis::Y => point_in_box(plot_box, v, u),
            };
            line.push(pixel_at(src, width, height, p));
            k += 1.0;
        }
        if let Some(prev) = &previous {
            profile.push(median_change(prev, &line));
        }
        previous = Some(line);
        i += 1.0;
    }
    DetectDividersResult { candidates: peaks_of(&profile, steps, min_strength, merge_within), profile }
}

/// How many pixel steps the axis spans: the longer of the box's two edges in that direction.
fn steps_along(b: &PlotBox, axis: ScanAxis) -> f64 {
    let [origin, along_x, along_y, opposite] = *b;
    let (a, c) = match axis {
        ScanAxis::X => (distance(origin, along_x), distance(along_y, opposite)),
        ScanAxis::Y => (distance(origin, along_y), distance(along_x, opposite)),
    };
    js_round(js_max(a, c))
}

fn distance(a: Point2D, b: Point2D) -> f64 {
    ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt()
}

/// A point inside the box at fractions (u along x, v along y).
fn point_in_box(b: &PlotBox, u: f64, v: f64) -> Point2D {
    let [c00, c10, c01, c11] = *b;
    let top = Point2D { x: c00.x + (c10.x - c00.x) * u, y: c00.y + (c10.y - c00.y) * u };
    let bottom = Point2D { x: c01.x + (c11.x - c01.x) * u, y: c01.y + (c11.y - c01.y) * u };
    Point2D { x: top.x + (bottom.x - top.x) * v, y: top.y + (bottom.y - top.y) * v }
}

/// The color at a point, or None for a pixel that is not there (off-image or transparent), which then cannot
/// masquerade as a color change.
fn pixel_at(src: &[u8], width: usize, height: usize, p: Point2D) -> Option<Rgb> {
    let (x, y) = (js_round(p.x), js_round(p.y));
    if !(x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64) {
        return None;
    }
    let idx = (y as usize * width + x as usize) * 4;
    if src[idx + 3] == 0 {
        return None;
    }
    Some([src[idx] as f64, src[idx + 1] as f64, src[idx + 2] as f64])
}

/// How much two adjacent scan lines differ: the MEDIAN of the per-position distances, which is what makes a
/// boundary mean "all the way across" (one cell's change in a column of twenty moves a mean, not a median).
fn median_change(a: &[Option<Rgb>], b: &[Option<Rgb>]) -> f64 {
    let mut diffs: Vec<f64> = a.iter().zip(b).filter_map(|(pa, pb)| Some(color_distance((*pa)?, (*pb)?))).collect();
    if diffs.is_empty() {
        return 0.0;
    }
    diffs.sort_by(|x, y| x.total_cmp(y));
    let mid = diffs.len() >> 1;
    if diffs.len() % 2 == 1 { diffs[mid] } else { (diffs[mid - 1] + diffs[mid]) / 2.0 }
}

/// Local maxima of the profile above the floor, with the peaks of one drawn rule merged at their
/// strength-weighted center.
fn peaks_of(profile: &[f64], steps: f64, min_strength: f64, merge_within: f64) -> Vec<DividerCandidate> {
    let mut raw = Vec::new();
    for (i, &v) in profile.iter().enumerate() {
        if v < min_strength {
            continue;
        }
        // The box's own edges are not discoveries: the step from paper to the first cell is the largest change
        // in the profile, and anything within a merge width of either end is that edge.
        let position = (i as f64 + 0.5) / steps;
        if position < merge_within || position > 1.0 - merge_within {
            continue;
        }
        // A plateau counts once: its first index.
        if i > 0 && profile[i - 1] > v {
            continue;
        }
        if i < profile.len() - 1 && profile[i + 1] >= v {
            continue;
        }
        raw.push(DividerCandidate { position, strength: v });
    }
    let mut merged: Vec<DividerCandidate> = Vec::new();
    for peak in raw {
        if let Some(last) = merged.last_mut() {
            if peak.position - last.position <= merge_within {
                let total = last.strength + peak.strength;
                last.position = (last.position * last.strength + peak.position * peak.strength) / total;
                last.strength = js_max(last.strength, peak.strength);
                continue;
            }
        }
        merged.push(peak);
    }
    merged.sort_by(|a, b| b.strength.partial_cmp(&a.strength).unwrap_or(std::cmp::Ordering::Equal));
    merged
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountCheck {
    pub agrees: bool,
    pub found: i64,
    pub expected: i64,
    pub missing: i64,
}

/// Compare what was found against how many cells the figure should have. Reports agreement or a miss and
/// stops there.
pub fn reconcile_with_count(candidates: &[DividerCandidate], expected_cells: f64) -> CountCheck {
    let expected = if expected_cells.fract() == 0.0 && expected_cells > 0.0 && expected_cells.is_finite() {
        expected_cells as i64 - 1
    } else {
        0
    };
    let found = candidates.len() as i64;
    CountCheck { agrees: found == expected, found, expected, missing: expected - found }
}

/// The box's two edges plus the strongest `expected_cells - 1` candidates, in order. None rather than a short
/// grid: a grid missing a boundary looks exactly like a grid, with cells silently twice as wide.
pub fn propose_dividers(candidates: &[DividerCandidate], expected_cells: f64) -> Option<Vec<f64>> {
    let check = reconcile_with_count(candidates, expected_cells);
    if check.expected < 1 && expected_cells != 1.0 {
        return None;
    }
    if !check.agrees && (candidates.len() as i64) < check.expected {
        return None;
    }
    let mut sorted = candidates.to_vec();
    sorted.sort_by(|a, b| b.strength.partial_cmp(&a.strength).unwrap_or(std::cmp::Ordering::Equal));
    let mut chosen: Vec<f64> = sorted.iter().take(check.expected as usize).map(|c| c.position).collect();
    chosen.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![0.0];
    out.extend(chosen);
    out.push(1.0);
    Some(out)
}

/// Every candidate as a grid, for a caller with no count to declare.
pub fn propose_all_dividers(candidates: &[DividerCandidate]) -> Vec<f64> {
    let mut positions: Vec<f64> = candidates.iter().map(|c| c.position).collect();
    positions.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![0.0];
    out.extend(positions);
    out.push(1.0);
    out
}
