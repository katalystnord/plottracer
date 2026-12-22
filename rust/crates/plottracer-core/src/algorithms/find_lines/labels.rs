//! Rust port of `algorithms/findLines/labels.ts`: contour labels as each line's IDENTITY.
//!
//! matplotlib's clabel, in reverse: a label is centered in a gap of its OWN line, the gap is the label's width
//! plus padding, and the text is turned to the gap's chord. So every bridged gap holding label ink is a SLOT, and
//! the slot's line is the line the label names. Each refused read keeps its reason.

use super::geom::{js, Pt};
use super::lines::FoundLine;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelSlot {
    pub line: usize,
    pub p0: Pt,
    pub p1: Pt,
    /// Degrees, the chord's direction folded into -90..90 (text is kept upright).
    pub angle: f64,
    /// Half the text band's height, px.
    pub half_h: f64,
    /// Where the label ink starts and ends along the chord, px from p0.
    pub ink_from: f64,
    pub ink_to: f64,
}

pub fn label_slots(lines: &[FoundLine], label_ink: &[Vec<Pt>], line_width: f64) -> Vec<LabelSlot> {
    let min_gap = 4.0 * line_width + 6.0;
    let ink: Vec<&Vec<Pt>> = label_ink.iter().filter(|p| !p.is_empty()).collect();
    let cents: Vec<Pt> = ink
        .iter()
        .map(|p| [p.iter().fold(0.0, |s, q| s + q[0]) / p.len() as f64, p.iter().fold(0.0, |s, q| s + q[1]) / p.len() as f64])
        .collect();
    let mut out = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        for &(p0, p1) in &l.gaps {
            let (vx, vy) = (p1[0] - p0[0], p1[1] - p0[1]);
            let lg = js::hypot2(vx, vy);
            if lg < min_gap {
                continue; // a dash gap
            }
            let (ux, uy) = (vx / lg, vy / lg);
            let (nx, ny) = (-uy, ux);
            let inside: Vec<usize> = (0..cents.len())
                .filter(|&i| {
                    let (rx, ry) = (cents[i][0] - p0[0], cents[i][1] - p0[1]);
                    let along = rx * ux + ry * uy;
                    let across = rx * nx + ry * ny;
                    along > -2.0 && along < lg + 2.0 && across.abs() < js::max(0.6 * lg, 8.0)
                })
                .collect();
            if inside.is_empty() {
                continue;
            }
            let (mut max_acr, mut from, mut to) = (0.0, f64::INFINITY, f64::NEG_INFINITY);
            for &i in &inside {
                for q in ink[i] {
                    max_acr = js::max(max_acr, ((q[0] - p0[0]) * nx + (q[1] - p0[1]) * ny).abs());
                    let al = (q[0] - p0[0]) * ux + (q[1] - p0[1]) * uy;
                    from = js::min(from, al);
                    to = js::max(to, al);
                }
            }
            let mut ang = (js::atan2(-uy, ux) * 180.0) / std::f64::consts::PI;
            if ang > 90.0 {
                ang -= 180.0;
            }
            if ang <= -90.0 {
                ang += 180.0;
            }
            out.push(LabelSlot { line: k, p0, p1, angle: ang, half_h: max_acr + 2.0, ink_from: js::max(0.0, from), ink_to: js::min(lg, to) });
        }
    }
    out
}

/// A Uint8ClampedArray store: clamped, then rounded half to even.
fn clamped(v: f64) -> u8 {
    if !(v > 0.0) {
        return 0;
    }
    if v >= 255.0 {
        return 255;
    }
    let f = v.floor();
    let d = v - f;
    (if d > 0.5 || (d == 0.5 && f % 2.0 != 0.0) { f + 1.0 } else { f }) as u8
}

