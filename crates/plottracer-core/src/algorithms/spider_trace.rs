//! Rust port of `algorithms/spiderTrace.ts`: the axis-aware color trace for spider / radar charts.
//!
//! A spider datum is where the series' shape crosses an axis, and a crossing is what a boundary is, so reading the
//! mask along a calibrated ray measures what the figure asserts. Assist, never sweep: this returns candidates with
//! their evidence and says so where the evidence is ambiguous, instead of choosing.

use super::marker_fit::js_round;
use super::sample_pixel::can_walk;

/// One contiguous stretch of matching pixels along a ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpokeRun {
    /// Distance from the origin, px, where the run starts and ends.
    pub from_px: f64,
    pub to_px: f64,
    /// The reading this run offers. Which end that is comes from the run itself: a run reaching the center window is
    /// a FILL (read its outer end; its middle would be half the value, the bar-midpoint defect), a long detached run
    /// is a spike's WEDGE (outer end), and a short detached run is a CROSSING, a stroke or vertex marker (its middle;
    /// the outer end over-read the bundled example by one marker radius).
    pub at_px: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpokeReason {
    NoneFound,
    Ambiguous,
    /// The ink was still going when the search stopped: the reading would be the search window's number.
    Clipped,
}

impl SpokeReason {
    pub fn as_str(self) -> &'static str {
        match self {
            SpokeReason::NoneFound => "none-found",
            SpokeReason::Ambiguous => "ambiguous",
            SpokeReason::Clipped => "clipped",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpokeCandidate {
    /// Index of the spoke searched along.
    pub index: usize,
    /// Every matching stretch found, outward from the center.
    pub runs: Vec<SpokeRun>,
    /// The crossing to offer, or `None` when the evidence does not support one.
    pub at_px: Option<f64>,
    /// Why there is no candidate; `None` when a single unambiguous run was found.
    pub reason: Option<SpokeReason>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpiderTraceOptions {
    /// How far past the calibrated known point to keep looking, as a fraction of the spoke.
    pub overshoot: f64,
    /// Sampling step along the ray, px (sub-pixel, so a 1 px line is not stepped over).
    pub step: f64,
    /// Runs shorter than this, px, are speckle.
    pub min_run_px: f64,
    /// Ignore anything this close to the center (the hub would register on every axis at once).
    pub ignore_centre_px: f64,
    /// How long a detached run may be, as a fraction of the spoke, and still read as ink crossing the ray.
    pub crossing_max_fraction: f64,
    /// Where nothing is on the ray itself, follow the line up to it from this far to either side, px; 0 does not look.
    /// A thin line loses its color where it crosses the axis drawn under or over it.
    pub beside_px: f64,
}

impl Default for SpiderTraceOptions {
    /// 10% crossing: the bundled example's vertex markers are 4.6% of their spoke; a sharp vertex's wedge is 50%.
    fn default() -> Self {
        SpiderTraceOptions { overshoot: 0.15, step: 0.5, min_run_px: 1.5, ignore_centre_px: 4.0, crossing_max_fraction: 0.1, beside_px: 0.0 }
    }
}

/// One spoke's direction (a unit vector) and length, in image pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpokeRay {
    pub ux: f64,
    pub uy: f64,
    pub length_px: f64,
}

/// Walk each ray outward through the color mask (one byte per pixel, non-zero where it matched the series color) and
/// report where the series crosses it. One run is a reading; several are a question (a grid ring, another series, a
/// fill's far edge), answered with the runs rather than a pick.
pub fn trace_spider_along_spokes(
    mask: &[u8],
    width: usize,
    height: usize,
    origin: (f64, f64),
    spokes: &[SpokeRay],
    options: &SpiderTraceOptions,
) -> Vec<SpokeCandidate> {
    let o = options;
    spokes
        .iter()
        .enumerate()
        .map(|(index, spoke)| {
            let max_px = spoke.length_px * (1.0 + o.overshoot);
            let mut runs = Vec::new();
            let mut run_start: Option<f64> = None;
            // Past here every sample is off the image: further from the center than any of its pixels.
            let furthest = origin.0.abs() + origin.1.abs() + (width + height) as f64 + 1.0;
            let speed = spoke.ux.hypot(spoke.uy);
            let walk_end = if speed == 0.0 { furthest } else { furthest / speed };
            // a step so fine, or so wrong, that the walk would not end samples nothing
            let walkable = o.step > 0.0 && can_walk(max_px.min(walk_end) / o.step, width, height);
            // `<=` so a crossing exactly at the far end is seen
            let mut t = 0.0f64;
            while walkable && t <= max_px + 1e-9 {
                let x = js_round(origin.0 + t * spoke.ux);
                let y = js_round(origin.1 + t * spoke.uy);
                let inside = x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64;
                let hit = inside && t >= o.ignore_centre_px && mask[y as usize * width + x as usize] != 0;
                if hit && run_start.is_none() {
                    run_start = Some(t);
                }
                if !hit {
                    if let Some(start) = run_start.take() {
                        push_run(&mut runs, start, t - o.step, o, spoke.length_px);
                    }
                }
                if !(t <= walk_end) {
                    break; // off the image for good
                }
                t += o.step;
            }
            let clipped = run_start.is_some();
            if let Some(start) = run_start {
                push_run(&mut runs, start, max_px, o, spoke.length_px);
            }
            if runs.is_empty() && o.beside_px > 0.0 {
                runs.extend(met_from_beside(mask, width, height, origin, spoke, o));
            }
            let (at_px, reason) = if runs.is_empty() {
                (None, Some(SpokeReason::NoneFound))
            } else if clipped {
                // no measured end, so no reading
                (None, Some(SpokeReason::Clipped))
            } else if runs.len() == 1 {
                (Some(runs[0].at_px), None)
            } else {
                (None, Some(SpokeReason::Ambiguous))
            };
            SpokeCandidate { index, runs, at_px, reason }
        })
        .collect()
}

/// Where a line on either side of the ray would meet it. None where neither side shows one line and one only, or where
/// the two sides disagree.
fn met_from_beside(mask: &[u8], width: usize, height: usize, origin: (f64, f64), spoke: &SpokeRay, o: &SpiderTraceOptions) -> Option<SpokeRun> {
    let max_px = spoke.length_px * (1.0 + o.overshoot);
    if !(o.step > 0.0 && max_px.is_finite() && o.beside_px.is_finite()) || max_px > (width + height) as f64 * 2.0 {
        return None;
    }
    let steps = (max_px / o.step) as usize;
    let far = o.beside_px as usize;
    let side = |sign: f64| {
        let mut seen: Vec<(f64, f64)> = Vec::new();
        for d in 1..=far {
            let away = d as f64;
            let (x0, y0) = (origin.0 - sign * away * spoke.uy, origin.1 + sign * away * spoke.ux);
            let hits: Vec<f64> = (0..=steps)
                .map(|i| i as f64 * o.step)
                .filter(|t| {
                    let (x, y) = (js_round(x0 + t * spoke.ux), js_round(y0 + t * spoke.uy));
                    *t >= o.ignore_centre_px && x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64 && mask[y as usize * width + x as usize] != 0
                })
                .collect();
            let (Some(first), Some(last)) = (hits.first(), hits.last()) else { continue };
            if hits.windows(2).any(|w| w[1] - w[0] > 2.5) || last - first > o.crossing_max_fraction.max(0.1) * spoke.length_px {
                return None; // two lines, or no line
            }
            seen.push((away, (first + last) / 2.0));
        }
        if seen.len() * 3 < far * 2 {
            return None;
        }
        let n = seen.len() as f64;
        let (ma, mt) = (seen.iter().map(|s| s.0).sum::<f64>() / n, seen.iter().map(|s| s.1).sum::<f64>() / n);
        let slope = seen.iter().map(|s| (s.0 - ma) * (s.1 - mt)).sum::<f64>() / seen.iter().map(|s| (s.0 - ma).powi(2)).sum::<f64>();
        let at = mt - slope * ma;
        seen.iter().all(|s| (at + slope * s.0 - s.1).abs() < 1.5).then_some(at)
    };
    let at = match (side(1.0), side(-1.0)) {
        (Some(a), Some(b)) if (a - b).abs() <= 3.0 => (a + b) / 2.0,
        (Some(a), None) | (None, Some(a)) => a,
        _ => return None,
    };
    (at >= o.ignore_centre_px && at <= max_px).then_some(SpokeRun { from_px: at, to_px: at, at_px: at })
}

fn push_run(runs: &mut Vec<SpokeRun>, from_px: f64, to_px: f64, o: &SpiderTraceOptions, spoke_length_px: f64) {
    // measured to the END of its last sample, so a single sample has zero length
    if to_px - from_px < o.min_run_px - 1e-9 {
        return;
    }
    // a crossing only when BOTH detached from the center AND a small fraction of the axis: a fill reaches the hub,
    // and a spike's wedge is detached but long
    let reaches_the_centre = from_px <= o.ignore_centre_px + o.step + 1e-9;
    let thin_enough_to_be_ink = to_px - from_px <= o.crossing_max_fraction * spoke_length_px;
    let is_crossing = !reaches_the_centre && thin_enough_to_be_ink;
    runs.push(SpokeRun { from_px, to_px, at_px: if is_crossing { (from_px + to_px) / 2.0 } else { to_px } });
}
