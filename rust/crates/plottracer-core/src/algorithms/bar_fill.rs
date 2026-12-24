//! Which legend entry a bar belongs to, by its whole fill: how light or colored it is, how much it varies, and which
//! way its pattern runs. New in the Rust app. A color alone cannot say it of a plain and a hatched bar in one ink, or
//! of a white one in an outline, whose color is the paper's.

use super::find_lines::geom::js;
use super::find_lines::ink::{Box, Rgb};

/// What fills a box, measured on the middle half of it: an outline, an error bar's cap and a neighbor stay outside.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub tone: Rgb,
    /// How far its lightness varies (standard deviation).
    spread: f64,
    /// Which way it varies: (across against down, one diagonal against the other), each from -1 to 1.
    lean: [f64; 2],
}

/// Nearer than this two fills are one: no reader tells them apart, and a bar this near to a second entry could be its.
pub const SAME_FILL: f64 = 0.02;
/// Further than this a bar has no entry's fill. On 202 published bar charts 99.5% of the bars lie within 0.3.
pub const NO_FILL: f64 = 0.35;

/// None for a box with less than two pixels each way to measure on.
pub fn fill_of(rgba: &[u8], width: usize, height: usize, b: &Box) -> Option<Fill> {
    // a quarter off each side, two pixels at least where the box has them
    let inner = |lo: f64, hi: f64, size: usize| {
        let long = hi - lo;
        let off = js::max(0.0, js::min(js::max(2.0, long / 4.0), (long - 2.0) / 2.0));
        (js::max(0.0, (lo + off).round()) as usize, (js::max(0.0, (hi - off).round()) as usize).min(size))
    };
    let ((x0, x1), (y0, y1)) = (inner(b.x0, b.x1, width), inner(b.y0, b.y1, height));
    if x1 < x0 + 2 || y1 < y0 + 2 || rgba.len() < width * height * 4 {
        return None;
    }
    let at = |x: usize, y: usize| -> Rgb {
        let i = (y * width + x) * 4;
        [f64::from(rgba[i]), f64::from(rgba[i + 1]), f64::from(rgba[i + 2])]
    };
    let light = |x: usize, y: usize| at(x, y).iter().sum::<f64>() / 3.0;
    let n = ((x1 - x0) * (y1 - y0)) as f64;
    let (mut tone, mut squares) = ([0.0; 3], 0.0);
    let (mut along, mut diagonal, mut all) = (0.0, 0.0, 0.0);
    for y in y0..y1 {
        for x in x0..x1 {
            let p = at(x, y);
            (0..3).for_each(|k| tone[k] += p[k] / n);
            let l = light(x, y);
            squares += l * l / n;
            if x + 1 < x1 && y + 1 < y1 {
                let (dx, dy) = (light(x + 1, y) - l, light(x, y + 1) - l);
                along += dx * dx - dy * dy;
                diagonal += 2.0 * dx * dy;
                all += dx * dx + dy * dy;
            }
        }
    }
    let mean = tone.iter().sum::<f64>() / 3.0;
    let lean = if all > 0.0 { [along / all, diagonal / all] } else { [0.0; 2] };
    Some(Fill { tone, spread: js::max(0.0, squares - mean * mean).sqrt(), lean })
}

/// How different two fills are: 0 is the same, about 1 black against white. The tone leads; the pattern's strength and
/// direction settle what the tone leaves open, the direction only as far as both have a pattern.
pub fn fill_distance(a: &Fill, b: &Fill) -> f64 {
    let square = |v: f64| v * v;
    let tone = (0..3).map(|k| square((a.tone[k] - b.tone[k]) / 255.0)).sum::<f64>() / 3.0;
    let spread = square((a.spread - b.spread) / 128.0);
    let lean = js::min(a.spread, b.spread) / 255.0 * (square(a.lean[0] - b.lean[0]) + square(a.lean[1] - b.lean[1]));
    (tone + 0.25 * spread + 0.1 * lean).sqrt()
}

/// Whose a bar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Entry(usize),
    /// Nearest to the first, and as near to the second.
    Either(usize, usize),
    Nobodys,
}

/// The entry whose sample is filled as this bar is.
pub fn whose_fill(bar: &Fill, samples: &[Fill]) -> Whose {
    let mut near: Vec<(f64, usize)> = samples.iter().enumerate().map(|(i, s)| (fill_distance(bar, s), i)).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    match near[..] {
        [] => Whose::Nobodys,
        [(d, _), ..] if d > NO_FILL => Whose::Nobodys,
        [(d, i), (e, j), ..] if e - d < SAME_FILL => Whose::Either(i, j),
        [(_, i), ..] => Whose::Entry(i),
    }
}
