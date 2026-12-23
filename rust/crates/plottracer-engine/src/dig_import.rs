//! Rust port of `engine/digImport.ts`: read an Engauge Digitizer project (`.dig`).
//!
//! Clean-room: Engauge Digitizer is GPL-2.0, which is not compatible with our AGPL-3.0, so this was written from the
//! file format (the structure of real `.dig` documents, read as data) and never from Engauge's C++. The test
//! fixtures are ours for the same reason. Reading many formats puts PlotTracer downstream of the whole field, so
//! nothing here has, or may grow, a matching writer.
//!
//! A `.dig` (version 6.3 and later) is UTF-8 XML: `<Document VersionNumber>` holding an `<Image Width Height>` whose
//! CDATA is a base64 Qt-serialized image, and one or more `<CoordSystem>` siblings (or, in Engauge 6.3, a flat
//! `<Coords/>` on the Document itself). Each system has `<Coords TypeString ScaleXThetaString ScaleYRadiusString
//! UnitsThetaString/>`, a `<Curve CurveName="Axes">` whose points carry a screen position and the graph values the
//! user typed, and `<CurvesGraphs>` whose curves carry screen positions only: Engauge recomputes graph coordinates
//! from the calibration, as we do, so importing carries the pixels and rebuilds the axes (tenet 9). Earlier
//! documents are a Qt binary stream and are refused by name.
//!
//! The TypeScript parses with fast-xml-parser (`ignoreAttributes: false, attributeNamePrefix: '@', parseAttributeValue:
//! false, parseTagValue: false, cdataPropName: '#cdata', trimValues: true`). What it builds from malformed XML, and
//! the messages it throws, are what the import reports, so the [`fxp`] submodule reproduces that parser's behavior
//! for these options (its tag scanner, attribute regex, entity decoder with its limits, DOCTYPE reader and the
//! tree-to-object step) rather than using a conforming XML parser such as `roxmltree`, which accepts and refuses
//! different documents. fast-xml-parser drops DOCTYPE entities whose values `is-unsafe` flags for HTML or XML; those
//! patterns are reproduced except the three that need a `&`, which a registered entity value never holds (the DOCTYPE
//! reader skips such values first). One known difference: text is carried as UTF-16 like JavaScript's, but a message
//! whose quoted context cuts a surrogate pair in half shows U+FFFD where JavaScript would keep the lone half.

use crate::base64::{base64_to_bytes, bytes_to_base64};
use crate::import_notes::IMAGE_UNREADABLE_NOTE;
use crate::starry_import::ImportError;
use crate::tar_read::utf8_decode;
use plottracer_core::algorithms::find_lines::geom::js as jsmath;
use plottracer_core::model::axes::polar::PolarAxes;
use plottracer_core::model::axes::xy::XYAxes;
use plottracer_core::model::calibration::{CalValue, Calibration};
use plottracer_core::model::dataset::{Dataset, PixelMetadata};
use plottracer_core::model::date_conversion::Clock;
use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_axes::AnyAxes;

pub use fxp::XVal;

/// The slice of fast-xml-parser 5 that `digImport` uses, on UTF-16 code units as JavaScript strings are.
pub mod fxp {
    use plottracer_core::model::math_functions::js;

    type U = Vec<u16>;

    /// A value in the object tree fast-xml-parser returns: text, an object (keys in insertion order), or an array
    /// (a repeated child, or an element that collapsed to a lone empty text array).
    #[derive(Debug, Clone, PartialEq)]
    pub enum XVal {
        Str(String),
        Obj(Vec<(String, XVal)>),
        Arr(Vec<XVal>),
    }

    impl XVal {
        /// `v[key]` on an object; nothing on text or an array (no key here is an array index or a string property).
        pub fn get(&self, key: &str) -> Option<&XVal> {
            match self {
                XVal::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                _ => None,
            }
        }
        /// `Boolean(v)`: only the empty string is falsy.
        pub fn truthy(&self) -> bool {
            !matches!(self, XVal::Str(s) if s.is_empty())
        }
        /// `String(v)`.
        pub fn js_string(&self) -> String {
            match self {
                XVal::Str(s) => s.clone(),
                XVal::Obj(_) => "[object Object]".into(),
                XVal::Arr(a) => a.iter().map(XVal::js_string).collect::<Vec<_>>().join(","),
            }
        }
        fn set(&mut self, key: String, v: XVal) {
            if let XVal::Obj(m) = self {
                match m.iter_mut().find(|(k, _)| *k == key) {
                    Some(slot) => slot.1 = v,
                    None => m.push((key, v)),
                }
            }
        }
        fn key_count(&self) -> usize {
            match self {
                XVal::Obj(m) => m.len(),
                _ => 0,
            }
        }
    }

    fn u(s: &str) -> U {
        s.encode_utf16().collect()
    }
    fn s(v: &[u16]) -> String {
        String::from_utf16_lossy(v)
    }
    fn is_ws(c: u16) -> bool {
        char::from_u32(c as u32).is_some_and(js::is_space)
    }
    fn trim(v: &[u16]) -> &[u16] {
        let start = v.iter().position(|&c| !is_ws(c)).unwrap_or(v.len());
        let end = v.iter().rposition(|&c| !is_ws(c)).map_or(start, |e| e + 1);
        &v[start..end.max(start)]
    }
    fn trim_start(v: &[u16]) -> &[u16] {
        &v[v.iter().position(|&c| !is_ws(c)).unwrap_or(v.len())..]
    }
    fn index_of(hay: &[u16], needle: &[u16], from: usize) -> Option<usize> {
        if needle.is_empty() {
            return Some(from.min(hay.len()));
        }
        (from..hay.len().saturating_sub(needle.len() - 1)).find(|&i| hay[i..i + needle.len()] == *needle)
    }
    /// `String.prototype.substring`: both ends clamp, and a start past the end swaps them.
    fn substring(v: &[u16], a: usize, b: usize) -> &[u16] {
        let (a, b) = (a.min(v.len()), b.min(v.len()));
        if a <= b { &v[a..b] } else { &v[b..a] }
    }
    fn at(v: &[u16], i: usize) -> Option<u16> {
        v.get(i).copied()
    }
    /// `xmlData[i]` interpolated into a message: the character, or "undefined" past the end.
    fn char_text(v: &[u16], i: usize) -> String {
        at(v, i).map_or("undefined".into(), |c| s(&[c]))
    }

    /// `parseInt(text, radix)` for radix 10 or 16 (16 accepts a `0x` prefix): leading whitespace, a sign, digits.
    fn parse_int(text: &[u16], radix: u32) -> f64 {
        let t = trim_start(text);
        let (neg, mut rest) = match t.first() {
            Some(&c) if c == b'-' as u16 => (true, &t[1..]),
            Some(&c) if c == b'+' as u16 => (false, &t[1..]),
            _ => (false, t),
        };
        if radix == 16 && rest.len() >= 2 && rest[0] == b'0' as u16 && (rest[1] == b'x' as u16 || rest[1] == b'X' as u16) {
            rest = &rest[2..];
        }
        let mut n = 0.0f64;
        let mut any = false;
        for &c in rest {
            let Some(d) = char::from_u32(c as u32).and_then(|ch| ch.to_digit(radix)) else { break };
            n = n * radix as f64 + d as f64;
            any = true;
        }
        if !any {
            return f64::NAN;
        }
        if neg { -n } else { n }
    }

    // Names: xml-naming's qName with XML 1.0 rules (fast-xml-parser passes it a version it does not recognize, so
    // the 1.0 tables always apply), on UTF-16 code units.

    fn name_start(c: u16) -> bool {
        matches!(c, 0x41..=0x5A | 0x61..=0x7A | 0x5F | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x2FF | 0x370..=0x37D
            | 0x37F..=0x486 | 0x488..=0x1FFF | 0x200C..=0x200D | 0x2070..=0x218F | 0x2C00..=0x2FEF | 0x3001..=0xD7FF
            | 0xF900..=0xFDCF | 0xFDF0..=0xFFFD)
    }
    fn name_char(c: u16) -> bool {
        name_start(c) || matches!(c, 0x2D | 0x2E | 0x30..=0x39 | 0xB7 | 0x300..=0x36F | 0x203F..=0x2040)
    }
    fn nc_name(v: &[u16]) -> bool {
        !v.is_empty() && name_start(v[0]) && v[1..].iter().all(|&c| name_char(c))
    }
    fn q_name(v: &[u16]) -> bool {
        match v.iter().position(|&c| c == b':' as u16) {
            None => nc_name(v),
            Some(i) => nc_name(&v[..i]) && nc_name(&v[i + 1..]),
        }
    }

