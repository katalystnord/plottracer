//! A page's text in pieces, as pdf.js 4.10's `getTextContent` cuts them (Apache-2.0): letters are joined while they
//! follow each other on a line, a gap becomes a space, and a larger one ends the piece. Text that runs right to left
//! is put in reading order.

use crate::content::{Arg, Broken, Op, Ops};
use crate::drawing::{matrix, Forms, MAX_FORMS};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Object, Stream};
use hayro::hayro_interpret::hayro_syntax::page::Resources;
use hayro::hayro_interpret::InterpreterSettings;
use hayro_font::{Font, FontCache, FontGlyph};
use plottracer_core::algorithms::find_lines::geom::js::hypot2;
use plottracer_engine::pdf_drawing::PdfTextItem;
use std::collections::HashMap;
use std::rc::Rc;
use unicode_normalization::UnicodeNormalization;
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

type Mat = [f64; 6];
const IDENTITY: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(m: &Mat, n: &Mat) -> Mat {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

fn shift(m: &mut Mat, x: f64, y: f64) {
    m[4] += m[0] * x + m[2] * y;
    m[5] += m[1] * x + m[3] * y;
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Letter,
    Space,
    /// Set over the letter before it: it takes no room.
    Mark,
    /// Not to be seen at all.
    Hidden,
}

struct Letter {
    text: String,
    /// How far it moves the pen, in thousandths of the font's size; down for a vertical font.
    advance: f64,
    kind: Kind,
}

struct LoadedFont<'a> {
    font: Option<Font<'a>>,
    vertical: bool,
    /// How much taller than its size a font of drawn glyphs stands: the box of its glyphs times its own scale. Used
    /// when the size is at most one, or `always`.
    height: Option<f64>,
    always: bool,
    /// The widths as the file writes them, by their single-precision form: that is all hayro gives, and a gap that
    /// is just a space wide must not turn on the difference.
    widths: HashMap<u32, f64>,
    /// The same for a font of single bytes, by letter; None when the file leaves the widths to the font.
    by_letter: Option<ByLetter>,
    /// What a letter's name says it is, where it is a name only by number.
    numbered: HashMap<u32, char>,
    letters: std::cell::RefCell<HashMap<(u32, u8), Rc<Letter>>>,
}

impl<'a> LoadedFont<'a> {
    fn new(dict: &Dict<'a>, cache: &FontCache<'a>, settings: &InterpreterSettings) -> Self {
        let font = cache.font(dict, &settings.font_resolver, &settings.cmap_resolver);
        let vertical = font.as_ref().is_some_and(|f| !f.is_horizontal());
        let (height, always) = if dict.get::<Name<'_>>("Subtype").as_deref() == Some(b"Type3") { drawn_height(dict) } else { (None, false) };
        LoadedFont { font, vertical, height, always, widths: written_widths(dict), by_letter: ByLetter::of(dict), numbered: numbered_names(dict), letters: Default::default() }
    }

    fn letter(&self, font: &Font<'_>, code: hayro_font::CharCode) -> Letter {
        let mut l = letter(font, code, self.vertical, self.numbered.get(&code.value).copied());
        if let Some(b) = &self.by_letter {
            l.advance = (code.value as usize).checked_sub(b.first).and_then(|i| b.widths.get(i)).copied().unwrap_or(b.missing);
        } else if let Some(w) = self.widths.get(&(l.advance as f32).to_bits()) {
            l.advance = *w;
        }
        l
    }

    fn letters(&self, text: &[u8]) -> Vec<Rc<Letter>> {
        let Some(font) = &self.font else { return Vec::new() };
        let mut out = Vec::new();
        let mut at = 0;
        while at < text.len() {
            let code = font.read_code(text, at);
            at += (code.len as usize).max(1);
            let known = self.letters.borrow().get(&(code.value, code.len)).cloned();
            out.push(known.unwrap_or_else(|| {
                let l = Rc::new(self.letter(font, code));
                self.letters.borrow_mut().insert((code.value, code.len), l.clone());
                l
            }));
        }
        out
    }
}

