//! Rust port of `engine/labelCalibration.ts`: the axes read from a drawn figure's own tick labels.
//!
//! In a PDF the tick labels are real text at real positions and the tick marks real strokes, so the calibration
//! can be READ: each label is paired with the tick mark drawn at it, and the pairs give the four calibration
//! points a user would click and type. Calibrate from the label text, refuse rather than guess, and pair each
//! label with its own tick mark.
//!
//! - a tick mark is a short straight stroke across an axis; the marks of one axis share their extent across it,
//!   so they are grouped by it. A gridline is a mark at the value too, and serves where a figure draws no ticks;
//! - a label pairs with a mark when its middle lies on the mark's line and it sits just beyond the mark's end;
//!   labels and marks left over are listed as not used, with the reason;
//! - an axis with fewer than two pairs, or whose pairs fit neither one linear nor one log scale (after vetting),
//!   is refused with the reason; so is an axis with a scale factor printed by it ("1e6");
//! - "10" with a smaller raised number after it is 10 to that power, and an axis of them is log.

use crate::data_area::{drawn_frame, DataArea};
use crate::drawing_placement::PlacedText;
use plottracer_core::algorithms::find_lines::from_drawing::{PlacedDrawing, PlacedShape};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::model::angle_text::parse_degrees;
use plottracer_core::model::math_functions::js::{is_space, string_to_number, trim};

pub type Pt = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VetHow {
    Reread,
    Reassigned,
}

impl VetHow {
    pub fn as_str(self) -> &'static str {
        match self {
            VetHow::Reread => "reread",
            VetHow::Reassigned => "reassigned",
        }
    }
}

/// A label paired with the tick mark drawn at it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LabelPair {
    pub value: f64,
    /// The label as read, an exponent written `10^3`.
    pub label: String,
    pub label_box: IBox,
    /// The tick mark's end on the axis line (the end away from the label), picture px.
    pub tick: Pt,
    /// Set when the vetting changed the value: the label as read, and how its value was found instead.
    pub vetted: Option<(String, VetHow)>,
}

/// A label or tick mark that was not used, and why.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnusedMark {
    /// The label's text, or None for a tick mark with no label.
    pub label: Option<String>,
    pub r#box: IBox,
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Bottom,
    Top,
    Left,
    Right,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Bottom => "bottom",
            Side::Top => "top",
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// What an axis that read says beyond its pairs.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AxisRead {
    pub log: bool,
    /// Which edge of the plot the labels were read along.
    pub side: Side,
    /// A second labelled axis on the far edge, not read (the reader takes the FIRST X and Y; a second axis is a
    /// special case for calibrating by hand), or None.
    pub second: Option<Side>,
}

/// One axis: read (`outcome` Ok) or refused with the reason (Err), with the pairs and the unused marks either way.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AxisFromLabels {
    /// 'x' or 'y'.
    pub axis: char,
    pub outcome: Result<AxisRead, String>,
    pub pairs: Vec<LabelPair>,
    pub unused: Vec<UnusedMark>,
    /// The numbers past a break, where the axis leaves out a stretch: `pairs` are then those before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub past: Option<PastBreak>,
}

/// What stands past the break of an axis. New in 3.6.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PastBreak {
    /// Where the break is taken to be: halfway between the last number before it and the first past it.
    pub at: Pt,
    pub pairs: Vec<LabelPair>,
}

impl AxisFromLabels {
    pub fn ok(&self) -> bool {
        self.outcome.is_ok()
    }
}

/// A calibration point: picture px and the data value there.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CalPoint {
    pub px: f64,
    pub py: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AxesFromLabels {
    pub x: AxisFromLabels,
    pub y: AxisFromLabels,
    /// The calibration's four points (x1, x2, y1, y2) when both axes were read.
    pub points: Option<Vec<CalPoint>>,
    /// Where the plot is, set by the picture reader from the frame it found (a drawn figure's frame is read
    /// apart from the labels, by `data_area::drawn_frame`).
    pub data_area: Option<DataArea>,
    /// The boxes of every tick label the picture reader's detector found, numbers or not.
    pub tick_labels: Option<Vec<IBox>>,
    /// The bars the picture reader's detector found. New in 3.8.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bars: Vec<IBox>,
    /// The color key, when the picture reader's detector found one's numbers; Err says why it could not be read.
    #[serde(default)]
    pub key: Option<Result<crate::heatmap_axes::KeyFromLabels, String>>,
    /// The second Y axis, along the right, when `y` was read along the left and this one reads too.
    pub right: Option<AxisFromLabels>,
    /// The value axis has no numbers: its scale is that of the numbers printed on the bars. New in 3.8.
    #[serde(default)]
    pub by_bars: bool,
}

impl AxesFromLabels {
    /// The value axis as the numbers on the bars have it, where it has none of its own.
    pub fn take_bar_scale(&mut self, s: &crate::bar_numbers::BarScale) {
        let area = self.data_area;
        let tick = |at: f64| if s.lying { [at, area.map_or(0.0, |a| a.y + a.height)] } else { [area.map_or(0.0, |a| a.x), at] };
        let pair = |value: f64, at: f64| {
            let [x, y] = tick(at);
            LabelPair { value, label: plottracer_core::model::math_functions::js::number_to_string(value), label_box: IBox { x0: x, y0: y, x1: x, y1: y }, tick: [x, y], vetted: None }
        };
        let axis = if s.lying { &mut self.x } else { &mut self.y };
        axis.outcome = Ok(AxisRead { log: false, side: if s.lying { Side::Bottom } else { Side::Left }, second: None });
        (axis.pairs, axis.unused) = (vec![pair(0.0, s.foot), pair(s.value, s.end)], Vec::new());
        self.by_bars = true;
    }
}

/// A label candidate: a number as printed, or 10 to a printed power.
#[derive(Clone, Debug)]
struct Label {
    str: String,
    value: f64,
    exponent: bool,
    r#box: IBox,
    size: f64,
    /// 0 to 100; 100 for a PDF's own text.
    confidence: f64,
    /// Other reads of the same label, parsed as the figure writes its numbers.
    alternatives: Vec<(String, f64)>,
}

/// A mark drawn at a value: a tick mark (short) or a gridline (long). `at` is its place along the axis,
/// `from`/`to` its extent across it.
#[derive(Clone, Copy, Debug)]
struct Tick {
    at: f64,
    from: f64,
    to: f64,
    grid: bool,
    /// 0 to 1; 1 for a PDF's own drawing.
    confidence: f64,
}

// ---- the number patterns, written out (the TypeScript's regular expressions) ----

fn digit_run(c: &[char], i: usize) -> usize {
    c[i.min(c.len())..].iter().take_while(|ch| ch.is_ascii_digit()).count()
}
fn at(c: &[char], i: usize) -> Option<char> {
    c.get(i).copied()
}

/// `/^[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?$/`
fn is_number(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    let mut i = 0;
    if matches!(at(&c, i), Some('+' | '-')) {
        i += 1;
    }
    let d = digit_run(&c, i);
    if d > 0 {
        i += d;
        if at(&c, i) == Some('.') {
            i += 1;
            i += digit_run(&c, i);
        }
    } else if at(&c, i) == Some('.') && digit_run(&c, i + 1) > 0 {
        i += 1 + digit_run(&c, i + 1);
    } else {
        return false;
    }
    if matches!(at(&c, i), Some('e' | 'E')) {
        let mut j = i + 1;
        if matches!(at(&c, j), Some('+' | '-')) {
            j += 1;
        }
        let e = digit_run(&c, j);
        if e == 0 {
            return false;
        }
        i = j + e;
    }
    i == c.len()
}

/// An optional sign: `[+-]` or, with `minus`, `[+\-\u2212]`.
fn skip_sign(c: &[char], minus: bool) -> usize {
    match at(c, 0) {
        Some('+' | '-') => 1,
        Some('\u{2212}') if minus => 1,
        _ => 0,
    }
}