    // is-unsafe's HTML and XML patterns, for DOCTYPE entity values (which never contain '&').

    fn lower(c: u16) -> u16 {
        if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c }
    }
    fn word(c: Option<u16>) -> bool {
        c.is_some_and(|c| c < 128 && ((c as u8).is_ascii_alphanumeric() || c == b'_' as u16))
    }
    /// Case-insensitive (ASCII) literal at `i`.
    fn lit(v: &[u16], i: usize, l: &str) -> bool {
        let l: Vec<u16> = l.encode_utf16().collect();
        i + l.len() <= v.len() && v[i..i + l.len()].iter().zip(&l).all(|(&a, &b)| lower(a) == b)
    }
    fn lit_cs(v: &[u16], i: usize, l: &str) -> bool {
        let l: Vec<u16> = l.encode_utf16().collect();
        i + l.len() <= v.len() && v[i..i + l.len()] == *l
    }
    fn sp4(c: Option<u16>) -> bool {
        matches!(c, Some(0x09 | 0x0A | 0x0D | 0x20))
    }
    fn skip_sp4(v: &[u16], mut i: usize) -> usize {
        while sp4(at(v, i)) {
            i += 1;
        }
        i
    }
    fn skip_ws(v: &[u16], mut i: usize) -> usize {
        while at(v, i).is_some_and(is_ws) {
            i += 1;
        }
        i
    }
    /// `lit` then one of `follow` (or a JavaScript whitespace when `ws` is set).
    fn tag_then(v: &[u16], i: usize, l: &str, ws: bool, follow: &str) -> bool {
        let n = l.encode_utf16().count();
        lit(v, i, l) && at(v, i + n).is_some_and(|c| (ws && is_ws(c)) || follow.encode_utf16().any(|f| f == c))
    }

    fn is_unsafe(v: &[u16]) -> bool {
        let n = v.len();
        let spaced = |i: usize, word: &str| -> Option<usize> {
            // `w[\t\n\r ]*o[\t\n\r ]*...`: the letters of `word` with [\t\n\r ] runs between them.
            let mut k = i;
            for (j, ch) in word.encode_utf16().enumerate() {
                if j > 0 {
                    k = skip_sp4(v, k);
                }
                if at(v, k).map(lower) != Some(ch) {
                    return None;
                }
                k += 1;
            }
            Some(k)
        };
        for i in 0..=n {
            // HTML
            if tag_then(v, i, "<script", true, ">/") || tag_then(v, i, "</script", true, ">") {
                return true;
            }
            if let Some(k) = spaced(i, "javascript") {
                if at(v, skip_sp4(v, k)) == Some(b':' as u16) {
                    return true;
                }
            }
            if lit(v, i, "vbscript") && at(v, skip_sp4(v, i + 8)) == Some(b':' as u16) {
                return true;
            }
            if lit(v, i, "data") {
                let k = skip_sp4(v, i + 4);
                if at(v, k) == Some(b':' as u16) {
                    let k = skip_sp4(v, k + 1);
                    if lit(v, k, "text/html") || lit(v, k, "application/xhtml") || lit(v, k, "image/svg+xml") {
                        return true;
                    }
                }
            }
            if lit(v, i, "on") && (i == 0 || !word(at(v, i - 1))) {
                let mut k = i + 2;
                while word(at(v, k)) {
                    k += 1;
                }
                let run = k - (i + 2);
                if (1..=30).contains(&run) && at(v, skip_ws(v, k)) == Some(b'=' as u16) {
                    return true;
                }
            }
            if lit(v, i, "style") {
                for gap in 0..=20 {
                    let k = i + 5 + gap;
                    if k > n {
                        break;
                    }
                    if lit(v, k, "expression") && at(v, skip_ws(v, k + 10)) == Some(b'(' as u16) {
                        return true;
                    }
                }
            }
            if tag_then(v, i, "<object", true, ">/") || tag_then(v, i, "<embed", true, ">/") || tag_then(v, i, "<base", true, ">") {
                return true;
            }
            if lit(v, i, "<meta") {
                for g1 in 0..=40 {
                    let k = i + 5 + g1;
                    if k > n {
                        break;
                    }
                    if lit(v, k, "http-equiv") {
                        for g2 in 0..=20 {
                            let m = k + 10 + g2;
                            if m > n {
                                break;
                            }
                            if lit(v, m, "refresh") {
                                return true;
                            }
                        }
                    }
                }
            }
            if lit(v, i, "srcdoc") && at(v, skip_ws(v, i + 6)) == Some(b'=' as u16) {
                return true;
            }
            if tag_then(v, i, "<iframe", true, ">/") || tag_then(v, i, "<form", true, ">/") {
                return true;
            }
            // XML
            if lit(v, i, "<![cdata[") || lit_cs(v, i, "]]>") {
                return true;
            }
            if lit(v, i, "<?") && (tag_then(v, i + 2, "xml", false, "- ") || lit(v, i + 2, "php") || lit(v, i + 2, "asp")) {
                return true;
            }
            if lit(v, i, "<!doctype") && (i + 9 == n || at(v, i + 9).is_some_and(|c| is_ws(c) || c == b'[' as u16)) {
                return true;
            }
            for kw in ["system", "public"] {
                if lit(v, i, kw) && (i == 0 || !word(at(v, i - 1))) && word(at(v, i)) {
                    let k = i + 6;
                    let m = skip_ws(v, k);
                    if m > k && matches!(at(v, m), Some(0x22 | 0x27)) {
                        return true;
                    }
                }
            }
            if tag_then(v, i, "<!entity", true, "%") {
                return true;
            }
            if lit(v, i, "xmlns") && (i == 0 || !word(at(v, i - 1))) {
                let k = skip_ws(v, i + 5);
                if at(v, k) == Some(b'=' as u16) {
                    return true;
                }
                if at(v, k) == Some(b':' as u16) {
                    let mut m = k + 1;
                    while word(at(v, m)) {
                        m += 1;
                    }
                    if (1..=40).contains(&(m - k - 1)) && at(v, skip_ws(v, m)) == Some(b'=' as u16) {
                        return true;
                    }
                }
            }
            if lit_cs(v, i, "<!--") || lit_cs(v, i, "-->") || lit_cs(v, i, "?>") {
                return true;
            }
        }
        false
    }

    // The entity decoder (@nodable/entities as fast-xml-parser configures it).

    const MAX_EXPANDED_LENGTH: f64 = 100000.0;

    struct Decoder {
        input: Vec<(U, U)>,
        xml11: bool,
        expanded: f64,
    }

    impl Decoder {
        fn resolve(&self, name: &[u16]) -> Option<U> {
            if let Some((_, v)) = self.input.iter().find(|(k, _)| k == name) {
                return Some(v.clone());
            }
            let base = [("amp", "&"), ("apos", "'"), ("gt", ">"), ("lt", "<"), ("quot", "\"")];
            base.iter().find(|(k, _)| u(k) == name).map(|(_, v)| u(v))
        }

        /// A numeric reference: `None` leaves it as written, `Some("")` removes it. fast-xml-parser does not decode
        /// numeric references (`numericAllowed` false); only null, surrogates and, in XML 1.0, the restricted C0
        /// controls are removed.
        fn ncr(&self, token: &[u16]) -> Option<U> {
            let cp = if matches!(at(token, 1), Some(0x78 | 0x58)) { parse_int(&token[2..], 16) } else { parse_int(&token[1..], 10) };
            if cp.is_nan() || cp < 0.0 || cp > 0x10FFFF as f64 {
                return None;
            }
            let cp = cp as u32;
            let removed = cp == 0 || (0xD800..=0xDFFF).contains(&cp) || (!self.xml11 && (1..=0x1F).contains(&cp) && ![9, 10, 13].contains(&cp));
            if removed { Some(Vec::new()) } else { None }
        }

        fn decode(&mut self, v: &[u16]) -> Result<U, String> {
            if !v.contains(&(b'&' as u16)) {
                return Ok(v.to_vec());
            }
            let mut out = U::new();
            let (mut last, mut i, len) = (0usize, 0usize, v.len());
            while i < len {
                if v[i] != b'&' as u16 {
                    i += 1;
                    continue;
                }
                let mut j = i + 1;
                while j < len && v[j] != b';' as u16 && j - i <= 32 {
                    j += 1;
                }
                if j >= len || v[j] != b';' as u16 {
                    i += 1;
                    continue;
                }
                let token = &v[i + 1..j];
                if token.is_empty() {
                    i += 1;
                    continue;
                }
                let replacement = if token[0] == b'#' as u16 { self.ncr(token) } else { self.resolve(token) };
                let Some(rep) = replacement else {
                    i += 1;
                    continue;
                };
                out.extend_from_slice(&v[last..i]);
                out.extend_from_slice(&rep);
                last = j + 1;
                i = last;
                let delta = rep.len() as f64 - (token.len() + 2) as f64;
                if delta > 0.0 {
                    self.expanded += delta;
                    if self.expanded > MAX_EXPANDED_LENGTH {
                        return Err(format!(
                            "[EntityReplacer] Expanded content length limit exceeded: {} > 100000",
                            js::number_to_string(self.expanded)
                        ));
                    }
                }
            }
            out.extend_from_slice(&v[last.min(len)..]);
            Ok(out)
        }
    }

    // The DOCTYPE reader.

    fn has_seq(v: &[u16], seq: &str, i: usize) -> bool {
        seq.encode_utf16().enumerate().all(|(j, c)| at(v, i + j + 1) == Some(c))
    }
    fn skip_whitespace(v: &[u16], i: usize) -> usize {
        skip_ws(v, i)
    }
    fn read_identifier_val(v: &[u16], mut i: usize, kind: &str) -> Result<(usize, U), String> {
        let start_char = at(v, i);
        if !matches!(start_char, Some(0x22 | 0x27)) {
            return Err(format!("Expected quoted string, found \"{}\"", char_text(v, i)));
        }
        i += 1;
        let start = i;
        while i < v.len() && Some(v[i]) != start_char {
            i += 1;
        }
        let val = v[start..i.min(v.len())].to_vec();
        if at(v, i) != start_char {
            return Err(format!("Unterminated {kind} value"));
        }
        Ok((i + 1, val))
    }
    fn read_until_ws(v: &[u16], mut i: usize, stop_at_quote: bool) -> usize {
        while i < v.len() && !is_ws(v[i]) && !(stop_at_quote && matches!(v[i], 0x22 | 0x27)) {
            i += 1;
        }
        i
    }
    fn upper6(v: &[u16], i: usize) -> String {
        s(substring(v, i, i + 6)).to_uppercase()
    }

    fn read_entity_exp(v: &[u16], i: usize) -> Result<(U, U, usize), String> {
        let mut i = skip_whitespace(v, i);
        let start = i;
        i = read_until_ws(v, i, true);
        let name = v[start..i].to_vec();
        if !q_name(&name) {
            return Err(format!("Invalid entity name {}", s(&name)));
        }
        i = skip_whitespace(v, i);
        if upper6(v, i) == "SYSTEM" {
            return Err("External entities are not supported".into());
        } else if at(v, i) == Some(b'%' as u16) {
            return Err("Parameter entities are not supported".into());
        }
        let (ni, val) = read_identifier_val(v, i, "entity")?;
        if val.len() > 10000 {
            return Err(format!("Entity \"{}\" size ({}) exceeds maximum allowed size (10000)", s(&name), val.len()));
        }
        Ok((name, val, ni - 1))
    }

    fn read_element_exp(v: &[u16], i: usize) -> Result<usize, String> {
        let mut i = skip_whitespace(v, i);
        let start = i;
        i = read_until_ws(v, i, false);
        let name = &v[start..i];
        if !q_name(name) {
            return Err(format!("Invalid element name: \"{}\"", s(name)));
        }
        i = skip_whitespace(v, i);
        if at(v, i) == Some(b'E' as u16) && has_seq(v, "MPTY", i) {
            i += 4;
        } else if at(v, i) == Some(b'A' as u16) && has_seq(v, "NY", i) {
            i += 2;
        } else if at(v, i) == Some(b'(' as u16) {
            i += 1;
            while i < v.len() && v[i] != b')' as u16 {
                i += 1;
            }
            if at(v, i) != Some(b')' as u16) {
                return Err("Unterminated content model".into());
            }
        } else {
            return Err(format!("Invalid Element Expression, found \"{}\"", char_text(v, i)));
        }
        Ok(i)
    }

    fn read_notation_exp(v: &[u16], i: usize) -> Result<usize, String> {
        let mut i = skip_whitespace(v, i);
        let start = i;
        i = read_until_ws(v, i, false);
        let name = &v[start..i];
        if !q_name(name) {
            return Err(format!("Invalid entity name {}", s(name)));
        }
        i = skip_whitespace(v, i);
        let kind = upper6(v, i);
        if kind != "SYSTEM" && kind != "PUBLIC" {
            return Err(format!("Expected SYSTEM or PUBLIC, found \"{kind}\""));
        }
        i += 6;
        i = skip_whitespace(v, i);
        if kind == "PUBLIC" {
            let (ni, _) = read_identifier_val(v, i, "publicIdentifier")?;
            i = skip_whitespace(v, ni);
            if matches!(at(v, i), Some(0x22 | 0x27)) {
                let (ni, _) = read_identifier_val(v, i, "systemIdentifier")?;
                i = ni;
            }
        } else {
            let (ni, sys) = read_identifier_val(v, i, "systemIdentifier")?;
            i = ni;
            if sys.is_empty() {
                return Err("Missing mandatory system identifier for SYSTEM notation".into());
            }
        }
        Ok(i - 1)
    }

    /// Returns the declared entities (name, value, in declaration order, a repeat replacing in place) and the index
    /// of the DOCTYPE's closing `>`.
    fn read_doctype(v: &[u16], i: usize) -> Result<(Vec<(U, U)>, usize), String> {
        let mut entities: Vec<(U, U)> = Vec::new();
        let mut count = 0usize;
        if !(has_seq(v, "OCTYPE", i + 2)) {
            return Err("Invalid Tag instead of DOCTYPE".into());
        }
        let mut i = i + 9;
        let mut angle = 1i64;
        let (mut has_body, mut comment) = (false, false);
        while i < v.len() {
            let c = v[i];
            if c == b'<' as u16 && !comment {
                if has_body && has_seq(v, "!ENTITY", i) {
                    i += 7;
                    let (name, val, ni) = read_entity_exp(v, i + 1)?;
                    i = ni;
                    if !val.contains(&(b'&' as u16)) {
                        if count >= 1000 {
                            return Err(format!("Entity count ({}) exceeds maximum allowed (1000)", count + 1));
                        }
                        match entities.iter_mut().find(|(k, _)| *k == name) {
                            Some(slot) => slot.1 = val,
                            None => entities.push((name, val)),
                        }
                        count += 1;
                    }
                } else if has_body && has_seq(v, "!ELEMENT", i) {
                    i += 8;
                    i = read_element_exp(v, i + 1)?;
                } else if has_body && has_seq(v, "!ATTLIST", i) {
                    i += 8;
                } else if has_body && has_seq(v, "!NOTATION", i) {
                    i += 9;
                    i = read_notation_exp(v, i + 1)?;
                } else if has_seq(v, "!--", i) {
                    comment = true;
                } else {
                    return Err("Invalid DOCTYPE".into());
                }
                angle += 1;
            } else if c == b'>' as u16 {
                if comment {
                    if i >= 2 && v[i - 1] == b'-' as u16 && v[i - 2] == b'-' as u16 {
                        comment = false;
                        angle -= 1;
                    }
                } else {
                    angle -= 1;
                }
                if angle == 0 {
                    break;
                }
            } else if c == b'[' as u16 {
                has_body = true;
            }
            i += 1;
        }
        if angle != 0 {
            return Err("Unclosed DOCTYPE".into());
        }
        Ok((entities, i))
    }

    // The ordered tree.

    enum CVal {
        Text(U),
        /// `[{ '#text': tagExp }]`
        Cdata(U),
        /// An element's child list, by arena index.
        Node(usize),
    }
    struct Child {
        key: U,
        val: CVal,
        attrs: Option<Vec<(U, U)>>,
    }
    struct Elem {
        tag: U,
        children: Vec<Child>,
    }

    const CRITICAL: [&str; 3] = ["__proto__", "constructor", "prototype"];
    const DANGEROUS: [&str; 7] = [
        "hasOwnProperty", "toString", "valueOf", "__defineGetter__", "__defineSetter__", "__lookupGetter__",
        "__lookupSetter__",
    ];

    /// A tag name as fast-xml-parser sanitizes it: the prototype names throw, the Object.prototype method names get
    /// a `__` prefix.
    fn sanitize(name: U) -> Result<U, String> {
        let text = s(&name);
        if CRITICAL.contains(&text.as_str()) {
            return Err(format!(
                "[SECURITY] Invalid name: \"{text}\" is a reserved JavaScript keyword that could cause prototype pollution"
            ));
        }
        if DANGEROUS.contains(&text.as_str()) {
            return Ok(u(&format!("__{text}")));
        }
        Ok(name)
    }

    struct TagExp {
        tag_name: U,
        tag_exp: U,
        close_index: usize,
    }

    /// The tag's text up to `closing` outside quotes (tabs outside quotes become spaces), split into name and the
    /// rest.
    fn read_tag_exp(v: &[u16], i: usize, closing: &[u16]) -> Option<TagExp> {
        let mut boundary: Option<u16> = None;
        let mut data = U::new();
        let mut index = i + 1;
        loop {
            if index >= v.len() {
                return None;
            }
            let c = v[index];
            if let Some(b) = boundary {
                if c == b {
                    boundary = None;
                }
                data.push(c);
            } else if c == 0x22 || c == 0x27 {
                boundary = Some(c);
                data.push(c);
            } else if c == closing[0] && (closing.len() == 1 || at(v, index + 1) == Some(closing[1])) {
                break;
            } else if c == 0x09 {
                data.push(0x20);
            } else {
                data.push(c);
            }
            index += 1;
        }
        let (tag_name, tag_exp) = match data.iter().position(|&c| is_ws(c)) {
            Some(sep) => (data[..sep].to_vec(), trim_start(&data[sep + 1..]).to_vec()),
            None => (data.clone(), data),
        };
        Some(TagExp { tag_name, tag_exp, close_index: index })
    }

    struct Parser {
        arena: Vec<Elem>,
        stack: Vec<Option<usize>>,
        decoder: Decoder,
        doctype_found: bool,
    }

    fn undefined_read(prop: &str) -> String {
        format!("Cannot read properties of undefined (reading '{prop}')")
    }

    impl Parser {
        /// `/([^\s=]+)\s*(=\s*(['"])([\s\S]*?)\3)?/gm` over the attribute text, then entity decoding and trimming.
        fn attributes(&mut self, text: &[u16]) -> Result<Option<Vec<(U, U)>>, String> {
            let mut matches: Vec<(U, Option<U>)> = Vec::new();
            let mut pos = 0;
            let n = text.len();
            let name_ch = |c: u16| !is_ws(c) && c != b'=' as u16;
            while let Some(start) = (pos..n).find(|&k| name_ch(text[k])) {
                let mut end = start;
                while end < n && name_ch(text[end]) {
                    end += 1;
                }
                let mut value = None;
                let mut next = end;
                let k = skip_ws(text, end);
                if at(text, k) == Some(b'=' as u16) {
                    let k = skip_ws(text, k + 1);
                    if let Some(q @ (0x22 | 0x27)) = at(text, k) {
                        if let Some(m) = (k + 1..n).find(|&m| text[m] == q) {
                            value = Some(text[k + 1..m].to_vec());
                            next = m + 1;
                        }
                    }
                }
                matches.push((text[start..end].to_vec(), value));
                pos = next;
            }
            let mut processed: Vec<Option<U>> = Vec::with_capacity(matches.len());
            for (_, v) in &matches {
                processed.push(match v {
                    Some(v) => Some(self.decoder.decode(trim(v))?),
                    None => None,
                });
            }
            let mut attrs: Vec<(U, U)> = Vec::new();
            for ((name, _), val) in matches.iter().zip(processed) {
                if let Some(val) = val {
                    let mut key = u("@");
                    key.extend_from_slice(name);
                    match attrs.iter_mut().find(|(k, _)| *k == key) {
                        Some(slot) => slot.1 = val,
                        None => attrs.push((key, val)),
                    }
                }
            }
            Ok(if attrs.is_empty() { None } else { Some(attrs) })
        }

        fn save_text(&mut self, text: &mut U, parent: Option<usize>) -> Result<(), String> {
            if text.is_empty() {
                return Ok(());
            }
            let Some(p) = parent else { return Err(undefined_read("child")) };
            let t = trim(text).to_vec();
            if !t.is_empty() {
                let val = self.decoder.decode(&t)?;
                if !val.is_empty() {
                    self.arena[p].children.push(Child { key: u("#text"), val: CVal::Text(val), attrs: None });
                }
            }
            text.clear();
            Ok(())
        }

        fn add_child(&mut self, parent: Option<usize>, tag: U, attrs: Option<Vec<(U, U)>>) -> Result<usize, String> {
            let Some(p) = parent else { return Err(undefined_read("addChild")) };
            let idx = self.arena.len();
            self.arena.push(Elem { tag: tag.clone(), children: Vec::new() });
            self.arena[p].children.push(Child { key: tag, val: CVal::Node(idx), attrs });
            Ok(idx)
        }

        fn parse(&mut self, xml: &[u16]) -> Result<(), String> {
            let tag_of = |p: &Parser, n: Option<usize>| n.map(|i| p.arena[i].tag.clone());
            let mut current: Option<usize> = Some(0);
            let mut text = U::new();
            let len = xml.len();
            let mut i = 0usize;
            while i < len {
                let ch = xml[i];
                if ch != b'<' as u16 {
                    text.push(ch);
                    i += 1;
                    continue;
                }
                let c1 = at(xml, i + 1);
                if c1 == Some(b'/' as u16) {
                    let close = index_of(xml, &u(">"), i).ok_or("Closing Tag is not closed.")?;
                    let tag_name = trim(substring(xml, i + 2, close)).to_vec();
                    sanitize(tag_name)?;
                    if current.is_some() {
                        self.save_text(&mut text, current)?;
                    }
                    current = self.stack.pop().flatten();
                    text.clear();
                    i = close;
                } else if c1 == Some(b'?' as u16) {
                    let t = read_tag_exp(xml, i, &u("?>")).ok_or("Pi Tag is not closed.")?;
                    self.save_text(&mut text, current)?;
                    let attrs = self.attributes(&t.tag_exp)?;
                    if let Some(a) = &attrs {
                        let ver = a.iter().find(|(k, _)| *k == u("@version")).map(|(_, v)| js::string_to_number(&s(v)));
                        let ver = ver.filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(1.0);
                        self.decoder.xml11 = ver == 1.1;
                    }
                    let keep = if t.tag_name != t.tag_exp { attrs } else { None };
                    let node = self.add_child(current, t.tag_name, keep)?;
                    self.arena[node].children.push(Child { key: u("#text"), val: CVal::Text(U::new()), attrs: None });
                    i = t.close_index + 1;
                } else if c1 == Some(b'!' as u16) && at(xml, i + 2) == Some(b'-' as u16) && at(xml, i + 3) == Some(b'-' as u16) {
                    let end = index_of(xml, &u("-->"), i + 4).ok_or("Comment is not closed.")?;
                    i = end + 2;
                } else if c1 == Some(b'!' as u16) && at(xml, i + 2) == Some(b'D' as u16) {
                    if self.doctype_found {
                        return Err("Multiple DOCTYPE declarations found.".into());
                    }
                    self.doctype_found = true;
                    let (entities, ni) = read_doctype(xml, i)?;
                    self.decoder.expanded = 0.0;
                    self.decoder.input = entities.into_iter().filter(|(_, v)| !is_unsafe(v)).collect();
                    i = ni;
                } else if c1 == Some(b'!' as u16) && at(xml, i + 2) == Some(b'[' as u16) {
                    let close = index_of(xml, &u("]]>"), i).ok_or("CDATA is not closed.")?;
                    let tag_exp = substring(xml, i + 9, close).to_vec();
                    self.save_text(&mut text, current)?;
                    let Some(cur) = current else { return Err(undefined_read("tagname")) };
                    self.arena[cur].children.push(Child { key: u("#cdata"), val: CVal::Cdata(tag_exp), attrs: None });
                    i = close + 2;
                } else {
                    let Some(t) = read_tag_exp(xml, i, &u(">")) else {
                        let ctx = substring(xml, i.saturating_sub(50), (i + 50).min(len));
                        return Err(format!("readTagExp returned undefined at position {i}. Context: \"{}\"", s(ctx)));
                    };
                    let mut tag_name = sanitize(t.tag_name)?;
                    let mut tag_exp = t.tag_exp;
                    let close_index = t.close_index;
                    if tag_name == u("#cdata") || tag_name == u("#text") {
                        return Err(format!("Invalid tag name: {}", s(&tag_name)));
                    }
                    if current.is_some() && !text.is_empty() && tag_of(self, current) != Some(u("!xml")) {
                        self.save_text(&mut text, current)?;
                    }
                    let mut attr_exp_present = true;
                    let mut self_closing = false;
                    if !tag_exp.is_empty() && tag_exp.last() == Some(&(b'/' as u16)) {
                        self_closing = true;
                        if tag_name.last() == Some(&(b'/' as u16)) {
                            tag_name.pop();
                            tag_exp = tag_name.clone();
                        } else {
                            tag_exp.pop();
                        }
                        attr_exp_present = tag_name != tag_exp;
                    }
                    let attrs = if tag_name != tag_exp && attr_exp_present { self.attributes(&tag_exp)? } else { None };
                    if self_closing {
                        let tag_name = sanitize(tag_name)?;
                        self.add_child(current, tag_name, attrs)?;
                    } else {
                        if self.stack.len() > 100 {
                            return Err("Maximum nested tags exceeded".into());
                        }
                        self.stack.push(current);
                        current = Some(self.add_child(current, tag_name, attrs)?);
                    }
                    text.clear();
                    i = close_index;
                }
                i += 1;
            }
            Ok(())
        }

        /// node2json's `compress`: an element's child list as an object.
        fn compress(&self, children: &[Child]) -> XVal {
            let mut obj = XVal::Obj(Vec::new());
            // The text children concatenated: a string, or `[]` from a self-closed `<#text/>`.
            let mut text: Option<Result<String, ()>> = None;
            for ch in children {
                if ch.key == u(":@") {
                    continue;
                }
                if ch.key == u("#text") {
                    let piece = match &ch.val {
                        CVal::Text(t) => Ok(s(t)),
                        _ => Err(()),
                    };
                    text = Some(match text {
                        None => piece,
                        Some(prev) => Ok(prev.unwrap_or_default() + &piece.unwrap_or_default()),
                    });
                    continue;
                }
                let mut val = match &ch.val {
                    CVal::Node(idx) => self.compress(&self.arena[*idx].children),
                    CVal::Cdata(t) => {
                        if t.is_empty() { XVal::Obj(Vec::new()) } else { XVal::Obj(vec![("#text".into(), XVal::Str(s(t)))]) }
                    }
                    CVal::Text(_) => continue,
                };
                if let Some(attrs) = &ch.attrs {
                    for (k, v) in attrs {
                        val.set(s(k), XVal::Str(s(v)));
                    }
                } else if val.key_count() == 1 && val.get("#text").is_some() {
                    val = val.get("#text").unwrap().clone();
                } else if val.key_count() == 0 {
                    val = XVal::Str(String::new());
                }
                let key = s(&ch.key);
                if let XVal::Obj(m) = &mut obj {
                    match m.iter_mut().find(|(k, _)| *k == key) {
                        Some(slot) => {
                            if let XVal::Arr(a) = &mut slot.1 {
                                a.push(val);
                            } else {
                                let first = std::mem::replace(&mut slot.1, XVal::Arr(Vec::new()));
                                slot.1 = XVal::Arr(vec![first, val]);
                            }
                        }
                        None => m.push((key, val)),
                    }
                }
            }
            match text {
                Some(Ok(t)) if !t.is_empty() => obj.set("#text".into(), XVal::Str(t)),
                Some(Err(())) => obj.set("#text".into(), XVal::Arr(Vec::new())),
                _ => {}
            }
            obj
        }
    }

    /// `new XMLParser(options).parse(text)` with digImport's options. `Err` carries the thrown message.
    pub fn parse(text: &str) -> Result<XVal, String> {
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let xml: U = normalized.encode_utf16().collect();
        let mut p = Parser {
            arena: vec![Elem { tag: u("!xml"), children: Vec::new() }],
            stack: Vec::new(),
            decoder: Decoder { input: Vec::new(), xml11: false, expanded: 0.0 },
            doctype_found: false,
        };
        p.parse(&xml)?;
        Ok(p.compress(&p.arena[0].children))
    }
}

