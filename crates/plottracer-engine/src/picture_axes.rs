//! Rust port of `engine/pictureAxes.ts`: [Read graph axis] on a PICTURE.
//!
//! A drawn PDF figure gives `label_calibration` its text and strokes exactly; a picture gives them through a
//! detector and the text reader:
//!
//! 1. the detector finds tick marks and tick labels as boxes, each with a score (0..1);
//! 2. each label box is cut out with a pixel of margin and read; a crop taller than it is wide is also read turned a
//!    quarter each way, since a Y label may be written sideways;
//! 3. the best read of each crop is its text, the other reads its alternatives (tried by the vetting), and its
//!    confidence goes with it;
//! 4. labels lead: each numeric label's center, placed on the plot area's edge, is where its value sits;
//! 5. `label_calibration` reads the axes from these, unchanged.
//!
//! Pure: the reading is done by the caller.

use crate::data_area::DataArea;
use crate::drawing_placement::PlacedText;
use crate::label_calibration::{read_axes_from_labels, read_right_axis, AxesFromLabels, AxisFromLabels, CalPoint, Side, LABEL_GAP, spaced_thousands};
use crate::printed_power::powers_in_line;
use plottracer_core::algorithms::color_bar::Point2D;
use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::grid_detect::{detect_dividers, DetectDividersOptions, ScanAxis};
use plottracer_core::model::math_functions::js::trim;

/// One box a detector found, in the figure's pixels. Classes are the training set's: x_tick, y_tick, x_tick_label,
/// y_tick_label, plot_area, legend_*, ...
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Detection {
    pub cls: String,
    pub r#box: IBox,
    /// 0..1
    pub score: f64,
}

/// Detections below this score are not used (the research's threshold).
pub const DETECTION_AT: f64 = 0.5;

/// A label to read: the crop's box in the figure's pixels and the quarter turns to read it at (0 = as printed; 90
/// and 270 counterclockwise).
#[derive(Clone, Debug, PartialEq)]
pub struct LabelCrop {
    pub r#box: IBox,
    pub turns: Vec<u16>,
}

/// One read of one crop at one turn; confidence 0..100, as the reader gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct CropRead {
    pub text: String,
    pub confidence: f64,
}

/// The crop's margin round the detector's label box, px.
const MARGIN: f64 = 1.0;

