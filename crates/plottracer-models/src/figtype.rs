//! Rust port of `ui/electron-figtype.cjs`: the two graph type classifiers, pixels in, raw scores out. What they add
//! up to is the engine's `figure_type`.

use crate::picture::Picture;
use crate::runtime::{Model, Stop};

/// Docling's input, each way; our own model brings its size.
const SIZE: usize = 224;
/// Longer than any figure is.
const MAX_SIDE: usize = 1 << 18;
const MEAN: [f64; 3] = [0.485, 0.456, 0.406];
/// Docling's own, kept for the fine-tune too.
const STD: [f64; 3] = [0.47853944, 0.4732864, 0.47434163];
const PRECISION_BITS: u32 = 32 - 8 - 2;

/// One output pixel's window on the source, and its fixed-point weights.
struct Window {
    from: usize,
    weights: Vec<i32>,
}

fn windows(in_size: usize, out_size: usize) -> Vec<Window> {
    let scale = in_size as f64 / out_size as f64;
    let filter = scale.max(1.0);
    (0..out_size)
        .map(|xx| {
            let center = (xx as f64 + 0.5) * scale;
            let from = (center - filter + 0.5).trunc().max(0.0) as usize;
            let to = ((center + filter + 0.5).trunc() as usize).min(in_size);
            let pre: Vec<f64> = (from..to)
                .map(|x| {
                    let t = ((x as f64 - center + 0.5) * (1.0 / filter)).abs();
                    if t < 1.0 { 1.0 - t } else { 0.0 }
                })
                .collect();
            let total: f64 = pre.iter().sum();
            let weights = pre.iter().map(|w| (0.5 + if total == 0.0 { 0.0 } else { w / total } * (1u32 << PRECISION_BITS) as f64).trunc() as i32).collect();
            Window { from, weights }
        })
        .collect()
}

fn clip8(v: i32) -> u8 {
    (v >> PRECISION_BITS).clamp(0, 255) as u8
}

/// Pillow's `Image.resize((W, H), BILINEAR)` to the unit: on a reduction its filter widens to cover every source
/// pixel. Both models were trained on images shrunk by it.
pub fn resize_like_pil(rgb: &[u8], w: usize, h: usize, to_w: usize, to_h: usize) -> Vec<u8> {
    let half = 1i32 << (PRECISION_BITS - 1);
    let across = if to_w == w {
        rgb.to_vec()
    } else {
        let wins = windows(w, to_w);
        let mut out = Vec::with_capacity(to_w * h * 3);
        for line in rgb.chunks_exact(w * 3) {
            for win in &wins {
                let mut s = [half; 3];
                for (k, p) in win.weights.iter().zip(line[win.from * 3..].chunks_exact(3)) {
                    for c in 0..3 {
                        s[c] += p[c] as i32 * k;
                    }
                }
                out.extend(s.map(clip8));
            }
        }
        out
    };
    if to_h == h {
        return across;
    }
    let stride = to_w * 3;
    let mut out = Vec::with_capacity(stride * to_h);
    let mut sums = vec![0i32; stride];
    for win in windows(h, to_h) {
        sums.fill(half);
        for (k, line) in win.weights.iter().zip(across[win.from * stride..].chunks_exact(stride)) {
            for (s, v) in sums.iter_mut().zip(line) {
                *s += *v as i32 * k;
            }
        }
        out.extend(sums.iter().map(|&s| clip8(s)));
    }
    out
}

/// Squashed to a square, alpha dropped as Pillow's `convert('RGB')`.
pub fn to_input(img: &Picture, side: usize) -> Vec<f32> {
    let rgb: Vec<u8> = img.as_canvas().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let small = resize_like_pil(&rgb, img.width, img.height, side, side);
    let mut out = Vec::with_capacity(3 * side * side);
    for c in 0..3 {
        out.extend(small.chunks_exact(3).map(|p| ((p[c] as f64 / 255.0 - MEAN[c]) / STD[c]) as f32));
    }
    out
}

fn too_long(img: &Picture) -> bool {
    img.width.max(img.height) > MAX_SIDE
}

/// The two models' raw scores for one figure: our own, and Docling's.
pub fn classify(side: usize, own: &mut Model, docling: &mut Model, img: &Picture, stop: &Stop) -> Result<(Vec<f64>, Vec<f64>), String> {
    // shrinking one takes room for its whole length times the models' width: a line of pixels would use all memory
    if too_long(img) {
        return Err("the figure is too long and narrow to read".into());
    }
    let run = |m: &mut Model, side: usize| -> Result<Vec<f64>, String> {
        let out = m.run([1, 3, side, side], to_input(img, side), stop)?;
        Ok(out.first().ok_or("the classifier gave no answer")?.data.iter().map(|&v| v as f64).collect())
    };
    Ok((run(own, side)?, run(docling, SIZE)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_pixels_is_not_shrunk() {
        let px = vec![0; (MAX_SIDE + 1) * 4];
        assert!(too_long(&Picture::new(&px, 1, MAX_SIDE + 1).unwrap()) && too_long(&Picture::new(&px, MAX_SIDE + 1, 1).unwrap()));
        assert!(!too_long(&Picture::new(&px[..MAX_SIDE * 4], 1, MAX_SIDE).unwrap()));
    }

    #[test]
    fn a_reduction_averages_what_a_pixel_covers() {
        // four gray columns to two: Pillow's triangle filter, checked with Pillow 12
        let rgb: Vec<u8> = [0u8, 40, 200, 240].iter().flat_map(|&v| [v; 3]).collect();
        let r = resize_like_pil(&rgb, 4, 1, 2, 1);
        assert_eq!((r[0], r[3]), (46, 194));
    }
}
