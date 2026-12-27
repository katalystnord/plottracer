//! Rust port of `algorithms/errorBarFind.ts`: finding an error bar's end from the image.
//!
//! From a datum, along the line its value axis runs on screen, follow the stem the figure draws to where it ends.
//! One side at a time; the caller asks for both.
//!
//! An end is reported only where the figure draws one (tenet 9): no mirroring, no default length. A side with no stem
//! beyond its marker, a stem lost in a bar of its own ink, or a stem that runs on into other ink is absent, with the
//! reason.
//!
//! How: at each step along the walk the ink is measured across it (a marker is wide, a stem narrow, a cap a short wide
//! run where the stem stops). "Ink" is a pixel's projection from the paper toward the datum's own color, so an
//! anti-aliased edge counts by half and a pale gridline of another color barely counts; a stem in another color than
//! its marker is found by a second walk.
//!
//! Every coordinate given must be finite (the TypeScript's NaN arithmetic on an undefined pixel is not reproduced).

use super::error_capture::js_hypot;

pub use super::error_capture::Point2D;

/// RGBA pixels, row-major, as the app's ImageData holds them.
#[derive(Clone, Copy, Debug)]
pub struct RasterImage<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
}

pub type Rgb = [f64; 3];

/// Why a side has no end: no narrow stem leaves the marker, or the ink carries on past the walk's bound (into an axis,
/// a frame, another series), so where the bar stops cannot be told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbsentWhy {
    NoStem,
    RunsOn,
}