/// The label, turned so its chord is horizontal and the text upright, ready for a text reader: cropped to the
/// label's own ink (not the gap, whose ends hold the line's stubs, read as minus signs), enlarged so the text is
/// `text_height` px tall, made black on white at a cut between ink and paper, and given a white margin.
pub fn slot_crop(rgba: &[u8], w: usize, h: usize, s: &LabelSlot, text_height: f64, margin: usize, ink_cut: Option<f64>) -> (Vec<u8>, usize, usize) {
    let u: Pt = {
        let l = js::hypot2(s.p1[0] - s.p0[0], s.p1[1] - s.p0[1]);
        [(s.p1[0] - s.p0[0]) / l, (s.p1[1] - s.p0[1]) / l]
    };
    let mid_along = (s.ink_from + s.ink_to) / 2.0;
    let c: Pt = [s.p0[0] + u[0] * mid_along, s.p0[1] + u[1] * mid_along];
    let hw = js::max(2.0, (s.ink_to - s.ink_from) / 2.0 + 1.5);
    let hh = s.half_h + 1.0;
    let rad = (-s.angle * std::f64::consts::PI) / 180.0;
    let d: Pt = [js::cos(rad), js::sin(rad)]; // along the text, image coordinates
    let n: Pt = [-d[1], d[0]]; // down the text
    let scale = js::max(2.0, text_height / (2.0 * hh));
    let ww = js::max(1.0, js::round(2.0 * hw * scale)) as usize;
    let hh_px = js::max(1.0, js::round(2.0 * hh * scale)) as usize;
    let (wf, hf) = (w as f64, h as f64);
    let grey = |x: f64, y: f64| -> f64 {
        if x < 0.0 || y < 0.0 || x > wf - 1.0 || y > hf - 1.0 || x.is_nan() || y.is_nan() {
            return 255.0;
        }
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f64, y - y0 as f64);
        let g = |xx: usize, yy: usize| -> f64 {
            let i = (yy * w + xx) * 4;
            0.299 * rgba[i] as f64 + 0.587 * rgba[i + 1] as f64 + 0.114 * rgba[i + 2] as f64
        };
        (g(x0, y0) * (1.0 - fx) + g(x1, y0) * fx) * (1.0 - fy) + (g(x0, y1) * (1.0 - fx) + g(x1, y1) * fx) * fy
    };
    let mut vals = vec![0.0; ww * hh_px];
    let (mut lo, mut hi) = (255.0, 0.0);
    for oy in 0..hh_px {
        for ox in 0..ww {
            let uu = (ox as f64 + 0.5) / scale - hw;
            let vv = (oy as f64 + 0.5) / scale - hh;
            let g = grey(c[0] + uu * d[0] + vv * n[0], c[1] + uu * d[1] + vv * n[1]);
            vals[oy * ww + ox] = g;
            lo = js::min(lo, g);
            hi = js::max(hi, g);
        }
    }
    let cut = ink_cut.map_or(0.0, |k| lo + k * (hi - lo));
    let (ow, oh) = (ww + 2 * margin, hh_px + 2 * margin);
    let mut out = vec![255u8; ow * oh * 4];
    for oy in 0..hh_px {
        for ox in 0..ww {
            let g = vals[oy * ww + ox];
            // a cut near the PAPER keeps the faint decimal point; None only stretches the contrast
            let v = if hi - lo < 30.0 {
                255.0
            } else if ink_cut.is_none() {
                (255.0 * (g - lo)) / (hi - lo)
            } else if g < cut {
                0.0
            } else {
                255.0
            };
            let i = ((oy + margin) * ow + ox + margin) * 4;
            let b = clamped(v);
            out[i] = b;
            out[i + 1] = b;
            out[i + 2] = b;
        }
    }
    (out, ow, oh)
}

/// Chosen on the research dev set: below 0.8 most reads were wrong; above it most were right, though not all, so
/// a read is OFFERED, never asserted. Re-measured for the PaddleOCR reader and kept.
pub const MIN_CONFIDENCE: f64 = 0.8;

