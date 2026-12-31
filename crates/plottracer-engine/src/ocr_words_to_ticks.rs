//! Rust port of `engine/ocrWordsToTicks.ts`: relating what was read to where the ticks are.
//!
//! The reader returns words with boxes in the straightened band's frame; each word is carried back to figure
//! pixels and filed under the category its ANCHOR lands in. The anchor is the corner nearest the axis line, not
//! the center: a rotated label extends away from its tick, and its center drifts further off the longer it is. A word
//! further along such a label is followed back along the text to where the labels end (3.8).

use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::model::math_functions::js::trim;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub confidence: f64,
    /// In the STRAIGHTENED image's frame, as the reader returned it.
    pub bbox: WordBox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Along {
    X,
    Y,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TickReading {
    pub category_index: usize,
    pub text: String,
    pub confidence: f64,
}

/// Which band `at` belongs to, reaching HALF A BAND past each end: the outermost labels overhang (a rotated one
/// leans past the end), as the dividers' own rule says the outermost bands extend. Bounded, though: a word might be
/// the axis title or a stray number, and forcing junk into category 0 is worse than dropping it.
fn band_for_anchor(at: f64, bands: &[(f64, f64)]) -> Option<usize> {
    if let Some(i) = bands.iter().position(|&(from, to)| at >= from && at <= to) {
        return Some(i);
    }
    let (first, last) = (bands.first()?, bands.last()?);
    if at < first.0 {
        return if first.0 - at <= (first.1 - first.0) / 2.0 { Some(0) } else { None };
    }
    if at - last.1 <= (last.1 - last.0) / 2.0 { Some(bands.len() - 1) } else { None }
}

/// A word filed under its category, with where it sits in the straightened frame.
#[derive(Clone, Debug)]
struct Placed {
    text: String,
    conf: f64,
    mid: f64,
    height: f64,
    left: f64,
}

/// The words of one label in reading order: down its lines, then across each line. Two words are on one line
/// when their middles are less than half a word's height apart (ordering by the top of each box read "3 Day").
fn in_reading_order(words: &[Placed]) -> Vec<Placed> {
    let mut by_mid = words.to_vec();
    js::sort_by(&mut by_mid, |a, b| a.mid - b.mid);
    let mut lines: Vec<Vec<Placed>> = Vec::new();
    for w in by_mid {
        let joins = lines.last().and_then(|l| l.first()).is_some_and(|first| w.mid - first.mid < js::max(first.height, w.height) / 2.0);
        if joins {
            lines.last_mut().unwrap().push(w);
        } else {
            lines.push(vec![w]);
        }
    }
    lines
        .into_iter()
        .flat_map(|mut line| {
            js::sort_by(&mut line, |a, b| a.left - b.left);
            line
        })
        .collect()
}

/// A word carrying a letter or a digit. A tick mark read as `-` is not a word; a name may contain punctuation
/// (`pH 7.4`, `n=12`), only a word made entirely of it carries nothing.
///
/// The TypeScript tests `/[\p{L}\p{N}]/u`; Rust's `is_alphabetic` is the Alphabetic property, which also admits
/// the combining marks Unicode lists as Other_Alphabetic, so a word made only of such marks is kept here and
/// dropped there.
fn has_letter_or_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_alphabetic() || c.is_numeric())
}

/// Text that rises this much for each px along the axis is printed at a slant, about 10 degrees.
const SLANTED: f64 = 0.18;

const STRONG_ENOUGH: f64 = 50.0;
/// Bounded by two measured cases: bar-ink junk at 0.22 of its category's best, a genuine weaker second line at
/// 0.43. 0.3 sits between with room on both sides.
const OUTLIER_FRACTION: f64 = 0.3;

/// Drop the words that read far worse than the best in their own category, but only when that best is strong
/// enough to be an authority: a band where everything reads weakly is a poor scan, and its words are kept.
fn kept_words(list: &[Placed]) -> Vec<Placed> {
    let best = js::max_of(list.iter().map(|w| w.conf));
    if best < STRONG_ENOUGH {
        return list.to_vec();
    }
    list.iter().filter(|w| w.conf >= best * OUTLIER_FRACTION).cloned().collect()
}

/// One reading per category, from a single read of the whole band. `to_source` carries the straightened frame
/// back to figure pixels; `dividers` are the category axis's N+1 dividers; `along` the dimension the categories
/// run in; `axis_at` where the axis LINE sits in the other dimension.
///
/// Multi-line labels fall out: words are grouped by the category their anchor lands in. A category no word
/// reaches gets no entry (an empty reading and an unread category would look identical downstream). A label's
/// confidence is its WEAKEST word's.
pub fn words_to_ticks(words: &[OcrWord], to_source: impl Fn(f64, f64) -> (f64, f64), dividers: &[(f64, f64)], along: Along, axis_at: f64) -> Vec<TickReading> {
    if dividers.len() < 2 {
        return Vec::new();
    }
    let pick = |p: (f64, f64)| if along == Along::X { p.0 } else { p.1 };
    let across = |p: (f64, f64)| if along == Along::X { p.1 } else { p.0 };
    let bands: Vec<(f64, f64)> = dividers
        .windows(2)
        .map(|w| {
            let (a, b) = (pick(w[0]), pick(w[1]));
            (js::min(a, b), js::max(a, b))
        })
        .collect();
    // categories in first-seen order, as the TypeScript's Map; sorted by index below
    let mut per_category: Vec<(usize, Vec<Placed>)> = Vec::new();
    let read = || words.iter().map(|w| (w, trim(&w.text))).filter(|(_, t)| !t.is_empty() && has_letter_or_digit(t));
    // a word's corner nearest the axis line, and how far off that is
    let anchor_of = |b: &WordBox| {
        let corners = [to_source(b.x0, b.y0), to_source(b.x1, b.y0), to_source(b.x0, b.y1), to_source(b.x1, b.y1)];
        corners.into_iter().map(|c| (c, (across(c) - axis_at).abs())).reduce(|a, c| if c.1 < a.1 { c } else { a }).unwrap()
    };
    let ends_at = js::min_of(read().map(|(w, _)| anchor_of(&w.bbox).1));
    for (word, clean) in read() {
        let b = &word.bbox;
        let (anchor, off) = anchor_of(b);
        let mut at = pick(anchor);
        // text printed at a slant: back along it to the level the labels end at
        let (from, to) = (to_source(b.x0, b.y0), to_source(b.x1, b.y0));
        let (run, rise) = (pick(to) - pick(from), across(to) - across(from));
        if rise.abs() > SLANTED * run.abs() {
            at += run / rise.abs() * (off - ends_at) * if rise * (across(anchor) - axis_at) > 0.0 { -1.0 } else { 1.0 };
        }
        let Some(index) = band_for_anchor(at, &bands) else { continue };
        let placed = Placed { text: clean.to_string(), conf: word.confidence, mid: (b.y0 + b.y1) / 2.0, height: b.y1 - b.y0, left: b.x0 };
        match per_category.iter_mut().find(|(i, _)| *i == index) {
            Some((_, list)) => list.push(placed),
            None => per_category.push((index, vec![placed])),
        }
    }
    js::sort_by(&mut per_category, |a, b| a.0 as f64 - b.0 as f64);
    let mut out = Vec::new();
    for (category_index, list) in per_category {
        let sorted = in_reading_order(&kept_words(&list));
        if sorted.is_empty() {
            continue;
        }
        out.push(TickReading {
            category_index,
            text: sorted.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "),
            confidence: js::min_of(sorted.iter().map(|w| w.conf)),
        });
    }
    out
}