fn letter(font: &Font<'_>, code: hayro_font::CharCode, vertical: bool, numbered: Option<char>) -> Letter {
    let read = match font.glyph(font.map_code(code), code) {
        FontGlyph::Outline(g) => g.as_unicode(),
        FontGlyph::Type3(g) => g.as_unicode(),
    };
    let text = match read {
        // Windows' letters have a hyphen where others have one that is only seen at the end of a line
        Some(BfString::Char('\u{ad}')) if code.value == 0xad && code.len == 1 => "-".into(),
        Some(BfString::Char(c)) => c.to_string(),
        Some(BfString::String(s)) => s,
        None => numbered.map(String::from).unwrap_or_default(),
    };
    let text = if text.is_empty() { char::from_u32(code.value & 0xffff).unwrap_or('\u{fffd}').to_string() } else { text };
    let advance = font.code_advance(code);
    let kind = if text.chars().next().is_some_and(is_space) {
        Kind::Space
    } else if text.chars().any(|c| c.general_category() == GeneralCategory::NonspacingMark) {
        Kind::Mark
    } else if text.chars().last().is_some_and(|c| c.general_category() == GeneralCategory::Format) {
        Kind::Hidden
    } else {
        Kind::Letter
    };
    Letter { text, advance: if vertical { advance.y } else { advance.x }, kind }
}

struct ByLetter {
    first: usize,
    widths: Vec<f64>,
    /// For a letter outside the list.
    missing: f64,
}

impl ByLetter {
    fn of(dict: &Dict<'_>) -> Option<ByLetter> {
        if matches!(dict.get::<Name<'_>>("Subtype").as_deref(), Some(b"Type0" | b"Type3")) {
            return None;
        }
        let widths = dict.get::<Array<'_>>("Widths")?.iter::<Object<'_>>().map(|o| if let Object::Number(n) = o { n.as_f64() } else { 0.0 }).collect();
        let missing = dict.get::<Dict<'_>>("FontDescriptor").and_then(|d| d.get::<f64>("MissingWidth")).unwrap_or(0.0);
        Some(ByLetter { first: dict.get::<usize>("FirstChar").unwrap_or(0), widths, missing })
    }
}

/// Letters named by number, `C82` or `g0052`, as many typesetters of journals wrote them: pdf.js's
/// `_simpleFontToUnicode`. The numbers are decimal unless one of the font's cannot be.
fn numbered_names(dict: &Dict<'_>) -> HashMap<u32, char> {
    let mut out = HashMap::new();
    let Some(encoding) = dict.get::<Dict<'_>>("Encoding") else { return out };
    let windows = encoding.get::<Name<'_>>("BaseEncoding").as_deref() == Some(b"WinAnsiEncoding");
    let mut names: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut at = 0u32;
    for o in encoding.get::<Array<'_>>("Differences").iter().flat_map(|a| a.iter::<Object<'_>>()) {
        match o {
            Object::Number(n) => at = n.as_f64() as u32,
            Object::Name(n) => {
                names.push((at, n.as_ref().to_vec()));
                at = at.saturating_add(1);
            }
            _ => {}
        }
    }
    let number = |n: &[u8], base: u32| std::str::from_utf8(n).ok().and_then(|s| u32::from_str_radix(s, base).ok());
    // these are words, not numbers
    names.retain(|(_, n)| !matches!(n.as_slice(), b"cent" | b"cap" | b"cdot" | b"Cdot"));
    let is_c = |n: &[u8]| matches!(n, [b'C' | b'c', rest @ ..] if matches!(rest.len(), 2 | 3));
    let hex = names.iter().any(|(_, n)| is_c(n) && number(&n[1..], 10).is_none() && n[1].is_ascii_hexdigit());
    for (code, n) in names {
        let value = match n.as_slice() {
            [b'G', rest @ ..] if rest.len() == 2 => number(rest, 16),
            [b'g', rest @ ..] if rest.len() == 4 => number(rest, 16),
            c if is_c(c) => number(&c[1..], if hex { 16 } else { 10 }),
            _ => None,
        };
        let Some(c) = value.filter(|v| *v > 0).and_then(char::from_u32) else { continue };
        let own = (windows && value == Some(code)).then(|| windows_letter(code)).flatten();
        out.insert(code, own.unwrap_or(c));
    }
    out
}

