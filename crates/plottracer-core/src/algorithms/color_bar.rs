//! Rust port of `algorithms/colorBar.ts`: turning a cell's color back into a POSITION on the key.
//!
//! In a heatmap the color IS the value, so a color error is a value error, and it is silent: a JPEG-shifted
//! cell returns a slightly wrong number with no symptom anywhere. So `invert_color` returns a measurement with
//! its evidence (`distance` off the ramp, the `t_low..t_high` stretch it cannot be told apart from, and `rivals`
//! for a cyclic key), while `lookup_color` is the plain lookup the heatmap reader uses: the color axis is an axis
//! like any other, and an X axis does not report a confidence band either.
//!
//! The uncertainty is an interval in POSITION, not a derivative: an interval converts through any monotone scale
//! (log keys included) by mapping its ends, and on a flat stretch of ramp it just gets wide where a derivative
//! would be infinite.
//!
//! POSITION ONLY: position to value is two labelled ticks on the key, the ordinary axis machinery
//! (`color_scale`). RGB Euclidean, not a perceptual space: we match a rendered pixel against the ramp in the SAME
//! rendering, and the errors being chased (8-bit rounding, JPEG chroma, anti-aliasing) live in RGB.
//!
//! The query functions take the strip's samples rather than the whole strip, because the samples are all they
//! read; `ColorBarStrip::samples` is what a caller passes.

pub use super::axis_ticks::Point2D;
use super::color_filter::{js_max, js_min, Rgb};
use super::sample_pixel::js_round;

/// The smallest color difference treated as real, as an RGB distance: the width the indistinguishable band gets
/// on an exact match, because no measurement off an 8-bit image has zero uncertainty.
pub const COLOR_NOISE_FLOOR: f64 = 4.0;

/// A strip shorter than this has nowhere near enough ramp to invert against, and is likelier a mis-click.
pub const MIN_STRIP_LENGTH_PX: f64 = 8.0;

/// How much color a strip must SPAN (its RGB bounding-box diagonal) to be a key. It catches clicking ACROSS the
/// bar instead of along it: real keys span hundreds of units, noise on a flat fill about ten.
pub const MIN_RAMP_SPREAD: f64 = 24.0;

/// One position along the key, and the color found there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorBarSample {
    /// Position along the strip, 0 at `from` and 1 at `to`.
    pub t: f64,
    pub rgb: Rgb,
    /// How much the band varies ACROSS its thickness here: the scan's own noise, measured off the figure. A
    /// printed key is one color across its width, so anything varying across it is the scan, never the data
    /// (David's proposal, 2026-08-20). It becomes the key's admission tolerance in `lookup_color`.
    pub noise: f64,
}

/// A sampled color key. The only way to obtain one is `sample_color_bar`, which refuses the unusable cases; a
/// project file stores the key's geometry and re-samples on load, so there is no second entrance.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorBarStrip {
    /// Ordered by `t` ascending. Positions where every pixel was transparent are absent rather than guessed, so
    /// the spacing is not always uniform.
    pub samples: Vec<ColorBarSample>,
    pub from: Point2D,
    pub to: Point2D,
    /// How many pixels across the strip were combined per sample (1 = the line).
    pub thickness: f64,
}

/// Why a strip was refused. Codes, not sentences: the sentence belongs where it is shown, and must name both
/// the requirement and its consequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorBarRefusal {
    /// The two ends coincide, are closer than `MIN_STRIP_LENGTH_PX`, or are not finite.
    NotALine,
    /// An end lies outside the image.
    OffImage,
    /// Everything along the strip was fully transparent.
    NoPixels,
    /// The key is a handful of DISCRETE BANDS. A banded key identifies a label, not a value: inverting against it
    /// lands on a plateau, and its middle is a number the figure never contains.
    Discrete,
    /// One flat color (see `MIN_RAMP_SPREAD`), most likely clicked across the bar.
    NoRamp,
}

impl ColorBarRefusal {
    /// The TypeScript's code for this refusal.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotALine => "not-a-line",
            Self::OffImage => "off-image",
            Self::NoPixels => "no-pixels",
            Self::Discrete => "discrete",
            Self::NoRamp => "no-ramp",
        }
    }
}

