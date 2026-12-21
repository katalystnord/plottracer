//! Rust port of `algorithms/colorFilter.ts`.
//!
//! First stage of automatic extraction: mark, pixel by pixel, which pixels of an RGBA image are within a
//! Euclidean RGB distance of a target color (or, in background mode, are not), as a one-byte-per-pixel 0/1 mask
//! with a count. Also paints such a mask as a translucent RGBA overlay for the preview. Pure and canvas-free.

/// A color as the TypeScript's `RGB` holds it: three numbers, not necessarily bytes (a typed target, an
/// interpolated key color, or the out-of-band `[-1, -1, -1]` grid detection uses for "nothing here").
pub type Rgb = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorFilterMode {
    Foreground,
    Background,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterRegion {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorFilterResult {
    pub mask: Vec<u8>,
    pub count: usize,
}

/// `Math.max` with JavaScript's NaN rule: NaN if either argument is NaN.
pub(crate) fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

/// `Math.min` with JavaScript's NaN rule.
pub(crate) fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// Column and row bounds `[x0, x1)` by `[y0, y1)` a region covers, clipped to the image. Both ends floor, so a
/// region starting mid-pixel still begins at that pixel's column. A NaN bound covers nothing.
fn region_bounds(width: usize, height: usize, region: Option<&FilterRegion>) -> (usize, usize, usize, usize) {
    let Some(r) = region else { return (0, width, 0, height) };
    let (w, h) = (width as f64, height as f64);
    let x0 = js_max(0.0, r.x.floor());
    let x1 = js_min(w, (r.x + r.width).floor());
    let y0 = js_max(0.0, r.y.floor());
    let y1 = js_min(h, (r.y + r.height).floor());
    if [x0, x1, y0, y1].iter().any(|v| v.is_nan()) || x1 <= x0 || y1 <= y0 {
        return (0, 0, 0, 0);
    }
    (x0 as usize, x1 as usize, y0 as usize, y1 as usize)
}

/// Marks the pixels close to `target` (foreground) or not close to it (background).
///
/// Squared distances are compared, so the tolerance's sign is irrelevant and a NaN tolerance makes nothing
/// close. Fully transparent pixels never count. Bytes missing from a short `src` read as the TypeScript's
/// `undefined`: never close and never transparent, so in background mode such a pixel is marked.
pub fn color_filter(
    src: &[u8],
    width: usize,
    height: usize,
    target: Rgb,
    tolerance: f64,
    mode: ColorFilterMode,
    region: Option<&FilterRegion>,
) -> ColorFilterResult {
    let mut mask = vec![0u8; width * height];
    let (x0, x1, y0, y1) = region_bounds(width, height, region);
    let limit = tolerance * tolerance;
    let want_close = mode == ColorFilterMode::Foreground;
    let byte = |i: usize| src.get(i).map(|&b| b as f64).unwrap_or(f64::NAN);
    let mut count = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = y * width + x;
            let o = p * 4;
            if src.get(o + 3) == Some(&0) {
                continue;
            }
            let dr = byte(o) - target[0];
            let dg = byte(o + 1) - target[1];
            let db = byte(o + 2) - target[2];
            let close = dr * dr + dg * dg + db * db <= limit;
            if close == want_close {
                mask[p] = 1;
                count += 1;
            }
        }
    }
    ColorFilterResult { mask, count }
}

/// A value written into a `Uint8ClampedArray`: clamped to 0..255, rounded half to even, NaN as 0.
pub(crate) fn clamp_u8(v: f64) -> u8 {
    if v.is_nan() { 0 } else { v.clamp(0.0, 255.0).round_ties_even() as u8 }
}

/// A transparent RGBA image with `rgba` wherever the mask entry is non-zero.
pub fn mask_to_rgba(mask: &[u8], width: usize, height: usize, rgba: [f64; 4]) -> Vec<u8> {
    let n = width * height;
    let mut out = vec![0u8; n * 4];
    let px = rgba.map(clamp_u8);
    for p in 0..n.min(mask.len()) {
        if mask[p] != 0 {
            out[p * 4..p * 4 + 4].copy_from_slice(&px);
        }
    }
    out
}