pub type DigResult<T> = Result<T, ImportError>;

/// A screen position, or graph values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XYPair {
    pub x: f64,
    pub y: f64,
}

/// One axis (calibration) point as the file records it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DigAxisPoint {
    pub screen: XYPair,
    /// What the user typed. For polar documents X is theta and Y is radius.
    pub graph: XYPair,
    /// "Four sides" mode marks the two points that fix only the X scale.
    pub is_x_only: bool,
}

/// One traced curve: a name and its pixels, in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct DigCurve {
    pub name: String,
    pub points: Vec<XYPair>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordsType {
    Cartesian,
    Polar,
}

impl CoordsType {
    pub fn as_str(self) -> &'static str {
        match self {
            CoordsType::Cartesian => "Cartesian",
            CoordsType::Polar => "Polar",
        }
    }
}

/// A parsed `.dig`, before it becomes our axes and datasets.
#[derive(Debug, Clone, PartialEq)]
pub struct DigProject {
    /// Engauge's own document version, e.g. "11.0": reported, never branched on but for the binary refusal.
    pub version: String,
    pub coords_type: CoordsType,
    pub is_log_x: bool,
    pub is_log_y: bool,
    /// Polar only: theta typed in degrees rather than radians.
    pub theta_in_degrees: bool,
    /// Set when a theta unit we cannot represent (gradians, turns) was converted to degrees, so the import says so.
    /// No note is the absence of a note.
    pub theta_note: Option<String>,
    pub image_data_url: Option<String>,
    pub image_size: Option<(f64, f64)>,
    pub axis_points: Vec<DigAxisPoint>,
    pub curves: Vec<DigCurve>,
    /// How many further coordinate systems the document held beyond the one read: the measurement the figure count
    /// is built from, not a message.
    pub extra_coord_systems: usize,
}

