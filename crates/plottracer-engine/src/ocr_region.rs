//! Rust port of `engine/ocrRegion.ts`: the pure half of reading a label off the figure. The reader takes bytes and
//! gives back text; everything about WHICH pixels it reads lives here.
//!
//! The crop and the quarter turn are `image_edit`'s own `crop_image` and `apply_image_edit_op`, so there is one
//! answer to "which pixels are inside this box". Some of this (the quarter turn, the per-label regions, the text
//! tidy) is reached now only from the older corpus harness: the card reads the whole band at one measured angle
//! (`ocr_deskew::find_band_angle`).

use crate::image_edit::{apply_image_edit_op, clamp_crop_rect, crop_image, to_uint8_clamp, CropRect, ImageEditOp};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::model::math_functions::js::{is_space, trim};

#[derive(Clone, Debug, PartialEq)]
pub struct OcrCrop {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

/// The pixels under one drawn box, turned `turns` quarter turns clockwise (the crop turns, never the figure). None
/// where the box has fallen off the figure or has no area: blank paper's reading would still look like a proposal.
pub fn crop_for_ocr(src: &[u8], width: usize, height: usize, rect: &CropRect, turns: u8) -> Option<OcrCrop> {
    let clamped = clamp_crop_rect(rect, width as f64, height as f64)?;
    let cropped = crop_image(src, width, height, &clamped)?;
    let mut out = OcrCrop { data: cropped.data, width: cropped.width, height: cropped.height };
    for _ in 0..turns {
        let t = apply_image_edit_op(ImageEditOp::RotateCw, &out.data, out.width, out.height);
        out = OcrCrop { data: t.data, width: t.width, height: t.height };
    }
    Some(out)
}

/// One label is one line, so the reader's line breaks collapse: runs of whitespace become one space, and the ends
/// are trimmed. Tidied, never invented: nothing is corrected, and an empty reading stays empty.
pub fn normalize_ocr_text(raw: &str) -> String {
    let mut s = String::with_capacity(raw.len());
    let mut in_space = false;
    for c in raw.chars() {
        if is_space(c) {
            if !in_space {
                s.push(' ');
            }
            in_space = true;
        } else {
            s.push(c);
            in_space = false;
        }
    }
    trim(&s).to_string()
}

/// Which way the labels on this axis are turned, asked of the AXIS: `confidence_by_turn[t][i]` is label `i` read
/// at turn `t`, and the turn with the best MEAN confidence wins (per label, the best confidence picks a confident
/// wrong turn one label in six). None unless all four turns were tried and none is empty.
pub fn axis_quarter_turn(confidence_by_turn: &[Vec<f64>]) -> Option<u8> {
    if confidence_by_turn.len() != 4 {
        return None;
    }
    let mut best = None;
    let mut best_mean = f64::NEG_INFINITY;
    for (t, row) in confidence_by_turn.iter().enumerate() {
        if row.is_empty() {
            return None;
        }
        let mean = row.iter().fold(0.0, |a, &b| a + b) / row.len() as f64;
        if mean > best_mean {
            best_mean = mean;
            best = Some(t as u8);
        }
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelRegion {
    pub category_index: usize,
    pub rect: CropRect,
}

/// One drag round the row of category labels, cut into one region per category at the axis's own N+1 dividers.
/// The user says where the labels are, the axis where one ends and the next begins. Dividers may run either way
/// (the order the user clicked), and a category the drag does not reach gets no region rather than a stretched
/// one. `along_x` names the dimension the categories run in.
pub fn label_regions_in_band(band: &CropRect, dividers: &[(f64, f64)], along_x: bool) -> Vec<LabelRegion> {
    if dividers.len() < 2 {
        return Vec::new();
    }
    let band_start = if along_x { band.x } else { band.y };
    let band_end = band_start + if along_x { band.width } else { band.height };
    let mut out = Vec::new();
    for (i, w) in dividers.windows(2).enumerate() {
        let (a, b) = if along_x { (w[0].0, w[1].0) } else { (w[0].1, w[1].1) };
        let from = js::max(js::min(a, b), band_start);
        let to = js::min(js::max(a, b), band_end);
        let size = to - from;
        // `< 1` is false for NaN, which the TypeScript lets through too
        if size < 1.0 {
            continue;
        }
        let rect = if along_x {
            CropRect { x: from, y: band.y, width: size, height: band.height }
        } else {
            CropRect { x: band.x, y: from, width: band.width, height: size }
        };
        out.push(LabelRegion { category_index: i, rect });
    }
    out
}

/// Which dimension an axis runs in, from the two ends the user clicked: true for x. Measured off the clicks rather
/// than read from the "Horizontal bars" option, which says how the bars are drawn.
pub fn axis_runs_along_x(a: (f64, f64), b: (f64, f64)) -> bool {
    (b.0 - a.0).abs() >= (b.1 - a.1).abs()
}

/// The height a crop is scaled up to before the reader sees it (measured: 70.1% to 78.8% exact on 876 real tick
/// labels; a short numeric label otherwise came back empty).
pub const OCR_MIN_HEIGHT: usize = 48;

/// Scale a crop up by a whole factor (at most 6) so short text is tall enough for the reader; unchanged when it is
/// already tall enough or empty. The TypeScript default `min_height` is [`OCR_MIN_HEIGHT`].
pub fn upscale_for_ocr(crop: &OcrCrop, min_height: usize) -> OcrCrop {
    if crop.height == 0 || crop.height >= min_height {
        return crop.clone();
    }
    upscale_by(crop, 6.min(min_height.div_ceil(crop.height)))
}

/// Bilinear enlargement by a whole factor, sampled at pixel CENTERS so the result is not shifted half a source
/// pixel. Bilinear, not nearest neighbor: measured 75.1% against 65.2%, the engine being trained on soft-edged
/// scans. A factor under 2 returns the crop. The first row and column extrapolate slightly (their sample position
/// is below 0), and the result clamps as a byte store does.
pub fn upscale_by(crop: &OcrCrop, factor: usize) -> OcrCrop {
    if factor < 2 {
        return crop.clone();
    }
    let (cw, ch) = (crop.width, crop.height);
    let (width, height) = (cw * factor, ch * factor);
    let f = factor as f64;
    let mut out = vec![0u8; width * height * 4];
    let at = |x: usize, y: usize, c: usize| crop.data[(y * cw + x) * 4 + c] as f64;
    for y in 0..height {
        let fy = js::min(ch as f64 - 1.0, (y as f64 + 0.5) / f - 0.5);
        let y0 = js::max(0.0, fy.floor());
        let y1 = js::min(ch as f64 - 1.0, y0 + 1.0);
        let wy = fy - y0;
        for x in 0..width {
            let fx = js::min(cw as f64 - 1.0, (x as f64 + 0.5) / f - 0.5);
            let x0 = js::max(0.0, fx.floor());
            let x1 = js::min(cw as f64 - 1.0, x0 + 1.0);
            let wx = fx - x0;
            let d = (y * width + x) * 4;
            let (x0u, x1u, y0u, y1u) = (x0 as usize, x1 as usize, y0 as usize, y1 as usize);
            for c in 0..4 {
                let top = at(x0u, y0u, c) * (1.0 - wx) + at(x1u, y0u, c) * wx;
                let bottom = at(x0u, y1u, c) * (1.0 - wx) + at(x1u, y1u, c) * wx;
                out[d + c] = to_uint8_clamp(js::round(top * (1.0 - wy) + bottom * wy));
            }
        }
    }
    OcrCrop { data: out, width, height }
}
