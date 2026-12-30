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

use crate::picture_axes::{Detection, DETECTION_AT};
use crate::data_area::DataArea;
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
pub(crate) struct TextLine {
    pub(crate) text: String,
    pub(crate) r#box: IBox,
    pub(crate) size: f64,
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
pub(crate) fn lines_of(pieces: Vec<TextLine>) -> Vec<TextLine> {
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

/// Words on one row this many text heights apart are one name, where only paper lies between them.
const WIDE_SPACE: f64 = 2.5;

/// The pieces of one name with a wide space in it, joined: between two entries stands a sample, and here only paper.
fn join_wide_spaces(mut lines: Vec<TextLine>, bare: impl Fn(&IBox) -> bool) -> Vec<TextLine> {
    let mut i = 0;
    while i < lines.len() {
        let a = lines[i].r#box;
        let next = (0..lines.len()).find(|&k| {
            let b = lines[k].r#box;
            let (low, tall) = (js::min(a.y1 - a.y0, b.y1 - b.y0), js::max(a.y1 - a.y0, b.y1 - b.y0));
            let one_row = js::min(a.y1, b.y1) - js::max(a.y0, b.y0) >= 0.5 * low;
            k != i && one_row && low >= 0.6 * tall && b.x0 > a.x1 && b.x0 - a.x1 <= WIDE_SPACE * tall && bare(&IBox { x0: a.x1 + 2.0, x1: b.x0 - 2.0, y0: js::min(a.y0, b.y0), y1: js::max(a.y1, b.y1) })
        });
        let Some(k) = next else {
            i += 1;
            continue;
        };
        let b = lines.remove(k);
        i -= usize::from(k < i);
        let l = &mut lines[i];
        l.text = format!("{} {}", l.text, b.text);
        l.r#box = IBox { x0: a.x0, x1: b.r#box.x1, y0: js::min(a.y0, b.r#box.y0), y1: js::max(a.y1, b.r#box.y1) };
    }
    lines
}

/// The legend of a picture, inside `bx`: the words joined into lines, a sample strip just left of each, or right of
/// them where the samples stand there.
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
    let all = join_wide_spaces(all, |b| b.x1 < b.x0 || ink_rows(b) == 0.0);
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
    // past the longest of the names that begin where this one does, or end there
    let right_strip_of = |l: &TextLine| {
        let h = l.r#box.y1 - l.r#box.y0;
        let column = lines.iter().filter(|o| (o.r#box.x0 - l.r#box.x0).abs() <= h || (o.r#box.x1 - l.r#box.x1).abs() <= h);
        let end = js::max_of(column.map(|o| o.r#box.x1).collect::<Vec<_>>());
        IBox { x0: js::min((end + 0.5 * h).floor(), wf - 1.0), x1: js::min(js::min(bx.x1.ceil(), (end + 4.0 * h).ceil()), wf - 1.0), ..strip_of(l) }
    };
    let ink_in = |b: &IBox| if b.x1 > b.x0 { fill_of(rgba, width, height, b).or_else(|| sample_ink(rgba, width, height, b)) } else { None };
    let with_ink = |strip: &dyn Fn(&TextLine) -> IBox| lines.iter().filter(|l| ink_in(&strip(l)).is_some()).count();
    // the usual side, unless it is empty at every name
    let on_the_right = !lines.is_empty() && with_ink(&strip_of) == 0 && with_ink(&right_strip_of) * 2 > lines.len();
    let mut out = Vec::new();
    for l in &lines {
        let strip = if on_the_right { right_strip_of(l) } else { strip_of(l) };
        let colour = fill_of(rgba, width, height, &strip).or_else(|| sample_ink(rgba, width, height, &strip));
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

/// The color a sample is filled with: the flat color there is most of, or what its outline holds where that color is the
/// outline's own.
fn fill_of(rgba: &[u8], width: usize, height: usize, b: &IBox) -> Option<Rgb> {
    let flat = swatch_fill(rgba, width, height, b);
    let outline = |c: &Rgb| c.iter().all(|v| *v <= 45.0);
    if flat.as_ref().is_some_and(|c| !outline(c)) {
        return flat;
    }
    framed_fill(rgba, width, height, b).or(flat)
}

/// The color inside a sample that is a frame closed all round, where that is one color and not the paper's. In a compressed
/// picture a fill is not flat, and in a small one hardly any of it is left, while the outline is as black as ever.
pub fn framed_fill(rgba: &[u8], width: usize, height: usize, b: &IBox) -> Option<Rgb> {
    let (x0, y0) = (b.x0.max(0.0).floor() as usize, b.y0.max(0.0).floor() as usize);
    let (x1, y1) = ((b.x1.ceil().max(0.0) as usize).min(width.checked_sub(1)?), (b.y1.ceil().max(0.0) as usize).min(height.checked_sub(1)?));
    let at = |x: usize, y: usize| -> Rgb { std::array::from_fn(|k| f64::from(rgba[(y * width + x) * 4 + k])) };
    if x1 < x0 + 4 || y1 < y0 + 4 {
        return None;
    }
    let far = |p: &Rgb, q: &Rgb| js::max_of([(p[0] - q[0]).abs(), (p[1] - q[1]).abs(), (p[2] - q[2]).abs()]);
    // the outline is the darkest there is: a dark fill is still lighter
    let ink = (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))).map(|(x, y)| at(x, y)).min_by(|p, q| p.iter().sum::<f64>().total_cmp(&q.iter().sum()))?;
    let dark = |x: usize, y: usize| far(&at(x, y), &ink) <= 45.0;
    let (rows, columns) = (|y: usize| (x0..=x1).filter(|&x| dark(x, y)).count(), |x: usize| (y0..=y1).filter(|&y| dark(x, y)).count());
    // the outline's sides: the first and the last row and column that are dark for most of the frame's length
    let long = (y0..=y1).map(rows).max()?;
    let tall = (x0..=x1).map(columns).max()?;
    if long < 5 || tall < 4 {
        return None;
    }
    let sides = |mut of: Vec<usize>| (of.len() >= 2).then(|| (of.remove(0), of.pop().unwrap_or(0)));
    let (top, bottom) = sides((y0..=y1).filter(|&y| rows(y) * 10 >= long * 9).collect())?;
    let (left, right) = sides((x0..=x1).filter(|&x| columns(x) * 10 >= tall * 9).collect())?;
    // a frame, and not a filled dark sample or a line with a marker on it
    if long > right - left + 3 || tall > bottom - top + 3 || long * 10 < (right - left + 1) * 9 || tall * 10 < (bottom - top + 1) * 9 {
        return None;
    }
    let inside: Vec<Rgb> = (top + 1..bottom).flat_map(|y| (left + 1..right).map(move |x| (x, y))).filter(|&(x, y)| !dark(x, y)).map(|(x, y)| at(x, y)).collect();
    if inside.len() < 4 || inside.len() * 4 < (bottom - top - 1) * (right - left - 1) {
        return None;
    }
    let middle: Rgb = std::array::from_fn(|k| {
        let mut v: Vec<f64> = inside.iter().map(|p| p[k]).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    });
    let even = inside.iter().filter(|p| far(p, &middle) <= 25.0).count() * 4 >= inside.len() * 3;
    // strokes close together are gray in a small picture: only a hue is sure to be a fill
    let hue = js::max_of(middle) - middle.iter().copied().fold(f64::INFINITY, f64::min) >= 12.0;
    (even && hue && far(&middle, &paper_colour(rgba, width, height)) > 8.0).then_some(middle)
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

/// The legend's samples among what the detector saw: those it is certain of, and those it is less certain of in one row or
/// column with them, of their size and with a name beside. A sign within a name ("+ IgE") is sometimes seen as one too.
pub fn sample_boxes(parts: &[Detection]) -> Vec<IBox> {
    let of = |cls: &'static str, at: f64| parts.iter().filter(move |d| d.cls == cls && d.score >= at);
    let in_name = |s: &Detection| of("legend_label", DETECTION_AT).any(|l| l.score > s.score && holds(&l.r#box, &s.r#box));
    let mut all: Vec<IBox> = of("legend_marker", SAMPLE_AT).filter(|s| !in_name(s)).map(|d| d.r#box).collect();
    let certain = all.clone();
    let like = |a: f64, b: f64| (a - b).abs() <= 0.2 * js::max(a, b);
    let one_of_them = |s: &IBox| {
        certain.iter().any(|c| {
            let (h, w) = (c.y1 - c.y0, c.x1 - c.x0);
            let in_line = ((s.y0 + s.y1) - (c.y0 + c.y1)).abs() <= 0.5 * h || ((s.x0 + s.x1) - (c.x0 + c.x1)).abs() <= 0.5 * w;
            like(s.y1 - s.y0, h) && like(s.x1 - s.x0, w) && in_line
        })
    };
    let named = |s: &IBox| parts.iter().any(|d| is_print(d) && d.score >= DETECTION_AT && beside_sample(&d.r#box, s));
    for d in parts.iter().filter(|d| matches!(d.cls.as_str(), "legend_marker" | "bar") && d.score >= LIKELY_AT) {
        let b = d.r#box;
        if certain.len() > 1 && one_of_them(&b) && named(&b) && !in_name(d) && !all.iter().any(|o| holds(o, &b) || holds(&b, o)) {
            all.push(b);
        }
    }
    all
}

/// Print that can be a name: names in a row under a plot look like the numbers of its axis, and are often called that.
fn is_print(d: &Detection) -> bool {
    matches!(d.cls.as_str(), "legend_label" | "x_tick_label" | "y_tick_label" | "key_tick_label")
}

/// A name stands right of its sample, on its row.
fn beside_sample(b: &IBox, s: &IBox) -> bool {
    let (h, off_row) = (b.y1 - b.y0, ((b.y0 + b.y1) - (s.y0 + s.y1)).abs() / 2.0);
    off_row <= 0.35 * h && b.x0 - s.x1 >= -0.25 * h && b.x0 - s.x1 <= 1.5 * h
}

/// Print this certain, whatever the detector takes it for, is a name where it stands right beside a sample.
const BESIDE_A_SAMPLE_AT: f64 = 0.25;

/// The boxes of the legend's names: those the detector is certain of, and beside each sample left without one the print
/// that stands there.
fn name_boxes(parts: &[Detection], samples: &[IBox]) -> Vec<IBox> {
    let mut names: Vec<IBox> = Vec::new();
    // a name seen twice is one
    let known = |names: &[IBox], b: &IBox| names.iter().any(|n| holds(n, b) || holds(b, n));
    for d in parts.iter().filter(|d| d.cls == "legend_label" && d.score >= DETECTION_AT) {
        if !known(&names, &d.r#box) {
            names.push(d.r#box);
        }
    }
    let own = pair_off(&names, samples);
    let mut others: Vec<&Detection> = parts.iter().filter(|d| is_print(d) && d.score >= BESIDE_A_SAMPLE_AT).collect();
    js::sort_by(&mut others, |a, b| b.score - a.score);
    for (_, s) in samples.iter().enumerate().filter(|(k, _)| !own.contains(&Some(*k))) {
        let alone = |b: &IBox| !samples.iter().any(|o| holds(b, o));
        if let Some(d) = others.iter().find(|d| beside_sample(&d.r#box, s) && alone(&d.r#box) && !known(&names, &d.r#box)) {
            names.push(d.r#box);
        }
    }
    names
}

fn holds(b: &IBox, middle_of: &IBox) -> bool {
    let (x, y) = ((middle_of.x0 + middle_of.x1) / 2.0, (middle_of.y0 + middle_of.y1) / 2.0);
    x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1
}

/// The boxes of the names in a legend, each with its sample's, as the detector saw them. A sample it missed is looked
/// for where the others stand from their names; a name with only paper there is the legend's title. None unless every
/// sample has a name: then one was missed, and the legend is to be read as a whole.
pub fn legend_pairs(parts: &[Detection], legend: &IBox, rgba: &[u8], width: usize, height: usize) -> Option<Vec<(IBox, IBox)>> {
    let samples: Vec<IBox> = sample_boxes(parts).into_iter().filter(|s| holds(legend, s)).collect();
    let names: Vec<IBox> = name_boxes(parts, &samples).into_iter().filter(|n| holds(legend, n)).collect();
    let own = pair_off(&names, &samples);
    if samples.is_empty() || own.iter().flatten().count() < samples.len() {
        return None;
    }
    // where a name was taken that the detector is not certain of, others it is as uncertain of are entries as well
    let certain = |n: &IBox| parts.iter().any(|d| d.cls == "legend_label" && d.score >= DETECTION_AT && d.r#box == *n);
    let left_over = |d: &Detection| d.cls == "legend_label" && d.score >= BESIDE_A_SAMPLE_AT && holds(legend, &d.r#box) && !names.iter().any(|n| holds(n, &d.r#box) || holds(&d.r#box, n));
    if !names.iter().all(certain) && parts.iter().any(left_over) {
        return None;
    }
    let of = |edge: fn(&IBox, &IBox) -> f64| {
        let mut all: Vec<f64> = names.iter().zip(&own).filter_map(|(n, k)| Some(edge(n, &samples[(*k)?]))).collect();
        all.sort_by(f64::total_cmp);
        all[all.len() / 2]
    };
    let (left, wide, tall) = (of(|n, s| s.x0 - n.x0), of(|_, s| s.x1 - s.x0), of(|_, s| s.y1 - s.y0));
    let expected = |n: &IBox| {
        let (x0, y0) = (n.x0 + left, (n.y0 + n.y1 - tall) / 2.0);
        let b = IBox { x0: js::max(0.0, x0), y0: js::max(0.0, y0), x1: js::min(width as f64 - 1.0, x0 + wide), y1: js::min(height as f64 - 1.0, y0 + tall) };
        (b.x1 > b.x0 && b.y1 > b.y0 && sample_ink(rgba, width, height, &b).is_some()).then_some(b)
    };
    let mut pairs: Vec<(IBox, IBox)> = names.iter().zip(&own).filter_map(|(n, k)| Some((*n, k.map_or_else(|| expected(n), |k| Some(samples[k]))?))).collect();
    js::sort_by(&mut pairs, |a, b| {
        let same_row = holds(&IBox { x0: f64::NEG_INFINITY, x1: f64::INFINITY, ..a.0 }, &b.0);
        if same_row { a.0.x0 - b.0.x0 } else { a.0.y0 - b.0.y0 }
    });
    Some(pairs)
}

/// Is there print in the legend beside these names and samples? Then the detector has missed an entry.
pub fn more_in_legend(pairs: &[(IBox, IBox)], legend: &IBox, rgba: &[u8], width: usize, height: usize) -> bool {
    let paper = paper_colour(rgba, width, height);
    let tall = pairs.iter().map(|(n, _)| n.y1 - n.y0).fold(0.0, js::max);
    // the frame of the legend is no print
    let (x0, y0) = ((legend.x0 + 4.0).max(0.0) as usize, (legend.y0 + 4.0).max(0.0) as usize);
    let (x1, y1) = (((legend.x1 - 4.0).max(0.0) as usize).min(width), ((legend.y1 - 4.0).max(0.0) as usize).min(height));
    let held = |x: f64, y: f64| pairs.iter().flat_map(|(n, s)| [n, s]).any(|b| x >= b.x0 - 5.0 && x <= b.x1 + 5.0 && y >= b.y0 - 4.0 && y <= b.y1 + 4.0);
    let print = |x: usize, y: usize| (0..3).any(|k| (f64::from(rgba[(y * width + x) * 4 + k]) - paper[k]).abs() > 80.0) && !held(x as f64, y as f64);
    // so many columns with print in one row of names
    pairs.iter().map(|p| (p.0.y0, p.0.y1)).any(|(top, bottom)| {
        let rows = (top.max(0.0) as usize).max(y0)..(bottom.ceil().max(0.0) as usize).min(y1);
        (x0..x1).filter(|x| rows.clone().any(|y| print(*x, y))).count() as f64 > 2.0 * tall
    })
}

/// A frame this certain is the legend's where the names seen for certain all lie in it.
const LIKELY_AT: f64 = 0.2;

/// The detector's frame of the legend, grown where its own names and samples stick out of it: to each name with its
/// sample that it holds a part of, and to those that stand in line with one, a row or so away, or in rows of the same kind. Where only names were
/// certain, the likeliest frame that holds them all.
pub fn whole_legend(parts: &[Detection], found: DataArea) -> DataArea {
    let samples = sample_boxes(parts);
    let names = name_boxes(parts, &samples);
    let mut entries: Vec<(IBox, IBox)> = names.iter().zip(pair_off(&names, &samples)).filter_map(|(n, k)| Some((*n, samples[k?]))).collect();
    // a sample further off than this is another's
    entries.retain(|(n, s)| js::max(n.x0 - s.x1, s.x0 - n.x1) <= 4.0 * (n.y1 - n.y0));
    let mut area = IBox { x0: found.x, y0: found.y, x1: found.x + found.width, y1: found.y + found.height };
    let frames = || parts.iter().filter(|d| d.cls == "legend_area");
    if !frames().any(|d| d.score >= DETECTION_AT) {
        let mut likely: Vec<&Detection> = frames().filter(|d| d.score >= LIKELY_AT && names.iter().all(|n| inside(n, &d.r#box))).collect();
        js::sort_by(&mut likely, |a, b| b.score - a.score);
        area = likely.first().map_or(area, |d| d.r#box);
    }
    let mut held: Vec<(IBox, IBox)> = Vec::new();
    while let Some(k) = entries.iter().position(|(n, s)| {
        let h = n.y1 - n.y0;
        let in_line = |o: &(IBox, IBox)| {
            let apart = js::max(o.0.y0 - n.y1, n.y0 - o.0.y1);
            let in_column = apart <= 1.5 * h && ((o.0.x0 - n.x0).abs() <= 0.5 * h || (o.0.x1 - n.x1).abs() <= 0.5 * h) && (o.1.x0 - s.x0).abs() <= h;
            // names set in rows, each row centered: their samples are of one size, and stand as near their names
            let like = |a: f64, b: f64| (a - b).abs() <= 0.2 * js::max(a, b);
            let one_kind = like(o.1.x1 - o.1.x0, s.x1 - s.x0) && like(o.1.y1 - o.1.y0, s.y1 - s.y0) && ((n.x0 - s.x1) - (o.0.x0 - o.1.x1)).abs() <= 0.5 * h;
            in_column || (one_kind && apart <= 2.0 * h && (apart > 0.0 || js::max(o.1.x0 - n.x1, s.x0 - o.0.x1) <= 6.0 * h))
        };
        holds(&area, n) || holds(&area, s) || held.iter().any(in_line)
    }) {
        let e = entries.remove(k);
        held.push(e);
        for b in [e.0, e.1] {
            area = IBox { x0: js::min(area.x0, b.x0), y0: js::min(area.y0, b.y0), x1: js::max(area.x1, b.x1), y1: js::max(area.y1, b.y1) };
        }
    }
    DataArea { x: area.x0, y: area.y0, width: area.x1 - area.x0, height: area.y1 - area.y0 }
}

/// The words of one name, on one line or more.
pub fn name_of(words: &[OcrWord]) -> String {
    let pieces = words.iter().map(|w| TextLine { text: w.text.clone(), r#box: w.bbox, size: w.bbox.y1 - w.bbox.y0 }).collect();
    lines_of(pieces).iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// An entry whose name and sample are known by their boxes: the sample's color and kind, off the picture.
pub fn entry_of(name: String, text_box: IBox, sample: IBox, rgba: &[u8], width: usize, height: usize) -> LegendEntry {
    let strip = IBox {
        x0: js::max(sample.x0.floor(), 0.0),
        y0: js::max(sample.y0.floor(), 0.0),
        x1: js::min(sample.x1.ceil(), width as f64 - 1.0),
        y1: js::min(sample.y1.ceil(), height as f64 - 1.0),
    };
    let colour = fill_of(rgba, width, height, &strip).or_else(|| sample_ink(rgba, width, height, &strip));
    let kind = colour.and_then(|c| sample_kind(rgba, width, &strip, c, text_box.y1 - text_box.y0));
    LegendEntry { name, colour, sample: kind.map(|k| k.0), text_box, sample_box: Some(kind.map_or(strip, |k| k.1)) }
}

/// Two colors further apart than this in one channel are two inks.
const ANOTHER_INK: f64 = 60.0;

fn apart(a: &Rgb, b: &Rgb) -> bool {
    a.iter().zip(b).any(|(p, q)| (p - q).abs() > ANOTHER_INK)
}

/// The other ink of a sample drawn in two, a line in one and its marker in another. An edge is no ink: it lies between
/// the first ink and the paper.
fn second_ink(rgba: &[u8], width: usize, height: usize, b: &IBox, first: &Rgb) -> Option<(Rgb, SampleKind, IBox)> {
    let to_paper: Rgb = std::array::from_fn(|k| 255.0 - first[k]);
    let long = to_paper.iter().map(|v| v * v).sum::<f64>().max(1.0);
    let mut inked: Vec<usize> = Vec::new();
    let mut off: Vec<(f64, Rgb, [usize; 2])> = Vec::new();
    for y in b.y0.max(0.0) as usize..=(b.y1.max(0.0) as usize).min(height - 1) {
        for x in b.x0.max(0.0) as usize..=(b.x1.max(0.0) as usize).min(width - 1) {
            let i = (y * width + x) * 4;
            let p: Rgb = std::array::from_fn(|k| rgba[i + k] as f64);
            if p.iter().all(|v| *v > 225.0) {
                continue;
            }
            inked.push(x);
            let along = (0..3).map(|k| (p[k] - first[k]) * to_paper[k]).sum::<f64>() / long;
            let away = (0..3).map(|k| (p[k] - first[k] - along * to_paper[k]).powi(2)).sum::<f64>().sqrt();
            if away > ANOTHER_INK / 2.0 {
                off.push((away, p, [x, y]));
            }
        }
    }
    if off.len() < 6 || off.len() * 10 < inked.len() {
        return None;
    }
    // the purest half of it: the rest is blended with what it touches
    off.sort_by(|a, b| b.0.total_cmp(&a.0));
    off.truncate(off.len().div_ceil(2));
    let middle = |k: usize| {
        let mut v: Vec<f64> = off.iter().map(|o| o.1[k]).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let color = [middle(0), middle(1), middle(2)];
    if !apart(&color, first) {
        return None;
    }
    // a line runs the length of its sample, a marker stands in it
    let reach = |k: usize| (off.iter().map(|o| o.2[k]).min().unwrap_or(0) as f64, off.iter().map(|o| o.2[k]).max().unwrap_or(0) as f64);
    let ((x0, x1), (y0, y1)) = (reach(0), reach(1));
    let whole = (inked.iter().max()? - inked.iter().min()? + 1) as f64;
    if x1 - x0 + 1.0 >= 0.7 * whole && x1 - x0 >= 1.5 * (y1 - y0) {
        return Some((color, SampleKind::Line, *b));
    }
    Some((color, SampleKind::Marker, IBox { x0: x0 - 1.0, y0: y0 - 1.0, x1: x1 + 1.0, y1: y1 + 1.0 }))
}

/// An entry's color is the one that tells it from the others. Where several are read in one color and their samples
/// hold a second, the lines all black with a marker of its own color each, or the markers all black on colored lines,
/// the second is theirs, if it divides them.
pub fn tell_apart_by_second_ink(entries: &mut [LegendEntry], rgba: &[u8], width: usize, height: usize) {
    let shared = |e: &LegendEntry, all: &[LegendEntry]| {
        e.colour.is_some_and(|c| all.iter().filter(|o| o.colour.is_some_and(|d| !apart(&c, &d))).count() > 1)
    };
    let second: Vec<_> = entries
        .iter()
        .map(|e| {
            let (b, t) = (e.sample_box?, &e.text_box);
            // a marker's box leaves out the line it stands on, which reaches as far to its other side as to its name
            let beside = if b.x1 <= t.x0 { t.x0 - b.x1 } else { b.x0 - t.x1 }.max(0.0);
            let whole = if e.sample == Some(SampleKind::Marker) { IBox { x0: b.x0 - beside + 1.0, x1: b.x1 + beside - 1.0, ..b } } else { b };
            second_ink(rgba, width, height, &whole, &e.colour?).filter(|_| shared(e, entries))
        })
        .collect();
    let found: Vec<Rgb> = second.iter().flatten().map(|s| s.0).collect();
    if !found.iter().any(|c| apart(c, &found[0])) {
        return;
    }
    for (e, second) in entries.iter_mut().zip(second) {
        if let Some((color, kind, b)) = second {
            (e.colour, e.sample, e.sample_box) = (Some(color), Some(kind), Some(b));
        }
    }
}

/// Each entry's own sample. None when an entry has none.
pub fn legend_samples(entries: &[LegendEntry], parts: &[Detection], legend: &IBox, rgba: &[u8], width: usize, height: usize) -> Option<Vec<IBox>> {
    if let Some(pairs) = legend_pairs(parts, legend, rgba, width, height) {
        let own: Option<Vec<IBox>> = entries.iter().map(|e| pairs.iter().find(|p| p.0 == e.text_box).map(|p| p.1)).collect();
        if own.is_some() {
            return own;
        }
    }
    let samples = sample_boxes(parts);
    let names: Vec<IBox> = entries.iter().map(|e| e.text_box).collect();
    pair_off(&names, &samples).into_iter().map(|k| k.map(|k| samples[k])).collect()
}

/// Which sample is each name's: on its row, the nearest beside it, no sample twice.
fn pair_off(names: &[IBox], samples: &[IBox]) -> Vec<Option<usize>> {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, t) in names.iter().enumerate() {
        for (k, s) in samples.iter().enumerate() {
            let height = t.y1 - t.y0;
            let off_row = ((s.y0 + s.y1) / 2.0 - (t.y0 + t.y1) / 2.0).abs();
            if off_row > height {
                continue;
            }
            // left of its name, as nearly every legend has it (or under its first letter, read as one), before right
            // of it; and on its row: a sample a row away can stand a pixel nearer
            let gap = if (s.x0 + s.x1) / 2.0 < t.x0 + js::min(height, (t.x1 - t.x0) / 2.0) { (t.x0 - s.x1).abs() } else { 1e4 + (s.x0 - t.x1).abs() };
            pairs.push((gap + 5.0 * off_row, i, k));
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut own: Vec<Option<usize>> = vec![None; names.len()];
    for (_, i, k) in pairs {
        if own[i].is_none() && !own.contains(&Some(k)) {
            own[i] = Some(k);
        }
    }
    own
}

/// How sure the detector must be of a legend's sample: it stands beside a name that was read, which is evidence too.
const SAMPLE_AT: f64 = 0.4;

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