/// Where Windows' letters are not the first of Unicode's.
fn windows_letter(code: u32) -> Option<char> {
    const FROM_80: [char; 32] = [
        '\u{20ac}', '\u{2022}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{2022}', '\u{17d}', '\u{2022}',
        '\u{2022}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{2022}', '\u{17e}', '\u{178}',
    ];
    FROM_80.get(code.checked_sub(0x80)? as usize).copied()
}

fn written_widths(dict: &Dict<'_>) -> HashMap<u32, f64> {
    let mut all = Vec::new();
    let mut take = |o: Object<'_>| match o {
        Object::Number(n) => all.push(n.as_f64()),
        Object::Array(a) => all.extend(a.iter::<Object<'_>>().filter_map(|o| if let Object::Number(n) = o { Some(n.as_f64()) } else { None })),
        _ => {}
    };
    if let Some(w) = dict.get::<Object<'_>>("Widths") {
        take(w);
    }
    // a font of many letters keeps them in the font below it, as runs of widths between the letters' numbers
    if let Some(below) = dict.get::<Array<'_>>("DescendantFonts").and_then(|a| a.flex_iter().next::<Dict<'_>>()) {
        for o in below.get::<Array<'_>>("W").iter().flat_map(|a| a.iter::<Object<'_>>()) {
            take(o);
        }
    }
    all.into_iter().map(|w| ((w as f32).to_bits(), w)).collect()
}

/// JavaScript's `\s`.
fn is_space(c: char) -> bool {
    matches!(c, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// For a font whose glyphs are little drawings (`TranslatedFont.loadType3Data`).
fn drawn_height(dict: &Dict<'_>) -> (Option<f64>, bool) {
    let four = |k: &str| dict.get::<Array<'_>>(k).map(|a| a.iter::<f64>().collect::<Vec<f64>>()).filter(|v| v.len() == 4);
    let normal = |b: &[f64]| [b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])];
    let scale = dict.get::<Array<'_>>("FontMatrix").map(|a| a.iter::<f64>().collect::<Vec<f64>>()).filter(|v| v.len() == 6);
    let Some(m) = scale.filter(|m| m[..] != [0.001, 0.0, 0.0, 0.001, 0.0, 0.0]) else { return (None, false) };
    let font_box = four("FontBBox").map_or([0.0; 4], |b| normal(&b));
    let size = |b: &[f64; 4]| hypot2(b[2] - b[0], b[3] - b[1]);
    let mut glyphs: Option<[f64; 4]> = None;
    let procs = dict.get::<Dict<'_>>("CharProcs").unwrap_or_default();
    for k in procs.keys() {
        let Some(data) = procs.get::<Stream<'_>>(k.as_ref()).and_then(|s| s.decoded_data().ok()) else { continue };
        let Ok(Some((Op::CharWidthBounds, a))) = Ops::new(&data).next() else { continue };
        let b = normal(&a[2..].iter().map(Arg::num).collect::<Vec<f64>>());
        if b[2] == b[0] || b[3] == b[1] {
            continue;
        }
        if size(&font_box) == 0.0 || (size(&b) / size(&font_box)).round() >= 10.0 {
            let g = glyphs.get_or_insert([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY]);
            *g = [g[0].min(b[0]), g[1].min(b[1]), g[2].max(b[2]), g[3].max(b[3])];
        }
    }
    let b = glyphs.unwrap_or(font_box);
    ((b[3] > b[1]).then(|| (b[3] - b[1]) * m[3]), glyphs.is_some())
}

