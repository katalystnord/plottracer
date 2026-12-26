//! Rust port of `algorithms/axisTicks.ts`: find the TICK MARKS a figure draws on an axis we were already given.
//!
//! A tick's POSITION is ink, so finding it is a measurement; its LABEL is text, so reading it is transcription
//! (OCR's half). Neither is inferred from the other, which is what lets the pair be offered as a calibration
//! proposal rather than applied.
//!
//! It never hunts for an axis: the line is the one the user clicked during calibration, and this looks in a
//! narrow band just outside it. `detect_axis_ticks` looks one way and the caller says which: outward finds the
//! ticks on every bundled figure, inward mostly finds the plot's own furniture against the spine (on a histogram,
//! the very bars the calibration must be independent of). `find_axis_ticks` searches inside only when the outside
//! finds fewer than two.
//!
//! Evenness is REPORTED, not enforced. It is not a refusal test on a log axis, whose minor ticks are deliberately
//! uneven; and detection that answers "nothing" rather than proposing what it found is a defect this project has
//! already paid for.

use super::sample_pixel::{can_walk, js_round, PixelSource};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DetectTicksOptions {
    /// How far outside the axis to look, in pixels: `[first, last)`. Default `[1, 12]`: a printed tick is short
    /// (5 px on the bundled figures) and a wider window starts collecting the tick LABELS underneath.
    pub band: Option<[f64; 2]>,
    /// How much darker than the local background a pixel must be to count as ink. A floor, not a knob: below it
    /// the difference is within what anti-aliasing and 8-bit rounding produce on their own. Default 40.
    pub min_contrast: Option<f64>,
    /// How many pixels of UNBROKEN ink, running outward from the axis, make a tick. A run attached to the spine
    /// rather than a fraction of a fixed window, because a threshold a half-pixel of rounding can flip measures the
    /// rounding, not the figure. Default 3.
    pub min_depth: Option<f64>,
    /// Columns closer together than this are one tick: a 2 px tick has two anti-aliased edges. Default 3.
    pub merge_within: Option<f64>,
    /// The widest a tick can be along the axis; a wider run is not a tick (a bar standing on the axis). Unlimited
    /// unless set.
    pub max_width: Option<f64>,
}