/// A percentile of an ASCENDING list, interpolated, and it never degenerates to the maximum.
///
/// Indexed on `n - 1` so `p` addresses positions and the top element is reached only at `p = 1`. The formula it
/// replaced (`floor(p * len)`) returned the maximum for every window of ten or fewer, which is most production
/// thicknesses, and one white border pixel then became the admission tolerance for an eighth of the key.
pub fn percentile_of_sorted(sorted: &[f64], p: f64) -> f64 {
    match sorted.len() {
        0 => 0.0,
        1 => sorted[0],
        n => {
            let at = p * (n - 1) as f64;
            let (lo, hi) = (at.floor(), at.ceil());
            let frac = at - lo;
            let (a, b) = (index(sorted, lo), index(sorted, hi));
            a + (b - a) * frac
        }
    }
}

/// `list[i]` with JavaScript's out-of-range rule: `undefined`, which turns arithmetic into NaN.
fn index(list: &[f64], i: f64) -> f64 {
    if i >= 0.0 && (i as usize) < list.len() && i.fract() == 0.0 { list[i as usize] } else { f64::NAN }
}

/// How much of a sampled window may be something other than the thing measured (a border, a tick, an
/// anti-aliased edge) before it stops being contamination and becomes the reading.
pub const CONTAMINATION_ALLOWANCE: f64 = 0.25;

/// Euclidean distance between two colors in RGB.
pub fn color_distance(a: Rgb, b: Rgb) -> f64 {
    let (dr, dg, db) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
    (dr * dr + dg * dg + db * db).sqrt()
}

/// The most representative color of a set: the member with the smallest total distance to the others.
///
/// A MEDOID, not a mean or per-channel median: those can return a blend that was never printed and sits between
/// two positions on the key. A medoid is always a color that was actually there. None for an empty set.
pub fn medoid_color(colors: &[Rgb]) -> Option<Rgb> {
    let mut best = *colors.first()?;
    let mut best_total = f64::INFINITY;
    for &candidate in colors {
        let total = colors.iter().fold(0.0, |acc, &other| acc + color_distance(candidate, other));
        if total < best_total {
            best_total = total;
            best = candidate;
        }
    }
    Some(best)
}

/// The diagonal of the sampled colors' RGB bounding box.
fn ramp_spread(samples: &[ColorBarSample]) -> f64 {
    let mut lo = [255.0f64; 3];
    let mut hi = [0.0f64; 3];
    for s in samples {
        for c in 0..3 {
            let v = s.rgb[c];
            if v < lo[c] {
                lo[c] = v;
            }
            if v > hi[c] {
                hi[c] = v;
            }
        }
    }
    color_distance(lo, hi)
}

