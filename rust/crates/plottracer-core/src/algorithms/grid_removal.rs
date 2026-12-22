//! Rust port of `algorithms/gridRemoval.ts`: grid line removal, repainting the pixels of the grid's color.
//!
//! Returns plain RGBA rather than a DOM `ImageData`, so it runs headless; the caller wraps it where a canvas
//! needs one.

/// An RGB triple. Channels are numbers, as in the TypeScript; [`remove_grid_lines_op`] stores them the way a
/// `Uint8ClampedArray` does.
pub type Rgb = [f64; 3];

/// The repainted image.
#[derive(Debug, Clone, PartialEq)]
pub struct GridRemovalResult {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// Always true: removing a grid keeps the view's zoom.
    pub keep_zoom: bool,
}

/// A number stored into a `Uint8ClampedArray`: NaN is 0, clamped to 0..255, rounded half to even.
fn clamp_u8(v: f64) -> u8 {
    if v.is_nan() {
        0
    } else {
        v.clamp(0.0, 255.0).round_ties_even() as u8
    }
}

/// Replace the pixels whose RGB lies within `tolerance` (Euclidean) of `grid_rgb` with `replace_rgb`, keeping
/// their alpha. `src` is RGBA, `width * height * 4` bytes. Squared distances, so a negative tolerance acts as
/// its magnitude and a NaN one matches nothing.
pub fn remove_grid_lines_op(src: &[u8], width: usize, height: usize, grid_rgb: Rgb, replace_rgb: Rgb, tolerance: f64) -> GridRemovalResult {
    let mut dst = vec![0u8; width * height * 4];
    let [gr, gg, gb] = grid_rgb;
    let replace = replace_rgb.map(clamp_u8);
    let t2 = tolerance * tolerance;
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let dr = s[0] as f64 - gr;
        let dg = s[1] as f64 - gg;
        let db = s[2] as f64 - gb;
        if dr * dr + dg * dg + db * db <= t2 {
            d[..3].copy_from_slice(&replace);
            d[3] = s[3];
        } else {
            d.copy_from_slice(s);
        }
    }
    GridRemovalResult { data: dst, width, height, keep_zoom: true }
}

/// JavaScript's `String.prototype.trim` whitespace: WhiteSpace and LineTerminator (unlike Rust's `trim`, it
/// includes U+FEFF and excludes U+0085).
fn js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}' | '\u{a}' | '\u{b}' | '\u{c}' | '\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}'
            | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// A hex color string as an RGB triple, or `None` if it is not one.
///
/// The grid color is a free text box, and this once parsed anything: a five-digit typo became a different
/// color and nonsense became 0, so a typo meant "remove BLACK" (the curves, axes and labels). `None`, not a
/// fallback: any substitute would erase something the user did not ask to erase, so the caller refuses at the
/// gesture. Three-digit shorthand is accepted because a person typing a color writes `#ccc`.
pub fn hex_to_rgb(hex: &str) -> Option<[u8; 3]> {
    let trimmed = hex.trim_matches(js_space);
    let body = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if !(body.len() == 3 || body.len() == 6) || !body.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = if body.len() == 3 { body.chars().flat_map(|c| [c, c]).collect() } else { body.to_string() };
    let v = u32::from_str_radix(&full, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}