/// One tick the figure actually draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TickCandidate {
    /// Where it sits along the axis, 0 at `from` and 1 at `to`.
    pub position: f64,
    /// Its pixel, on the axis line itself.
    pub pixel: Point2D,
    /// How many samples of the band carried ink, so a user can see why it was proposed.
    pub depth: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetectTicksResult {
    pub candidates: Vec<TickCandidate>,
    /// The largest departure from a constant pitch, as a fraction of it; None with fewer than three ticks (two
    /// are evenly spaced by definition).
    pub evenness: Option<f64>,
    /// The mean gap in pixels, None when evenness is.
    pub pitch: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickSide {
    Outward,
    Inward,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FindTicksResult {
    pub result: DetectTicksResult,
    pub side: TickSide,
}

const DEFAULT_BAND: [f64; 2] = [1.0, 12.0];
const DEFAULT_MIN_CONTRAST: f64 = 40.0;
const DEFAULT_MIN_DEPTH: f64 = 3.0;
const DEFAULT_MERGE_PX: f64 = 3.0;

/// `Math.hypot` as V8 computes it (scaled by the larger magnitude, Kahan-summed), so a length that decides a
/// `ceil` comes out bit-identical to the TypeScript's.
pub(crate) fn js_hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    if a == f64::INFINITY || b == f64::INFINITY {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let max = a.max(b);
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// Rec. 601 luma at the rounded pixel, None off the image. A non-finite coordinate is None too (the TypeScript
/// reads past the array there and gets NaN, which its median then sorts unpredictably).
fn luma(src: &PixelSource, x: f64, y: f64) -> Option<f64> {
    let (cx, cy) = (js_round(x), js_round(y));
    if !cx.is_finite() || !cy.is_finite() || cx < 0.0 || cy < 0.0 || cx >= src.width as f64 || cy >= src.height as f64 {
        return None;
    }
    let o = (cy as usize * src.width + cx as usize) * 4;
    Some(0.299 * src.data[o] as f64 + 0.587 * src.data[o + 1] as f64 + 0.114 * src.data[o + 2] as f64)
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 255.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let mid = sorted.len() >> 1;
    if sorted.len() % 2 == 1 { sorted[mid] } else { (sorted[mid - 1] + sorted[mid]) / 2.0 }
}

fn empty() -> DetectTicksResult {
    DetectTicksResult { candidates: vec![], evenness: None, pitch: None }
}

/// Scan the band just outside `from`..`to` and report the tick marks drawn there.
///
/// `outward` is a unit vector pointing AWAY from the plot; the caller supplies it because the caller knows where
/// the plot is, and a second copy of that convention here would drift from `engine/`'s.
pub fn detect_axis_ticks(src: &PixelSource, from: Point2D, to: Point2D, outward: Point2D, options: &DetectTicksOptions) -> DetectTicksResult {
    let [band_from, band_to] = options.band.unwrap_or(DEFAULT_BAND);
    let min_contrast = options.min_contrast.unwrap_or(DEFAULT_MIN_CONTRAST);
    let min_depth = options.min_depth.unwrap_or(DEFAULT_MIN_DEPTH);
    let merge_within = options.merge_within.unwrap_or(DEFAULT_MERGE_PX);

    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = js_hypot(dx, dy);
    let band_size = band_to - band_from;
    let walkable = [length, band_from.abs(), band_to.abs()].iter().all(|&v| can_walk(v, src.width, src.height));
    if !walkable || length < 2.0 || band_size < 1.0 {
        return empty();
    }
    let (ux, uy) = (dx / length, dy / length);
    // CEIL, and the last sample clamped to the far end, so the tick sitting ON `to` is inside the scan; flooring
    // dropped the final tick of an eight-tick axis.
    let steps = length.ceil() as usize;
    let along = |s: usize| (s as f64).min(length);

    // One pass to learn the background, then one to find the ink: the median of the band IS the paper this figure
    // is printed on, where a fixed "darker than 128" would fail on a grey panel or a faint tick.
    let mut samples = Vec::new();
    let mut per_step: Vec<Vec<f64>> = Vec::with_capacity(steps + 1);
    for s in 0..=steps {
        let bx = from.x + ux * along(s);
        let by = from.y + uy * along(s);
        let mut column = Vec::new();
        let mut d = band_from;
        while d < band_to {
            if let Some(l) = luma(src, bx + outward.x * d, by + outward.y * d) {
                column.push(l);
                samples.push(l);
            }
            d += 1.0;
        }
        per_step.push(column);
    }
    let paper = median(&samples);
    let run_depth = |column: &[f64]| column.iter().take_while(|&&l| l < paper - min_contrast).count();

    let mut runs: Vec<(Vec<usize>, usize)> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut deepest = 0;
    for (s, column) in per_step.iter().enumerate() {
        let depth = run_depth(column);
        if depth as f64 >= min_depth {
            current.push(s);
            deepest = deepest.max(depth);
        } else if !current.is_empty() {
            runs.push((std::mem::take(&mut current), deepest));
            deepest = 0;
        }
    }
    if !current.is_empty() {
        runs.push((current, deepest));
    }

    // A tick drawn two pixels wide has two anti-aliased edges and one meaning.
    let mut merged: Vec<(Vec<usize>, usize)> = Vec::new();
    for (steps_of, depth) in runs {
        if let Some(last) = merged.last_mut() {
            if steps_of[0] as f64 - *last.0.last().unwrap() as f64 <= merge_within {
                last.0.extend(steps_of);
                last.1 = last.1.max(depth);
                continue;
            }
        }
        merged.push((steps_of, depth));
    }

    let max_width = options.max_width.unwrap_or(f64::INFINITY);
    let candidates: Vec<TickCandidate> = merged
        .iter()
        .filter(|(st, _)| (st[st.len() - 1] as f64 - st[0] as f64 + 1.0) <= max_width)
        .map(|(st, depth)| {
            let centre = st.iter().fold(0.0, |a, &b| a + along(b)) / st.len() as f64;
            TickCandidate { position: centre / length, pixel: Point2D { x: from.x + ux * centre, y: from.y + uy * centre }, depth: *depth }
        })
        .collect();
    let (evenness, pitch) = spacing_of(&candidates, length);
    DetectTicksResult { candidates, evenness, pitch }
}

/// The widest a tick drawn inside the plot may be: a few pixels, never a bar.
const INWARD_MAX_WIDTH: f64 = 6.0;

/// Find the ticks an axis draws, outside first and inside only when the outside finds fewer than two.
///
/// Many published figures draw their ticks inward (Origin's default), and two ticks are enough to calibrate, so
/// an axis whose outside gives two is never searched inside at all. The inside search starts past the axis
/// line's own ink (measured: the first depth where most columns are paper), and drops the frame's own side line
/// at either end and data ink shorter than half the typical tick.
pub fn find_axis_ticks(src: &PixelSource, from: Point2D, to: Point2D, outward: Point2D, options: &DetectTicksOptions) -> FindTicksResult {
    let out = detect_axis_ticks(src, from, to, outward, options);
    if out.candidates.len() >= 2 {
        return FindTicksResult { result: out, side: TickSide::Outward };
    }
    let inward = Point2D { x: -outward.x, y: -outward.y };
    let [band_from, band_to] = options.band.unwrap_or(DEFAULT_BAND);
    let start = spine_inner_edge(src, from, to, inward, options.min_contrast.unwrap_or(DEFAULT_MIN_CONTRAST), band_from);
    let band = band_to - band_from;
    let found = detect_axis_ticks(
        src,
        from,
        to,
        inward,
        &DetectTicksOptions { band: Some([start, start + band]), max_width: Some(options.max_width.unwrap_or(INWARD_MAX_WIDTH)), ..*options },
    );
    let length = js_hypot(to.x - from.x, to.y - from.y);
    let at_end = |c: &TickCandidate| c.position * length <= 3.0 || (1.0 - c.position) * length <= 3.0;
    let not_frame: Vec<TickCandidate> = found.candidates.into_iter().filter(|c| !(at_end(c) && c.depth as f64 >= band)).collect();
    let typical = median(&not_frame.iter().map(|c| c.depth as f64).collect::<Vec<_>>());
    let candidates: Vec<TickCandidate> = not_frame.into_iter().filter(|c| c.depth as f64 >= typical / 2.0).collect();
    let (evenness, pitch) = spacing_of(&candidates, length);
    if candidates.len() > out.candidates.len() {
        FindTicksResult { result: DetectTicksResult { candidates, evenness, pitch }, side: TickSide::Inward }
    } else {
        FindTicksResult { result: out, side: TickSide::Outward }
    }
}

/// The first depth, going `dir` from the axis line, at which most of the line's columns are paper.
fn spine_inner_edge(src: &PixelSource, from: Point2D, to: Point2D, dir: Point2D, min_contrast: f64, first: f64) -> f64 {
    let length = js_hypot(to.x - from.x, to.y - from.y);
    if !(length >= 2.0) || !can_walk(length, src.width, src.height) || !can_walk(first.abs(), src.width, src.height) {
        return first;
    }
    let (ux, uy) = ((to.x - from.x) / length, (to.y - from.y) / length);
    let mut lumas: Vec<Vec<f64>> = Vec::new();
    let mut d = first;
    while d < first + 8.0 {
        let mut row = Vec::new();
        let mut s = 0.0;
        while s <= length {
            if let Some(l) = luma(src, from.x + ux * s + dir.x * d, from.y + uy * s + dir.y * d) {
                row.push(l);
            }
            s += 1.0;
        }
        lumas.push(row);
        d += 1.0;
    }
    let paper = median(&lumas.concat());
    for (i, row) in lumas.iter().enumerate() {
        let ink = row.iter().filter(|&&l| l < paper - min_contrast).count();
        if (ink as f64) < row.len() as f64 / 2.0 {
            return first + i as f64;
        }
    }
    first
}

/// How regular the spacing is: the free self-check, returned rather than acted on.
fn spacing_of(candidates: &[TickCandidate], length: f64) -> (Option<f64>, Option<f64>) {
    if candidates.len() < 3 {
        return (None, None);
    }
    let gaps: Vec<f64> = candidates.windows(2).map(|w| (w[1].position - w[0].position) * length).collect();
    let mean = gaps.iter().fold(0.0, |a, b| a + b) / gaps.len() as f64;
    if !(mean > 0.0) {
        return (None, None);
    }
    let worst = gaps.iter().map(|g| (g - mean).abs()).fold(f64::NEG_INFINITY, f64::max);
    (Some(worst / mean), Some(mean))
}