/// `/<!DOCTYPE\s+engauge/i` or `/<Document\s[^>]*VersionNumber=/` in `head`.
fn sniff(head: &str) -> bool {
    let h: Vec<char> = head.chars().collect();
    let lit_ci = |i: usize, l: &str| l.chars().enumerate().all(|(k, c)| h.get(i + k).is_some_and(|x| x.to_ascii_lowercase() == c));
    let lit = |i: usize, l: &str| l.chars().enumerate().all(|(k, c)| h.get(i + k) == Some(&c));
    for i in 0..h.len() {
        if lit_ci(i, "<!doctype") {
            let mut k = i + 9;
            let start = k;
            while h.get(k).is_some_and(|&c| js::is_space(c)) {
                k += 1;
            }
            if k > start && lit_ci(k, "engauge") {
                return true;
            }
        }
        if lit(i, "<Document") && h.get(i + 9).is_some_and(|&c| js::is_space(c)) {
            let end = (i + 10..h.len()).find(|&k| h[k] == '>').unwrap_or(h.len());
            if (i + 10..end).any(|k| k + 14 <= end && lit(k, "VersionNumber=")) {
                return true;
            }
        }
    }
    false
}

/// Does this look like an Engauge XML document? Sniffs the content, never the extension, and only the first KB
/// (the marker is well inside it in every real document). Recognizes the document, not whether we can open what is
/// inside: that is `read_engauge_project`'s job.
pub fn is_engauge_document(bytes: &[u8]) -> bool {
    sniff(&utf8_decode(&bytes[..bytes.len().min(1024)]))
}

