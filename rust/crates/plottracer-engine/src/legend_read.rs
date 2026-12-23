//! Rust port of `engine/legendRead.ts`: the LEGEND read inside a box the user marked. One entry per legend line: its
//! text, and the color of the sample drawn just left of it (a swatch, a line, a marker).
//!
//! Two instruments, the same answer:
//! - a DRAWN figure: the page's own text pieces, and the drawn shape nearest left of each line of text, on its line;
//!   its color and its kind are the drawing's;
//! - a PICTURE: the text reader's words (with their boxes), and the sample's color in a strip just left of each line
//!   of text, the background left out. The kind of sample is measured off the pixels where it can be.
//!
//! Nothing is applied here.
//!
//! Deviation: a picture word counts as a name when it holds a letter or a digit. The TypeScript tests `\p{L}\p{N}`;
//! this uses `char::is_alphabetic || char::is_numeric`, which agrees on every letter and number and also accepts the
//! few marks and symbols with the Other_Alphabetic property (combining vowel signs, circled letters).

use crate::drawing_placement::PlacedText;
use plottracer_core::algorithms::find_lines::from_drawing::PlacedDrawing;
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::model::math_functions::js::trim;
use std::collections::HashMap;

pub type Rgb = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleKind {
    Swatch,
    Line,
    Marker,
}

impl SampleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SampleKind::Swatch => "swatch",
            SampleKind::Line => "line",
            SampleKind::Marker => "marker",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegendEntry {
    pub name: String,
    /// The sample's color, 0-255, or None when none was found beside the text.
    pub colour: Option<Rgb>,
    /// What the sample is, when the drawing or the pixels say.
    pub sample: Option<SampleKind>,
    pub text_box: IBox,
    /// Where the sample is: the drawn shape, or on a picture the strip just left of the text (or the marker's own
    /// box). Its line style is measured there.
    pub sample_box: Option<IBox>,
}

/// A word the text reader found, in the picture's pixels.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OcrWord {
    pub text: String,
    pub bbox: IBox,
}

#[derive(Clone, Debug)]
struct TextLine {
    text: String,
    r#box: IBox,
    size: f64,
}

fn inside(b: &IBox, r: &IBox) -> bool {
    b.x0 >= r.x0 && b.y0 >= r.y0 && b.x1 <= r.x1 && b.y1 <= r.y1
}

/// `a || b` on comparator results: the second decides where the first is 0 or NaN.
fn or_else(a: f64, b: f64) -> f64 {
    if a != 0.0 && !a.is_nan() { a } else { b }
}