/// `[1-9]\d{0,2}` then one or more `sep` followed by three digits, from `i`: the index after the groups and the
/// group count, or None.
fn grouped(c: &[char], i: usize, sep: char) -> Option<(usize, usize)> {
    if !matches!(at(c, i), Some('1'..='9')) {
        return None;
    }
    let lead = 1 + digit_run(c, i + 1);
    if lead > 3 {
        return None;
    }
    let mut j = i + lead;
    let mut groups = 0;
    while at(c, j) == Some(sep) && digit_run(c, j + 1) >= 3 {
        // `\d{3}` takes exactly three; a fourth digit then fails the next step, so stop there
        j += 4;
        groups += 1;
        if at(c, j).is_some_and(|ch| ch.is_ascii_digit()) {
            return Some((j, groups));
        }
    }
    Some((j, groups))
}

/// "80 000", with a space between its thousands as SI writes them, is one number: it without the spaces. New in 3.8.
pub(crate) fn spaced_thousands(t: &str) -> Option<String> {
    let c: Vec<char> = t.trim().chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    let (mut j, groups) = grouped(&c, skip_sign(&c, true), ' ')?;
    if groups == 0 {
        return None;
    }
    if matches!(at(&c, j), Some('.' | ',')) && digit_run(&c, j + 1) > 0 {
        j += 1 + digit_run(&c, j + 1);
    }
    (j == c.len()).then(|| c.into_iter().filter(|c| *c != ' ').collect())
}

/// `/^[+\-\u2212]?[1-9]\d{0,2}(\.\d{3})+(,\d+)?$/`
fn is_dot_thousands(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    let i = skip_sign(&c, true);
    let Some((mut j, groups)) = grouped(&c, i, '.') else { return false };
    if groups == 0 {
        return false;
    }
    if at(&c, j) == Some(',') {
        let d = digit_run(&c, j + 1);
        if d == 0 {
            return false;
        }
        j += 1 + d;
    }
    j == c.len()
}

/// `/^[+-]?[1-9]\d{0,2}(,\d{3})+(\.\d+)?$/`
fn is_comma_thousands(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    let i = skip_sign(&c, false);
    let Some((mut j, groups)) = grouped(&c, i, ',') else { return false };
    if groups == 0 {
        return false;
    }
    if at(&c, j) == Some('.') {
        let d = digit_run(&c, j + 1);
        if d == 0 {
            return false;
        }
        j += 1 + d;
    }
    j == c.len()
}

/// `/^[+\-\u2212]?[1-9]\d{0,2}(\.\d{3}){2,}/` (a prefix)
fn starts_dot_thousands_twice(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    let i = skip_sign(&c, true);
    grouped(&c, i, '.').is_some_and(|(_, g)| g >= 2)
}

/// Digits, `sep`, digits, and nothing else after an optional sign: the two digit runs.
fn split_on(t: &str, sep: char, minus: bool) -> Option<(String, String)> {
    let c: Vec<char> = t.chars().collect();
    let i = skip_sign(&c, minus);
    let d1 = digit_run(&c, i);
    if d1 == 0 || at(&c, i + d1) != Some(sep) {
        return None;
    }
    let d2 = digit_run(&c, i + d1 + 1);
    if i + d1 + 1 + d2 != c.len() {
        return None;
    }
    Some((c[i..i + d1].iter().collect(), c[i + d1 + 1..].iter().collect()))
}

/// `/^[+-]?\d+,\d+$/`
fn is_simple_decimal_comma(t: &str) -> bool {
    split_on(t, ',', false).is_some_and(|(_, b)| !b.is_empty())
}

/// `/^[+\-\u2212]?(0S\d+|\d+S\d{1,2}|\d+S\d{4,})$/` for the separator S: DECIMAL_COMMA and DOT_DECIMAL.
fn is_only_decimal(t: &str, sep: char) -> bool {
    match split_on(t, sep, true) {
        None => false,
        Some((a, b)) => (a == "0" && !b.is_empty()) || matches!(b.len(), 1 | 2) || b.len() >= 4,
    }
}

/// `/^(1e[+-]?\d+|×\s*10\^[+-]?\d+)$/i`
fn is_scale_factor(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    let exp_tail = |j: usize| -> bool {
        let mut j = j;
        if matches!(at(&c, j), Some('+' | '-')) {
            j += 1;
        }
        let d = digit_run(&c, j);
        d > 0 && j + d == c.len()
    };
    if at(&c, 0) == Some('1') && matches!(at(&c, 1), Some('e' | 'E')) {
        return exp_tail(2);
    }
    if at(&c, 0) == Some('\u{d7}') {
        let mut j = 1;
        while at(&c, j).is_some_and(is_space) {
            j += 1;
        }
        if at(&c, j) == Some('1') && at(&c, j + 1) == Some('0') && at(&c, j + 2) == Some('^') {
            return exp_tail(j + 3);
        }
    }
    false
}

/// `/^([-\u2212,.]|\d+)$/`
fn is_piece(t: &str) -> bool {
    let c: Vec<char> = t.chars().collect();
    (c.len() == 1 && matches!(c[0], '-' | '\u{2212}' | ',' | '.')) || (!c.is_empty() && c.iter().all(|ch| ch.is_ascii_digit()))
}

/// A label without a trailing percent sign: "95%" is the number 95, as printed (the unit is the axis's).
fn unsigned(s: &str) -> String {
    let t = trim(s);
    match t.strip_suffix('%') {
        Some(rest) => rest.trim_end_matches(is_space).to_string(),
        None => t.to_string(),
    }
}

/// How the figure writes its numbers, decided once from all its labels.
#[derive(Clone, Copy, Debug, Default)]
struct NumberStyle {
    /// "0,5" means a half.
    decimal_comma: bool,
    /// "1.000" means a thousand.
    dot_thousands: bool,
}

/// A printed number, the minus sign (U+2212) understood, and commas and dots as the figure uses them.
fn parse_number(s: &str, style: NumberStyle) -> Option<f64> {
    let number = s.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '\u{2212}' | '+' | ' '))).unwrap_or(s.len());
    let thousands = !style.decimal_comma && is_comma_thousands(trim(&s[..number]));
    if let Some(degrees) = parse_degrees(&if thousands { s.replace(',', "") } else { s.to_string() }) {
        return Some(degrees);
    }
    let mut t: String = unsigned(s).replace('\u{2212}', "-").chars().filter(|c| !matches!(c, '\u{2009}' | '\u{202f}' | '\u{a0}')).collect();
    if style.dot_thousands && is_dot_thousands(&t) {
        t = t.replace('.', "").replacen(',', ".", 1);
    } else if style.decimal_comma && is_simple_decimal_comma(&t) {
        t = t.replacen(',', ".", 1);
    } else if is_comma_thousands(&t) {
        t = t.replace(',', "");
    }
    if !is_number(&t) {
        return None;
    }
    Some(string_to_number(&t))
}

fn union(bs: &[IBox]) -> IBox {
    IBox {
        x0: js::min_of(bs.iter().map(|b| b.x0)),
        y0: js::min_of(bs.iter().map(|b| b.y0)),
        x1: js::max_of(bs.iter().map(|b| b.x1)),
        y1: js::max_of(bs.iter().map(|b| b.y1)),
    }
}