pub(crate) fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    js::sort_numbers(&mut s);
    let n = s.len();
    // an empty list reads s[NaN] in the TypeScript: undefined, NaN once used as a number
    if n == 0 {
        return f64::NAN;
    }
    if n % 2 == 1 { s[(n - 1) / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

/// `/^[+\-\u2212]?[\d.,]+([eE][+\-\u2212]?\d+)?$/`
fn is_numeric(s: &str) -> bool {
    let c: Vec<char> = s.chars().collect();
    let sign = |ch: Option<&char>| matches!(ch, Some('+' | '-' | '\u{2212}'));
    let mut i = usize::from(sign(c.first()));
    let body = c[i..].iter().take_while(|ch| ch.is_ascii_digit() || **ch == '.' || **ch == ',').count();
    if body == 0 {
        return false;
    }
    i += body;
    if i == c.len() {
        return true;
    }
    // the body is greedy but may give back nothing an exponent could use (it holds no e), so the tail decides
    if !matches!(c[i], 'e' | 'E') {
        return false;
    }
    i += 1;
    if sign(c.get(i)) {
        i += 1;
    }
    let d = c[i.min(c.len())..].iter().take_while(|ch| ch.is_ascii_digit()).count();
    d > 0 && i + d == c.len()
}

fn is_label_class(cls: &str) -> bool {
    cls == "x_tick_label" || cls == "y_tick_label"
}

/// The best plot area: the first with the highest score.
fn plot_area(dets: &[Detection]) -> Option<IBox> {
    let mut best: Option<&Detection> = None;
    for d in dets.iter().filter(|d| d.cls == "plot_area") {
        if best.is_none_or(|b| d.score > b.score) {
            best = Some(d);
        }
    }
    best.map(|d| d.r#box)
}

/// The label crops to read, in the order `picture_axes` expects their reads.
pub fn label_crops(dets: &[Detection], width: f64, height: f64) -> Vec<LabelCrop> {
    crops_of(dets, width, height, is_label_class)
}

pub(crate) fn crops_of(dets: &[Detection], width: f64, height: f64, wanted: fn(&str) -> bool) -> Vec<LabelCrop> {
    let mut out = Vec::new();
    for d in dets {
        if d.score < DETECTION_AT || !wanted(&d.cls) {
            continue;
        }
        let b = IBox {
            x0: js::max(0.0, js::round(d.r#box.x0) - MARGIN),
            y0: js::max(0.0, js::round(d.r#box.y0) - MARGIN),
            x1: js::min(width, js::round(d.r#box.x1) + MARGIN),
            y1: js::min(height, js::round(d.r#box.y1) + MARGIN),
        };
        if b.x1 - b.x0 < 2.0 || b.y1 - b.y0 < 2.0 {
            continue;
        }
        let tall = b.y1 - b.y0 > 1.2 * (b.x1 - b.x0);
        out.push(LabelCrop { r#box: b, turns: if tall { vec![0, 90, 270] } else { vec![0] } });
    }
    out
}

/// Each crop's text: its most confident non-empty read, with the other reads as alternatives.
pub fn crop_texts(crops: &[LabelCrop], reads: &[Vec<CropRead>]) -> Vec<PlacedText> {
    let mut out = Vec::new();
    for (i, c) in crops.iter().enumerate() {
        let rs: Vec<(String, f64)> = reads.get(i).map_or(&[][..], |r| &r[..]).iter().map(|r| (trim(&r.text).to_string(), r.confidence)).filter(|r| !r.0.is_empty()).collect();
        if rs.is_empty() {
            continue;
        }
        let mut best = &rs[0];
        for r in &rs[1..] {
            if r.1 > best.1 {
                best = r;
            }
        }
        let mut alternatives: Vec<String> = Vec::new();
        for r in &rs {
            if r.0 != best.0 && !alternatives.contains(&r.0) {
                alternatives.push(r.0.clone());
            }
        }
        out.push(PlacedText { str: best.0.clone(), r#box: c.r#box, size: c.r#box.y1 - c.r#box.y0, confidence: Some(best.1), alternatives: Some(alternatives) });
    }
    out
}

/// Where the tick labels of each axis must be: a strip under the X axis and left of the Y axis, placed from the
/// detector's plot area, out as far as its label boxes reach and stopping short of the tick marks (a reader takes a
/// tick beside a label into it: "-6-"), enlarged so the labels are read at least about 32 px high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelBand {
    /// 'x' or 'y'.
    pub axis: char,
    pub r#box: IBox,
    /// The enlargement the strip is read at; a word's box divides by it on the way home.
    pub factor: f64,
}

/// Detections at or above this score place the strips (labels are many, a strip is cheap).
pub const BAND_AT: f64 = 0.3;

pub fn label_bands(dets: &[Detection], width: f64, height: f64) -> Vec<LabelBand> {
    let Some(pa) = plot_area(dets) else { return Vec::new() };
    let mut out = Vec::new();
    for axis in ['x', 'y'] {
        let cls = format!("{axis}_tick_label");
        let labs: Vec<IBox> = dets.iter().filter(|d| d.cls == cls && d.score >= BAND_AT).map(|d| d.r#box).collect();
        let mut hs: Vec<f64> = labs.iter().map(|b| b.y1 - b.y0).collect();
        js::sort_numbers(&mut hs);
        let lh = if hs.is_empty() { 12.0 } else { hs[hs.len() / 2] };
        let b = if axis == 'x' {
            let below: Vec<&IBox> = labs.iter().filter(|l| l.y0 >= pa.y1 - 6.0).collect();
            let near = if below.is_empty() { pa.y1 + 0.6 * lh } else { js::min_of(below.iter().map(|l| l.y0)) };
            let reach = if below.is_empty() { pa.y1 + 3.0 * lh } else { js::max_of(below.iter().map(|l| l.y1)) };
            IBox { x0: pa.x0 - 3.0 * lh, y0: near - 2.0, x1: pa.x1 + 3.0 * lh, y1: reach + 4.0 }
        } else {
            let left: Vec<&IBox> = labs.iter().filter(|l| l.x1 <= pa.x0 + 6.0).collect();
            let near = if left.is_empty() { pa.x0 - 0.6 * lh } else { js::max_of(left.iter().map(|l| l.x1)) };
            let reach = if left.is_empty() { pa.x0 - 4.0 * lh } else { js::min_of(left.iter().map(|l| l.x0)) };
            IBox { x0: reach - 4.0, y0: pa.y0 - lh, x1: near + 2.0, y1: pa.y1 + lh }
        };
        let bx = IBox {
            x0: js::round(js::max(0.0, b.x0)),
            y0: js::round(js::max(0.0, b.y0)),
            x1: js::round(js::min(width, b.x1)),
            y1: js::round(js::min(height, b.y1)),
        };
        if bx.x1 - bx.x0 < 4.0 || bx.y1 - bx.y0 < 4.0 {
            continue;
        }
        out.push(LabelBand { axis, r#box: bx, factor: js::max(1.0, js::min(6.0, (32.0 / js::max(1.0, lh)).ceil())) });
    }
    out
}

/// A word the strip reader found in a strip, in the strip's enlarged frame; confidence 0..100.
#[derive(Clone, Debug, PartialEq)]
pub struct BandWord {
    pub text: String,
    pub confidence: f64,
    pub bbox: IBox,
}

/// A word that is one of several in a label already read whole: the "80" of "80 000".
fn a_word_of(w: &PlacedText, label: &PlacedText) -> bool {
    let (cx, cy, b) = ((w.r#box.x0 + w.r#box.x1) / 2.0, (w.r#box.y0 + w.r#box.y1) / 2.0, &label.r#box);
    b.x0 <= cx && cx <= b.x1 && b.y0 <= cy && cy <= b.y1 && w.str != label.str && label.str.split_whitespace().any(|part| part == w.str)
}

/// The labels' text: each crop's read leads; the strip's read of the same label is a second opinion (agreeing, it
/// raises the confidence; differing, it is an alternative the vetting can try); a word the strip found where the
/// detector boxed no label is a label too.
pub fn label_texts(crops: &[LabelCrop], crop_reads: &[Vec<CropRead>], bands: &[LabelBand], band_words: &[Vec<BandWord>]) -> Vec<PlacedText> {
    let from_crops = crop_texts(crops, crop_reads);
    let mut words: Vec<PlacedText> = Vec::new();
    for (i, b) in bands.iter().enumerate() {
        for w in band_words.get(i).map_or(&[][..], |v| &v[..]) {
            let t = trim(&w.text);
            if t.is_empty() {
                continue;
            }
            let bx = IBox {
                x0: b.r#box.x0 + w.bbox.x0 / b.factor,
                y0: b.r#box.y0 + w.bbox.y0 / b.factor,
                x1: b.r#box.x0 + w.bbox.x1 / b.factor,
                y1: b.r#box.y0 + w.bbox.y1 / b.factor,
            };
            words.push(PlacedText { str: t.to_string(), r#box: bx, size: bx.y1 - bx.y0, confidence: Some(w.confidence), alternatives: Some(Vec::new()) });
        }
    }
    let mut used = vec![false; words.len()];
    let mut texts: Vec<PlacedText> = from_crops
        .into_iter()
        .map(|c| {
            let cx = (c.r#box.x0 + c.r#box.x1) / 2.0;
            let cy = (c.r#box.y0 + c.r#box.y1) / 2.0;
            let mut confidence = c.confidence.unwrap_or(0.0);
            let mut alternatives = c.alternatives.clone().unwrap_or_default();
            for (k, w) in words.iter().enumerate() {
                if cx < w.r#box.x0 - 2.0 || cx > w.r#box.x1 + 2.0 || cy < w.r#box.y0 - 2.0 || cy > w.r#box.y1 + 2.0 {
                    continue;
                }
                used[k] = true;
                if a_word_of(w, &c) {
                    continue;
                }
                if w.str == c.str {
                    confidence = js::max(confidence, w.confidence.unwrap_or(0.0));
                } else if !alternatives.contains(&w.str) {
                    alternatives.push(w.str.clone());
                }
            }
            words.iter().enumerate().filter(|(_, w)| a_word_of(w, &c)).for_each(|(k, _)| used[k] = true);
            PlacedText { str: spaced_thousands(&c.str).unwrap_or_else(|| c.str.clone()), confidence: Some(confidence), alternatives: Some(alternatives), ..c }
        })
        .collect();
    texts.extend(words.into_iter().zip(used).filter(|(_, u)| !u).map(|(w, _)| w));
    texts
}

/// Numbers along the top of the plot are an axis from this many on: a title has one or two.
const ALONG_THE_TOP: usize = 3;

/// LABELS LEAD: a printed label is centered on its value, so each numeric label's center, placed on the plot area's
/// edge, is where its value sits; no tick mark is used. Each becomes a short stroke across the plot's edge, 2 pt
/// each way, or a little further in where the labels stand so close that the stroke would reach over them. Tick marks
/// are for category axes.
pub fn label_ticks(texts: &[PlacedText], dets: &[Detection], px_per_pt: f64) -> Vec<PlacedShape> {
    let Some(pa) = plot_area(dets) else { return Vec::new() };
    let h = 2.0 * px_per_pt;
    let high = |t: &PlacedText| t.r#box.y1 - t.r#box.y0;
    // how far a label may reach over the plot's edge
    let over = |t: &PlacedText| js::max(4.0, 0.6 * high(t));
    let (mut below, mut beside, mut above) = (Vec::new(), Vec::new(), Vec::new());
    for (i, t) in texts.iter().enumerate().filter(|(_, t)| t.str.chars().any(|c| c.is_ascii_digit())) {
        let b = &t.r#box;
        let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        let (level, upright) = (cx >= pa.x0 - 20.0 && cx <= pa.x1 + 20.0, cy >= pa.y0 - 20.0 && cy <= pa.y1 + 20.0);
        // clear of the plot first: a number at the corner, near both edges, belongs to the one it is clear of
        if b.y0 >= pa.y1 - 4.0 && level {
            below.push((i, t, cx));
        } else if b.x1 <= pa.x0 + 4.0 && upright {
            beside.push((i, t, cy));
        } else if b.y0 >= pa.y1 - over(t) && level {
            below.push((i, t, cx));
        } else if b.x1 <= pa.x0 + over(t) && upright {
            beside.push((i, t, cy));
        } else if b.y1 <= pa.y0 + over(t) && level && is_numeric(&t.str) {
            above.push((i, t, cx));
        }
    }
    // the edge as the detector has it, unless the stroke there would lie over the labels
    let edge = |labels: &[(usize, &PlacedText, f64)], at: f64, room: &dyn Fn(&PlacedText) -> f64| {
        let least: Vec<f64> = labels.iter().map(|(_, t, _)| room(t)).collect();
        let size: Vec<f64> = labels.iter().map(|(_, t, _)| high(t)).collect();
        let short = h - median(&least);
        if short > 0.1 * median(&size) { at - short } else { at }
    };
    let mut out = Vec::new();
    if !below.is_empty() {
        let y = edge(&below, pa.y1, &|t| t.r#box.y0 - pa.y1);
        out.extend(below.iter().map(|(i, _, x)| (*i, stroke([*x, y - h], [*x, y + h]))));
    }
    if !beside.is_empty() {
        // measured outward, so the edge moves the other way
        let x = -edge(&beside, -pa.x0, &|t| pa.x0 - t.r#box.x1);
        out.extend(beside.iter().map(|(i, _, y)| (*i, stroke([x - h, *y], [x + h, *y]))));
    }
    if above.len() >= ALONG_THE_TOP {
        let y = -edge(&above, -pa.y0, &|t| pa.y0 - t.r#box.y1);
        out.extend(above.iter().map(|(i, _, x)| (*i, stroke([*x, y - h], [*x, y + h]))));
    }
    // in the order of the texts
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, s)| s).collect()
}

pub(crate) fn stroke(from: [f64; 2], to: [f64; 2]) -> PlacedShape {
    PlacedShape {
        subs: vec![vec![from, to]],
        stroked: true,
        filled: false,
        stroke: [0.0, 0.0, 0.0],
        fill: [0.0, 0.0, 0.0],
        line_width: 1.0,
        dash: None,
        clip: None,
        confidence: Some(1.0),
    }
}

/// How far from the box's paper a pixel must be to be ink (the tick finder's contrast).
const INK_CONTRAST: f64 = 40.0;

/// A LABEL IS WHERE ITS INK IS, NOT WHERE ITS BOX IS: the detector draws tick label boxes about 2 px below the ink,
/// and labels lead, so the box finds the label and its position is measured off the pixels: the box shrunk to the
/// ink inside it, the paper being the box's own median. A box with no ink in it is kept as it is.
pub fn ink_box(data: &[u8], width: usize, height: usize, b: &IBox) -> IBox {
    let x0 = js::max(0.0, b.x0.floor());
    let y0 = js::max(0.0, b.y0.floor());
    let x1 = js::min(width as f64, b.x1.ceil());
    let y1 = js::min(height as f64, b.y1.ceil());
    if !(x1 - x0 >= 1.0) || !(y1 - y0 >= 1.0) {
        return *b;
    }
    let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
    let w = x1 - x0;
    let mut l = vec![0.0f64; w * (y1 - y0)];
    for y in y0..y1 {
        for x in x0..x1 {
            let o = (y * width + x) * 4;
            l[(y - y0) * w + x - x0] = 0.299 * data[o] as f64 + 0.587 * data[o + 1] as f64 + 0.114 * data[o + 2] as f64;
        }
    }
    let paper = median(&l);
    let (mut ix0, mut iy0, mut ix1, mut iy1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (i, v) in l.iter().enumerate() {
        if (v - paper).abs() < INK_CONTRAST {
            continue;
        }
        let x = (x0 + i % w) as f64;
        let y = (y0 + i / w) as f64;
        ix0 = js::min(ix0, x);
        iy0 = js::min(iy0, y);
        ix1 = js::max(ix1, x + 1.0);
        iy1 = js::max(iy1, y + 1.0);
    }
    if ix0 == f64::INFINITY { *b } else { IBox { x0: ix0, y0: iy0, x1: ix1, y1: iy1 } }
}

/// The texts without the numbers that end a name beside the plot: the year in "Okafor 2011" is no place on an axis.
fn without_names(text: &[PlacedText], pa: &IBox) -> Vec<PlacedText> {
    let named = |s: &str| s.trim_start().chars().take_while(|c| c.is_alphabetic()).count() >= 3;
    let of_a_name = |t: &PlacedText| {
        let (b, high) = (&t.r#box, t.r#box.y1 - t.r#box.y0);
        b.x1 <= pa.x0 + 4.0
            && is_numeric(&t.str)
            && text.iter().any(|o| {
                let level = b.y1.min(o.r#box.y1) - b.y0.max(o.r#box.y0) > 0.5 * high;
                level && named(&o.str) && o.r#box.x0 < b.x0 - high && o.r#box.x1 > b.x0 - 1.2 * high
            })
    };
    text.iter().filter(|t| !of_a_name(t)).cloned().collect()
}

/// The picture's pixels, RGBA.
#[derive(Clone, Copy, Debug)]
pub struct Picture<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
}

/// The axes read from a picture: the detector's plot area and label boxes, the crops' reads and the strips' words,
/// labels leading (see `label_ticks`). Given the picture's pixels, label boxes shrink to their ink and the points are
/// placed on the drawn axis lines (`on_axis_lines`), at the data area's corners (`at_corners`).
pub fn picture_axes(dets: &[Detection], crop_reads: &[Vec<CropRead>], band_words: &[Vec<BandWord>], width: f64, height: f64, src: Option<Picture>) -> AxesFromLabels {
    let read0 = powers_in_line(label_texts(&label_crops(dets, width, height), crop_reads, &label_bands(dets, width, height), band_words));
    let text: Vec<PlacedText> = match src {
        Some(p) => read0.into_iter().map(|t| PlacedText { r#box: ink_box(p.data, p.width, p.height, &t.r#box), ..t }).collect(),
        None => read0,
    };
    let text = plot_area(dets).map_or_else(|| text.clone(), |pa| without_names(&text, &pa));
    // The rules in label_calibration are in PDF points; a picture has none, so the labels' own height stands in,
    // taken as 9 pt (the research's scale).
    let heights: Vec<f64> = text.iter().filter(|t| is_numeric(&t.str)).map(|t| t.size).collect();
    let px_per_pt = if heights.is_empty() { 1.2 } else { median(&heights) / 9.0 };
    let drawing = PlacedDrawing { shapes: label_ticks(&text, dets, px_per_pt), text: text.iter().map(|t| t.r#box).collect(), px_per_pt };
    let bars = dets.iter().filter(|d| d.cls == "bar" && d.score >= DETECTION_AT).map(|d| d.r#box).collect();
    let read = AxesFromLabels { bars, ..pictures_own_words(read_axes_from_labels(&drawing, &text, width, height)) };
    let tick_labels: Vec<IBox> = dets.iter().filter(|d| is_label_class(&d.cls) && d.score >= DETECTION_AT).map(|d| d.r#box).collect();
    let Some(pa) = plot_area(dets) else {
        return AxesFromLabels { tick_labels: Some(tick_labels), ..read };
    };
    let area = |b: &IBox| DataArea { x: b.x0, y: b.y0, width: b.x1 - b.x0, height: b.y1 - b.y0 };
    let right = right_axis(dets, &text, &pa, px_per_pt, width, height);
    let Some(p) = src else {
        return with_right(AxesFromLabels { data_area: Some(area(&pa)), tick_labels: Some(tick_labels), ..with_second_axes(read, dets, &pa) }, right, dets, &pa);
    };
    // A) the corners of the data area: the detector's plot area, on the lines the figure draws; B) each axis's
    // range at them, from its labels
    let lines = axis_lines_near(p, dets);
    let corners = IBox { x0: lines.y.unwrap_or(pa.x0), y0: lines.top.unwrap_or(pa.y0), x1: lines.right.unwrap_or(pa.x1), y1: lines.x.unwrap_or(pa.y1) };
    let mut right = right.map(|r| across(r, lines.right));
    let mut read = on_axis_lines(&read, &lines);
    onto_their_ticks(&mut read.x, p, &corners, [0.0, 1.0]);
    onto_their_ticks(&mut read.y, p, &corners, [-1.0, 0.0]);
    if let Some(r) = &mut right {
        onto_their_ticks(r, p, &corners, [1.0, 0.0]);
    }
    with_right(AxesFromLabels { data_area: Some(area(&corners)), tick_labels: Some(tick_labels), ..with_second_axes(at_corners(&read, &corners), dets, &pa) }, right, dets, &pa)
}

/// The Y axis along the plot's right edge, from the labels the detector found there; None when it does not read.
fn right_axis(dets: &[Detection], text: &[PlacedText], pa: &IBox, px_per_pt: f64, width: f64, height: f64) -> Option<AxisFromLabels> {
    let labels: Vec<&IBox> = dets.iter().filter(|d| d.cls == "y_tick_label" && d.score >= DETECTION_AT && d.r#box.x0 >= pa.x1 - 4.0).map(|d| &d.r#box).collect();
    let there: Vec<PlacedText> = text
        .iter()
        .filter(|t| {
            let (cx, cy) = ((t.r#box.x0 + t.r#box.x1) / 2.0, (t.r#box.y0 + t.r#box.y1) / 2.0);
            labels.iter().any(|b| cx >= b.x0 && cx <= b.x1 && cy >= b.y0 && cy <= b.y1)
        })
        .cloned()
        .collect();
    let gap = js::min_of(there.iter().map(|t| t.r#box.x0)) - pa.x1;
    if there.len() < 2 || gap > LABEL_GAP * median(&there.iter().map(|t| t.size).collect::<Vec<_>>()) {
        return None;
    }
    // each label's own center is its tick, on the edge; the stroke reaches the nearest label's side of it
    let h = 2.0 * px_per_pt;
    let ticks = there.iter().map(|t| (t.r#box.y0 + t.r#box.y1) / 2.0).map(|cy| stroke([pa.x1 - h, cy], [pa.x1 + h, cy])).collect();
    let drawing = PlacedDrawing { shapes: ticks, text: there.iter().map(|t| t.r#box).collect(), px_per_pt };
    Some(read_right_axis(&drawing, &there, width, height)).filter(|a| a.ok()).map(|a| across(a, Some(pa.x1)))
}

/// A Y axis's ticks moved onto this column.
fn across(mut a: AxisFromLabels, column: Option<f64>) -> AxisFromLabels {
    if let Some(x) = column {
        a.pairs.iter_mut().for_each(|p| p.tick[0] = x);
    }
    a
}

/// The right axis beside the left one, or in its place where the left has no numbers printed. Numbers there that could
/// not be read are said to be so, and the right axis does not pass for the left one.
fn with_right(mut read: AxesFromLabels, right: Option<AxisFromLabels>, dets: &[Detection], pa: &IBox) -> AxesFromLabels {
    let printed_left = dets.iter().filter(|d| d.cls == "y_tick_label" && d.score >= DETECTION_AT && d.r#box.x1 <= pa.x0 + 4.0).count() >= SECOND_AXIS_LABELS;
    match right {
        Some(r) if !read.y.ok() && read.y.pairs.is_empty() && !printed_left => read.y = r,
        r => read.right = r,
    }
    read
}

/// On a picture each label's own center is its tick, so an axis with no pairs read no numbers at all, and one with a
/// single pair read one; the PDF reader's words would send the user looking for tick marks that play no part.
fn pictures_own_words(read: AxesFromLabels) -> AxesFromLabels {
    let say = |mut a: AxisFromLabels| {
        if let Err(reason) = &a.outcome {
            let instead = match reason.as_str() {
                "no label sits at a tick mark" => Some("no numbers were read along it"),
                "only one label sits at a tick mark; two are needed" => Some("only one number was read along it; two are needed"),
                _ => None,
            };
            if let Some(s) = instead {
                a.outcome = Err(s.to_string());
            }
        }
        a
    };
    AxesFromLabels { x: say(read.x), y: say(read.y), ..read }
}

/// At least this many of the detector's tick labels beyond the plot's far edge make a second axis there.
const SECOND_AXIS_LABELS: usize = 2;

/// A second axis on a picture is said, as on a PDF: tick labels the detector found beyond the plot's right edge (or
/// above its top) belong to an axis the read does not take.
fn with_second_axes(mut read: AxesFromLabels, dets: &[Detection], pa: &IBox) -> AxesFromLabels {
    let beyond = |cls: &str, side: &dyn Fn(&IBox) -> bool| dets.iter().filter(|d| d.cls == cls && d.score >= DETECTION_AT && side(&d.r#box)).count() >= SECOND_AXIS_LABELS;
    let right = beyond("y_tick_label", &|b| b.x0 >= pa.x1 - 4.0);
    let top = beyond("x_tick_label", &|b| b.y1 <= pa.y0 + 4.0);
    if let Ok(r) = &mut read.x.outcome {
        if top && r.second.is_none() {
            r.second = Some(Side::Top);
        }
    }
    if let Ok(r) = &mut read.y.outcome {
        if right && r.second.is_none() {
            r.second = Some(Side::Right);
        }
    }
    read
}

/// How far either side of the detector's edge the strip runs, in pixels. `detect_dividers` proposes interior rules
/// only, nothing within its 8 px merge window of the strip's own edges, so a strip 20 px each side accepts a line
/// within 12 px of the detector's edge.
const AXIS_REACH: f64 = 20.0;

/// The drawn lines found near the detector's plot edges, in pixels, or None where none was found: `x` the X axis
/// (a row), `y` the Y axis (a column), `right` and `top` the frame's other two sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AxisLines {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub right: Option<f64>,
    pub top: Option<f64>,
}

/// The drawn X and Y axis lines (and the frame's right and top) near the detector's plot edges. The heatmap grid's
/// own rule finder, on a strip centered on each edge: a rule is a change running all the way across, which an axis
/// line is and a tick, a label or a data line is not. The strongest rule wins.
pub fn axis_lines_near(src: Picture, dets: &[Detection]) -> AxisLines {
    let Some(pa) = plot_area(dets) else { return AxisLines { x: None, y: None, right: None, top: None } };
    let r = AXIS_REACH;
    let p = |x: f64, y: f64| Point2D { x, y };
    let first = |corners: [Point2D; 4], axis: ScanAxis| {
        detect_dividers(src.data, src.width, src.height, &corners, axis, &DetectDividersOptions::default()).candidates.first().map(|c| c.position)
    };
    // X axis: a horizontal rule, scanned upward across the strip (corners: origin, along x, along y, opposite)
    let xs = first([p(pa.x0, pa.y1 + r), p(pa.x1, pa.y1 + r), p(pa.x0, pa.y1 - r), p(pa.x1, pa.y1 - r)], ScanAxis::Y);
    // Y axis: a vertical rule, scanned rightward
    let ys = first([p(pa.x0 - r, pa.y1), p(pa.x0 + r, pa.y1), p(pa.x0 - r, pa.y0), p(pa.x0 + r, pa.y0)], ScanAxis::X);
    let rs = first([p(pa.x1 - r, pa.y1), p(pa.x1 + r, pa.y1), p(pa.x1 - r, pa.y0), p(pa.x1 + r, pa.y0)], ScanAxis::X);
    let ts = first([p(pa.x0, pa.y0 + r), p(pa.x1, pa.y0 + r), p(pa.x0, pa.y0 - r), p(pa.x1, pa.y0 - r)], ScanAxis::Y);
    AxisLines {
        x: xs.map(|t| pa.y1 + r - t * 2.0 * r),
        y: ys.map(|t| pa.x0 - r + t * 2.0 * r),
        right: rs.map(|t| pa.x1 - r + t * 2.0 * r),
        top: ts.map(|t| pa.y0 + r - t * 2.0 * r),
    }
}

/// The read with its points and ticks moved ACROSS each axis onto the drawn line; along the axis, where the labels
/// put them, nothing changes. A line not found leaves its axis alone.
pub fn on_axis_lines(read: &AxesFromLabels, lines: &AxisLines) -> AxesFromLabels {
    let mv = |a: &AxisFromLabels| {
        let mut a = a.clone();
        if !a.ok() {
            return a;
        }
        let along_x = a.axis == 'x';
        let Some(line) = (if along_x { lines.x } else { lines.y }) else { return a };
        for p in &mut a.pairs {
            p.tick = if along_x { [p.tick[0], line] } else { [line, p.tick[1]] };
        }
        if let Some(past) = &mut a.past {
            for t in past.pairs.iter_mut().map(|p| &mut p.tick).chain([&mut past.at]) {
                t[usize::from(along_x)] = line;
            }
        }
        a
    };
    let points = read.points.as_ref().map(|ps| {
        ps.iter()
            .enumerate()
            .map(|(i, p)| {
                if i < 2 {
                    lines.x.map_or(*p, |l| CalPoint { py: l, ..*p })
                } else {
                    lines.y.map_or(*p, |l| CalPoint { px: l, ..*p })
                }
            })
            .collect()
    });
    AxesFromLabels { x: mv(&read.x), y: mv(&read.y), points, data_area: None, tick_labels: None, bars: read.bars.clone(), key: None, right: read.right.clone(), by_bars: read.by_bars }
}

/// Labels further off their ticks than this were moved, px.
const MOVED: f64 = 3.0;
/// The offsets of moved labels are the same to within this, px.
const TOGETHER: f64 = 4.0;

/// LABELS SET ANEW BESIDE THEIR TICKS: a journal that prints a figure's numbers over again may put every one of them
/// the same way off its tick, by half a label. Where the axis draws one tick for each label and no other, and all of
/// them stand off their labels by one and the same step, within the label's own size and nearer to it than to the next,
/// the ticks are the places. The step is the labels' middles', or that of the ends they are lined up by: a minus sign
/// makes one longer than another. In any other case the labels lead. `outward` points from the plot to the labels.
fn onto_their_ticks(a: &mut AxisFromLabels, src: Picture, corners: &IBox, outward: [f64; 2]) {
    use plottracer_core::algorithms::axis_ticks::{find_axis_ticks, DetectTicksOptions, Point2D};
    use plottracer_core::algorithms::sample_pixel::PixelSource;
    if !a.ok() || a.past.is_some() || a.pairs.len() < 3 {
        return;
    }
    let k = usize::from(outward[0] != 0.0);
    let line = a.pairs[0].tick[1 - k];
    let at: Vec<f64> = a.pairs.iter().map(|p| p.tick[k]).collect();
    let gap = at.windows(2).map(|w| (w[1] - w[0]).abs()).fold(f64::INFINITY, f64::min);
    let along = |b: &IBox| if k == 0 { b.x1 - b.x0 } else { b.y1 - b.y0 };
    let reach = (median(&a.pairs.iter().map(|p| along(&p.label_box)).collect::<Vec<_>>()) / 2.0 + 2.0).min(gap / 4.0);
    let point = |t: f64| if k == 0 { Point2D { x: t, y: line } } else { Point2D { x: line, y: t } };
    let (from, to) = if k == 0 { (corners.x0, corners.x1) } else { (corners.y0, corners.y1) };
    let pixels = PixelSource { data: src.data, width: src.width, height: src.height };
    let ticks: Vec<f64> = find_axis_ticks(&pixels, point(from), point(to), Point2D { x: outward[0], y: outward[1] }, &DetectTicksOptions::default()).result.candidates.iter().map(|c| if k == 0 { c.pixel.x } else { c.pixel.y }).collect();
    if ticks.len() != at.len() {
        return;
    }
    let own: Vec<f64> = at.iter().map(|&p| ticks.iter().copied().min_by(|a, b| (a - p).abs().total_cmp(&(b - p).abs())).unwrap()).collect();
    let mean = own.iter().zip(&at).map(|(t, p)| t - p).sum::<f64>() / at.len() as f64;
    let in_step = |end: f64| {
        let off = own.iter().zip(&a.pairs).map(|(t, p)| t - p.tick[k] - end * along(&p.label_box) / 2.0);
        let (least, most) = off.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, m), o| (l.min(o), m.max(o)));
        most - least <= TOGETHER
    };
    if ![0.0, -1.0, 1.0].into_iter().any(in_step) || mean.abs() <= MOVED || mean.abs() > reach {
        return;
    }
    for (p, t) in a.pairs.iter_mut().zip(own) {
        p.tick[k] = t;
    }
}

fn is_log(a: &AxisFromLabels) -> bool {
    a.outcome.as_ref().is_ok_and(|r| r.log)
}

/// An axis's scale from its label pairs: value (log10 value on a log axis) against position along it, by least
/// squares over every pair, so one label read a pixel off does not set the range alone.
pub(crate) fn scale_of(a: &AxisFromLabels) -> Option<impl Fn(f64) -> f64> {
    let k = if a.axis == 'x' { 0 } else { 1 };
    let log = is_log(a);
    let pts: Vec<(f64, f64)> = a.pairs.iter().filter(|p| !log || p.value > 0.0).map(|p| (p.tick[k], if log { js::log10(p.value) } else { p.value })).collect();
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() as f64;
    let mx = pts.iter().fold(0.0, |s, p| s + p.0) / n;
    let my = pts.iter().fold(0.0, |s, p| s + p.1) / n;
    let sxx = pts.iter().fold(0.0, |s, p| s + js::pow(p.0 - mx, 2.0));
    if sxx == 0.0 {
        return None;
    }
    let slope = pts.iter().fold(0.0, |s, p| s + (p.0 - mx) * (p.1 - my)) / sxx;
    Some(move |at: f64| {
        let v = my + slope * (at - mx);
        if log { js::pow(10.0, v) } else { v }
    })
}

/// A) THE CORNERS OF THE DATA AREA, B) EACH AXIS'S VALUE RANGE AT THEM: the labels give each axis its scale; the
/// calibration points go on the corners (X1 = Y1 at the origin, X2 at the X axis's end, Y2 at the Y axis's top),
/// each carrying the value its scale gives there, unrounded. `corners`: x0 the Y axis, y1 the X axis, x1 the X axis's end, y0
/// the Y axis's top.
pub fn at_corners(read: &AxesFromLabels, corners: &IBox) -> AxesFromLabels {
    let none = || AxesFromLabels { points: None, ..read.clone() };
    // no one scale reaches from corner to corner of a broken axis
    if !read.x.ok() || !read.y.ok() || read.x.past.is_some() || read.y.past.is_some() {
        return none();
    }
    let (Some(sx), Some(sy)) = (scale_of(&read.x), scale_of(&read.y)) else { return none() };
    let IBox { x0, y0, x1, y1 } = *corners;
    let origin = CalPoint { px: x0, py: y1, x: sx(x0), y: sy(y1) };
    AxesFromLabels {
        points: Some(vec![origin, CalPoint { px: x1, py: y1, x: sx(x1), y: sy(y1) }, origin, CalPoint { px: x0, py: y0, x: sx(x0), y: sy(y0) }]),
        ..read.clone()
    }
}

/// The legend's rectangle off the chart-element detector, for Auto detect legend: the detector's legend area, the
/// most certain one; else the box round the legend's markers and labels it found. None when it found nothing of a
/// legend, and the caller says so rather than guessing.
pub fn legend_from_detections(dets: &[Detection]) -> Option<DataArea> {
    let sure: Vec<&Detection> = dets.iter().filter(|d| d.score >= DETECTION_AT).collect();
    let mut areas: Vec<&Detection> = sure.iter().copied().filter(|d| d.cls == "legend_area").collect();
    js::sort_by(&mut areas, |a, b| b.score - a.score);
    let boxes: Vec<IBox> = match areas.first() {
        Some(a) => vec![a.r#box],
        None => sure.iter().filter(|d| d.cls == "legend_marker" || d.cls == "legend_label").map(|d| d.r#box).collect(),
    };
    if boxes.is_empty() {
        return None;
    }
    let x0 = js::min_of(boxes.iter().map(|b| b.x0));
    let y0 = js::min_of(boxes.iter().map(|b| b.y0));
    let x1 = js::max_of(boxes.iter().map(|b| b.x1));
    let y1 = js::max_of(boxes.iter().map(|b| b.y1));
    if x1 > x0 && y1 > y0 { Some(DataArea { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }) } else { None }
}
