//! A label printed as a power of ten, 10 with a raised exponent, found by its shape. A text reader takes a line of
//! print as one row of letters, so 10 squared comes back as "102"; the two parts are told apart here by where their ink
//! stands, and each is read alone. New in the Rust app.

use crate::drawing_placement::PlacedText;
use crate::ocr_region::OcrCrop;
use crate::picture_axes::Picture;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;

/// Paper left round each part, px: the text reader needs some.
const MARGIN: usize = 4;

/// The two parts of a label whose end is raised, each on paper of its own: (the base, its exponent). None for any
/// other label.
pub fn power_crops(src: Picture, label: &IBox) -> Option<(OcrCrop, OcrCrop)> {
    let x0 = label.x0.floor().max(0.0) as usize;
    let y0 = label.y0.floor().max(0.0) as usize;
    let x1 = (label.x1.ceil().max(0.0) as usize).min(src.width);
    let y1 = (label.y1.ceil().max(0.0) as usize).min(src.height);
    if x1 < x0 + 8 || y1 < y0 + 6 {
        return None;
    }
    let light = |x: usize, y: usize| {
        let i = (y * src.width + x) * 4;
        0.299 * src.data[i] as f64 + 0.587 * src.data[i + 1] as f64 + 0.114 * src.data[i + 2] as f64
    };
    let mut all: Vec<f64> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).map(|(x, y)| light(x, y)).collect();
    all.sort_by(f64::total_cmp);
    let paper = all[all.len() / 2];
    let ground = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).find(|&(x, y)| light(x, y) == paper)?;
    let ground: [u8; 4] = src.data[(ground.1 * src.width + ground.0) * 4..][..4].try_into().ok()?;
    // letters that touch at a faint contrast come apart at a stronger one
    [40.0, 80.0, 120.0].into_iter().find_map(|contrast| {
        let ink = |x: usize, y: usize| (light(x, y) - paper).abs() >= contrast;
        let extent = |from: usize, to: usize| -> Option<[usize; 4]> {
            let mut b: Option<[usize; 4]> = None;
            for y in y0..y1 {
                for x in (from..to).filter(|&x| ink(x, y)) {
                    b = Some(b.map_or([x, y, x + 1, y + 1], |b| [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)]));
                }
            }
            b
        };
        let blank = |x: usize| (y0..y1).all(|y| !ink(x, y));
        (x0 + 1..x1 - 1).filter(|&x| blank(x) && !blank(x - 1)).find_map(|gap| {
            let (base, power) = (extent(x0, gap)?, extent(gap, x1)?);
            let tall = (base[3] - base[1]) as f64;
            let high = (power[3] - power[1]) as f64;
            let raised = (power[3] as f64) < base[3] as f64 - 0.25 * tall && (power[1] as f64) < base[1] as f64 + 0.35 * tall;
            // "10" is wider than it is tall by a little; its exponent follows closely
            let near = ((power[0] - base[2]) as f64) < 0.6 * tall;
            let two_digits = ((base[2] - base[0]) as f64) > 0.8 * tall;
            // an exponent has a digit's height; the axis's tick mark beside a plain 10 has only a line's
            let digit = high >= 0.35 * tall && high < 0.9 * tall;
            (tall >= 5.0 && raised && near && two_digits && digit).then(|| (alone(src, base, ground), alone(src, power, ground)))
        })
    })
}

/// A part's pixels on paper, with a margin.
fn alone(src: Picture, [x0, y0, x1, y1]: [usize; 4], ground: [u8; 4]) -> OcrCrop {
    let (width, height) = (x1 - x0 + 2 * MARGIN, y1 - y0 + 2 * MARGIN);
    let mut data = ground.repeat(width * height);
    for y in y0..y1 {
        let from = (y * src.width + x0) * 4;
        let to = ((y - y0 + MARGIN) * width + MARGIN) * 4;
        let n = (x1 - x0) * 4;
        data[to..to + n].copy_from_slice(&src.data[from..from + n]);
    }
    OcrCrop { data, width, height }
}

/// "10^3" from the two parts' reads; None unless they are a ten and a whole number.
pub fn power_text(base: &str, exponent: &str) -> Option<String> {
    let tidy = |s: &str| s.split_whitespace().collect::<String>().replace(['\u{2212}', '\u{2013}', '\u{2014}', '_', '~'], "-");
    let (base, exponent) = (tidy(base), tidy(exponent));
    let n: i32 = exponent.trim_start_matches('+').parse().ok()?;
    (base == "10" && n.abs() < 100).then(|| format!("10^{n}"))
}

/// A label whose parts were not told apart, in line with one that was: "104" beside 10^3 is 10^4. Labels in line are
/// of one axis, and an axis does not print both.
pub fn powers_in_line(texts: Vec<PlacedText>) -> Vec<PlacedText> {
    let powers: Vec<(IBox, f64)> = texts.iter().filter(|t| t.str.starts_with("10^")).map(|t| (t.r#box, t.size)).collect();
    let one_digit = |s: &str| s.strip_prefix("10").and_then(|e| e.parse::<u8>().ok()).filter(|_| s.len() == 3);
    texts
        .into_iter()
        .map(|t| {
            let b = t.r#box;
            let in_line = |(p, size): &(IBox, f64)| {
                let near = 0.6 * size;
                ((p.y0 + p.y1) / 2.0 - (b.y0 + b.y1) / 2.0).abs() < near || (p.x0 - b.x0).abs() < near || (p.x1 - b.x1).abs() < near
            };
            match one_digit(&t.str) {
                Some(e) if powers.iter().any(in_line) => PlacedText { str: format!("10^{e}"), ..t },
                _ => t,
            }
        })
        .collect()
}