/// Text pieces joined into the legend's lines of text: pieces that overlap in height and follow each other closely;
/// a wider gap starts another entry (a legend set in columns). Top to bottom, then left to right.
fn lines_of(pieces: Vec<TextLine>) -> Vec<TextLine> {
    let mut sorted: Vec<TextLine> = pieces.into_iter().filter(|p| !trim(&p.text).is_empty()).collect();
    js::sort_by(&mut sorted, |a, b| or_else(a.r#box.y0 - b.r#box.y0, a.r#box.x0 - b.r#box.x0));
    let mut lines: Vec<TextLine> = Vec::new();
    for p in sorted {
        let found = lines.iter_mut().find(|l| {
            let overlap = js::min(l.r#box.y1, p.r#box.y1) - js::max(l.r#box.y0, p.r#box.y0);
            let gap = p.r#box.x0 - l.r#box.x1;
            overlap >= 0.5 * js::min(l.r#box.y1 - l.r#box.y0, p.r#box.y1 - p.r#box.y0) && gap > -0.5 * p.size && gap < 1.0 * p.size
        });
        match found {
            None => lines.push(TextLine { text: trim(&p.text).to_string(), r#box: p.r#box, size: p.size }),
            Some(line) => {
                let gap = p.r#box.x0 - line.r#box.x1;
                if gap > 0.15 * p.size {
                    line.text.push(' ');
                }
                line.text.push_str(trim(&p.text));
                line.r#box = IBox {
                    x0: js::min(line.r#box.x0, p.r#box.x0),
                    y0: js::min(line.r#box.y0, p.r#box.y0),
                    x1: js::max(line.r#box.x1, p.r#box.x1),
                    y1: js::max(line.r#box.y1, p.r#box.y1),
                };
            }
        }
    }
    js::sort_by(&mut lines, |a, b| or_else(a.r#box.y0 - b.r#box.y0, a.r#box.x0 - b.r#box.x0));
    lines
}

/// The legend of a drawn figure, inside `bx`: each line of text with the drawn shape nearest left of it, on its line.
pub fn read_legend_from_drawing(d: &PlacedDrawing, text: &[PlacedText], bx: &IBox) -> Vec<LegendEntry> {
    let lines = lines_of(text.iter().filter(|t| inside(&t.r#box, bx)).map(|t| TextLine { text: t.str.clone(), r#box: t.r#box, size: t.size }).collect());
    let mut out = Vec::new();
    for l in &lines {
        let h = l.size;
        // (gap, colour, sample, box)
        let mut best: Option<(f64, Rgb, SampleKind, IBox)> = None;
        for s in &d.shapes {
            for sp in &s.subs {
                if sp.len() < 2 {
                    continue;
                }
                let b = IBox {
                    x0: js::min_of(sp.iter().map(|p| p[0])),
                    y0: js::min_of(sp.iter().map(|p| p[1])),
                    x1: js::max_of(sp.iter().map(|p| p[0])),
                    y1: js::max_of(sp.iter().map(|p| p[1])),
                };
                if !inside(&b, bx) {
                    continue;
                }
                let (w, ht) = (b.x1 - b.x0, b.y1 - b.y0);
                // the legend's frame, or something else
                if w > 6.0 * h || ht > 2.0 * h {
                    continue;
                }
                let cy = (b.y0 + b.y1) / 2.0;
                if cy < l.r#box.y0 - 0.3 * h || cy > l.r#box.y1 + 0.3 * h {
                    continue;
                }
                let gap = l.r#box.x0 - b.x1;
                if gap < -0.5 || gap > 3.0 * h {
                    continue;
                }
                let last = sp[sp.len() - 1];
                let closed = js::hypot2(sp[0][0] - last[0], sp[0][1] - last[1]) < 0.05 * h;
                let sample = if s.filled && closed {
                    Some(if w >= 1.5 * h { SampleKind::Swatch } else { SampleKind::Marker })
                } else if s.stroked && !closed {
                    Some(SampleKind::Line)
                } else if s.stroked {
                    Some(SampleKind::Marker)
                } else {
                    None
                };
                let Some(sample) = sample else { continue };
                let colour = if s.filled && closed { s.fill } else { s.stroke };
                // a line sample wins over a marker drawn on it, as the series is the line
                let better = match &best {
                    None => true,
                    Some((bg, _, bs, _)) => {
                        (sample == SampleKind::Line && *bs == SampleKind::Marker) || (!(*bs == SampleKind::Line && sample == SampleKind::Marker) && gap < *bg)
                    }
                };
                if better {
                    best = Some((gap, colour, sample, b));
                }
            }
        }
        if let Some((_, colour, sample, b)) = best {
            out.push(LegendEntry { name: l.text.clone(), colour: Some(colour), sample: Some(sample), text_box: l.r#box, sample_box: Some(b) });
        }
    }
    out
}

/// The RGB at `i`, or None where the TypeScript would read past the array (undefined, NaN in every comparison).
fn rgb_at(rgba: &[u8], i: i64) -> Option<[f64; 3]> {
    if i < 0 || i as usize + 2 >= rgba.len() {
        return None;
    }
    let i = i as usize;
    Some([rgba[i] as f64, rgba[i + 1] as f64, rgba[i + 2] as f64])
}

/// The legend of a picture, inside `bx`: the words joined into lines, a sample strip just left of each.
pub fn read_legend_from_pixels(words: &[OcrWord], rgba: &[u8], width: usize, height: usize, bx: &IBox) -> Vec<LegendEntry> {
    let (wf, hf) = (width as f64, height as f64);
    // a "word" with no letter or digit is a sample read as text ("=", "-"), not a name
    let all = lines_of(
        words
            .iter()
            .filter(|w| inside(&w.bbox, bx) && w.text.chars().any(|c| c.is_alphabetic() || c.is_numeric()))
            .map(|w| TextLine { text: w.text.clone(), r#box: w.bbox, size: w.bbox.y1 - w.bbox.y0 })
            .collect(),
    );
    let strip_of = |l: &TextLine| {
        let h = l.r#box.y1 - l.r#box.y0;
        IBox {
            x0: js::max(bx.x0.floor(), (l.r#box.x0 - 4.0 * h).floor()),
            // well short of the text: a read word's box starts a pixel or two right of its first glyph
            x1: js::min((l.r#box.x0 - 0.5 * h).ceil(), wf - 1.0),
            y0: js::max(l.r#box.y0.floor(), 0.0),
            y1: js::min(l.r#box.y1.ceil(), hf - 1.0),
        }
    };
    // a word read INSIDE another entry's sample strip, on its row, whose ink is a thin band, is that sample (letters
    // fill their box's height); or whose ink is that sample's own color, where the sample is not drawn in the names'
    // ink (a marker on a sample line read as a character)
    let paper = paper_colour(rgba, width, height);
    let ink_rows = |b: &IBox| -> f64 {
        let mut n = 0.0;
        let (ylo, yhi) = (js::max(0.0, b.y0.floor()), js::min(hf - 1.0, b.y1.ceil()));
        let (xlo, xhi) = (js::max(0.0, b.x0.floor()), js::min(wf - 1.0, b.x1.ceil()));
        let mut y = ylo;
        while y <= yhi {
            let mut x = xlo;
            while x <= xhi {
                let i = ((y * wf + x) * 4.0) as usize;
                let d = js::max_of([(rgba[i] as f64 - paper[0]).abs(), (rgba[i + 1] as f64 - paper[1]).abs(), (rgba[i + 2] as f64 - paper[2]).abs()]);
                if d > 80.0 {
                    n += 1.0;
                    break;
                }
                x += 1.0;
            }
            y += 1.0;
        }
        n
    };
    let near = |a: Option<Rgb>, b: Option<Rgb>| match (a, b) {
        (Some(a), Some(b)) => js::max_of([(a[0] - b[0]).abs(), (a[1] - b[1]).abs(), (a[2] - b[2]).abs()]) <= 60.0,
        _ => false,
    };
    let lines: Vec<&TextLine> = all
        .iter()
        .enumerate()
        .filter(|(li, l)| {
            !all.iter().enumerate().any(|(oi, o)| {
                if oi == *li {
                    return false;
                }
                let st = strip_of(o);
                let cy = (l.r#box.y0 + l.r#box.y1) / 2.0;
                let in_strip = l.r#box.x0 >= st.x0 - 1.0 && l.r#box.x1 <= o.r#box.x0 && cy >= o.r#box.y0 && cy <= o.r#box.y1;
                if !in_strip {
                    return false;
                }
                if ink_rows(&l.r#box) <= js::max(2.0, 0.5 * (l.r#box.y1 - l.r#box.y0)) {
                    return true;
                }
                let sample_ink_of = sample_ink(rgba, width, height, &st);
                near(sample_ink(rgba, width, height, &l.r#box), sample_ink_of) && !near(sample_ink_of, sample_ink(rgba, width, height, &o.r#box))
            })
        })
        .map(|(_, l)| l)
        .collect();
    let mut out = Vec::new();
    for l in lines {
        let strip = strip_of(l);
        let colour = swatch_fill(rgba, width, height, &strip).or_else(|| sample_ink(rgba, width, height, &strip));
        let kind = colour.and_then(|c| sample_kind(rgba, width, &strip, c, l.r#box.y1 - l.r#box.y0));
        out.push(LegendEntry {
            name: l.text.clone(),
            colour,
            sample: kind.map(|k| k.0),
            text_box: l.r#box,
            sample_box: Some(kind.map_or(strip, |k| k.1)),
        });
    }
    out
}

/// What a sample on a picture is: its ink (within 60 of the sample's color) runs across the strip, at least 1.3
/// text heights, for a line, and stands within one text height each way for a marker, whose box is then the
/// marker's own. Anything between is not said.
fn sample_kind(rgba: &[u8], width: usize, strip: &IBox, colour: Rgb, text_height: f64) -> Option<(SampleKind, IBox)> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut y = strip.y0;
    while y <= strip.y1 {
        let mut x = strip.x0;
        while x <= strip.x1 {
            let i = ((y * width as f64 + x) * 4.0) as i64;
            // past the array the TypeScript compares NaN, which is never "too far", so the pixel counts
            let far = rgb_at(rgba, i).is_some_and(|p| js::max_of([(p[0] - colour[0]).abs(), (p[1] - colour[1]).abs(), (p[2] - colour[2]).abs()]) > 60.0);
            if !far {
                x0 = js::min(x0, x);
                x1 = js::max(x1, x);
                y0 = js::min(y0, y);
                y1 = js::max(y1, y);
            }
            x += 1.0;
        }
        y += 1.0;
    }
    if x1 < x0 {
        return None;
    }
    let across = x1 - x0 + 1.0;
    let tall = y1 - y0 + 1.0;
    if across >= 1.3 * text_height {
        return Some((SampleKind::Line, *strip));
    }
    if across <= text_height && tall <= text_height {
        return Some((SampleKind::Marker, IBox { x0: x0 - 1.0, y0: y0 - 1.0, x1: x1 + 1.0, y1: y1 + 1.0 }));
    }
    None
}

/// A filled swatch's color: its FILL, not its outline. The flat color (each channel within 12) with the most
/// INTERIOR pixels (all four neighbors the same color) is the sample's, where it is an area: at least 4 interior
/// pixels and a quarter of its own. A stroke (a sample line, an outline, the legend's frame) has almost no interior,
/// so strokes never compete with a fill. Nothing is measured against the text, so it holds at any scale.
pub fn swatch_fill(rgba: &[u8], width: usize, height: usize, b: &IBox) -> Option<Rgb> {
    let bx0 = js::max(0.0, b.x0.floor());
    let bx1 = js::min(width as f64 - 1.0, b.x1.ceil());
    let by0 = js::max(0.0, b.y0.floor());
    let by1 = js::min(height as f64 - 1.0, b.y1.ceil());
    let (w, h) = (bx1 - bx0 + 1.0, by1 - by0 + 1.0);
    if !(w > 0.0) || !(h > 0.0) {
        return None;
    }
    let (w, h, bx0, by0) = (w as usize, h as usize, bx0 as usize, by0 as usize);
    let mut key_at = vec![-1i64; w * h];
    // key -> (n, r, g, b)
    let mut buckets: HashMap<i64, (f64, f64, f64, f64)> = HashMap::new();
    for y in by0..by0 + h {
        for x in bx0..bx0 + w {
            let i = (y * width + x) * 4;
            let (r, g, bl) = (rgba[i] as i64, rgba[i + 1] as i64, rgba[i + 2] as i64);
            // the background, as sample_ink
            if r > 225 && g > 225 && bl > 225 {
                continue;
            }
            let key = (r / 12) * 65536 + (g / 12) * 256 + bl / 12;
            key_at[(y - by0) * w + (x - bx0)] = key;
            let k = buckets.entry(key).or_insert((0.0, 0.0, 0.0, 0.0));
            k.0 += 1.0;
            k.1 += r as f64;
            k.2 += g as f64;
            k.3 += bl as f64;
        }
    }
    // in first-seen order, as a Map iterates
    let mut interior: Vec<(i64, usize)> = Vec::new();
    let mut slot: HashMap<i64, usize> = HashMap::new();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let j = y * w + x;
            let key = key_at[j];
            if key >= 0 && key_at[j - 1] == key && key_at[j + 1] == key && key_at[j - w] == key && key_at[j + w] == key {
                let s = *slot.entry(key).or_insert_with(|| {
                    interior.push((key, 0));
                    interior.len() - 1
                });
                interior[s].1 += 1;
            }
        }
    }
    let (mut best_key, mut best_interior) = (-1i64, 0usize);
    for &(key, n) in &interior {
        if n > best_interior {
            best_interior = n;
            best_key = key;
        }
    }
    let best = buckets.get(&best_key)?;
    if (best_interior as f64) < js::max(4.0, 0.25 * best.0) {
        return None;
    }
    Some([js::round(best.1 / best.0), js::round(best.2 / best.0), js::round(best.3 / best.0)])
}

/// A legend sample's ink: its strongest pixels, the 15% furthest from the paper, averaged; None with too few to say.
/// Not the commonest color: on a thin or dotted sample line that is the gray of the anti-aliased edge, not the ink.
pub fn sample_ink(rgba: &[u8], width: usize, height: usize, b: &IBox) -> Option<Rgb> {
    // (r, g, b, d)
    let mut px: Vec<(f64, f64, f64, f64)> = Vec::new();
    let (ylo, yhi) = (js::max(0.0, b.y0.floor()), js::min(height as f64 - 1.0, b.y1.ceil()));
    let (xlo, xhi) = (js::max(0.0, b.x0.floor()), js::min(width as f64 - 1.0, b.x1.ceil()));
    let mut y = ylo;
    while y <= yhi {
        let mut x = xlo;
        while x <= xhi {
            let i = (y as usize * width + x as usize) * 4;
            let (r, g, bl) = (rgba[i] as f64, rgba[i + 1] as f64, rgba[i + 2] as f64);
            if !(r > 225.0 && g > 225.0 && bl > 225.0) {
                px.push((r, g, bl, 765.0 - r - g - bl + (js::max_of([r, g, bl]) - js::min_of([r, g, bl])) * 2.0));
            }
            x += 1.0;
        }
        y += 1.0;
    }
    if px.len() < 6 {
        return None;
    }
    js::sort_by(&mut px, |p, q| q.3 - p.3);
    let n = std::cmp::max(3, (px.len() as f64 * 0.15).ceil() as usize);
    let top = &px[..n.min(px.len())];
    let mean = |f: fn(&(f64, f64, f64, f64)) -> f64| js::round(top.iter().fold(0.0, |s, p| s + f(p)) / top.len() as f64);
    Some([mean(|p| p.0), mean(|p| p.1), mean(|p| p.2)])
}

/// Before the text reader sees a legend on a picture: strongly COLORED pixels (a swatch, a colored sample line)
/// turned white, so they cannot be read as glyphs. Legend text is dark and unsaturated, and is kept. In place.
pub fn whiten_colour(rgba: &mut [u8]) {
    for p in rgba.chunks_exact_mut(4) {
        let (r, g, b) = (p[0], p[1], p[2]);
        if r.max(g).max(b) as i32 - r.min(g).min(b) as i32 > 60 {
            p[0] = 255;
            p[1] = 255;
            p[2] = 255;
        }
    }
}