/// The pre-6.3 Qt binary serialization: NUL bytes never occur in the XML documents and are all over the Qt stream.
fn looks_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(512)].contains(&0)
}

const BINARY_REFUSAL: &str = "This is an Engauge Digitizer project saved in the old binary format (before Engauge 6.3), which PlotTracer cannot read. Re-save it with a current version of Engauge to get an XML .dig file.";

/// Image magic numbers, so the payload's own bytes decide what it is.
const IMAGE_MAGIC: [(&str, &[u8]); 4] = [
    ("image/png", &[0x89, 0x50, 0x4e, 0x47]),
    ("image/jpeg", &[0xff, 0xd8, 0xff]),
    ("image/gif", &[0x47, 0x49, 0x46, 0x38]),
    ("image/bmp", &[0x42, 0x4d]),
];

/// Where the real image starts inside the decoded payload. The Qt framing before the image's magic is located by
/// that magic rather than by a hardcoded width, within the first 64 bytes so a corrupt payload cannot scan megabytes.
fn find_image_start(bytes: &[u8]) -> Option<(usize, &'static str)> {
    for off in 0..bytes.len().min(64) {
        for (mime, magic) in IMAGE_MAGIC {
            if bytes.len() >= off + magic.len() && &bytes[off..off + magic.len()] == magic {
                return Some((off, mime));
            }
        }
    }
    None
}