impl AbsentWhy {
    pub fn as_str(self) -> &'static str {
        match self {
            AbsentWhy::NoStem => "no-stem",
            AbsentWhy::RunsOn => "runs-on",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ErrorEnd {
    /// `end` in image pixels: the middle of the cap's thickness, or where an uncapped stem's ink falls below half.
    Found { end: Point2D, capped: bool },
    Absent { why: AbsentWhy },
}

const NO_STEM: ErrorEnd = ErrorEnd::Absent { why: AbsentWhy::NoStem };

/// How far, in px, ink across the walk is looked for on each side of the walk's line.
const ACROSS: f64 = 14.0;
/// Step along the walk, px.
const STEP: f64 = 0.25;
/// A stem is at most this wide, px, and narrower than half the marker.
const STEM_MAX: f64 = 4.5;
/// The stem must run at least this far, px (a marker's own edge is not a bar).
const STEM_MIN_LENGTH: f64 = 3.0;
/// A marker is at most this long along the walk, px.
const MARKER_MAX: f64 = 14.0;
/// The walk's line may drift this far sideways, px, to stay on a stem not exactly through the datum.
const DRIFT: f64 = 2.5;

/// Bilinear sample at image coordinates (pixel centers at +0.5), edges clamped.
pub(crate) fn sample(img: &RasterImage, x: f64, y: f64) -> Rgb {
    let u = (x - 0.5).max(0.0).min((img.width - 1) as f64);
    let v = (y - 0.5).max(0.0).min((img.height - 1) as f64);
    let (x0, y0) = (u.floor() as usize, v.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(img.width - 1), (y0 + 1).min(img.height - 1));
    let (fx, fy) = (u - x0 as f64, v - y0 as f64);
    let at = |xx: usize, yy: usize, c: usize| img.data[(yy * img.width + xx) * 4 + c] as f64;
    let mut out = [0.0; 3];
    for (c, o) in out.iter_mut().enumerate() {
        *o = (at(x0, y0, c) * (1.0 - fx) + at(x1, y0, c) * fx) * (1.0 - fy)
            + (at(x0, y1, c) * (1.0 - fx) + at(x1, y1, c) * fx) * fy;
    }
    out
}

fn dist(a: Rgb, b: Rgb) -> f64 {
    js_hypot(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// How much of an ink a pixel holds, 0 (paper) to 1.
enum Coverage {
    /// The ink is the paper's color: nothing to follow by it.
    Nothing,
    /// Projection onto paper to ink, only for colors on the way from one to the other: a third color lying in that
    /// direction (white against a bar's fill, read toward a gray stem) is not this ink.
    Toward { paper: Rgb, d: Rgb, dd: f64 },
    /// Any ink: distance from the paper over 120.
    Any { paper: Rgb },
}

impl Coverage {
    fn new(paper: Rgb, ink: Option<Rgb>) -> Coverage {
        match ink {
            Some(ink) => {
                let d = [ink[0] - paper[0], ink[1] - paper[1], ink[2] - paper[2]];
                let dd = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                if dd < 40.0 * 40.0 { Coverage::Nothing } else { Coverage::Toward { paper, d, dd } }
            }
            None => Coverage::Any { paper },
        }
    }
    fn at(&self, img: &RasterImage, x: f64, y: f64) -> f64 {
        match *self {
            Coverage::Nothing => 0.0,
            Coverage::Toward { paper, d, dd } => {
                let c = sample(img, x, y);
                let t = ((c[0] - paper[0]) * d[0] + (c[1] - paper[1]) * d[1] + (c[2] - paper[2]) * d[2]) / dd;
                let k = t.max(0.0).min(1.0);
                let off = js_hypot(&[
                    c[0] - paper[0] - t * d[0],
                    c[1] - paper[1] - t * d[1],
                    c[2] - paper[2] - t * d[2],
                ]);
                if off > 30.0 { 0.0 } else { k }
            }
            Coverage::Any { paper } => (dist(sample(img, x, y), paper) / 120.0).min(1.0),
        }
    }
}

/// One walk with one notion of ink.
fn walk(img: &RasterImage, datum: Point2D, dir: Point2D, max_length: f64, cov: &Coverage) -> ErrorEnd {
    let n = Point2D { x: -dir.y, y: dir.x };
    let mut offset = 0.0f64; // sideways drift of the stem's center from the walk's line
    let mut widths: Vec<f64> = Vec::new();
    let mut centers: Vec<f64> = Vec::new();
    let mut last_on: i64 = -1;
    let mut started = false;
    let mut i: i64 = 0;
    while (i as f64) * STEP <= max_length {
        let t = i as f64 * STEP;
        let at = |s: f64| cov.at(img, datum.x + dir.x * t + n.x * s, datum.y + dir.y * t + n.y * s);
        // the ink across, at 0.5 px spacing; among equal ink, the position nearest the walk's own line (across a
        // marker's solid top every position is full, and taking the first would walk the center off sideways)
        let (mut best, mut best_s) = (-1.0f64, offset);
        let mut s = offset - 1.0;
        while s <= offset + 1.0 {
            let c = at(s);
            if c > best + 1e-6 || (c >= best - 1e-6 && s.abs() < best_s.abs()) {
                best = best.max(c);
                best_s = s;
            }
            s += 0.5;
        }
        let on = best >= 0.5;
        if on {
            if best_s.abs() <= DRIFT {
                offset = best_s;
            }
            let mut w = 0.0;
            let mut s = offset;
            while s <= offset + ACROSS && at(s) >= 0.5 {
                w += 0.5;
                s += 0.5;
            }
            let mut s = offset - 0.5;
            while s >= offset - ACROSS && at(s) >= 0.5 {
                w += 0.5;
                s -= 0.5;
            }
            widths.push(w);
            centers.push(best);
            last_on = i;
            started = true;
        } else {
            widths.push(0.0);
            centers.push(best);
            // a hollow or white-filled marker: paper at the datum, ink further out
            if !started && t <= 12.0 {
                i += 1;
                continue;
            }
            // inside a hollow marker's ring: a gap that close to the datum is the ring's inside, not the bar's end
            if started && t <= 12.0 && (i - last_on) as f64 * STEP <= 6.0 {
                i += 1;
                continue;
            }
            // a gap of more than a pixel ends the bar
            if started && (i - last_on) as f64 * STEP > 1.0 {
                break;
            }
            if !started {
                return NO_STEM;
            }
        }
        i += 1;
    }
    if !started {
        return NO_STEM;
    }
    let last_on = last_on as usize;
    if last_on as f64 * STEP >= max_length - 1.0 {
        return ErrorEnd::Absent { why: AbsentWhy::RunsOn };
    }

    // the marker: the widest ink near the datum; the stem: narrower than both STEM_MAX and half the marker; with no
    // marker wider than a stem where the walk starts (a bar's own end), any ink up to STEM_MAX wide is stem
    let near = widths.len().min((12.0 / STEP).round() as usize);
    let marker_width = widths[..near].iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let narrow = if marker_width > STEM_MAX { STEM_MAX.min((marker_width / 2.0).max(1.0)) } else { STEM_MAX };
    // the stem starts where the marker ends, and a marker is short: wide ink running on past MARKER_MAX is a bar's
    // fill or a line, and a narrow run beyond it (a category tick under the baseline) is not this datum's bar
    let Some(first_narrow) = widths.iter().enumerate().position(|(i, &wd)| i <= last_on && wd > 0.0 && wd <= narrow)
    else {
        return NO_STEM;
    };
    if first_narrow as f64 * STEP > MARKER_MAX {
        return NO_STEM;
    }
    let (mut run, mut stem_run) = (0usize, 0usize);
    let mut stem_widths: Vec<f64> = Vec::new();
    for &w in &widths[..=last_on] {
        if w > 0.0 && w <= narrow {
            run += 1;
            stem_widths.push(w);
        } else {
            run = 0;
        }
        stem_run = stem_run.max(run);
    }
    if (stem_run as f64) * STEP < STEM_MIN_LENGTH {
        return NO_STEM;
    }
    stem_widths.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let stem_width = stem_widths[stem_widths.len() >> 1];

    // the cap: a wide run at the far end, at least two stems wide and the stem plus 2 px (Stata draws a 4 px cap on a
    // 1 px stem); never searched back past where the stem starts, or a short whisker's search reaches the bar's own
    // outline and records the bar's top as the cap
    let cap_wide = (2.0 * stem_width).max(stem_width + 2.0);
    let (mut cap_hi, mut cap_lo): (i64, i64) = (-1, -1);
    let mut i = last_on as i64;
    while i > first_narrow as i64 && (last_on as i64 - i) as f64 * STEP <= stem_width + 4.0 {
        if widths[i as usize] >= cap_wide {
            if cap_hi < 0 {
                cap_hi = i;
            }
            cap_lo = i;
        } else if cap_hi >= 0 {
            break;
        }
        i -= 1;
    }
    let point_at = |t: f64| Point2D { x: datum.x + dir.x * t + n.x * offset, y: datum.y + dir.y * t + n.y * offset };
    if cap_hi >= 0 {
        let t = ((cap_lo + cap_hi) as f64 / 2.0) * STEP;
        return ErrorEnd::Found { end: point_at(t), capped: true };
    }
    // uncapped: where the stem's center ink falls through half, between the last step on and the next
    let c0 = centers[last_on];
    let c1 = centers.get(last_on + 1).copied().unwrap_or(0.0);
    let frac = if c0 > c1 { (c0 - 0.5) / (c0 - c1) } else { 0.0 };
    let t = (last_on as f64 + frac.max(0.0).min(1.0)) * STEP;
    ErrorEnd::Found { end: point_at(t), capped: false }
}

/// The datum's own ink color: the pixel at its center, or (a hollow marker) the first ink out along the walk.
fn ink_at(img: &RasterImage, datum: Point2D, dir: Point2D, paper: Rgb) -> Option<Rgb> {
    let mut t = 0.0;
    while t <= 12.0 {
        let c = sample(img, datum.x + dir.x * t, datum.y + dir.y * t);
        if dist(c, paper) >= 80.0 {
            return Some(c);
        }
        t += 0.5;
    }
    None
}

/// Where the error bar on one side of `datum` ends, walking along `dir` (any nonzero vector, image pixels), or why
/// there is none. `max_length` bounds the walk; a bar reaching it is reported as running on.
pub fn find_error_end(img: &RasterImage, datum: Point2D, dir: Point2D, paper: Rgb, max_length: f64) -> ErrorEnd {
    let len = js_hypot(&[dir.x, dir.y]);
    // no direction to walk, or no pixels to walk over
    if !(len > 0.0) || img.width == 0 || img.height == 0 {
        return NO_STEM;
    }
    let d = Point2D { x: dir.x / len, y: dir.y / len };
    let own = ink_at(img, datum, d, paper);
    let by_own = own.map(|o| walk(img, datum, d, max_length, &Coverage::new(paper, Some(o))));
    if let Some(e @ ErrorEnd::Found { .. }) = by_own {
        return e;
    }
    // a stem in another color than its marker: followed by its own ink, the first color along the walk that is
    // neither the marker's nor the paper's
    if let Some(own) = own {
        let mut t = 1.0;
        while t <= MARKER_MAX + 4.0 {
            let c = sample(img, datum.x + d.x * t, datum.y + d.y * t);
            if dist(c, own) < 80.0 || dist(c, paper) < 80.0 {
                t += 0.5;
                continue;
            }
            let by_stem = walk(img, datum, d, max_length, &Coverage::new(paper, Some(c)));
            if matches!(by_stem, ErrorEnd::Found { .. }) {
                return by_stem;
            }
            break;
        }
    }
    let by_any = walk(img, datum, d, max_length, &Coverage::new(paper, None));
    if matches!(by_any, ErrorEnd::Found { .. }) {
        return by_any;
    }
    by_own.unwrap_or(by_any)
}

/// Both ends of one bar: `dir` and its opposite, each bounded by its own maximum. Where one side is found and the
/// other is not, the other is walked once more by the found bar's own ink against the fill its walk starts in: a
/// black error bar drawn down into a colored bar has a stem of its own color there, which neither the bar's color nor
/// "any ink" can see.
pub fn find_error_ends(
    img: &RasterImage,
    datum: Point2D,
    dir: Point2D,
    paper: Rgb,
    max_forward: f64,
    max_back: f64,
) -> [ErrorEnd; 2] {
    let len = js_hypot(&[dir.x, dir.y]);
    if !(len > 0.0) {
        return [NO_STEM, NO_STEM];
    }
    let fwd = Point2D { x: dir.x / len, y: dir.y / len };
    let back = Point2D { x: -fwd.x, y: -fwd.y };
    let mut ends = [find_error_end(img, datum, fwd, paper, max_forward), find_error_end(img, datum, back, paper, max_back)];
    for (found, missing, d, max) in [(0usize, 1usize, back, max_back), (1, 0, fwd, max_forward)] {
        let ErrorEnd::Found { end, .. } = ends[found] else { continue };
        if matches!(ends[missing], ErrorEnd::Found { .. }) {
            continue;
        }
        // the stem's own ink, 2 px back from its end toward the datum: the strongest pixel across it, since a 1 px
        // stem on a pixel boundary sampled at the walk's line is half paper
        let toward = if found == 0 { fwd } else { back };
        let across = Point2D { x: -toward.y, y: toward.x };
        let mut stem_ink = sample(img, end.x - toward.x * 2.0, end.y - toward.y * 2.0);
        let mut o = -2.0;
        while o <= 2.0 {
            let c = sample(img, end.x - toward.x * 2.0 + across.x * o, end.y - toward.y * 2.0 + across.y * o);
            if dist(c, paper) > dist(stem_ink, paper) {
                stem_ink = c;
            }
            o += 0.5;
        }
        // the fill beside the stem, not on it: a few px into the walk and 6 px to either side, whichever differs more
        // from the stem's ink
        let side = Point2D { x: -d.y, y: d.x };
        let beside = [6.0, -6.0].map(|o| sample(img, datum.x + d.x * 3.0 + side.x * o, datum.y + d.y * 3.0 + side.y * o));
        let fill = if dist(beside[0], stem_ink) >= dist(beside[1], stem_ink) { beside[0] } else { beside[1] };
        // 40, as Coverage's own floor: Stata's gray whisker is 49 from the blue fill it crosses
        if dist(stem_ink, fill) < 40.0 {
            continue;
        }
        let again = walk(img, datum, d, max, &Coverage::new(fill, Some(stem_ink)));
        if matches!(again, ErrorEnd::Found { .. }) {
            ends[missing] = again;
        }
    }
    ends
}