#[derive(Clone)]
struct State<'a> {
    ctm: Mat,
    font: Option<Rc<LoadedFont<'a>>>,
    font_name: Option<Vec<u8>>,
    size: f64,
    text: Mat,
    line: Mat,
    char_spacing: f64,
    word_spacing: f64,
    leading: f64,
    h_scale: f64,
    rise: f64,
}

impl State<'_> {
    fn next_line(&mut self) {
        shift(&mut self.line, 0.0, -self.leading);
        self.text = self.line;
    }

    fn vertical(&self) -> bool {
        self.font.as_ref().is_some_and(|f| f.vertical)
    }

    /// Move the pen along the text.
    fn go(&mut self, by: f64) {
        if self.vertical() { shift(&mut self.text, 0.0, -by) } else { shift(&mut self.text, by * self.h_scale, 0.0) }
    }

    fn pen(&self) -> Mat {
        let mut m = [self.size * self.h_scale, 0.0, 0.0, self.size, 0.0, self.rise];
        if let Some(f) = &self.font {
            if let Some(h) = f.height.filter(|_| self.size <= 1.0 || f.always) {
                m[3] *= h;
            }
        }
        mul(&self.ctm, &mul(&self.text, &m))
    }

    fn scale(&self) -> f64 {
        hypot2(self.ctm[0], self.ctm[1]) * hypot2(self.line[0], self.line[1])
    }
}

/// The piece being put together.
#[derive(Default)]
struct Piece {
    open: bool,
    text: String,
    total: f64,
    width: f64,
    height: f64,
    vertical: bool,
    last: Option<Mat>,
    at: Mat,
    scale: f64,
    min_gap: f64,
    max_gap: f64,
    not_a_space: f64,
    back: f64,
}

pub struct TextWalk<'a, 's> {
    pub out: Vec<PdfTextItem>,
    settings: InterpreterSettings,
    cache: FontCache<'a>,
    fonts: HashMap<usize, Rc<LoadedFont<'a>>>,
    piece: Piece,
    /// Whether each of the last two letters was a space; the older one first.
    spaces: [bool; 2],
    view: [f64; 4],
    stop: &'s dyn Fn() -> bool,
    stopped: bool,
    forms: Forms,
    steps: usize,
}

impl<'a, 's> TextWalk<'a, 's> {
    pub fn new(view: [f64; 4], settings: InterpreterSettings, stop: &'s dyn Fn() -> bool) -> Self {
        TextWalk { out: Vec::new(), settings, cache: FontCache::new(), fonts: HashMap::new(), piece: Piece::default(), spaces: [true; 2], view, stop, stopped: false, forms: Forms::default(), steps: 0 }
    }

    pub fn page(&mut self, data: &[u8], res: &Resources<'a>) {
        let s = State { ctm: IDENTITY, font: None, font_name: None, size: 0.0, text: IDENTITY, line: IDENTITY, char_spacing: 0.0, word_spacing: 0.0, leading: 0.0, h_scale: 1.0, rise: 0.0 };
        self.stream(data, res, s, 0);
    }

    fn stream(&mut self, data: &[u8], res: &Resources<'a>, s: State<'a>, depth: usize) {
        // each stream puts its own pieces together
        let outer = (std::mem::take(&mut self.piece), std::mem::replace(&mut self.spaces, [true; 2]));
        let _ = self.operators(data, res, s, depth);
        self.flush();
        (self.piece, self.spaces) = outer;
    }

