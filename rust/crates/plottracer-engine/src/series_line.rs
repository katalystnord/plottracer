//! Rust port of `engine/seriesLine.ts`: connecting-polyline geometry for a data series.
//!
//! A dense auto-trace draws as a thin line rather than a furry band of dots, but a scatter must stay points.
//! Rather than a per-series flag in the record (tenet 10), the condition that produces the band decides: a median
//! consecutive gap at or below [`SERIES_LINE_GAP`] is a curve. Within a curve the line is still broken wherever one
//! gap is much larger than typical, so a genuine discontinuity is not bridged by a spurious straight segment.

use plottracer_core::algorithms::find_lines::geom::js;

/// Median consecutive gap (image px) at or below which a series is a connected curve.
pub const SERIES_LINE_GAP: f64 = 4.0;

/// The INDICES of each contiguous run (each at least 2 points), or none for a sparse or scatter series. The single
/// definition of a run: `polyline_runs` and `run_coverage` are expressed in terms of it, so they cannot disagree.
pub fn polyline_run_indices(pts: &[(f64, f64)]) -> Vec<Vec<usize>> {
    if pts.len() < 2 {
        return Vec::new();
    }
    let gaps: Vec<f64> = (1..pts.len()).map(|i| js::hypot2(pts[i].0 - pts[i - 1].0, pts[i].1 - pts[i - 1].1)).collect();
    let mut sorted = gaps.clone();
    js::sort_numbers(&mut sorted);
    let median = sorted[gaps.len() / 2];
    if median > SERIES_LINE_GAP {
        return Vec::new();
    }
    // break where a gap is much larger than typical, never below the absolute floor (a near-uniform curve with a
    // median near 0 must not shatter)
    let brk = js::max(SERIES_LINE_GAP, median * 4.0);
    let mut runs = Vec::new();
    let mut cur = vec![0];
    for i in 1..pts.len() {
        if gaps[i - 1] > brk {
            if cur.len() >= 2 {
                runs.push(cur);
            }
            cur = vec![i];
        } else {
            cur.push(i);
        }
    }
    if cur.len() >= 2 {
        runs.push(cur);
    }
    runs
}

/// The series split into runs to draw as connecting lines, or none for a scatter. Order kept, points never moved.
pub fn polyline_runs(pts: &[(f64, f64)]) -> Vec<Vec<(f64, f64)>> {
    polyline_run_indices(pts).into_iter().map(|run| run.into_iter().map(|i| pts[i]).collect()).collect()
}

/// Both answers a caller needs about a series, from one pass: `dense` (draw a connecting line) and `strays`, the
/// indices no run covers, ascending, whose dots the caller must still draw. A stray reading must stay visible:
/// unreadable is acceptable, invisible is not.
pub fn run_coverage(pts: &[(f64, f64)]) -> (bool, Vec<usize>) {
    let runs = polyline_run_indices(pts);
    if runs.is_empty() {
        return (false, Vec::new());
    }
    let mut covered = vec![false; pts.len()];
    for run in &runs {
        for &i in run {
            covered[i] = true;
        }
    }
    (true, (0..pts.len()).filter(|&i| !covered[i]).collect())
}