#[derive(Clone, Debug, PartialEq)]
pub struct RawRead {
    pub text: Option<String>,
    pub confidence: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotRead {
    /// What the reader made of it, tidied.
    pub text: String,
    /// 0..1, or None when the reader gives none.
    pub confidence: Option<f64>,
    pub value: Option<f64>,
    /// Why the read was refused, or None when it was accepted.
    pub refused: Option<String>,
}

/// JavaScript's `\s`: WhiteSpace plus LineTerminator, which is not Rust's `char::is_whitespace` (U+0085 and
/// U+FEFF differ).
fn js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

/// `/^-?\d+(\.\d+)?$/`
fn is_number(t: &str) -> bool {
    let b = t.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let s = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == s {
        return false;
    }
    if i == b.len() {
        return true;
    }
    if b[i] != b'.' {
        return false;
    }
    i += 1;
    let s = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    i > s && i == b.len()
}

fn decimals(t: &str) -> usize {
    t.split('.').nth(1).map_or(0, |d| d.encode_utf16().count())
}

/// Apply the reading rules to every slot's raw read. A typographic minus (U+2212) or an en dash (U+2013) in front
/// of a number is how many figures print a negative label, and OCR returns it as read.
pub fn read_slots(raw: &[RawRead], min_confidence: f64) -> Vec<SlotRead> {
    let tidy: Vec<String> = raw
        .iter()
        .map(|r| r.text.as_deref().unwrap_or("").chars().filter(|&c| !js_space(c)).map(|c| if c == '\u{2212}' || c == '\u{2013}' { '-' } else { c }).collect())
        .collect();
    let pre: Vec<Option<String>> = raw
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if let Some(c) = r.confidence {
                if c < min_confidence {
                    return Some(format!("the reader was unsure ({}%)", js::num_to_string(js::round(c * 100.0))));
                }
            }
            let b = tidy[i].as_bytes();
            let s = usize::from(b.first() == Some(&b'-'));
            if b.len() >= s + 2 && b[s] == b'0' && b[s + 1].is_ascii_digit() {
                return Some("the decimal point was lost".to_string());
            }
            None
        })
        .collect();
    let mut decs: Vec<usize> = Vec::new();
    for (i, t) in tidy.iter().enumerate() {
        if pre[i].is_none() && is_number(t) {
            decs.push(decimals(t));
        }
    }
    // the figure's format is the MOST decimals among confident reads, and only once two reads show it
    let max_dec = decs.iter().copied().max().unwrap_or(0);
    let dec = if max_dec > 0 && decs.iter().filter(|&&d| d == max_dec).count() >= 2 { Some(max_dec) } else { None };
    tidy.into_iter()
        .enumerate()
        .map(|(i, t)| {
            let confidence = raw[i].confidence;
            let refuse = |t: String, why: String| SlotRead { text: t, confidence, value: None, refused: Some(why) };
            if let Some(p) = &pre[i] {
                return refuse(t, p.clone());
            }
            if !is_number(&t) {
                let why = if t.is_empty() { "nothing could be read" } else { "it is not a number" };
                return refuse(t, why.to_string());
            }
            let d = decimals(&t);
            let digits = t.bytes().filter(|b| b.is_ascii_digit()).count();
            if let Some(dec) = dec {
                if d < dec && digits >= 2 {
                    return refuse(t, format!("{d} decimals where this figure's labels have {dec} - the decimal point may have been lost"));
                }
            }
            let value = t.parse::<f64>().ok();
            SlotRead { text: t, confidence, value, refused: None }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineLabelLevel {
    pub value: Option<f64>,
    /// Two labels on one line that disagree: never resolved silently.
    pub conflict: Option<Vec<f64>>,
}

/// Each line's level from the accepted reads in its slots.
pub fn levels_from_reads(line_count: usize, slots: &[LabelSlot], reads: &[SlotRead]) -> Vec<LineLabelLevel> {
    (0..line_count)
        .map(|k| {
            let mut vals: Vec<f64> = Vec::new();
            for (i, s) in slots.iter().enumerate() {
                if s.line != k {
                    continue;
                }
                if let Some(v) = reads[i].value {
                    if !vals.contains(&v) {
                        vals.push(v);
                    }
                }
            }
            if vals.len() == 1 {
                LineLabelLevel { value: Some(vals[0]), conflict: None }
            } else if vals.len() > 1 {
                js::sort_numbers(&mut vals);
                LineLabelLevel { value: None, conflict: Some(vals) }
            } else {
                LineLabelLevel { value: None, conflict: None }
            }
        })
        .collect()
}
