//! Rust port of `engine/ocrDeskew.ts`: straighten the label band, then read it whole.
//!
//! The angle is a property of the AXIS (every label on an axis is drawn at the same angle), so it is found once
//! for the band, by READING: the reader's mean confidence peaks sharply at the true angle, where a
//! projection-profile deskew fails on a category axis (short staggered labels never share a row). Coarse then
//! fine, so a sweep costs about a dozen reads.

use crate::image_edit::to_uint8_clamp;
use plottracer_core::algorithms::find_lines::geom::js;

/// Candidate angles swept, in degrees, both signs (+90 and -90 are different pictures). Reaches 90 because
/// vertical labels are one of the two commonest non-horizontal layouts.
pub const DESKEW_RANGE_DEG: f64 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AngleSweepStep {
    pub radians: f64,
    pub mean_confidence: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BandAngle {
    pub radians: f64,
    pub sweep: Vec<AngleSweepStep>,
}

/// The angle whose reading scores best, from a caller that knows how to read (`read_at(radians)` returns the
/// mean confidence there). The reader is injected so this needs no OCR engine; the TypeScript's reader is
/// asynchronous, this one is called in the same order. The TypeScript defaults are 15 and 5 degrees.
///
/// The refinement is clamped to the declared range (unclamped, a winner at the end probed past it). Nothing
/// scored is not an angle: when every read scores 0 or less this returns None, rather than reporting the first
/// candidate as the axis's angle.
pub fn find_band_angle(mut read_at: impl FnMut(f64) -> f64, coarse_step_deg: f64, fine_step_deg: f64) -> Option<BandAngle> {
    let mut sweep = Vec::new();
    let mut score = |deg: f64, sweep: &mut Vec<AngleSweepStep>| {
        let radians = (deg * std::f64::consts::PI) / 180.0;
        let mean_confidence = read_at(radians);
        sweep.push(AngleSweepStep { radians, mean_confidence });
        mean_confidence
    };
    let mut best_deg = 0.0;
    let mut best_score = f64::NEG_INFINITY;
    let mut deg = -DESKEW_RANGE_DEG;
    while deg <= DESKEW_RANGE_DEG {
        let s = score(deg, &mut sweep);
        if s > best_score {
            best_score = s;
            best_deg = deg;
        }
        deg += coarse_step_deg;
    }
    let from = js::max(best_deg - coarse_step_deg + fine_step_deg, -DESKEW_RANGE_DEG);
    let to = js::min(best_deg + coarse_step_deg, DESKEW_RANGE_DEG + fine_step_deg);
    let mut deg = from;
    while deg < to {
        if deg != best_deg {
            let s = score(deg, &mut sweep);
            if s > best_score {
                best_score = s;
                best_deg = deg;
            }
        }
        deg += fine_step_deg;
    }
    // `<= 0` is false for NaN, which the TypeScript lets through too
    if best_score <= 0.0 {
        return None;
    }
    Some(BandAngle { radians: (best_deg * std::f64::consts::PI) / 180.0, sweep })
}

/// A straightened band, and the way back to the original crop's pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct DeskewedBand {
    pub data: Vec<u8>,
    pub width: usize,
    pub height: usize,
    cos: f64,
    sin: f64,
    src_w: f64,
    src_h: f64,
}

impl DeskewedBand {
    /// Map a point in the straightened image back to the ORIGINAL crop's frame: what turns a word's box into a
    /// position on the category axis.
    pub fn to_source(&self, x: f64, y: f64) -> (f64, f64) {
        let (ox, oy) = (self.width as f64 / 2.0, self.height as f64 / 2.0);
        let (dx, dy) = (x - ox, y - oy);
        (dx * self.cos - dy * self.sin + self.src_w / 2.0, dx * self.sin + dy * self.cos + self.src_h / 2.0)
    }
}

/// Rotate a band by `-radians`, so text that ran at that angle comes out level. Bilinear (measured: nearest
/// neighbor read 65.2% against bilinear's 75.1% on 876 real tick labels). The output is the rotated content's own
/// bounding box, and the paper color (the mean of the top and bottom rows) fills the exposed corners, so the
/// reader is not handed black wedges.
pub fn deskew_band(data: &[u8], width: usize, height: usize, radians: f64) -> DeskewedBand {
    let cos = js::cos(radians);
    let sin = js::sin(radians);
    let (w, h) = (width as f64, height as f64);
    let out_w = js::max(1.0, ((w * cos).abs() + (h * sin).abs()).ceil()) as usize;
    let out_h = js::max(1.0, ((w * sin).abs() + (h * cos).abs()).ceil()) as usize;
    let mut out = vec![0u8; out_w * out_h * 4];
    let paper = border_colour(data, width, height);
    let band = DeskewedBand { data: Vec::new(), width: out_w, height: out_h, cos, sin, src_w: w, src_h: h };
    let at = |px: usize, py: usize, c: usize| data.get((py * width + px) * 4 + c).copied().unwrap_or(0) as f64;
    for y in 0..out_h {
        for x in 0..out_w {
            let (sx, sy) = band.to_source(x as f64 + 0.5, y as f64 + 0.5);
            let d = (y * out_w + x) * 4;
            if sx < 0.0 || sy < 0.0 || sx >= w - 1.0 || sy >= h - 1.0 {
                out[d] = paper[0];
                out[d + 1] = paper[1];
                out[d + 2] = paper[2];
                out[d + 3] = 255;
                continue;
            }
            let x0 = sx.floor();
            let y0 = sy.floor();
            let (wx, wy) = (sx - x0, sy - y0);
            let (x0, y0) = (x0 as usize, y0 as usize);
            for c in 0..4 {
                let top = at(x0, y0, c) * (1.0 - wx) + at(x0 + 1, y0, c) * wx;
                let bottom = at(x0, y0 + 1, c) * (1.0 - wx) + at(x0 + 1, y0 + 1, c) * wx;
                out[d + c] = to_uint8_clamp(js::round(top * (1.0 - wy) + bottom * wy));
            }
        }
    }
    DeskewedBand { data: out, ..band }
}

/// The mean color of the top and bottom rows (a one-row band counts its row twice); white for an empty band.
fn border_colour(data: &[u8], width: usize, height: usize) -> [u8; 3] {
    let (mut r, mut g, mut b, mut n) = (0.0, 0.0, 0.0, 0usize);
    let px = |i: usize| data.get(i).copied().unwrap_or(0) as f64;
    for x in 0..width {
        // `height - 1` of an empty band is -1 in the TypeScript, whose reads there are undefined, counted as 0
        for y in [0i64, height as i64 - 1] {
            if y >= 0 {
                let i = (y as usize * width + x) * 4;
                r += px(i);
                g += px(i + 1);
                b += px(i + 2);
            }
            n += 1;
        }
    }
    if n == 0 {
        return [255, 255, 255];
    }
    let n = n as f64;
    [to_uint8_clamp(js::round(r / n)), to_uint8_clamp(js::round(g / n)), to_uint8_clamp(js::round(b / n))]
}