/// `attr`: an attribute (fast-xml-parser's `@` prefix) of an object node, as text.
fn attr(node: Option<&XVal>, name: &str) -> Option<String> {
    match node {
        Some(n @ XVal::Obj(_)) => n.get(&format!("@{name}")).map(XVal::js_string),
        _ => None,
    }
}

/// A numeric attribute; `None` when absent or not a finite number, so the caller refuses rather than importing NaN.
fn num_attr(node: Option<&XVal>, name: &str) -> Option<f64> {
    let n = js::string_to_number(&attr(node, name)?);
    n.is_finite().then_some(n)
}

/// fast-xml-parser collapses one child to a value and repeats to an array; this reads both as a list.
fn as_array(v: Option<&XVal>) -> Vec<&XVal> {
    match v {
        None => Vec::new(),
        Some(XVal::Arr(a)) => a.iter().collect(),
        Some(v) => vec![v],
    }
}

fn get<'a>(v: Option<&'a XVal>, key: &str) -> Option<&'a XVal> {
    v.and_then(|v| v.get(key))
}

/// A curve's points. A point with no readable screen position is dropped rather than guessed at (tenets 9, 10).
fn read_points(curve: &XVal) -> Vec<XYPair> {
    let mut out = Vec::new();
    for p in as_array(get(curve.get("CurvePoints"), "Point")) {
        let screen = p.get("PositionScreen");
        if let (Some(x), Some(y)) = (num_attr(screen, "X"), num_attr(screen, "Y")) {
            out.push(XYPair { x, y });
        }
    }
    out
}

/// Decode and parse a `.dig` and find its Document, which is normally the root but also comes wrapped in an
/// `<ErrorReport>` (a crash report carries the whole, readable project).
fn parse_dig_document(bytes: &[u8]) -> DigResult<XVal> {
    if looks_binary(bytes) {
        return Err(ImportError::Refused(BINARY_REFUSAL.into()));
    }
    let doc = fxp::parse(&utf8_decode(bytes))
        .map_err(|m| ImportError::Refused(format!("Could not read this Engauge project - {m}")))?;
    let root = doc.get("Document").or_else(|| get(doc.get("ErrorReport"), "Document"));
    match root {
        Some(r) if r.truthy() => Ok(r.clone()),
        _ => Err(ImportError::Refused("This file isn't an Engauge Digitizer project (no Document element).".into())),
    }
}

/// Parse a `.dig` into its parts, reading coordinate system `system_index`. Refuses, naming what it found, rather
/// than returning a half-read project.
pub fn read_engauge_project(bytes: &[u8], system_index: i64) -> DigResult<DigProject> {
    let root = parse_dig_document(bytes)?;
    let systems = as_array(root.get("CoordSystem"));
    read_system(&root, &systems, system_index, true)
}

/// Every coordinate system of the document, or why it cannot be read, out of one parse; without the picture.
pub fn read_engauge_systems(bytes: &[u8]) -> DigResult<Vec<DigResult<DigProject>>> {
    let root = parse_dig_document(bytes)?;
    let systems = as_array(root.get("CoordSystem"));
    let count = count_systems(&root, &systems)?;
    Ok((0..count).map(|i| read_system(&root, &systems, i as i64, false)).collect())
}

fn read_system(root: &XVal, systems: &[&XVal], system_index: i64, with_picture: bool) -> DigResult<DigProject> {
    let version = attr(Some(root), "VersionNumber").unwrap_or_else(|| "unknown".into());

    // The image. A corrupt payload is not fatal: the calibration and points are still worth importing.
    let mut image_data_url = None;
    let mut image_size = None;
    if let Some(node) = root.get("Image").filter(|n| with_picture && n.truthy()) {
        if let (Some(w), Some(h)) = (num_attr(Some(node), "Width"), num_attr(Some(node), "Height")) {
            image_size = Some((w, h));
        }
        if let Some(XVal::Str(payload)) = node.get("#cdata") {
            if !js::trim(payload).is_empty() {
                let compact: String = payload.chars().filter(|&c| !js::is_space(c)).collect();
                if let Ok(raw) = base64_to_bytes(&compact) {
                    if let Some((off, mime)) = find_image_start(&raw) {
                        image_data_url = Some(format!("data:{mime};base64,{}", bytes_to_base64(&raw[off..])));
                    }
                }
            }
        }
    }

    // The coordinate system: repeated <CoordSystem> siblings (there is no wrapper element), or Engauge 6.3's flat
    // <Coords/> on the Document itself, which is one figure at index 0. Which system is read is the caller's choice.
    let picked = usize::try_from(system_index).ok().and_then(|i| systems.get(i).copied());
    let coord_system = match picked {
        Some(s) => Some(s),
        None if system_index == 0 && root.get("Coords").is_some_and(XVal::truthy) => Some(root),
        None => None,
    };
    let Some(coord_system) = coord_system.filter(|c| c.truthy()) else {
        return Err(ImportError::Refused(if systems.is_empty() {
            "This Engauge project has no coordinate system to read.".into()
        } else {
            format!("This Engauge project has no figure {system_index}.")
        }));
    };
    let extra = systems.len().saturating_sub(1);

    let coords = coord_system.get("Coords");
    let type_string = attr(coords, "TypeString").unwrap_or_else(|| "Cartesian".into());
    let coords_type = match type_string.as_str() {
        "Cartesian" => CoordsType::Cartesian,
        "Polar" => CoordsType::Polar,
        other => {
            return Err(ImportError::Refused(format!(
                "This Engauge project uses {other} coordinates, which PlotTracer cannot read yet."
            )))
        }
    };
    let is_log_x = attr(coords, "ScaleXThetaString").as_deref().unwrap_or("Linear") == "Log";
    let is_log_y = attr(coords, "ScaleYRadiusString").as_deref().unwrap_or("Linear") == "Log";
    // Engauge writes one of "Degrees (...)" (four variants), "Gradians", "Radians" or "Turns", never localized.
    // Degrees and radians stay in the file's own unit (our polar axes read both); gradians and turns have no native
    // form here, so they become degrees and the import says so.
    let theta_units = attr(coords, "UnitsThetaString").unwrap_or_else(|| "Degrees (DDD.DDDDD)".into());
    let mut theta_in_degrees = true;
    let mut theta_to_degrees = 1.0;
    let mut theta_note = None;
    if coords_type == CoordsType::Polar {
        if theta_units.starts_with("Degrees") {
            theta_in_degrees = true;
        } else if theta_units == "Radians" {
            theta_in_degrees = false;
        } else if theta_units == "Gradians" || theta_units == "Turns" {
            theta_to_degrees = if theta_units == "Gradians" { 0.9 } else { 360.0 };
            theta_note = Some(format!(
                "This project's angles were recorded in {}; they were read as the same angles in degrees.",
                theta_units.to_lowercase()
            ));
        } else {
            return Err(ImportError::Refused(format!(
                "This Engauge project records angles in {theta_units}, which PlotTracer cannot read yet."
            )));
        }
    }

    // The axis (calibration) points live in a Curve named "Axes" beside the data curves.
    let mut axis_points = Vec::new();
    let curves_here = as_array(coord_system.get("Curve"));
    if let Some(axes_curve) = curves_here.into_iter().find(|c| attr(Some(c), "CurveName").as_deref() == Some("Axes")) {
        for p in as_array(get(axes_curve.get("CurvePoints"), "Point")) {
            let (screen, graph) = (p.get("PositionScreen"), p.get("PositionGraph"));
            let (Some(sx), Some(sy), Some(gx), Some(gy)) =
                (num_attr(screen, "X"), num_attr(screen, "Y"), num_attr(graph, "X"), num_attr(graph, "Y"))
            else {
                continue;
            };
            axis_points.push(DigAxisPoint {
                screen: XYPair { x: sx, y: sy },
                // For a polar document X is theta: the one place the file's numbers become ours.
                graph: XYPair { x: gx * theta_to_degrees, y: gy },
                is_x_only: attr(Some(p), "IsXOnly").as_deref().unwrap_or("False") == "True",
            });
        }
    }

    let curves = as_array(get(coord_system.get("CurvesGraphs"), "Curve"))
        .into_iter()
        .map(|c| DigCurve { name: attr(Some(c), "CurveName").unwrap_or_else(|| "Curve".into()), points: read_points(c) })
        .collect();

    Ok(DigProject {
        version,
        coords_type,
        is_log_x,
        is_log_y,
        theta_in_degrees,
        theta_note,
        image_data_url,
        image_size,
        axis_points,
        curves,
        extra_coord_systems: extra,
    })
}

