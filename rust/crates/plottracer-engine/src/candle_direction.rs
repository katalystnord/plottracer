//! Rust port of `engine/candleDirection.ts`: which way each candle moved, measured from the figure's color.
//!
//! A candle's two body edges are geometrically indistinguishable, so color is the only signal the figure carries.
//! Rather than assume a convention (filled/hollow in print, green/red on platforms), the bodies are CLUSTERED: a
//! figure has two body appearances, and which one rises is one fact per figure, offered with a measured default
//! the user can flip. Nothing here decides what a candle means (tenet 9).

use crate::histogram_glyph::Point2D;
use plottracer_core::algorithms::color_bar::{color_distance, medoid_color};
use plottracer_core::algorithms::color_filter::Rgb;
use plottracer_core::algorithms::find_lines::geom::js;

/// Below this, two bodies are the same appearance drawn twice.
pub const SAME_APPEARANCE: f64 = 40.0;

/// The bodies split into the figure's two appearances: a group (0 or 1) per body and the two cluster seeds.
#[derive(Debug, Clone, PartialEq)]
pub struct CandleClusters {
    pub group: Vec<u8>,
    /// None when every body looks alike (a chart whose periods all rose has one appearance).
    pub centres: Option<[Rgb; 2]>,
}

/// Split the bodies into two appearances, seeded from the two most distant samples rather than iterated: with
/// k=2 and a figure that draws two colors, the extremes ARE the clusters. All-zero with no centres when the
/// widest spread is under [`SAME_APPEARANCE`].
pub fn cluster_candle_bodies(bodies: &[Rgb]) -> CandleClusters {
    let Some(&first) = bodies.first() else {
        return CandleClusters { group: Vec::new(), centres: None };
    };
    let (mut seed_a, mut seed_b, mut widest) = (first, first, 0.0);
    for &a in bodies {
        for &b in bodies {
            let d = color_distance(a, b);
            if d > widest {
                widest = d;
                seed_a = a;
                seed_b = b;
            }
        }
    }
    if widest < SAME_APPEARANCE {
        return CandleClusters { group: vec![0; bodies.len()], centres: None };
    }
    CandleClusters {
        group: bodies.iter().map(|&c| if color_distance(c, seed_a) <= color_distance(c, seed_b) { 0 } else { 1 }).collect(),
        centres: Some([seed_a, seed_b]),
    }
}

/// Which of the two appearances is the RISING one, offered rather than asserted.
///
/// Two rules: if exactly one appearance sits on the figure's own background, that one is hollow and hollow rises
/// (print); otherwise the greener (g - r) rises (platforms). The first exists because the second cannot separate
/// an achromatic figure. Never refuses: the user can see the overlay disagree and flip it.
pub fn rising_appearance(centres: [Rgb; 2], background: Rgb) -> u8 {
    let [a, b] = centres;
    let a_on_paper = color_distance(a, background) < SAME_APPEARANCE;
    let b_on_paper = color_distance(b, background) < SAME_APPEARANCE;
    if a_on_paper != b_on_paper {
        return if a_on_paper { 0 } else { 1 };
    }
    let greenness = |c: Rgb| c[1] - c[0];
    if greenness(a) >= greenness(b) { 0 } else { 1 }
}

/// Is each candle rising? `flipped` is the user saying the measured default has it backwards. A
/// single-appearance figure reports every candle the same way.
pub fn candle_directions(bodies: &[Rgb], background: Rgb, flipped: bool) -> Vec<bool> {
    let CandleClusters { group, centres } = cluster_candle_bodies(bodies);
    let Some(centres) = centres else {
        return vec![!flipped; bodies.len()];
    };
    let rising = rising_appearance(centres, background);
    group.into_iter().map(|g| (g == rising) != flipped).collect()
}

/// `src[(y * width + x) * 4 ..]` as the TypeScript reads it: an index off the array reads 0.
fn pixel_at(src: &[u8], width: f64, x: f64, y: f64) -> Rgb {
    let i = (y * width + x) * 4.0;
    let at = |k: f64| -> f64 {
        if k >= 0.0 && k.fract() == 0.0 && (k as usize) < src.len() { src[k as usize] as f64 } else { 0.0 }
    };
    [at(i), at(i + 1.0), at(i + 2.0)]
}

/// The color of one candle's real body: the MEDOID (an actually sampled pixel, never a blend) of the box between
/// the two body edges, inset from its own edges so an anti-aliased border does not blend paper into the reading.
/// A doji still reads: the figure draws a line there in the candle's color. None only when the box has no pixels.
pub fn sample_candle_body(
    src: &[u8],
    width: usize,
    height: usize,
    body_low: Point2D,
    body_high: Point2D,
    half_width: f64,
) -> Option<Rgb> {
    let (w, h) = (width as f64, height as f64);
    let cross = (body_low.x + body_high.x) / 2.0;
    let v_min = js::min(body_low.y, body_high.y);
    let v_max = js::max(body_low.y, body_high.y);
    let inset = js::min(3.0, (v_max - v_min) / 4.0);
    let top = (v_min + inset).ceil();
    let bottom = (v_max - inset).floor();
    let left = (cross - half_width / 2.0).ceil();
    let right = (cross + half_width / 2.0).floor();
    if bottom < top || right < left {
        return None;
    }
    let mut samples = Vec::new();
    let mut y = top;
    while y <= bottom {
        if y >= 0.0 && y < h {
            let mut x = left;
            while x <= right {
                if x >= 0.0 && x < w {
                    samples.push(pixel_at(src, w, x, y));
                }
                x += 1.0;
            }
        }
        y += 1.0;
    }
    medoid_color(&samples)
}

/// The figure's paper color, the medoid of its border ring. Not assumed white: a dark-themed chart is a real
/// figure, and the hollow test compares against this.
pub fn sample_background(src: &[u8], width: usize, height: usize) -> Rgb {
    let (w, h) = (width as f64, height as f64);
    let step = js::max(1.0, (js::min(w, h) / 32.0).floor());
    let mut samples = Vec::new();
    let mut x = 0.0;
    while x < w {
        samples.push(pixel_at(src, w, x, 0.0));
        samples.push(pixel_at(src, w, x, h - 1.0));
        x += step;
    }
    let mut y = 0.0;
    while y < h {
        samples.push(pixel_at(src, w, 0.0, y));
        samples.push(pixel_at(src, w, w - 1.0, y));
        y += step;
    }
    medoid_color(&samples).unwrap_or([255.0, 255.0, 255.0])
}