/// Whether two clicked ends can be a strip, on GEOMETRY ALONE: the calibration walk refuses a degenerate pair
/// the moment it is clicked, before any color is read. One rule, two entrances.
pub fn check_strip_geometry(from: Point2D, to: Point2D) -> Option<ColorBarRefusal> {
    if ![from.x, from.y, to.x, to.y].iter().all(|v| v.is_finite()) {
        return Some(ColorBarRefusal::NotALine);
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if (dx * dx + dy * dy).sqrt() < MIN_STRIP_LENGTH_PX {
        return Some(ColorBarRefusal::NotALine);
    }
    None
}

/// The check `sample_color_bar` applies to what it read. None when the samples are usable.
pub fn check_strip_samples(samples: &[ColorBarSample]) -> Option<ColorBarRefusal> {
    if let Some(r) = check_strip_colors(samples) {
        return Some(r);
    }
    if samples.len() >= MIN_SAMPLES_TO_JUDGE_BANDING && count_color_levels(samples) <= MAX_DISCRETE_LEVELS {
        return Some(ColorBarRefusal::Discrete);
    }
    None
}

/// What a key must have whether it is a ramp or drawn in bands.
fn check_strip_colors(samples: &[ColorBarSample]) -> Option<ColorBarRefusal> {
    if samples.len() < 2 {
        return Some(ColorBarRefusal::NoPixels);
    }
    (ramp_spread(samples) < MIN_RAMP_SPREAD).then_some(ColorBarRefusal::NoRamp)
}

/// How many distinct colors the strip shows, walking it end to end and counting a new level whenever the color
/// leaves the current one by more than a step.
///
/// The step is measured against the key's OWN spread, because a monochrome key over a narrow range moves a
/// fraction of an RGB unit per sample: low CONTRAST is not few LEVELS, and only the second is a reason to refuse.
/// Real keys come out at 108 to 260 levels, banded ones at a handful.
pub fn count_color_levels(samples: &[ColorBarSample]) -> usize {
    let tolerance = ramp_spread(samples) / LEVELS_A_RAMP_MUST_RESOLVE;
    let mut levels = 0;
    let mut current: Option<Rgb> = None;
    for s in samples {
        if current.is_none_or(|c| color_distance(s.rgb, c) > tolerance) {
            levels += 1;
            current = Some(s.rgb);
        }
    }
    levels
}

/// How finely a continuous ramp is expected to resolve its own range.
const LEVELS_A_RAMP_MUST_RESOLVE: f64 = 64.0;
/// Above this many distinct colors the key is a ramp. The least any real fixture shows is 108.
const MAX_DISCRETE_LEVELS: usize = 20;
/// Below this many samples the strip is too short to judge banding: few pixels, not few bands.
const MIN_SAMPLES_TO_JUDGE_BANDING: usize = 60;
/// How much of the bar's short side to sample across, leaving its drawn frame outside the window.
const STRIP_INSET_FRACTION: f64 = 0.6;

/// The strip a user DREW, from two opposite corners of the colored bar: `(from, to, thickness)`.
///
/// Corners are a target a person can hit (a centerline has nothing drawn on it), and the short side measures
/// the sampling thickness. Inset from the short sides because a key's black frame is where a corner click lands;
/// the long axis is not inset, since the ramp's ends are the bar's ends. The ramp runs along the LONGER side.
pub fn strip_from_corners(a: Point2D, b: Point2D) -> Option<(Point2D, Point2D, f64)> {
    if ![a.x, a.y, b.x, b.y].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    let (w, h) = (x1 - x0, y1 - y0);
    let horizontal = w >= h;
    let short_side = if horizontal { h } else { w };
    let thickness = js_max(1.0, js_round(short_side * STRIP_INSET_FRACTION));
    Some(if horizontal {
        (Point2D { x: x0, y: (y0 + y1) / 2.0 }, Point2D { x: x1, y: (y0 + y1) / 2.0 }, thickness)
    } else {
        (Point2D { x: (x0 + x1) / 2.0, y: y0 }, Point2D { x: (x0 + x1) / 2.0, y: y1 }, thickness)
    })
}

/// Pixels read across a key; of a thicker one, evenly spaced ones.
const MOST_ACROSS: f64 = 256.0;

/// Read the key: walk from `from` to `to`, one sample per pixel step, combining `thickness` pixels across the
/// strip (default 1) by MEDOID, so a border or label clipping the window is outvoted rather than averaged in.
///
/// Fully transparent pixels are skipped; a position whose whole cross-section is transparent is DROPPED, which
/// is why samples carry their own `t`.
pub fn sample_color_bar(
    src: &[u8],
    width: usize,
    height: usize,
    from: Point2D,
    to: Point2D,
    thickness: Option<f64>,
) -> Result<ColorBarStrip, ColorBarRefusal> {
    let strip = sample_any_color_bar(src, width, height, from, to, thickness)?;
    match check_strip_samples(&strip.samples) {
        Some(r) => Err(r),
        None => Ok(strip),
    }
}

/// The same for a key that may be drawn in bands (`color_bands`).
pub fn sample_any_color_bar(src: &[u8], width: usize, height: usize, from: Point2D, to: Point2D, thickness: Option<f64>) -> Result<ColorBarStrip, ColorBarRefusal> {
    let thickness = js_max(1.0, js_round(thickness.unwrap_or(1.0)));
    if let Some(r) = check_strip_geometry(from, to) {
        return Err(r);
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = (dx * dx + dy * dy).sqrt();
    let (wf, hf) = (width as f64, height as f64);
    let inside = |p: Point2D| p.x >= 0.0 && p.y >= 0.0 && p.x <= wf - 1.0 && p.y <= hf - 1.0;
    if !inside(from) || !inside(to) {
        return Err(ColorBarRefusal::OffImage);
    }
    // Unit vector across the strip, for the thickness window.
    let (px, py) = (-dy / length, dx / length);
    // Past this many pixels across, both ends are off the image wherever the strip lies, so a thicker one reads the
    // same pixels. Even stays even: that is what puts the samples on or between the pixel rows.
    let widest = 2.0 * (wf + hf);
    let across = if thickness > widest { widest + if thickness % 2.0 == 1.0 { 1.0 } else { 0.0 } } else { thickness };
    let half = (across - 1.0) / 2.0;
    // The settled color is compared with every other pixel across, so a box drawn over a whole figure took minutes.
    let every = js_max(1.0, (across / MOST_ACROSS).ceil());
    let steps = js_round(length) as usize;
    let mut samples = Vec::new();
    let mut window: Vec<Rgb> = Vec::new();
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let (cx, cy) = (from.x + dx * t, from.y + dy * t);
        window.clear();
        let mut k = 0.0;
        while k < across {
            let off = k - half;
            k += every;
            let x = js_round(cx + px * off);
            let y = js_round(cy + py * off);
            if x < 0.0 || y < 0.0 || x >= wf || y >= hf {
                continue;
            }
            let idx = (y as usize * width + x as usize) * 4;
            if src[idx + 3] == 0 {
                continue;
            }
            window.push([src[idx] as f64, src[idx + 1] as f64, src[idx + 2] as f64]);
        }
        if let Some(rgb) = medoid_color(&window) {
            // The noise must survive a border in the band for the same reason the color does: it becomes the
            // admission tolerance for an eighth of the key.
            let mut spread: Vec<f64> = window.iter().map(|&c| color_distance(c, rgb)).collect();
            spread.sort_by(|a, b| a.total_cmp(b));
            let noise = percentile_of_sorted(&spread, 1.0 - CONTAMINATION_ALLOWANCE);
            samples.push(ColorBarSample { t, rgb, noise });
        }
    }
    if let Some(r) = check_strip_colors(&samples) {
        return Err(r);
    }
    Ok(ColorBarStrip { samples, from, to, thickness })
}

/// Where a clicked point falls along the strip `from`..`to`, in the samples' 0..1 frame (outside means past an
/// end). A projection, because the component ACROSS the strip carries no information. It is how a labelled tick
/// becomes a position, and the key cursor's drag uses the same projection so the two cannot disagree. None for
/// a degenerate strip or a non-finite point.
pub fn position_on_strip(from: Point2D, to: Point2D, point: Point2D) -> Option<f64> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 || !point.x.is_finite() || !point.y.is_finite() {
        return None;
    }
    Some(((point.x - from.x) * dx + (point.y - from.y) * dy) / len2)
}