/// How many figures (coordinate systems) the document holds, counted from the parse alone: a count that had to
/// read a figure would inherit its refusals, and one unreadable system would hide every readable one beside it.
pub fn count_engauge_figures(bytes: &[u8]) -> DigResult<usize> {
    let root = parse_dig_document(bytes)?;
    count_systems(&root, &as_array(root.get("CoordSystem")))
}

fn count_systems(root: &XVal, systems: &[&XVal]) -> DigResult<usize> {
    if systems.is_empty() {
        return if root.get("Coords").is_some_and(XVal::truthy) {
            Ok(1)
        } else {
            Err(ImportError::Refused("This Engauge project has no coordinate system to read.".into()))
        };
    }
    Ok(systems.len())
}

/// A `.dig` turned into our own model, ready to open.
#[derive(Debug, Clone)]
pub struct ImportedDigFigure {
    pub config_id: String,
    pub axes: AnyAxes,
    pub datasets: Vec<Dataset>,
    pub image_data_url: Option<String>,
    /// What the file held that we could not carry, in plain words: an import that quietly drops part of a project
    /// is the failure this codebase has killed repeatedly.
    pub notes: Vec<String>,
}

/// A number for Calibration, which parses its values as TEXT. Load-bearing: the input parser tries a date first,
/// and a bare number in 0..23 parses as an hour of the day, which once produced calibrations off by ~1.8e12.
fn num_text(n: f64) -> Option<CalValue> {
    Some(CalValue::Str(js::number_to_string(n)))
}
fn zero() -> Option<CalValue> {
    Some(CalValue::Str("0".into()))
}

/// Our four-point XY calibration from Engauge's axis points: a change of representation of the same affine map,
/// nothing estimated (tenets 9, 10). Ordinarily the three points form an L (two share a graph Y and fix X, two share
/// a graph X and fix Y, the corner in both), and our axes get the user's own typed numbers with the corner in both
/// pairs, which is exact because our axes build the map from the two pixel difference vectors. Four-sided documents
/// mark the X pair themselves. `None` when the points cannot fix a system.
fn build_xy_calibration(pts: &[DigAxisPoint], is_log_x: bool, is_log_y: bool) -> Option<(Calibration, Option<String>)> {
    // Two values are the same when they lie together on THIS axis: a limit in units took every value of a figure in
    // femtomoles for one. On a log axis it is the decades between them that count.
    let near_on = |log: bool, value: fn(&DigAxisPoint) -> f64| {
        let at = move |v: f64| if log { jsmath::log10(v) } else { v };
        let (lo, hi) = pts.iter().map(|p| at(value(p))).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (jsmath::min(lo, v), jsmath::max(hi, v)));
        move |a: f64, b: f64| (at(a) - at(b)).abs() <= 1e-9 * (hi - lo)
    };
    let near_x = near_on(is_log_x, |p| p.graph.x);
    let near_y = near_on(is_log_y, |p| p.graph.y);
    let mut x_pair: Option<[DigAxisPoint; 2]> = None;
    let mut y_pair: Option<Vec<DigAxisPoint>> = None;
    let x_only: Vec<DigAxisPoint> = pts.iter().filter(|p| p.is_x_only).copied().collect();
    if x_only.len() == 2 && pts.len() >= 4 {
        x_pair = Some([x_only[0], x_only[1]]);
        y_pair = Some(pts.iter().filter(|p| !p.is_x_only).take(2).copied().collect());
    } else if pts.len() >= 3 {
        'x: for i in 0..pts.len() {
            for j in i + 1..pts.len() {
                if near_y(pts[i].graph.y, pts[j].graph.y) && !near_x(pts[i].graph.x, pts[j].graph.x) {
                    x_pair = Some([pts[i], pts[j]]);
                    break 'x;
                }
            }
        }
        'y: for i in 0..pts.len() {
            for j in i + 1..pts.len() {
                if near_x(pts[i].graph.x, pts[j].graph.x) && !near_y(pts[i].graph.y, pts[j].graph.y) {
                    y_pair = Some(vec![pts[i], pts[j]]);
                    break 'y;
                }
            }
        }
    }
    if let (Some(xp), Some(yp)) = (x_pair, y_pair.as_ref().filter(|y| y.len() >= 2)) {
        // The two pixel difference vectors must be independent, or there is no invertible transform.
        let (dx1, dy1) = (xp[0].screen.x - xp[1].screen.x, xp[0].screen.y - xp[1].screen.y);
        let (dx2, dy2) = (yp[0].screen.x - yp[1].screen.x, yp[0].screen.y - yp[1].screen.y);
        if (dx1 * dy2 - dx2 * dy1).abs() >= 1e-9 {
            let mut calib = Calibration::new(Some(2));
            calib.add_point(xp[0].screen.x, xp[0].screen.y, num_text(xp[0].graph.x), zero(), None);
            calib.add_point(xp[1].screen.x, xp[1].screen.y, num_text(xp[1].graph.x), zero(), None);
            calib.add_point(yp[0].screen.x, yp[0].screen.y, zero(), num_text(yp[0].graph.y), None);
            calib.add_point(yp[1].screen.x, yp[1].screen.y, zero(), num_text(yp[1].graph.y), None);
            let note = (pts.len() > 4).then(|| format!("The file held {} axis points; the four that fix the scales were used.", pts.len()));
            return Some((calib, note));
        }
    }
    // No L: Engauge lets the three points sit anywhere, so solve the affine map they define and express it as the
    // four points our axes want. Still exact, but read back in values of our choosing, so the caller says so.
    build_xy_from_affine(pts, is_log_x, is_log_y)
}

