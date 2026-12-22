//! Rust port of `algorithms/findLines/lineKey.ts`: a CONTOUR plot's color key, the level axis calibrated by color.
//!
//! A LINE CONTOUR'S KEY IS NOT A STRIP: matplotlib's colorbar for `ax.contour(..., cmap=)` is a white bar crossed
//! by one colored STROKE per level, which the heatmap's strip reader would refuse or read the white of. So the key
//! is read along its long axis as a series of colored samples; a line's level is the position of the sample whose
//! color matches its ink, turned into a value through two labelled ticks, in the level axis's own scale.

use super::geom::js;
use super::ink::Rgb;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeySample {
    /// 0 at the first corner's end of the long axis, 1 at the other.
    pub t: f64,
    pub rgb: Rgb,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineKey {
    pub samples: Vec<KeySample>,
    /// Start and end of the long axis, image px.
    pub from: [f64; 2],
    pub to: [f64; 2],
}

/// A labelled tick on the key: its position along it and its value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyTick {
    pub t: f64,
    pub value: f64,
}

fn paperish(c: &Rgb) -> bool {
    c[0] > 235.0 && c[1] > 235.0 && c[2] > 235.0
}

/// Per channel, the upper median of the colors.
fn median_colour(cs: &[Rgb]) -> Rgb {
    [0, 1, 2].map(|k| {
        let mut v: Vec<f64> = cs.iter().map(|c| c[k]).collect();
        js::sort_numbers(&mut v);
        v[cs.len() / 2]
    })
}

/// Read the key between two opposite corners of its bar. The long side is the key's axis; along it, every
/// position whose middle third is not paper gives a sample (the median color across the bar there).
pub fn read_line_key(rgba: &[u8], w: usize, h: usize, a: [f64; 2], b: [f64; 2]) -> Option<LineKey> {
    let (x0, x1) = (js::min(a[0], b[0]), js::max(a[0], b[0]));
    let (y0, y1) = (js::min(a[1], b[1]), js::max(a[1], b[1]));
    if x1 - x0 < 2.0 || y1 - y0 < 2.0 {
        return None;
    }
    let vertical = y1 - y0 >= x1 - x0;
    // the key's axis runs from the FIRST corner's end, so a key clicked top-first reads top-first
    let from = if vertical { [(x0 + x1) / 2.0, if a[1] <= b[1] { y0 } else { y1 }] } else { [if a[0] <= b[0] { x0 } else { x1 }, (y0 + y1) / 2.0] };
    let to = if vertical { [(x0 + x1) / 2.0, if a[1] <= b[1] { y1 } else { y0 }] } else { [if a[0] <= b[0] { x1 } else { x0 }, (y0 + y1) / 2.0] };
    let len = if vertical { y1 - y0 } else { x1 - x0 };
    let across = if vertical { [x0 + (x1 - x0) / 3.0, x1 - (x1 - x0) / 3.0] } else { [y0 + (y1 - y0) / 3.0, y1 - (y1 - y0) / 3.0] };
    let px = |x: f64, y: f64| -> Rgb {
        let xi = js::max(0.0, js::min(w as f64 - 1.0, js::round(x))) as usize;
        let yi = js::max(0.0, js::min(h as f64 - 1.0, js::round(y))) as usize;
        let o = (yi * w + xi) * 4;
        [rgba[o] as f64, rgba[o + 1] as f64, rgba[o + 2] as f64]
    };
    let mut samples = Vec::new();
    // a 2 px margin inside the bar: its outline is not a color of the key
    let mut s = 2.0;
    while s <= len - 2.0 {
        let t = s / len;
        let along = if vertical { from[1] + (to[1] - from[1]) * t } else { from[0] + (to[0] - from[0]) * t };
        let mut cs: Vec<Rgb> = Vec::new();
        let mut c = across[0].ceil();
        while c <= across[1].floor() {
            cs.push(if vertical { px(c, along) } else { px(along, c) });
            c += 1.0;
        }
        if !cs.is_empty() {
            let med = median_colour(&cs);
            if !paperish(&med) {
                samples.push(KeySample { t, rgb: med });
            }
        }
        s += 1.0;
    }
    if samples.is_empty() { None } else { Some(LineKey { samples, from, to }) }
}