/// The ink the key carries at a position: the key read FORWARDS. Every color the app DRAWS for a value comes
/// from here, never from the sampled pixel, so figure, key and output matrix agree by construction (David: the
/// color is only the number's representation).
///
/// Interpolated between the bracketing samples (snapping would quantize to the key's pitch), by POSITION rather
/// than index because dropped samples make the grid non-uniform, and clamped past either end because the key has
/// no ink beyond itself.
pub fn color_at_position(samples: &[ColorBarSample], t: f64) -> Option<Rgb> {
    if samples.is_empty() || !t.is_finite() {
        return None;
    }
    let (first, last) = (samples[0], samples[samples.len() - 1]);
    if t <= first.t {
        return Some(first.rgb);
    }
    if t >= last.t {
        return Some(last.rgb);
    }
    let mut hi = 1;
    while hi < samples.len() - 1 && samples[hi].t < t {
        hi += 1;
    }
    let (a, b) = (samples[hi - 1], samples[hi]);
    let span = b.t - a.t;
    if span <= 0.0 {
        return Some(a.rgb);
    }
    let f = (t - a.t) / span;
    Some([0, 1, 2].map(|c| js_round(a.rgb[c] + (b.rgb[c] - a.rgb[c]) * f)))
}

/// One stretch of the key a queried color is consistent with: `t` the best position in it, `t_low..t_high`
/// how far that reading could move without the color changing by more than the error measured on this pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorBarBand {
    pub t: f64,
    pub t_low: f64,
    pub t_high: f64,
    /// RGB distance from the queried color to the ramp, at `t`.
    pub distance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorBarReading {
    pub band: ColorBarBand,
    /// Other, disjoint stretches equally consistent with the color, nearest first. Non-empty means the position
    /// is AMBIGUOUS, not merely imprecise.
    pub rivals: Vec<ColorBarBand>,
}

/// Distance from `rgb` to the segment `a`..`b` in RGB, and where along it (`u`, clamped to 0..1) the closest
/// point sits. The only caller projects onto segments leaving a plateau, whose ends differ in color.
fn project_onto_segment(rgb: Rgb, a: Rgb, b: Rgb) -> (f64, f64) {
    let v = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let w = [rgb[0] - a[0], rgb[1] - a[1], rgb[2] - a[2]];
    let u = js_min(1.0, js_max(0.0, (w[0] * v[0] + w[1] * v[1] + w[2] * v[2]) / len2));
    let closest = [a[0] + v[0] * u, a[1] + v[1] * u, a[2] + v[2] * u];
    (u, color_distance(rgb, closest))
}