/// Pieces of text that touch on one line, at one size, joined when together they make a number: a minus set
/// apart, a decimal comma set as its own piece. Pieces further apart than a quarter of their size are separate.
fn join_touching(text: &[PlacedText]) -> Vec<PlacedText> {
    let same_line = |a: &PlacedText, b: &PlacedText| {
        let overlap = js::min(a.r#box.y1, b.r#box.y1) - js::max(a.r#box.y0, b.r#box.y0);
        (b.size - a.size).abs() <= 0.15 * a.size
            && overlap >= 0.5 * js::min(a.r#box.y1 - a.r#box.y0, b.r#box.y1 - b.r#box.y0)
            && b.r#box.x0 >= a.r#box.x1 - 0.2 * a.size
            && b.r#box.x0 <= a.r#box.x1 + 0.25 * a.size
    };
    let mut used = vec![false; text.len()];
    let mut out = Vec::new();
    for (i, a) in text.iter().enumerate() {
        if used[i] {
            continue;
        }
        if !is_piece(trim(&a.str)) {
            out.push(a.clone());
            continue;
        }
        let mut chain = vec![i];
        loop {
            let last = &text[*chain.last().unwrap()];
            let j = text.iter().enumerate().position(|(k, b)| !used[k] && !chain.contains(&k) && is_piece(trim(&b.str)) && same_line(last, b));
            match j {
                Some(j) => chain.push(j),
                None => break,
            }
        }
        let s: String = chain.iter().map(|&k| trim(&text[k].str)).collect();
        if chain.len() > 1 && parse_number(&s, NumberStyle { decimal_comma: true, dot_thousands: false }).is_some() {
            for &k in &chain {
                used[k] = true;
            }
            let bs: Vec<IBox> = chain.iter().map(|&k| text[k].r#box).collect();
            let conf: Vec<f64> = chain.iter().filter_map(|&k| text[k].confidence).collect();
            out.push(PlacedText {
                str: s,
                size: a.size,
                r#box: union(&bs),
                confidence: if conf.is_empty() { None } else { Some(js::min_of(conf.iter().copied())) },
                alternatives: None,
            });
        } else {
            out.push(a.clone());
        }
    }
    out
}

/// The page's labels: numbers, with "10" and a smaller raised number after it joined into 10 to that power, and
/// scale factors kept apart. The number style is decided from all the labels: a dot with three digits after it
/// is a thousands separator unless the figure shows real decimal dots (and thousands step in round amounts, so
/// every three-digit group must be a multiple of 50); on a figure with decimal commas a dot can only be one.
fn labels_of(pieces: &[PlacedText]) -> (Vec<Label>, Vec<PlacedText>) {
    let text = join_touching(pieces);
    let decimal_comma = text.iter().any(|t| is_only_decimal(&unsigned(&t.str), ','));
    let dotted: Vec<String> = text.iter().map(|t| unsigned(&t.str)).filter(|t| is_dot_thousands(t)).collect();
    let round_groups = dotted.iter().all(|t| {
        let head = t.split(',').next().unwrap_or("");
        let c: Vec<char> = head.chars().collect();
        let mut ok = true;
        let mut i = 0;
        while i < c.len() {
            if c[i] == '.' && digit_run(&c, i + 1) >= 3 {
                let g: String = c[i + 1..i + 4].iter().collect();
                if string_to_number(&g) % 50.0 != 0.0 {
                    ok = false;
                }
                i += 4;
            } else {
                i += 1;
            }
        }
        ok
    });
    let dot_thousands = decimal_comma
        || text.iter().any(|t| starts_dot_thousands_twice(trim(&t.str)))
        || (!dotted.is_empty() && round_groups && !text.iter().any(|t| is_only_decimal(&unsigned(&t.str), '.')));
    let style = NumberStyle { decimal_comma, dot_thousands };
    let mut used = vec![false; text.len()];
    let mut labels = Vec::new();
    let mut factors = Vec::new();
    for (i, a) in text.iter().enumerate() {
        let base = trim(&a.str).replace('\u{2212}', "-");
        if base != "10" && base != "-10" && base != "\u{d7}10" && base != "\u{d7}\u{2009}10" {
            continue;
        }
        // the exponent: smaller, starting at the base's right end, raised above its baseline
        let j = text.iter().enumerate().position(|(k, b)| {
            if k == i || used[k] {
                return false;
            }
            let Some(n) = parse_number(&b.str, NumberStyle::default()) else { return false };
            n.is_finite()
                && n.fract() == 0.0
                && b.size < 0.85 * a.size
                && b.r#box.x0 >= a.r#box.x1 - 0.3 * a.size
                && b.r#box.x0 <= a.r#box.x1 + 0.5 * a.size
                && b.r#box.y1 < a.r#box.y1 - 0.25 * a.size
                && b.r#box.y0 >= a.r#box.y0 - a.size
        });
        let Some(j) = j else { continue };
        used[i] = true;
        used[j] = true;
        let e = parse_number(&text[j].str, NumberStyle::default()).unwrap();
        let b = text[j].r#box;
        let bx = IBox { x0: js::min(a.r#box.x0, b.x0), y0: js::min(a.r#box.y0, b.y0), x1: js::max(a.r#box.x1, b.x1), y1: js::max(a.r#box.y1, b.y1) };
        if base.starts_with('\u{d7}') {
            factors.push(PlacedText { str: format!("\u{d7}10^{}", js::num_to_string(e)), r#box: bx, size: a.size, confidence: None, alternatives: None });
            continue;
        }
        labels.push(Label {
            str: format!("{base}^{}", js::num_to_string(e)),
            value: if base.starts_with('-') { -1.0 } else { 1.0 } * js::pow(10.0, e),
            exponent: true,
            r#box: bx,
            size: a.size,
            confidence: js::min(a.confidence.unwrap_or(100.0), text[j].confidence.unwrap_or(100.0)),
            alternatives: Vec::new(),
        });
    }
    let powers = labels.iter().any(|l| l.exponent) || text.iter().any(|t| trim(&t.str).starts_with("10^"));
    for (i, t) in text.iter().enumerate() {
        if used[i] {
            continue;
        }
        if is_scale_factor(&trim(&t.str).replace('\u{2212}', "-")) {
            factors.push(t.clone());
            continue;
        }
        // a power the picture reader put together (`printed_power`)
        if let Some(e) = trim(&t.str).strip_prefix("10^").and_then(|e| e.parse::<i32>().ok()) {
            labels.push(Label {
                str: trim(&t.str).to_string(),
                value: js::pow(10.0, f64::from(e)),
                exponent: true,
                r#box: t.r#box,
                size: t.size,
                confidence: t.confidence.unwrap_or(100.0),
                alternatives: Vec::new(),
            });
            continue;
        }
        // beside other powers of ten a ring is a small 0: ten to the power 0, or a misread one, but not ten degrees
        if powers && matches!(trim(&t.str).strip_prefix("10"), Some("\u{b0}" | "\u{ba}" | "\u{2da}")) {
            continue;
        }
        if let Some(v) = parse_number(&t.str, style) {
            labels.push(Label {
                str: trim(&t.str).to_string(),
                value: v,
                exponent: false,
                r#box: t.r#box,
                size: t.size,
                confidence: t.confidence.unwrap_or(100.0),
                alternatives: t.alternatives.iter().flatten().filter_map(|a| parse_number(a, style).map(|v| (a.clone(), v))).collect(),
            });
        }
    }
    over_the_date_line(&mut labels);
    (labels, factors)
}

/// A map with west to the right of east goes over the 180th meridian: 170° W is 190 there, so that the values run on.
fn over_the_date_line(labels: &mut [Label]) {
    let side = |l: &Label, c: char| parse_degrees(&l.str).is_some() && l.str.contains(c);
    let east = labels.iter().filter(|l| side(l, 'E')).map(|l| l.r#box.x1).fold(f64::NEG_INFINITY, f64::max);
    let west = labels.iter().filter(|l| side(l, 'W')).map(|l| l.r#box.x0).fold(f64::INFINITY, f64::min);
    if east.is_finite() && west.is_finite() && east < west {
        labels.iter_mut().filter(|l| side(l, 'W')).for_each(|l| l.value += 360.0);
    }
}

/// The straight strokes across each axis: vertical ones for X, horizontal ones for Y.
fn ticks_of(d: &PlacedDrawing, width: f64, height: f64) -> (Vec<Tick>, Vec<Tick>) {
    let k = d.px_per_pt;
    let (mut x, mut y) = (Vec::new(), Vec::new());
    let inside = |p: &Pt| p[0] >= 0.0 && p[0] <= width && p[1] >= 0.0 && p[1] <= height;
    for s in &d.shapes {
        if !s.stroked {
            continue;
        }
        for sp in &s.subs {
            if sp.len() != 2 {
                continue;
            }
            let (p, q) = (sp[0], sp[1]);
            if !inside(&p) || !inside(&q) {
                continue;
            }
            let (dx, dy) = ((q[0] - p[0]).abs(), (q[1] - p[1]).abs());
            let len = js::hypot2(dx, dy);
            if len < 0.8 * k {
                continue;
            }
            let grid = len > 12.0 * k;
            let confidence = s.confidence.unwrap_or(1.0);
            if dx <= 0.01 * len {
                x.push(Tick { at: (p[0] + q[0]) / 2.0, from: js::min(p[1], q[1]), to: js::max(p[1], q[1]), grid, confidence });
            } else if dy <= 0.01 * len {
                y.push(Tick { at: (p[1] + q[1]) / 2.0, from: js::min(p[0], q[0]), to: js::max(p[0], q[0]), grid, confidence });
            }
        }
    }
    (x, y)
}

/// Numbers whose minus sign is drawn and not among the text, as matplotlib's PDFs have it: a short filled bar just left
/// of the number, at the height of a minus. A mark that also stands before a zero of the same height is no sign (a tick
/// between the axis and its number).
fn with_drawn_minus(d: &PlacedDrawing, text: Vec<PlacedText>) -> Vec<PlacedText> {
    let bar = |s: &PlacedShape| -> Option<IBox> {
        let [p] = s.subs.as_slice() else { return None };
        let (x0, x1) = (js::min_of(p.iter().map(|p| p[0])), js::max_of(p.iter().map(|p| p[0])));
        let (y0, y1) = (js::min_of(p.iter().map(|p| p[1])), js::max_of(p.iter().map(|p| p[1])));
        let edge = 0.05 * (y1 - y0);
        let square = p.len() >= 4 && p.iter().all(|p| js::min(p[0] - x0, x1 - p[0]) <= edge && js::min(p[1] - y0, y1 - p[1]) <= edge);
        (s.filled && square && x1 - x0 > 3.0 * (y1 - y0)).then_some(IBox { x0, y0, x1, y1 })
    };
    let bars: Vec<IBox> = d.shapes.iter().filter_map(bar).collect();
    let level = |t: &PlacedText| t.r#box.y1 - t.r#box.y0 <= 1.3 * t.size;
    let sign_of = |t: &PlacedText| {
        let (size, b) = (t.size, &t.r#box);
        bars.iter().find(|m| {
            let (gap, mid) = (b.x0 - m.x1, (m.y0 + m.y1) / 2.0);
            level(t) && (-0.05..=0.3).contains(&(gap / size)) && (0.3..=1.0).contains(&((m.x1 - m.x0) / size)) && (m.y1 - m.y0) <= 0.2 * size && mid > b.y0 + 0.3 * size && mid < b.y1 - 0.15 * size
        })
    };
    let begins_with_digit = |t: &PlacedText| trim(&t.str).starts_with(|c: char| c.is_ascii_digit() || c == '.');
    let zero = |t: &PlacedText| parse_number(&t.str, NumberStyle::default()) == Some(0.0);
    let ticks: Vec<f64> = text.iter().filter(|t| zero(t) && sign_of(t).is_some()).map(|t| t.size).collect();
    text.iter()
        .map(|t| match sign_of(t).filter(|_| begins_with_digit(t) && !ticks.iter().any(|s| (s - t.size).abs() < 0.05 * s)) {
            Some(m) => PlacedText { str: format!("\u{2212}{}", trim(&t.str)), r#box: IBox { x0: js::min(m.x0, t.r#box.x0), ..t.r#box }, ..t.clone() },
            None => t.clone(),
        })
        .collect()
}

/// Tick marks (indices) grouped into rows that share their extent across the axis; a mark painted twice counts once.
fn rows_of(ticks: &[Tick], k: f64) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..ticks.len()).collect();
    js::sort_by(&mut order, |&a, &b| ticks[a].at - ticks[b].at);
    let near = 0.25 * k;
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for t in order {
        let tk = ticks[t];
        match rows.iter_mut().find(|r| (ticks[r[0]].from - tk.from).abs() <= near && (ticks[r[0]].to - tk.to).abs() <= near) {
            None => rows.push(vec![t]),
            Some(row) => {
                if !row.iter().any(|&u| (ticks[u].at - tk.at).abs() < 0.05 * k) {
                    row.push(t);
                }
            }
        }
    }
    rows
}

/// A pair: indices of a tick and a label.
type Pair = (usize, usize);

/// Pairs split where their values turn back or repeat AND the spacing breaks there (over 1.5 times the usual
/// spacing, or under 0.6 of it): stacked or side-by-side panels share an axis line's extent, and each is an axis
/// of its own. Neither alone is enough: a log axis's spacing is uneven by nature, and an axis printed 0, 2, 4, 9,
/// 8, 10 turns back at an ordinary spacing (one misprinted axis, refused rather than half read).
fn panel_runs(pairs: &[Pair], ticks: &[Tick], labels: &[Label]) -> Vec<Vec<Pair>> {
    let mut sorted = pairs.to_vec();
    js::sort_by(&mut sorted, |a, b| ticks[a.0].at - ticks[b.0].at);
    if sorted.len() < 3 {
        return vec![sorted];
    }
    let gaps: Vec<f64> = sorted.windows(2).map(|w| ticks[w[1].0].at - ticks[w[0].0].at).collect();
    let mut g2 = gaps.clone();
    js::sort_numbers(&mut g2);
    let usual = g2[gaps.len() >> 1];
    let mut runs: Vec<Vec<Pair>> = vec![vec![sorted[0]]];
    let mut dir = 0.0;
    for i in 1..sorted.len() {
        let d = js::sign(labels[sorted[i].1].value - labels[sorted[i - 1].1].value);
        let turns = d == 0.0 || (dir != 0.0 && d != dir);
        let breaks = gaps[i - 1] > 1.5 * usual || gaps[i - 1] < 0.6 * usual;
        if turns && breaks {
            runs.push(vec![sorted[i]]);
            dir = 0.0;
            continue;
        }
        let run = runs.last_mut().unwrap();
        if !run.is_empty() {
            dir = d;
        }
        run.push(sorted[i]);
    }
    runs
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scale {
    Linear,
    Log,
}

/// Does one linear or one log scale fit the pairs? Positions in px against values, every pair within half a pixel
/// (or 0.2% of their span) of the fit.
fn fits(pos: &[f64], val: &[f64]) -> bool {
    let n = pos.len() as f64;
    let mv = val.iter().fold(0.0, |a, v| a + v) / n;
    let mp = pos.iter().fold(0.0, |a, v| a + v) / n;
    let (mut sxx, mut sxy) = (0.0, 0.0);
    for i in 0..pos.len() {
        sxx += js::pow(val[i] - mv, 2.0);
        sxy += (val[i] - mv) * (pos[i] - mp);
    }
    if sxx == 0.0 || sxy == 0.0 {
        return false;
    }
    let b = sxy / sxx;
    let a = mp - b * mv;
    let span = js::max_of(pos.iter().copied()) - js::min_of(pos.iter().copied());
    if span <= 0.0 {
        return false;
    }
    let tol = js::max(0.5, 0.002 * span);
    pos.iter().zip(val).all(|(p, v)| (a + b * v - p).abs() <= tol)
}

/// Whether the pairs fit one scale, and which. Exponent labels fit only a log one.
fn scale_of(pairs: &[Pair], ticks: &[Tick], labels: &[Label]) -> Option<Scale> {
    if pairs.len() < 2 {
        return None;
    }
    let mut sorted = pairs.to_vec();
    js::sort_by(&mut sorted, |a, b| ticks[a.0].at - ticks[b.0].at);
    let pos: Vec<f64> = sorted.iter().map(|q| ticks[q.0].at).collect();
    let val: Vec<f64> = sorted.iter().map(|q| labels[q.1].value).collect();
    if !sorted.iter().any(|q| labels[q.1].exponent) && fits(&pos, &val) {
        return Some(Scale::Linear);
    }
    if val.iter().all(|&v| v > 0.0) && fits(&pos, &val.iter().map(|&v| js::log10(v)).collect::<Vec<_>>()) {
        return Some(Scale::Log);
    }
    None
}

/// Pair each label with the tick mark of `row` drawn at it, on one side (`far`: below X, right of Y). One label
/// per mark, the nearest; pairs in the order their marks were first claimed.
fn pair_row(row: &[usize], ticks: &[Tick], labels: &[Label], axis_x: bool, far: bool, k: f64) -> Vec<Pair> {
    let from = ticks[row[0]].from;
    let to = ticks[row[0]].to;
    let mut best: Vec<(usize, usize, f64)> = Vec::new();
    for (li, l) in labels.iter().enumerate() {
        let (lo, hi) = if axis_x { (l.r#box.y0, l.r#box.y1) } else { (l.r#box.x0, l.r#box.x1) };
        // a level label's middle is its digits' middle, about a third of its size above the baseline; a label
        // turned along the axis has its run's middle
        let level = l.r#box.y1 - l.r#box.y0 <= 1.3 * l.size;
        let mid = if axis_x {
            (l.r#box.x0 + l.r#box.x1) / 2.0
        } else if level {
            l.r#box.y1 - 0.35 * l.size
        } else {
            (l.r#box.y0 + l.r#box.y1) / 2.0
        };
        let gap = if far { lo - to } else { from - hi };
        // just beyond the marks' end; a label's ascenders may reach a little into an inward tick's line
        if gap < -js::max(0.5 * k, 0.15 * l.size) || gap > js::max(2.0 * l.size, 12.0 * k) {
            continue;
        }
        let tol = js::max(0.5 * k, 0.2 * l.size);
        let mut tick = None;
        let mut off = f64::INFINITY;
        for &t in row {
            let o = (ticks[t].at - mid).abs();
            if o <= tol && o < off {
                tick = Some(t);
                off = o;
            }
        }
        let Some(t) = tick else { continue };
        match best.iter_mut().find(|e| e.0 == t) {
            None => best.push((t, li, off)),
            Some(e) => {
                if off < e.2 {
                    e.1 = li;
                    e.2 = off;
                }
            }
        }
    }
    best.into_iter().map(|(t, l, _)| (t, l)).collect()
}

/// Vetting the pairs before refusing an axis: two pairs per axis are enough to calibrate, so one pair that does
/// not fit must not cost the whole axis. If at least two other pairs have HIGH confidence, a pair that disagrees
/// with them is checked in this order: the tick mark's placement; another read of the value; if the mark is in
/// the right place, the value its neighbors give it; otherwise it is set aside. Corrections only when the pairs
/// that agree outnumber those that do not, and a pair a pixel or two off whose mark is on the spacing agrees.
/// A PDF's own text and drawing count as exact.
const HIGH_LABEL: f64 = 80.0;
const HIGH_MARK: f64 = 0.5;

struct VetPair {
    tick: usize,
    label: usize,
    value: f64,
    vetted: Option<(String, VetHow)>,
}

struct Vetted {
    pairs: Vec<VetPair>,
    aside: Vec<(usize, &'static str)>,
    scale: Scale,
}

#[derive(Clone, Copy)]
struct Fit {
    a: f64,
    b: f64,
}

fn lsq(ps: &[(f64, f64)]) -> Option<Fit> {
    let n = ps.len() as f64;
    let mv = ps.iter().fold(0.0, |s, &(_, v)| s + v) / n;
    let mp = ps.iter().fold(0.0, |s, &(p, _)| s + p) / n;
    let svv = ps.iter().fold(0.0, |s, &(_, v)| s + js::pow(v - mv, 2.0));
    if !(svv > 0.0) {
        return None;
    }
    let b = ps.iter().fold(0.0, |s, &(p, v)| s + (v - mv) * (p - mp)) / svv;
    if b == 0.0 { None } else { Some(Fit { a: mp - b * mv, b }) }
}

fn vet_pairs(pairs: &[Pair], row: &[usize], ticks: &[Tick], labels: &[Label], axis_x: bool, k: f64) -> Option<Vetted> {
    let lv = |q: &Pair| labels[q.1].value;
    let ta = |q: &Pair| ticks[q.0].at;
    let strong: Vec<Pair> = pairs.iter().copied().filter(|q| labels[q.1].confidence >= HIGH_LABEL && ticks[q.0].confidence >= HIGH_MARK).collect();
    let span = js::max_of(pairs.iter().map(ta)) - js::min_of(pairs.iter().map(ta));
    let tol = js::max(0.5 * k, 0.005 * span);
    let strict = js::max(0.5, 0.002 * span);
    let fs = |scale: Scale, v: f64| if scale == Scale::Log { js::log10(v) } else { v };
    struct Best {
        scale: Scale,
        fit: Fit,
        anchors: Vec<Pair>,
        support: usize,
    }
    let mut best: Option<Best> = None;
    for scale in [Scale::Linear, Scale::Log] {
        if scale == Scale::Linear && pairs.iter().any(|q| labels[q.1].exponent) {
            continue;
        }
        if scale == Scale::Log && strong.iter().any(|q| lv(q) <= 0.0) {
            continue;
        }
        let f = |v: f64| fs(scale, v);
        let mut group: Vec<Pair> = Vec::new();
        for i in 0..strong.len() {
            for j in i + 1..strong.len() {
                let Some(fit) = lsq(&[(ta(&strong[i]), f(lv(&strong[i]))), (ta(&strong[j]), f(lv(&strong[j])))]) else { continue };
                let g: Vec<Pair> = strong.iter().copied().filter(|q| (fit.a + fit.b * f(lv(q)) - ta(q)).abs() <= tol).collect();
                if g.len() > group.len() {
                    group = g;
                }
            }
        }
        if group.len() < 2 {
            continue;
        }
        let pts: Vec<(f64, f64)> = group.iter().map(|q| (ta(q), f(lv(q)))).collect();
        let Some(fit) = lsq(&pts) else { continue };
        if group.iter().any(|q| (fit.a + fit.b * f(lv(q)) - ta(q)).abs() > tol) {
            continue;
        }
        let support = pairs.iter().filter(|q| (scale == Scale::Linear || lv(q) > 0.0) && (fit.a + fit.b * f(lv(q)) - ta(q)).abs() <= tol).count();
        let better = match &best {
            None => true,
            Some(b) => support > b.support || (support == b.support && group.len() > b.anchors.len()),
        };
        if better {
            best = Some(Best { scale, fit, anchors: group, support });
        }
    }
    let Best { scale, fit, anchors, .. } = best?;
    let f = |v: f64| fs(scale, v);
    let at_v = |v: f64| fit.a + fit.b * f(v);
    let value_at = |pos: f64| (pos - fit.a) / fit.b;
    let mut sorted = anchors.clone();
    js::sort_by(&mut sorted, |p, q| f(lv(p)) - f(lv(q)));
    let gaps: Vec<f64> = sorted.windows(2).map(|w| f(lv(&w[1])) - f(lv(&w[0]))).filter(|&g| g > 1e-12).collect();
    let step = if gaps.is_empty() { None } else { Some(js::min_of(gaps.iter().copied())) };
    let base = f(lv(&sorted[0]));
    // "the right place": where the anchors' spacing puts a mark, within the picture-noise tolerance in pixels.
    // `base`, `step` and the snapped value are already on the scale (a log axis's are logs), so the position is
    // `a + b * snapped`, not `at_v(snapped)`, which would take the log a second time (v2.9.1).
    let on_spacing = |pos: f64| step.is_some_and(|s| (fit.a + fit.b * (base + js::round((value_at(pos) - base) / s) * s) - pos).abs() <= tol);
    let digits = anchors
        .iter()
        .map(|q| {
            let s = js::num_to_string(lv(q));
            s.split('.').nth(1).map_or(0, |d| d.chars().count())
        })
        .fold(0usize, usize::max);
    let tidy = |v: f64| string_to_number(&js::to_fixed(v, 12.min(digits + 2)));
    let mut out = Vetted { pairs: anchors.iter().map(|q| VetPair { tick: q.0, label: q.1, value: lv(q), vetted: None }).collect(), aside: Vec::new(), scale };
    let mut taken: Vec<usize> = pairs.iter().map(|q| q.0).collect();
    let mid = |l: &Label| if axis_x { (l.r#box.x0 + l.r#box.x1) / 2.0 } else { (l.r#box.y0 + l.r#box.y1) / 2.0 };
    let fits_at = |v: f64, pos: f64| (scale == Scale::Linear || v > 0.0) && (at_v(v) - pos).abs() <= strict;
    let snap_at = |pos: f64| step.map(|s| base + js::round((value_at(pos) - base) / s) * s);
    let agrees = |q: &Pair| fits_at(lv(q), ta(q)) || ((scale == Scale::Linear || lv(q) > 0.0) && (at_v(lv(q)) - ta(q)).abs() <= tol);
    let others: Vec<Pair> = pairs.iter().copied().filter(|q| !anchors.contains(q)).collect();
    let disagree = others.iter().filter(|q| !agrees(q)).count();
    if disagree >= anchors.len() + (others.len() - disagree) {
        return None;
    }
    let unfold = |v: f64| if scale == Scale::Log { js::pow(10.0, v) } else { v };
    for q in &others {
        let l = &labels[q.1];
        if agrees(q) {
            out.pairs.push(VetPair { tick: q.0, label: q.1, value: l.value, vetted: None });
            continue;
        }
        // 1. the tick mark's placement: off the spacing, a free mark on it at the label, else aside
        if !on_spacing(ta(q)) {
            let free = row.iter().copied().find(|&t| {
                !taken.contains(&t) && on_spacing(ticks[t].at) && (ticks[t].at - mid(l)).abs() <= js::max(tol, 0.25 * l.size) && (at_v(l.value) - ticks[t].at).abs() <= tol
            });
            if let Some(t) = free {
                taken.push(t);
                out.pairs.push(VetPair { tick: t, label: q.1, value: l.value, vetted: None });
                continue;
            }
            out.aside.push((q.1, "it does not fit the other labels, and its tick mark is off their spacing"));
            continue;
        }
        // 2. reread the value
        if let Some(alt) = l.alternatives.iter().find(|a| fits_at(a.1, ta(q))) {
            out.pairs.push(VetPair { tick: q.0, label: q.1, value: alt.1, vetted: Some((l.str.clone(), VetHow::Reread)) });
            continue;
        }
        // 3. the mark is in the right place, the value is wrong: the value its neighbors give it
        if step.is_some() {
            let v = snap_at(ta(q)).unwrap();
            let fixed = tidy(unfold(v));
            if (fixed - l.value).abs() <= 1e-9 * js::max(1.0, l.value.abs()) {
                out.aside.push((q.1, "it does not fit the other labels, and its tick mark is off their spacing"));
                continue;
            }
            out.pairs.push(VetPair { tick: q.0, label: q.1, value: fixed, vetted: Some((l.str.clone(), VetHow::Reassigned)) });
            continue;
        }
        // 4. none of these
        out.aside.push((q.1, "it does not fit the other labels, and no other read or value from its neighbors fits it"));
    }
    if out.pairs.len() >= 2 { Some(out) } else { None }
}

/// An axis that leaves out a stretch: its numbers in two groups, one after the other, each on a scale of its own of the
/// same kind and the same way, with values left out between them. Two numbers always agree, so at least one group has
/// three; and no number of one group stands where the other's scale has it, as one misread number leaves the ones after
/// it. The group of the smaller values comes first.
fn broken_scales(pairs: &[Pair], ticks: &[Tick], labels: &[Label], k: f64) -> Option<(Scale, [Vec<Pair>; 2])> {
    let mut sorted = pairs.to_vec();
    js::sort_by(&mut sorted, |a, b| labels[a.1].value - labels[b.1].value);
    let at: Vec<f64> = sorted.iter().map(|q| ticks[q.0].at).collect();
    let way = js::sign(at[at.len() - 1] - at[0]);
    if sorted.len() < 5 || way == 0.0 || at.windows(2).any(|w| (w[1] - w[0]) * way <= 0.0) {
        return None;
    }
    let spacing = js::min_of(at.windows(2).map(|w| (w[1] - w[0]).abs()));
    let tol = js::max(0.5 * k, 0.005 * (at[at.len() - 1] - at[0]).abs());
    for scale in [Scale::Linear, Scale::Log] {
        let val: Vec<f64> = sorted.iter().map(|q| if scale == Scale::Log { js::log10(labels[q.1].value) } else { labels[q.1].value }).collect();
        if val.iter().any(|v| !v.is_finite()) || (scale == Scale::Linear && sorted.iter().any(|q| labels[q.1].exponent)) {
            continue;
        }
        for n in 2..=sorted.len() - 2 {
            let of = |r: std::ops::Range<usize>| lsq(&r.clone().map(|i| (at[i], val[i])).collect::<Vec<_>>()).map(|f| (f, r));
            let (Some((low, l)), Some((high, h))) = (of(0..n), of(n..sorted.len())) else { continue };
            let off = |f: &Fit, i: usize| (f.a + f.b * val[i] - at[i]) * way;
            let own = l.clone().all(|i| off(&low, i).abs() <= tol) && h.clone().all(|i| off(&high, i).abs() <= tol);
            // the scale of the lower group would have the others further on, by half a step at the least; and the reverse
            let left_out = h.clone().all(|i| off(&low, i) >= spacing / 2.0) && l.clone().all(|i| off(&high, i) <= -spacing / 2.0);
            if own && left_out && low.b * way > 0.0 && high.b * way > 0.0 {
                return Some((scale, [sorted[l].to_vec(), sorted[h].to_vec()]));
            }
        }
    }
    None
}

/// Why numbers that were read give no axis when they are not of one scale.
pub(crate) const NO_ONE_SCALE: &str = "the labels do not fit one linear or one log scale";

/// `only_far`: only labels right of their Y ticks (under their X ticks). `corrected`: a number that does not fit the
/// others' scale is reread or taken from its neighbors.
fn read_axis(axis_x: bool, only_far: bool, corrected: bool, ticks: &[Tick], labels: &[Label], factors: &[PlacedText], k: f64) -> AxisFromLabels {
    let axis = if axis_x { 'x' } else { 'y' };
    let tick_box = |t: &Tick| if axis_x { IBox { x0: t.at, y0: t.from, x1: t.at, y1: t.to } } else { IBox { x0: t.from, y0: t.at, x1: t.to, y1: t.at } };
    struct Cand {
        row: Vec<usize>,
        pairs: Vec<Pair>,
        far: bool,
        scale: Option<Scale>,
    }
    let mut candidates: Vec<Cand> = Vec::new();
    for row in rows_of(ticks, k) {
        for far in [true, false].into_iter().filter(|far| *far || !only_far) {
            for pairs in panel_runs(&pair_row(&row, ticks, labels, axis_x, far, k), ticks, labels) {
                if !pairs.is_empty() {
                    let scale = scale_of(&pairs, ticks, labels);
                    candidates.push(Cand { row: row.clone(), pairs, far, scale });
                }
            }
        }
    }
    // The FIRST axis: X along the bottom, Y along the left, when it reads; the far edge only when it is the
    // figure's only one. Then the most pairs wins, a candidate that fits one scale before one that does not, so
    // long as it holds at least half the most pairs; on a tie, tick marks before gridlines.
    let first = |c: &Cand| if axis_x { c.far } else { !c.far };
    let reads = |c: &Cand| c.scale.is_some() && c.pairs.len() >= 2;
    let most = candidates.iter().map(|c| c.pairs.len()).max().unwrap_or(0);
    let most_first = candidates.iter().filter(|c| first(c)).map(|c| c.pairs.len()).max().unwrap_or(0);
    let rank = |c: &Cand| -> f64 {
        (if first(c) && reads(c) && c.pairs.len() * 2 >= most_first { 2e6 } else { 0.0 })
            + (if c.scale.is_some() && c.pairs.len() * 2 >= most { 1e6 } else { 0.0 })
            + c.pairs.len() as f64 * 2.0
            + if ticks[c.row[0]].grid { 0.0 } else { 1.0 }
    };
    let mut pick: Option<usize> = None;
    for (i, c) in candidates.iter().enumerate() {
        if pick.is_none_or(|b| rank(c) > rank(&candidates[b])) {
            pick = Some(i);
        }
    }
    let Some(pick) = pick else {
        return AxisFromLabels { axis, outcome: Err("no label sits at a tick mark".into()), pairs: Vec::new(), unused: Vec::new(), past: None };
    };
    let p = &candidates[pick];
    let row = &p.row;
    // the end on the axis line: a tick mark's end away from its label, a gridline's end nearest it
    let end = |t: &Tick| if p.far != t.grid { t.from } else { t.to };
    let pair_of = |t: &Tick, l: &Label, value: f64, vetted: Option<(String, VetHow)>| LabelPair {
        value,
        label: l.str.clone(),
        label_box: l.r#box,
        tick: if axis_x { [t.at, end(t)] } else { [end(t), t.at] },
        vetted,
    };
    let mut pairs: Vec<LabelPair> = p.pairs.iter().map(|q| pair_of(&ticks[q.0], &labels[q.1], labels[q.1].value, None)).collect();
    js::sort_by(&mut pairs, |a, b| a.value - b.value);
    // what lies along this axis but was not used: marks on the same axis line with no label (minor ticks), and
    // numbers in the label band with no mark
    let axis_line = end(&ticks[row[0]]);
    let mut unused: Vec<UnusedMark> = Vec::new();
    let paired: Vec<usize> = p.pairs.iter().map(|q| q.0).collect();
    for (ti, t) in ticks.iter().enumerate() {
        let twin = row.iter().copied().find(|&u| (ticks[u].at - t.at).abs() < 0.05 * k);
        if paired.contains(&ti) || twin.is_some_and(|u| paired.contains(&u)) {
            continue;
        }
        let on_line = (end(t) - axis_line).abs() <= 0.25 * k;
        if on_line && !unused.iter().any(|u| u.label.is_none() && ((if axis_x { u.r#box.x0 } else { u.r#box.y0 }) - t.at).abs() < 0.05 * k) {
            unused.push(UnusedMark { label: None, r#box: tick_box(t), reason: "no label at it".into() });
        }
    }
    let band = union(&p.pairs.iter().map(|q| labels[q.1].r#box).collect::<Vec<_>>());
    let used_labels: Vec<usize> = p.pairs.iter().map(|q| q.1).collect();
    for (li, l) in labels.iter().enumerate() {
        if used_labels.contains(&li) {
            continue;
        }
        let across = if axis_x { l.r#box.y0 <= band.y1 && l.r#box.y1 >= band.y0 } else { l.r#box.x0 <= band.x1 && l.r#box.x1 >= band.x0 };
        if across {
            unused.push(UnusedMark { label: Some(l.str.clone()), r#box: l.r#box, reason: "no tick mark at it".into() });
        }
    }
    // a scale factor by the axis means its labels are not the values
    let reach = 3.0 * js::max_of(p.pairs.iter().map(|q| labels[q.1].size));
    let mut around_boxes = vec![band];
    around_boxes.extend(p.pairs.iter().map(|q| tick_box(&ticks[q.0])));
    let around = union(&around_boxes);
    let factor = factors.iter().find(|f| {
        f.r#box.x1 >= around.x0 - reach && f.r#box.x0 <= around.x1 + reach && f.r#box.y1 >= around.y0 - reach && f.r#box.y0 <= around.y1 + reach
    });
    if let Some(f) = factor {
        let reason = format!("a scale factor ({}) is printed by the axis, so the labels are not the values", trim(&f.str));
        return AxisFromLabels { axis, outcome: Err(reason), pairs, unused, past: None };
    }
    if pairs.len() < 2 {
        return AxisFromLabels { axis, outcome: Err("only one label sits at a tick mark; two are needed".into()), pairs, unused, past: None };
    }
    let mut past = None;
    let broken = if p.scale.is_none() { broken_scales(&p.pairs, ticks, labels, k) } else { None };
    let scale = match p.scale {
        Some(s) => s,
        None if broken.is_some() => {
            let (scale, [before, beyond]) = broken.unwrap();
            let read = |side: &[Pair]| {
                let mut out: Vec<LabelPair> = side.iter().map(|q| pair_of(&ticks[q.0], &labels[q.1], labels[q.1].value, None)).collect();
                js::sort_by(&mut out, |a, b| a.value - b.value);
                out
            };
            pairs = read(&before);
            let beyond = read(&beyond);
            let (a, b) = (pairs[pairs.len() - 1].tick, beyond[0].tick);
            past = Some(PastBreak { at: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], pairs: beyond });
            scale
        }
        None => {
            let Some(v) = vet_pairs(&p.pairs, row, ticks, labels, axis_x, k).filter(|_| corrected) else {
                return AxisFromLabels { axis, outcome: Err(NO_ONE_SCALE.into()), pairs, unused, past: None };
            };
            pairs = v.pairs.into_iter().map(|q| pair_of(&ticks[q.tick], &labels[q.label], q.value, q.vetted)).collect();
            js::sort_by(&mut pairs, |a, b| a.value - b.value);
            for (li, reason) in v.aside {
                unused.push(UnusedMark { label: Some(labels[li].str.clone()), r#box: labels[li].r#box, reason: reason.into() });
            }
            v.scale
        }
    };
    let side = if axis_x {
        if p.far { Side::Bottom } else { Side::Top }
    } else if p.far {
        Side::Right
    } else {
        Side::Left
    };
    let second = if first(p) && candidates.iter().any(|c| !first(c) && reads(c)) { Some(if axis_x { Side::Top } else { Side::Right }) } else { None };
    AxisFromLabels { axis, outcome: Ok(AxisRead { log: scale == Scale::Log, side, second }), pairs, unused, past }
}

/// A number along the axis agrees with its scale where it stands this near its place, of the numbers' whole stretch.
const AGREES: f64 = 0.03;

/// Why the scale of an axis that was read is to be looked at: it rests on two numbers and no other, or many of the numbers
/// printed along it do not stand where it puts them, as where a digit was misread, or where they are names of groups at
/// even spaces and no scale. None where there is no such reason. Of 264 published axes it doubts 12, of which 8 are wrong.
pub fn axis_doubt(a: &AxisFromLabels) -> Option<String> {
    let read = a.outcome.as_ref().ok()?;
    let k = usize::from(a.axis != 'x');
    let all: Vec<&LabelPair> = a.pairs.iter().chain(a.past.iter().flat_map(|p| &p.pairs)).collect();
    let (first, last) = (a.pairs.first()?, a.pairs.last()?);
    let on = |v: f64| if read.log { js::log10(v) } else { v };
    let (from, to) = (on(first.value), on(last.value));
    let step = (last.tick[k] - first.tick[k]) / (to - from);
    if !step.is_finite() {
        return None;
    }
    let middle = |b: &IBox| if k == 0 { (b.x0 + b.x1) / 2.0 } else { (b.y0 + b.y1) / 2.0 };
    // a label can stand beside its tick mark, all by the same
    let mut beside: Vec<f64> = all.iter().map(|p| middle(&p.label_box) - p.tick[k]).collect();
    beside.sort_by(f64::total_cmp);
    let beside = beside[beside.len() / 2];
    let near = AGREES * all.iter().map(|p| (p.tick[k] - first.tick[k]).abs()).fold(0.0, f64::max) + 2.0;
    let (mut agree, mut not): (Vec<&str>, Vec<&str>) = Default::default();
    for p in &all {
        if p.vetted.is_some() { &mut not } else { &mut agree }.push(&p.label);
    }
    for u in &a.unused {
        let Some(label) = u.label.as_deref() else { continue };
        let at = middle(&u.r#box);
        // the same label read twice, and past a break another scale
        if a.past.is_some() || all.iter().any(|p| (middle(&p.label_box) - at).abs() < near) {
            continue;
        }
        let read = [false, true].map(|decimal_comma| parse_number(label, NumberStyle { decimal_comma, dot_thousands: false }));
        let mut places = read.into_iter().flatten().map(|v| first.tick[k] + (on(v) - from) * step + beside).peekable();
        if places.peek().is_some() {
            if places.any(|p| (p - at).abs() <= near) { &mut agree } else { &mut not }.push(label);
        }
    }
    let name = a.axis.to_ascii_uppercase();
    let list = |of: &[&str]| match of {
        [one] => one.to_string(),
        [some @ .., one] if of.len() <= 4 => format!("{} and {one}", some.join(", ")),
        _ => format!("{} and {} more", of[..3].join(", "), of.len() - 3),
    };
    if !not.is_empty() && (agree.len() <= 2 || not.len() * 2 >= agree.len()) {
        let stand = if not.len() == 1 { "does not stand" } else { "do not stand" };
        return Some(format!("Along {name}, {} {stand} where the scale read from {} puts {}. Check that axis: a number may be misread, or they are names of groups and no scale.", list(&not), list(&agree), if not.len() == 1 { "it" } else { "them" }));
    }
    (agree.len() == 2).then(|| format!("The {name} axis rests on two numbers only, {}. Check that both are right.", list(&agree)))
}

fn box_key(b: &IBox) -> String {
    format!("{},{},{},{}", js::num_to_string(b.x0), js::num_to_string(b.y0), js::num_to_string(b.x1), js::num_to_string(b.y1))
}

/// Read the axes of a drawn figure from its tick labels and tick marks. `d` and `text` are the page's drawing and
/// text placed in the picture (`place_drawing`, `place_text_items`); only what lies in the picture is read (a
/// label by its middle: it may run a little past the page's edge). A label the OTHER axis paired is not reported
/// as unused (the "0" at the corner belongs to one axis and sits within the other's reach).
pub fn read_axes_from_labels(d: &PlacedDrawing, text: &[PlacedText], width: f64, height: f64) -> AxesFromLabels {
    read_axes(d, text, width, height, true)
}

/// The same with every number as it was read, whether or not it fits the scale of the others.
pub(crate) fn read_axes_as_printed(d: &PlacedDrawing, text: &[PlacedText], width: f64, height: f64) -> AxesFromLabels {
    read_axes(d, text, width, height, false)
}

/// How far beyond the plot's edge the nearest label of an axis there may start, in label heights: further out it belongs
/// to something else, such as a color key.
pub(crate) const LABEL_GAP: f64 = 2.5;

fn read_axes(d: &PlacedDrawing, text: &[PlacedText], width: f64, height: f64, corrected: bool) -> AxesFromLabels {
    let k = d.px_per_pt;
    let in_picture = |b: &IBox| {
        let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        cx >= 0.0 && cy >= 0.0 && cx <= width && cy <= height
    };
    let inside: Vec<PlacedText> = text.iter().filter(|t| in_picture(&t.r#box)).cloned().collect();
    let (labels, factors) = labels_of(&with_drawn_minus(d, inside));
    let (tx, ty) = ticks_of(d, width, height);
    let x0 = read_axis(true, false, corrected, &tx, &labels, &factors, k);
    let y0 = read_axis(false, false, corrected, &ty, &labels, &factors, k);
    let not_used_elsewhere = |a: &AxisFromLabels, other: &AxisFromLabels| -> AxisFromLabels {
        let used: Vec<String> = other.pairs.iter().map(|p| box_key(&p.label_box)).collect();
        let mut out = a.clone();
        out.unused.retain(|u| u.label.is_none() || !used.contains(&box_key(&u.r#box)));
        out
    };
    let x = not_used_elsewhere(&x0, &y0);
    let y = not_used_elsewhere(&y0, &x0);
    let second = y.outcome.as_ref().is_ok_and(|r| r.second == Some(Side::Right));
    let right = second.then(|| read_axis(false, true, corrected, &ty, &labels, &factors, k)).filter(|r| r.ok());
    // it stands on the plot's own edge
    let beside = |r: &AxisFromLabels, plot: &DataArea| {
        let sizes: Vec<f64> = labels.iter().filter(|l| r.pairs.iter().any(|p| box_key(&p.label_box) == box_key(&l.r#box))).map(|l| l.size).collect();
        r.pairs[0].tick[0] - (plot.x + plot.width) <= LABEL_GAP * crate::picture_axes::median(&sizes)
    };
    let points = if x.ok() && y.ok() {
        let (x1, x2) = (&x.pairs[0], &x.pairs[x.pairs.len() - 1]);
        let (y1, y2) = (&y.pairs[0], &y.pairs[y.pairs.len() - 1]);
        Some(vec![
            CalPoint { px: x1.tick[0], py: x1.tick[1], x: x1.value, y: 0.0 },
            CalPoint { px: x2.tick[0], py: x2.tick[1], x: x2.value, y: 0.0 },
            CalPoint { px: y1.tick[0], py: y1.tick[1], x: 0.0, y: y1.value },
            CalPoint { px: y2.tick[0], py: y2.tick[1], x: 0.0, y: y2.value },
        ])
    } else {
        None
    };
    let mut read = AxesFromLabels { x, y, points, data_area: None, tick_labels: None, bars: Vec::new(), key: None, right: None, by_bars: false };
    read.right = right.filter(|r| drawn_frame(d, &read).is_none_or(|plot| beside(r, &plot)));
    read
}

/// The Y axis along the right alone, from the drawing and the text there.
pub(crate) fn read_right_axis(d: &PlacedDrawing, text: &[PlacedText], width: f64, height: f64) -> AxisFromLabels {
    let (labels, factors) = labels_of(text);
    let (_, ty) = ticks_of(d, width, height);
    read_axis(false, true, true, &ty, &labels, &factors, d.px_per_pt)
}

/// The numbers among words read off a picture, commas and dots as the figure uses them; "(75 %)" is 75. New in 3.8.
pub(crate) fn numbers_of(words: &[crate::legend_read::OcrWord]) -> Vec<(f64, IBox)> {
    let bare = |t: &str| t.trim_matches(|c: char| matches!(c, '(' | ')' | '%' | ' ')).to_string();
    let pieces: Vec<PlacedText> = words
        .iter()
        .map(|w| PlacedText { str: bare(&w.text), r#box: w.bbox, size: w.bbox.y1 - w.bbox.y0, confidence: None, alternatives: None })
        .filter(|p| p.str.bytes().any(|b| b.is_ascii_digit()))
        .collect();
    labels_of(&pieces).0.into_iter().map(|l| (l.value, l.r#box)).collect()
}