/// 2x2 inverse, or `None` when singular.
fn inv2(m: [f64; 4]) -> Option<[f64; 4]> {
    let det = m[0] * m[3] - m[1] * m[2];
    // against the size of the rows: a map from pixels to very small units has a very small determinant and is sound
    let size = m[0].hypot(m[1]) * m[2].hypot(m[3]);
    if !det.is_finite() || det.abs().partial_cmp(&(1e-12 * size)) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    Some([m[3] / det, -m[1] / det, -m[2] / det, m[0] / det])
}

/// The general three-point case: recover the affine map (in log10 space on a log axis), then hand our axes the
/// pre-images of (x0,y0) (x1,y0) and (x0,y0) (x0,y1), values chosen inside the figure's own range.
fn build_xy_from_affine(pts: &[DigAxisPoint], is_log_x: bool, is_log_y: bool) -> Option<(Calibration, Option<String>)> {
    if pts.len() < 3 {
        return None;
    }
    let (p1, p2, p3) = (pts[0], pts[1], pts[2]);
    let fx = |v: f64| if is_log_x { jsmath::log10(v) } else { v };
    let fy = |v: f64| if is_log_y { jsmath::log10(v) } else { v };
    let gx = [fx(p1.graph.x), fx(p2.graph.x), fx(p3.graph.x)];
    let gy = [fy(p1.graph.y), fy(p2.graph.y), fy(p3.graph.y)];
    if !gx.iter().chain(gy.iter()).all(|v| v.is_finite()) {
        return None;
    }
    let m = [p1.screen.x - p3.screen.x, p2.screen.x - p3.screen.x, p1.screen.y - p3.screen.y, p2.screen.y - p3.screen.y];
    let n = [gx[0] - gx[2], gx[1] - gx[2], gy[0] - gy[2], gy[1] - gy[2]];
    let mi = inv2(m)?;
    let a = [
        n[0] * mi[0] + n[1] * mi[2],
        n[0] * mi[1] + n[1] * mi[3],
        n[2] * mi[0] + n[3] * mi[2],
        n[2] * mi[1] + n[3] * mi[3],
    ];
    let ai = inv2(a)?;
    let c = [gx[2] - (a[0] * p3.screen.x + a[1] * p3.screen.y), gy[2] - (a[2] * p3.screen.x + a[3] * p3.screen.y)];
    let span = |vals: [f64; 3]| -> (f64, f64) {
        let lo = jsmath::min(jsmath::min(vals[0], vals[1]), vals[2]);
        let hi = jsmath::max(jsmath::max(vals[0], vals[1]), vals[2]);
        if hi > lo { (lo, hi) } else { (lo, lo + 1.0) }
    };
    let (x0, x1) = span(gx);
    let (y0, y1) = span(gy);
    let pre = |x: f64, y: f64| (ai[0] * (x - c[0]) + ai[1] * (y - c[1]), ai[2] * (x - c[0]) + ai[3] * (y - c[1]));
    let (q1, q2, q3, q4) = (pre(x0, y0), pre(x1, y0), pre(x0, y0), pre(x0, y1));
    // Back to natural units: our axes re-apply the log themselves.
    let ux = |v: f64| if is_log_x { jsmath::pow(10.0, v) } else { v };
    let uy = |v: f64| if is_log_y { jsmath::pow(10.0, v) } else { v };
    let mut calib = Calibration::new(Some(2));
    calib.add_point(q1.0, q1.1, num_text(ux(x0)), zero(), None);
    calib.add_point(q2.0, q2.1, num_text(ux(x1)), zero(), None);
    calib.add_point(q3.0, q3.1, zero(), num_text(uy(y0)), None);
    calib.add_point(q4.0, q4.1, zero(), num_text(uy(y1)), None);
    Some((
        calib,
        Some("This project's three axis points were not placed on the axes themselves, so the calibration was rebuilt as an equivalent pair of X and Y reference points. The data values are unchanged.".into()),
    ))
}

/// Our polar calibration: the origin (the point whose radius is zero, found in the file, not assumed first), then
/// two points carrying the radial scale, theta in the graph X slot and radius in graph Y.
fn build_polar_calibration(pts: &[DigAxisPoint]) -> Option<Calibration> {
    let none = 1e-12 * pts.iter().map(|p| p.graph.y.abs()).fold(f64::NEG_INFINITY, jsmath::max);
    let origin = pts.iter().position(|p| p.graph.y.abs() <= none)?;
    let radial: Vec<&DigAxisPoint> =
        pts.iter().enumerate().filter(|(i, p)| *i != origin && p.graph.y.abs() > none).map(|(_, p)| p).collect();
    if radial.len() < 2 {
        return None;
    }
    let o = pts[origin];
    let mut calib = Calibration::new(Some(2));
    calib.add_point(o.screen.x, o.screen.y, zero(), zero(), None);
    calib.add_point(radial[0].screen.x, radial[0].screen.y, num_text(radial[0].graph.y), num_text(radial[0].graph.x), None);
    calib.add_point(radial[1].screen.x, radial[1].screen.y, num_text(radial[1].graph.y), num_text(radial[1].graph.x), None);
    Some(calib)
}

/// Turn a parsed `.dig` into our axes and datasets. Refuses rather than guessing: an uncalibrated document, or one
/// whose axis points cannot fix a system, is an error the UI shows, not a figure with quietly wrong numbers. There is
/// no "the other systems were not imported" note: every system is listed at the door and the user picks one.
pub fn import_engauge_figure(project: &DigProject, clock: &Clock) -> DigResult<ImportedDigFigure> {
    let mut notes = Vec::new();
    if let Some(n) = &project.theta_note {
        notes.push(n.clone());
    }
    if project.image_data_url.is_none() {
        notes.push(IMAGE_UNREADABLE_NOTE.to_string());
    }
    let (axes, config_id) = if project.coords_type == CoordsType::Polar {
        let Some(calib) = build_polar_calibration(&project.axis_points) else {
            return Err(ImportError::Refused(
                "This Engauge project's polar axes are incomplete - PlotTracer needs the centre point and two points at a known radius.".into(),
            ));
        };
        let mut polar = PolarAxes::new();
        // Engauge measures theta counterclockwise.
        if !polar.calibrate(&calib, project.theta_in_degrees, false, project.is_log_y, true) {
            return Err(ImportError::Refused("This Engauge project's polar axes could not be calibrated.".into()));
        }
        (AnyAxes::Polar(polar), "polar")
    } else {
        let Some((calib, note)) = build_xy_calibration(&project.axis_points, project.is_log_x, project.is_log_y) else {
            let n = project.axis_points.len();
            return Err(ImportError::Refused(if n == 0 {
                "This Engauge project has no axis points, so it was never calibrated.".into()
            } else {
                format!("This Engauge project's {n} axis points do not fix an X and a Y scale, so PlotTracer cannot calibrate it.")
            }));
        };
        if let Some(note) = note {
            notes.push(note);
        }
        let mut xy = XYAxes::new();
        if !xy.calibrate(&calib, project.is_log_x, project.is_log_y, false, clock) {
            return Err(ImportError::Refused(if project.is_log_x || project.is_log_y {
                "This Engauge project's log axes could not be calibrated - a log scale needs axis values greater than zero.".into()
            } else {
                "This Engauge project's axes could not be calibrated.".into()
            }));
        }
        (AnyAxes::XY(xy), "xy")
    };

    // An empty curve is kept: the user named it in Engauge, and a silently missing series is worse than an empty one.
    let mut datasets: Vec<Dataset> = project
        .curves
        .iter()
        .map(|curve| {
            let mut ds = Dataset::new(None);
            ds.name = curve.name.clone();
            for p in &curve.points {
                ds.add_pixel(p.x, p.y, PixelMetadata::Absent);
            }
            ds
        })
        .collect();
    if datasets.is_empty() {
        let mut ds = Dataset::new(None);
        ds.name = "Data".into();
        datasets.push(ds);
    }
    Ok(ImportedDigFigure { config_id: config_id.into(), axes, datasets, image_data_url: project.image_data_url.clone(), notes })
}