/// Invert a color against a sampled key: where on the bar it is, how far off the ramp, how precisely placed,
/// and whether uniquely. None for fewer than two samples.
pub fn invert_color(samples: &[ColorBarSample], rgb: Rgb) -> Option<ColorBarReading> {
    let n = samples.len();
    if n < 2 {
        return None;
    }
    let d: Vec<f64> = samples.iter().map(|s| color_distance(rgb, s.rgb)).collect();
    let best = first_min(&d);

    // A color occupies a STRETCH of the key (a colormap is a lookup table, repeated over a couple of pixels) and
    // the reading is its middle: the first tied position biased every jet reading low by 0.6 to 0.8 degrees.
    let plateau = tied_run(&d, best);
    let mut t = (samples[plateau.0].t + samples[plateau.1].t) / 2.0;
    let mut distance = d[best];

    // Refine between samples, on the segments leaving the plateau (inside it every color is identical).
    for j in [plateau.0 as isize - 1, plateau.1 as isize] {
        if j < 0 || j as usize + 1 >= n {
            continue;
        }
        let (lo, hi) = (samples[j as usize], samples[j as usize + 1]);
        let (u, pd) = project_onto_segment(rgb, lo.rgb, hi.rgb);
        if pd < distance {
            distance = pd;
            t = lo.t + (hi.t - lo.t) * u;
        }
    }

    // Which other positions is this color equally consistent with? The mismatch splits into a part OFF the ramp
    // (`distance`, common to every position) and a part ALONG it, sqrt(d^2 - distance^2); a position stays when
    // its along-ramp part is within the error measured here, floored by the noise floor and by the key's own
    // step at this point (two renderings of one lookup table need not share bin edges, so a band narrower than a
    // step would exclude the right answer at distance 0). Testing `d <= distance` instead collapses every band.
    let step = local_step(samples, plateau);
    let along_tolerance = js_max(js_max(distance, COLOR_NOISE_FLOOR), step);
    let tolerance = (distance * distance + along_tolerance * along_tolerance).sqrt();

    let mut bands: Vec<(ColorBarBand, usize, usize)> = Vec::new();
    let mut run_start: Option<usize> = None;
    for i in 0..=n {
        let within = i < n && d[i] <= tolerance;
        if within && run_start.is_none() {
            run_start = Some(i);
        }
        if !within {
            if let Some(s) = run_start.take() {
                bands.push((band_from_run(samples, &d, s, i - 1, tolerance), s, i - 1));
            }
        }
    }

    // The winner is the band holding the NEAREST SAMPLE, not the one whose span contains the refined `t`: where
    // two bands abut, picking by span would swap a reading for its rival.
    let Some(winner_index) = bands.iter().position(|b| best >= b.1 && best <= b.2) else {
        // The refined position beat every sampled one: the reading is a point, not a band.
        return Some(ColorBarReading { band: ColorBarBand { t, t_low: t, t_high: t, distance }, rivals: vec![] });
    };
    let winner = bands[winner_index].0;
    let mut rivals: Vec<ColorBarBand> =
        bands.iter().enumerate().filter(|(i, _)| *i != winner_index).map(|(_, b)| b.0).collect();
    rivals.sort_by(|a, b| a.distance.partial_cmp(&b.distance).unwrap_or(std::cmp::Ordering::Equal));
    Some(ColorBarReading { band: ColorBarBand { t, t_low: winner.t_low, t_high: winner.t_high, distance }, rivals })
}

/// The index of the first minimum under a strict `<`, as the TypeScript's loops find it (NaN never wins).
fn first_min(d: &[f64]) -> usize {
    let mut best = 0;
    for i in 0..d.len() {
        if d[i] < d[best] {
            best = i;
        }
    }
    best
}