    fn load(&mut self, dict: Option<Dict<'a>>) -> Rc<LoadedFont<'a>> {
        let Some(dict) = dict else {
            return Rc::new(LoadedFont { font: None, vertical: false, height: None, always: false, widths: HashMap::new(), by_letter: None, numbered: HashMap::new(), letters: Default::default() });
        };
        let key = dict.data().as_ptr() as usize;
        if let Some(f) = self.fonts.get(&key) {
            return f.clone();
        }
        let f = Rc::new(LoadedFont::new(&dict, &self.cache, &self.settings));
        self.fonts.insert(key, f.clone());
        f
    }

    fn operators(&mut self, data: &[u8], res: &Resources<'a>, mut s: State<'a>, depth: usize) -> Result<(), Broken> {
        let mut ops = Ops::new(data);
        let mut saved: Vec<State<'a>> = Vec::new();
        // a form may call another font by the name in use outside it
        let mut own_font = false;
        while let Some((op, args)) = ops.next()? {
            self.steps += 1;
            // once told to stop, the forms around this one stop too
            self.stopped |= self.steps % 1024 == 0 && (self.stop)();
            if self.stopped {
                return Err(Broken);
            }
            let n = |i: usize| args.get(i).map_or(f64::NAN, Arg::num);
            let six = || [n(0), n(1), n(2), n(3), n(4), n(5)];
            match op {
                Op::Save => saved.push(s.clone()),
                Op::Restore => {
                    if let Some(old) = saved.pop() {
                        let same_font = match (&s.font, &old.font) {
                            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                            (None, None) => true,
                            _ => false,
                        };
                        if !same_font || s.size != old.size || s.font_name != old.font_name {
                            self.flush();
                        }
                        s = old;
                    }
                }
                Op::Transform => s.ctm = mul(&s.ctm, &six()),
                Op::Font => {
                    let Some(name) = args[0].name() else { return Err(Broken) };
                    let size = n(1);
                    if own_font && s.font.is_some() && s.font_name.as_deref() == Some(name) && s.size == size {
                        continue;
                    }
                    self.flush();
                    own_font = true;
                    s.font = Some(self.load(res.get_font(&Name::new_unescaped(name))));
                    s.font_name = Some(name.to_vec());
                    s.size = size;
                }
                Op::Rise => s.rise = n(0),
                Op::HScale => s.h_scale = n(0) / 100.0,
                Op::Leading => s.leading = n(0),
                Op::MoveText | Op::LeadingMoveText => {
                    if op == Op::LeadingMoveText {
                        s.leading = -n(1);
                    }
                    shift(&mut s.line, n(0), n(1));
                    s.text = s.line;
                }
                Op::NextLine => s.next_line(),
                Op::TextMatrix => {
                    s.text = six();
                    s.line = s.text;
                    self.rescale(&s);
                }
                Op::CharSpacing => s.char_spacing = n(0),
                Op::WordSpacing => s.word_spacing = n(0),
                Op::BeginText => {
                    s.text = IDENTITY;
                    s.line = IDENTITY;
                }
                Op::ShowSpaced | Op::ShowText | Op::NextLineShow | Op::NextLineSpacingShow if s.font.is_none() => {}
                Op::ShowSpaced => {
                    let Arg::List(parts) = &args[0] else { continue };
                    let factor = (if s.vertical() { 1.0 } else { -1.0 }) * s.size / 1000.0;
                    let mut held: Vec<u8> = Vec::new();
                    for p in parts {
                        match p {
                            Arg::Text(t) => held.extend(t),
                            Arg::Num(v) if *v != 0.0 => self.show(&mut s, &std::mem::take(&mut held), v * factor),
                            _ => {}
                        }
                    }
                    if !held.is_empty() {
                        self.show(&mut s, &held, 0.0);
                    }
                }
                Op::ShowText => self.show_arg(&mut s, &args[0]),
                Op::NextLineShow => {
                    s.next_line();
                    self.show_arg(&mut s, &args[0]);
                }
                Op::NextLineSpacingShow => {
                    (s.word_spacing, s.char_spacing) = (n(0), n(1));
                    s.next_line();
                    self.show_arg(&mut s, &args[2]);
                }
                Op::XObject => {
                    self.flush();
                    let Some(x) = args[0].name().and_then(|n| res.get_x_object(&Name::new_unescaped(n))) else { continue };
                    let d = x.dict();
                    if d.get::<Name<'_>>("Subtype").as_deref() != Some(b"Form") || depth >= MAX_FORMS {
                        continue;
                    }
                    let Ok(inner) = x.decoded_data() else { continue };
                    if !self.forms.one_more(inner.len()) {
                        self.stopped = true;
                        return Err(Broken);
                    }
                    let mut start = s.clone();
                    if let Some(m) = matrix(d) {
                        start.ctm = mul(&start.ctm, &m);
                    }
                    let own = d.get::<Dict<'_>>("Resources").map(Resources::new);
                    self.stream(&inner, own.as_ref().unwrap_or(res), start, depth + 1);
                }
                Op::GState => {
                    let state = args[0].name().and_then(|n| res.get_ext_g_state(&Name::new_unescaped(n)));
                    let Some(font) = state.and_then(|g| g.get::<Array<'_>>("Font")) else { continue };
                    self.flush();
                    let mut parts = font.flex_iter();
                    let dict = parts.next::<Dict<'_>>();
                    s.font_name = None;
                    s.size = parts.next::<f64>().unwrap_or(f64::NAN);
                    s.font = Some(self.load(dict));
                }
                Op::BeginMarked | Op::BeginMarkedProps | Op::EndMarked => self.flush(),
                _ => {}
            }
        }
        Ok(())
    }

    fn show_arg(&mut self, s: &mut State<'a>, a: &Arg) {
        if let Arg::Text(t) = a {
            self.show(s, t, 0.0);
        }
    }

    // ---------------------------------------------------------------- spaces between letters

    fn forget_letters(&mut self) {
        self.spaces = [true; 2];
    }

    /// A space stood before this letter, and a letter before that.
    fn was_apart(&self) -> bool {
        !self.spaces[0] && self.spaces[1]
    }

    fn saw(&mut self, space: bool) -> bool {
        let apart = self.was_apart();
        self.spaces = [self.spaces[1], space];
        apart
    }

    // ---------------------------------------------------------------- pieces

    fn open(&mut self, s: &State<'a>) {
        if self.piece.open {
            return;
        }
        let m = s.pen();
        let vertical = s.vertical();
        self.piece = Piece {
            open: true,
            at: m,
            vertical,
            width: if vertical { hypot2(m[0], m[1]) } else { 0.0 },
            height: if vertical { 0.0 } else { hypot2(m[2], m[3]) },
            total: if vertical { hypot2(m[0], m[1]) } else { 0.0 },
            scale: s.scale(),
            min_gap: s.size * 0.102,
            max_gap: s.size * 0.6,
            not_a_space: s.size * 0.03,
            back: s.size * -0.2,
            last: self.piece.last,
            text: String::new(),
        };
    }

    fn rescale(&mut self, s: &State<'a>) {
        let p = &mut self.piece;
        let scale = s.scale();
        if !p.open || scale == p.scale {
            return;
        }
        if p.vertical {
            p.height = 0.0;
        } else {
            p.total += p.width * p.scale;
            p.width = 0.0;
        }
        p.scale = scale;
    }

    fn flush(&mut self) {
        let p = &mut self.piece;
        if !p.open {
            return;
        }
        if !p.vertical {
            p.total += p.width * p.scale;
        }
        self.out.push(PdfTextItem { str: in_reading_order(written_out(&p.text), p.vertical), transform: p.at, width: p.total.abs() });
        p.open = false;
        p.text.clear();
    }

    fn blank(&mut self, width: f64, at: Option<Mat>) {
        self.out.push(PdfTextItem { str: " ".into(), transform: at.unwrap_or(IDENTITY), width });
    }

    fn end_line(&mut self, s: &State<'a>) {
        self.forget_letters();
        if self.piece.open {
            self.flush();
        } else {
            self.out.push(PdfTextItem { str: String::new(), transform: s.pen(), width: 0.0 });
        }
    }

    /// False when the gap was wide enough to end the piece, with a blank one written for it.
    fn gap_in_piece(&mut self, gap: f64, way: f64) -> bool {
        let p = &mut self.piece;
        if way * p.min_gap <= gap && gap <= way * p.max_gap {
            if p.open {
                p.text.push(' ');
                self.forget_letters();
            }
            return true;
        }
        let (vertical, at) = (p.vertical, p.last);
        self.flush();
        self.forget_letters();
        self.blank(if vertical { 0.0 } else { gap.abs() }, at);
        false
    }

    /// Where this letter stands against the last one, and what that makes of the piece. False when it is off the page.
    fn place(&mut self, s: &State<'a>, advance: f64) -> bool {
        let m = s.pen();
        let (mut x, mut y) = (m[4], m[5]);
        let v = self.view;
        let vertical = s.vertical();
        let off = if vertical { x < v[0] || x > v[2] || y + advance < v[1] || y > v[3] } else { x + advance < v[0] || x > v[2] || y < v[1] || y > v[3] };
        if off {
            return false;
        }
        let Some(last) = self.piece.last else { return true };
        let (mut lx, mut ly) = (last[4], last[5]);
        if (lx, ly) == (x, y) {
            return true;
        }
        if m[0] != 0.0 && m[1] == 0.0 && m[2] == 0.0 {
            if m[0] < 0.0 {
                (x, y, lx, ly) = (-x, -y, -lx, -ly);
            }
        } else if m[1] != 0.0 && m[0] == 0.0 && m[3] == 0.0 {
            (x, y, lx, ly) = if m[1] > 0.0 { (y, x, ly, lx) } else { (-y, -x, -ly, -lx) };
        } else {
            let turned = |x: f64, y: f64, m: &Mat| {
                let k = hypot2(m[0], m[1]);
                ((m[0] * x + m[1] * y) / k, (m[2] * x + m[3] * y) / k)
            };
            (x, y) = turned(x, y, &m);
            (lx, ly) = turned(lx, ly, &last);
        }
        let p = &self.piece;
        // along the text, across it, how far the piece has come along, and its size across
        let (along, across, length, thick) = if vertical { ((ly - y) / p.scale, x - lx, p.height, p.width) } else { ((x - lx) / p.scale, y - ly, p.width, p.height) };
        let way = if length > 0.0 { 1.0 } else if length < 0.0 { -1.0 } else { 0.0 };
        if along < way * p.back {
            if across.abs() > 0.5 * thick {
                self.end_line(s);
            } else {
                self.forget_letters();
                self.flush();
            }
            return true;
        }
        if across.abs() > thick {
            self.end_line(s);
            return true;
        }
        if along <= way * p.not_a_space {
            self.forget_letters();
        }
        let on = |p: &mut Piece| if vertical { p.height += along } else { p.width += along };
        if along <= way * self.piece.min_gap {
            if self.was_apart() {
                let at = self.piece.last;
                self.forget_letters();
                self.flush();
                self.blank(if vertical { 0.0 } else { along.abs() }, at);
            } else {
                on(&mut self.piece);
            }
        } else if self.gap_in_piece(along, way) {
            if self.piece.text.is_empty() {
                let at = self.piece.last;
                self.forget_letters();
                self.blank(if vertical { 0.0 } else { along.abs() }, at);
            } else {
                on(&mut self.piece);
            }
        }
        if across.abs() > (if vertical { self.piece.width } else { self.piece.height }) * 0.25 {
            self.flush();
        }
        true
    }

    fn show(&mut self, s: &mut State<'a>, text: &[u8], extra: f64) {
        if text.is_empty() {
            let by = s.char_spacing + extra;
            if by != 0.0 {
                s.go(by);
            }
            return;
        }
        let Some(font) = s.font.clone() else { return };
        let letters = font.letters(text);
        let scale = 0.001 * s.size;
        for (i, l) in letters.iter().enumerate() {
            if l.kind == Kind::Hidden {
                continue;
            }
            let after = s.char_spacing + if i + 1 == letters.len() { extra } else { 0.0 };
            let mut advance = l.advance * scale;
            if l.kind == Kind::Space {
                s.go(after + s.word_spacing + if font.vertical { -advance } else { advance });
                self.saw(true);
                continue;
            }
            if l.kind != Kind::Mark && !self.place(s, advance) {
                s.go(if font.vertical { -advance } else { advance });
                continue;
            }
            self.open(s);
            if l.kind == Kind::Mark {
                advance = 0.0;
            }
            if font.vertical {
                shift(&mut s.text, 0.0, advance);
                self.piece.height += advance.abs();
            } else {
                advance *= s.h_scale;
                shift(&mut s.text, advance, 0.0);
                self.piece.width += advance;
            }
            if advance != 0.0 {
                self.piece.last = Some(s.pen());
            }
            if self.saw(false) {
                self.piece.text.push(' ');
            }
            self.piece.text.push_str(&l.text);
            if after != 0.0 {
                s.go(after);
            }
        }
    }
}

/// A page draws a Hebrew or Arabic word from its left, which is its end. The piece is right to left as a whole once
/// three in ten of its letters are, as pdf.js has it.
fn in_reading_order(s: String, vertical: bool) -> String {
    use unicode_bidi::{bidi_class, BidiClass, BidiInfo, Level};
    let leftward = s.chars().filter(|&c| matches!(bidi_class(c), BidiClass::R | BidiClass::AL | BidiClass::AN)).count();
    if leftward == 0 || vertical {
        return s;
    }
    let all = s.encode_utf16().count();
    let level = if all > 4 && (leftward as f64) < 0.3 * all as f64 { Level::ltr() } else { Level::rtl() };
    let read = BidiInfo::new(&s, Some(level));
    read.paragraphs.iter().map(|p| read.reorder_line(p, p.range.clone())).collect()
}

/// `normalizeUnicode`: ligatures and presentation forms as the letters they stand for.
fn written_out(s: &str) -> String {
    let stands_for_others = |c: char| {
        matches!(c, '\u{a0}' | '\u{b5}' | '\u{37e}' | '\u{eb3}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{2126}' | '\u{fb00}'..='\u{fb06}'
            | '\u{fb20}'..='\u{fb36}' | '\u{fb38}'..='\u{fb3c}' | '\u{fb3e}' | '\u{fb40}'..='\u{fb41}' | '\u{fb43}'..='\u{fb44}'
            | '\u{fb46}'..='\u{fba1}' | '\u{fba4}'..='\u{fba9}' | '\u{fbae}'..='\u{fbb1}' | '\u{fbd3}'..='\u{fbdc}' | '\u{fbde}'..='\u{fbe7}'
            | '\u{fbea}'..='\u{fbf8}' | '\u{fbfc}'..='\u{fbfd}' | '\u{fc00}'..='\u{fc5d}' | '\u{fc64}'..='\u{fcf1}' | '\u{fcf5}'..='\u{fd3d}'
            | '\u{fd88}' | '\u{fdf4}' | '\u{fdfa}'..='\u{fdfb}' | '\u{fe71}' | '\u{fe77}' | '\u{fe79}' | '\u{fe7b}' | '\u{fe7d}')
    };
    if !s.chars().any(stands_for_others) {
        return s.into();
    }
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\u{fb05}' => out.push_str("\u{17f}t"),
            c if stands_for_others(c) => out.extend(std::iter::once(c).nfkc()),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ligature_is_written_out() {
        assert_eq!(written_out("e\u{fb03}cient \u{b5}m"), "e\u{fb03}cient \u{b5}m".nfkc().collect::<String>());
        assert_eq!(written_out("\u{fb05}"), "\u{17f}t");
        assert_eq!(written_out("m\u{b2}"), "m\u{b2}");
    }
}