/// Where a tick's pixel falls along the key's axis, 0..1.
pub fn key_position(key: &LineKey, p: [f64; 2]) -> f64 {
    let (vx, vy) = (key.to[0] - key.from[0], key.to[1] - key.from[1]);
    let l2 = vx * vx + vy * vy;
    if l2 > 0.0 { ((p[0] - key.from[0]) * vx + (p[1] - key.from[1]) * vy) / l2 } else { 0.0 }
}

/// The position on the key of the sample nearest in color to `rgb`, or None when no sample is within `max_dist`
/// (RGB distance) of it. Where adjacent samples match about as well (a stroke is a few px thick), their middle is
/// taken. 30: a line's anti-aliased ink sits up to ~20 from its own stroke, and neighboring levels ~22 apart.
pub fn key_position_of_colour(key: &LineKey, rgb: Rgb, max_dist: f64) -> Option<f64> {
    let d: Vec<f64> = key.samples.iter().map(|s| js::hypot(&[s.rgb[0] - rgb[0], s.rgb[1] - rgb[1], s.rgb[2] - rgb[2]])).collect();
    let mut best: Option<usize> = None;
    for i in 0..d.len() {
        if best.is_none_or(|b| d[i] < d[b]) {
            best = Some(i);
        }
    }
    let best = best?;
    if d[best] > max_dist {
        return None;
    }
    // the run of near-equally good samples around the best one: the stroke's middle
    let (mut lo, mut hi) = (best, best);
    let near = d[best] + 12.0;
    while lo > 0 && d[lo - 1] <= near && key.samples[best].t - key.samples[lo - 1].t < 0.03 {
        lo -= 1;
    }
    while hi < d.len() - 1 && d[hi + 1] <= near && key.samples[hi + 1].t - key.samples[best].t < 0.03 {
        hi += 1;
    }
    Some((key.samples[lo].t + key.samples[hi].t) / 2.0)
}

/// A position on the key as a value, through two labelled ticks, in the axis's scale. None for ticks at one
/// position, or a log key with a tick at 0 or below.
pub fn key_value_at(t: f64, tick_a: KeyTick, tick_b: KeyTick, log: bool) -> Option<f64> {
    if (tick_b.t - tick_a.t).abs() < 1e-9 {
        return None;
    }
    if log {
        if tick_a.value <= 0.0 || tick_b.value <= 0.0 {
            return None;
        }
        let (la, lb) = (js::log10(tick_a.value), js::log10(tick_b.value));
        return Some(js::pow(10.0, la + ((lb - la) * (t - tick_a.t)) / (tick_b.t - tick_a.t)));
    }
    Some(tick_a.value + ((tick_b.value - tick_a.value) * (t - tick_a.t)) / (tick_b.t - tick_a.t))
}

/// A line's ink color, from the image at its own points (at most about 200 of them): the median of the samples
/// that are not paper. None when fewer than three sit on anything colored.
pub fn line_ink_colour(rgba: &[u8], w: usize, h: usize, pts: &[[f64; 2]]) -> Option<Rgb> {
    let mut cs: Vec<Rgb> = Vec::new();
    let step = (pts.len() / 200).max(1);
    for p in pts.iter().step_by(step) {
        let (xi, yi) = (js::round(p[0]), js::round(p[1]));
        if xi < 0.0 || yi < 0.0 || xi >= w as f64 || yi >= h as f64 {
            continue;
        }
        let o = (yi as usize * w + xi as usize) * 4;
        let c = [rgba[o] as f64, rgba[o + 1] as f64, rgba[o + 2] as f64];
        if !paperish(&c) {
            cs.push(c);
        }
    }
    if cs.len() < 3 {
        return None;
    }
    Some(median_colour(&cs))
}

/// The resolution a level read off the key has: one significant figure of how much the value changes over one
/// pixel of the key at position t. A level is rounded to this and no further (a fixed number of significant
/// figures gave every line on a key from 10000 to 10010 the same level).
pub fn key_resolution(key_length_px: f64, tick_a: KeyTick, tick_b: KeyTick, log: bool, t: f64) -> f64 {
    let dt = 1.0 / js::max(1.0, key_length_px);
    let (Some(a), Some(b)) = (key_value_at(t, tick_a, tick_b, log), key_value_at(t + dt, tick_a, tick_b, log)) else { return 0.0 };
    let step = (b - a).abs();
    if !(step > 0.0) {
        return 0.0;
    }
    js::pow(10.0, js::log10(step).floor())
}