/// WHERE ON THE KEY THIS COLOR IS: a lookup, not an estimate.
///
/// A figure is drawn from a colormap and the key is that same table printed (every cell of both clean fixtures
/// is exactly present in its key), so there is nothing to estimate. Tolerance decides in or out; the plateau's
/// middle decides where, so widening the tolerance never moves a reading.
///
/// Both sides are noisy and both are measured: the key's own noise per eighth of it, plus `sample_noise` (the
/// cell's own spread) BOUNDED by the key's, because unbounded, the more contaminated a cell the wider its own
/// admission became (pure red admitted against a grey ramp). Contamination is evidence, never allowance.
///
/// None means NOT MEASURABLE: nothing on the range is within tolerance, or it holds the color in more than one
/// separate place.
pub fn lookup_color(samples: &[ColorBarSample], rgb: Rgb, sample_noise: f64) -> Option<f64> {
    if samples.len() < 2 {
        return None;
    }
    let key = key_tolerance(samples);
    let tol: Vec<f64> = key.iter().map(|&k| k + js_min(sample_noise, k)).collect();
    let d: Vec<f64> = samples.iter().map(|s| color_distance(rgb, s.rgb)).collect();
    let best = first_min(&d);
    if d[best] > tol[best] {
        return None;
    }
    let mut runs = 0;
    for i in 0..samples.len() {
        let within = d[i] <= tol[i];
        let prev = i > 0 && d[i - 1] <= tol[i - 1];
        if within && !prev {
            runs += 1;
        }
    }
    if runs != 1 {
        return None;
    }
    let plateau = tied_run(&d, best);
    Some((samples[plateau.0].t + samples[plateau.1].t) / 2.0)
}

/// How far a color may sit from THIS key and still be on it, per eighth of the key: the p90 of the measured
/// cross-band noise there (p90 so one stray pixel cannot open a chunk up), floored at `COLOR_NOISE_FLOOR`.
/// Chunked because compression noise tracks local contrast.
fn key_tolerance(samples: &[ColorBarSample]) -> Vec<f64> {
    const CHUNKS: usize = 8;
    let n = samples.len();
    let mut out = vec![0.0; n];
    for c in 0..CHUNKS {
        let (lo, hi) = (c * n / CHUNKS, (c + 1) * n / CHUNKS);
        if hi <= lo {
            continue;
        }
        let mut noises: Vec<f64> = samples[lo..hi].iter().map(|x| x.noise).collect();
        noises.sort_by(|a, b| a.total_cmp(b));
        let p90 = noises[(noises.len() - 1).min((0.9 * noises.len() as f64).floor() as usize)];
        let tol = js_max(p90, COLOR_NOISE_FLOOR);
        out[lo..hi].fill(tol);
    }
    out
}

/// The contiguous stretch from `first` whose samples are EXACTLY as good a match: the lookup table's plateau.
/// Forward only, by contract: callers find their minimum with a strict `<`, so nothing before `first` ties.
/// Exact equality is right here: equal RGB triples give equal distances by the same arithmetic.
fn tied_run(d: &[f64], first: usize) -> (usize, usize) {
    let target = d[first];
    let mut hi = first;
    while hi < d.len() - 1 && d[hi + 1] == target {
        hi += 1;
    }
    (first, hi)
}

/// One step of the key here: the color distance from a plateau to the nearest DIFFERENT color beside it,
/// measured where it is read because a colormap's step varies along its length. Zero with no neighbor.
fn local_step(samples: &[ColorBarSample], plateau: (usize, usize)) -> f64 {
    let here = samples[plateau.0].rgb;
    let mut step = f64::INFINITY;
    if plateau.0 > 0 {
        step = js_min(step, color_distance(here, samples[plateau.0 - 1].rgb));
    }
    if plateau.1 < samples.len() - 1 {
        step = js_min(step, color_distance(here, samples[plateau.1 + 1].rgb));
    }
    if step.is_finite() { step } else { 0.0 }
}

/// A maximal run of under-tolerance samples as a band, its edges interpolated to where the distance crosses the
/// tolerance; a run reaching an end of the strip stops there.
fn band_from_run(samples: &[ColorBarSample], d: &[f64], i0: usize, i1: usize, tolerance: f64) -> ColorBarBand {
    let mut best = i0;
    for i in i0..=i1 {
        if d[i] < d[best] {
            best = i;
        }
    }
    let tied = tied_run(d, best);
    // `d[outer] > tolerance >= d[inner]` because the run is maximal, so the denominator is never zero.
    let edge = |inner: usize, outer: usize| {
        let f = (tolerance - d[inner]) / (d[outer] - d[inner]);
        samples[inner].t + (samples[outer].t - samples[inner].t) * f
    };
    ColorBarBand {
        t: (samples[tied.0].t + samples[tied.1].t) / 2.0,
        t_low: if i0 > 0 { edge(i0, i0 - 1) } else { samples[i0].t },
        t_high: if i1 < samples.len() - 1 { edge(i1, i1 + 1) } else { samples[i1].t },
        distance: d[best],
    }
}
