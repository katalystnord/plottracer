//! Rust port of `algorithms/samplePixel.ts`: the color at a click, and the INK color near one.

use super::color_filter::{js_max, js_min, Rgb};
use std::collections::HashMap;

/// Enough of an ImageData to read a pixel out of: RGBA bytes, row-major.
#[derive(Clone, Copy, Debug)]
pub struct PixelSource<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
}

/// Whether a walk of `steps` one-pixel steps can be a walk over this image. One longer than the image has pixels
/// comes from a coordinate that is not on the figure (or not a number), and following it would not end.
pub(crate) fn can_walk(steps: f64, width: usize, height: usize) -> bool {
    steps <= width as f64 * height as f64
}

/// `Math.round`: halves go toward positive infinity. (`f64::round` sends -2.5 to -3, and `(x + 0.5).floor()`
/// turns 0.49999999999999994 into 1.)
pub(crate) fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

impl PixelSource<'_> {
    fn byte(&self, i: f64) -> Option<f64> {
        if i.is_nan() || i < 0.0 {
            return None;
        }
        self.data.get(i as usize).map(|&b| b as f64)
    }
}

/// The color at one pixel, rounded and clamped to the image.
///
/// One rule for every eyedropper: the clamp is the part that must not be forgotten (a click at -3 would index
/// backwards into the array), and it rounds rather than floors because a click at 0.6 is nearer pixel 1.
///
/// None where the TypeScript reads past the array and returns `undefined` channels: a NaN coordinate, or an
/// image with no pixels.
pub fn sample_pixel_rgb(image: &PixelSource, x: f64, y: f64) -> Option<Rgb> {
    let cx = js_max(0.0, js_min(image.width as f64 - 1.0, js_round(x)));
    let cy = js_max(0.0, js_min(image.height as f64 - 1.0, js_round(y)));
    let o = (cy * image.width as f64 + cx) * 4.0;
    Some([image.byte(o)?, image.byte(o + 1.0)?, image.byte(o + 2.0)?])
}

/// The INK color near a click: of the pixels within `radius`, the one that differs most from the paper.
///
/// For a thin line, the pixel under the cursor is usually an anti-aliased edge, a mix of ink and paper; a pale
/// grey taken for a black line makes every line read wider than it is and neighbors look merged.
///
/// `radius` is a whole number of pixels (the TypeScript, given a fractional one, indexes between pixels). A
/// click farther off than any picture reaches falls back to `sample_pixel_rgb`; the TypeScript never returns for one.
pub fn sample_ink_rgb(image: &PixelSource, x: f64, y: f64, radius: i64) -> Option<Rgb> {
    if !(x.abs() < 1e12 && y.abs() < 1e12) {
        return sample_pixel_rgb(image, x, y);
    }
    let (cx, cy) = (js_round(x) as i64, js_round(y) as i64);
    let at = |xx: i64, yy: i64| -> Option<Rgb> {
        if xx < 0 || yy < 0 || xx >= image.width as i64 || yy >= image.height as i64 {
            return None;
        }
        let o = (yy as usize * image.width + xx as usize) * 4;
        Some([image.data[o] as f64, image.data[o + 1] as f64, image.data[o + 2] as f64])
    };
    // The paper is read from a RING around the click, not from the window the ink is looked for in: a thick line
    // fills a small window and its own ink became "the commonest color".
    let mut index: HashMap<[u8; 3], usize> = HashMap::new();
    let mut counts: Vec<(Rgb, usize)> = Vec::new();
    for yy in cy - 12..=cy + 12 {
        for xx in cx - 12..=cx + 12 {
            let (dx, dy) = ((xx - cx) as f64, (yy - cy) as f64);
            let r = (dx * dx + dy * dy).sqrt();
            if r < 8.0 || r > 12.0 {
                continue;
            }
            let Some(c) = at(xx, yy) else { continue };
            let k = [(c[0] as u8) >> 4, (c[1] as u8) >> 4, (c[2] as u8) >> 4];
            match index.get(&k) {
                Some(&i) => counts[i].1 += 1,
                None => {
                    index.insert(k, counts.len());
                    counts.push((c, 1));
                }
            }
        }
    }
    if counts.is_empty() {
        return sample_pixel_rgb(image, x, y);
    }
    // Commonest first; ties keep first-seen order, as a stable sort does.
    let mut paper = counts[0];
    for &e in &counts[1..] {
        if e.1 > paper.1 {
            paper = e;
        }
    }
    let paper = paper.0;
    let far = |c: Rgb| (c[0] - paper[0]).powi(2) + (c[1] - paper[1]).powi(2) + (c[2] - paper[2]).powi(2);
    // Nearest ink first: a pixel at or beside the click that is clearly not paper is the line clicked on, and a
    // darker neighbor further out (a frame 2 px away) must not win just by contrasting more.
    let strongest = |ox: i64, oy: i64, r: i64| -> Option<(Rgb, i64, i64, f64)> {
        let mut best: Option<(Rgb, i64, i64, f64)> = None;
        for yy in oy - r..=oy + r {
            for xx in ox - r..=ox + r {
                let Some(c) = at(xx, yy) else { continue };
                let d = far(c);
                if best.is_none_or(|b| d > b.3) {
                    best = Some((c, xx, yy, d));
                }
            }
        }
        best
    };
    for r in [1, radius] {
        let Some(hit) = strongest(cx, cy, r) else { continue };
        if hit.3.sqrt() >= 60.0 || r == radius {
            // One step further INTO that line: a pale anti-aliased edge gives way to the line's core, and a
            // separate line two pixels on is out of reach.
            let core = strongest(hit.1, hit.2, 1);
            return Some(match core {
                Some(c) if c.3 > hit.3 => c.0,
                _ => hit.0,
            });
        }
    }
    sample_pixel_rgb(image, x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_far_off_the_picture_is_answered() {
        let image = PixelSource { data: &[0; 16], width: 2, height: 2 };
        for v in [1e19, 1e300, -1e300, f64::INFINITY, f64::NAN] {
            assert_eq!(sample_ink_rgb(&image, v, 0.0, 3), sample_pixel_rgb(&image, v, 0.0), "{v}");
            assert_eq!(sample_ink_rgb(&image, 0.0, v, 3), sample_pixel_rgb(&image, 0.0, v), "{v}");
        }
    }
}
