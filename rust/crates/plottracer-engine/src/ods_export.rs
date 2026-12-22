//! Rust port of `engine/odsExport.ts`: OpenDocument Spreadsheet export, the open-standard sibling of the XLSX
//! export, written by hand. An .ods is a ZIP of three parts; emitting ~40 lines of XML does not justify a
//! spreadsheet dependency, and ISO/IEC 26300 is readable without anybody's product.
//!
//! Each SECTION becomes its own table (a sheet), the same rule XLSX follows: traced points on one tab,
//! measurements on another, each curve fit on its own, so derived data is never mixed into the record.
//!
//! The rule that is easy to get wrong: `mimetype` must be the FIRST entry and STORED uncompressed. Readers sniff it
//! at a fixed offset, so an .ods whose mimetype is deflated, or merely not first, is a valid ZIP that spreadsheet
//! applications refuse.
//!
//! The archive layout follows fflate's `zipSync` field for field (header versions, flags, DOS time from the local
//! clock, no extra fields); only the deflate streams differ, since they come from `miniz_oxide` at fflate's
//! default level 6. Pure: sections in, bytes out.

use crate::table_formats::{Cell, TableSection};
use plottracer_core::model::date_conversion::{fields_of, local_time, Clock};
use plottracer_core::model::math_functions::js;
use std::collections::HashSet;

const MIMETYPE: &str = "application/vnd.oasis.opendocument.spreadsheet";

/// Characters outside XML 1.0's Char set (section 2.2): C0 controls other than tab, newline and carriage return,
/// DEL and the C1 controls, and U+FFFE / U+FFFF. They cannot be escaped (`&#x1;` is just as illegal), only
/// removed, and a conformant reader rejects the whole workbook over one of them. Reachable without typing: every
/// importer takes series and category names verbatim from somebody else's file.
fn xml_illegal(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{fffe}' | '\u{ffff}')
}

/// Drop what XML cannot represent. Dropped, not substituted: a name is a label a person chose, and inventing a
/// visible character inside it would be a different wrong answer.
fn xml_safe(text: &str) -> String {
    text.chars().filter(|&c| !xml_illegal(c)).collect()
}

/// XML text escaping, ampersand first.
fn xml(text: &str) -> String {
    xml_safe(text).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `s.slice(0, n)` counted in UTF-16 code units, as JavaScript counts. A surrogate pair cut in half leaves a lone
/// surrogate, which the UTF-8 encoder later writes as U+FFFD; it becomes U+FFFD here directly.
fn slice_utf16(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&units)
}

/// Table names must be unique and carry none of `' " / \ : * ? [ ]`: sanitize, cap at 100 UTF-16 units, then
/// de-duplicate case-insensitively with a suffix, mirroring the XLSX writer so one export has the same tab names
/// in both formats. Illegal characters are stripped BEFORE de-duplicating: two titles differing only by a control
/// character are one name once written. The cap is re-applied after the suffix.
fn unique_table_name(raw: &str, used: &mut HashSet<String>) -> String {
    let replaced: String = xml_safe(raw)
        .chars()
        .map(|c| if matches!(c, '\'' | '"' | '\\' | '/' | ':' | '*' | '?' | '[' | ']') { ' ' } else { c })
        .collect();
    let mut base = slice_utf16(js::trim(&replaced), 100);
    if base.is_empty() {
        base = "Sheet".into();
    }
    let mut name = base.clone();
    let mut n = 2;
    while used.contains(&name.to_lowercase()) {
        let suffix = format!(" ({n})");
        n += 1;
        name = slice_utf16(&base, 100 - suffix.len()) + &suffix;
    }
    used.insert(name.to_lowercase());
    name
}

/// One cell. A finite number is written as a float with its numeric `office:value`, so the spreadsheet treats it
/// as a number. A blank stays blank, never 0: a cell nobody measured must not arrive as a measurement of zero.
fn cell(value: &Cell) -> String {
    match value {
        Cell::Text(s) if s.is_empty() => "<table:table-cell/>".into(),
        Cell::Num(x) if x.is_finite() => {
            let s = js::number_to_string(*x);
            format!(r#"<table:table-cell office:value-type="float" office:value="{s}"><text:p>{}</text:p></table:table-cell>"#, xml(&s))
        }
        Cell::Num(x) => string_cell(&js::number_to_string(*x)),
        Cell::Text(s) => string_cell(s),
    }
}

fn string_cell(s: &str) -> String {
    format!(r#"<table:table-cell office:value-type="string"><text:p>{}</text:p></table:table-cell>"#, xml(s))
}

fn row(cells: &[Cell]) -> String {
    format!("<table:table-row>{}</table:table-row>", cells.iter().map(cell).collect::<String>())
}

/// The `content.xml` part.
pub fn content_xml(sections: &[TableSection]) -> String {
    let mut used = HashSet::new();
    let tables: String = sections
        .iter()
        .enumerate()
        .map(|(i, section)| {
            let fallback = if i == 0 { "Data".to_string() } else { format!("Sheet {}", i + 1) };
            let name = unique_table_name(section.title.as_deref().unwrap_or(&fallback), &mut used);
            let body: String = std::iter::once(row(&section.header)).chain(section.rows.iter().map(|r| row(r))).collect();
            format!(r#"<table:table table:name="{}">{body}</table:table>"#, xml(&name))
        })
        .collect();
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            "<office:document-content",
            r#" xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0""#,
            r#" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0""#,
            r#" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0""#,
            r#" office:version="1.3">"#,
            "<office:body><office:spreadsheet>{}</office:spreadsheet></office:body>",
            "</office:document-content>"
        ),
        tables
    )
}

/// The `META-INF/manifest.xml` part.
pub fn manifest_xml() -> String {
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8"?>"#,
            r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">"#,
            r#"<manifest:file-entry manifest:full-path="/" manifest:media-type="{}"/>"#,
            r#"<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>"#,
            "</manifest:manifest>"
        ),
        MIMETYPE
    )
}

/// Build an .ods workbook from the export sections; returns the file bytes. `clock` gives the entries' modified
/// time, read in its zone as fflate reads `Date.now()` in local time. `Err` is fflate's refusal of a clock outside
/// the DOS date range.
pub fn sections_to_ods(sections: &[TableSection], clock: &Clock) -> Result<Vec<u8>, String> {
    let dos_time = dos_date_time(clock)?;
    let mut zip = ZipWriter::new(dos_time);
    // FIRST, and stored: see the module note.
    zip.add("mimetype", MIMETYPE.as_bytes(), false);
    zip.add("META-INF/manifest.xml", manifest_xml().as_bytes(), true);
    zip.add("content.xml", content_xml(sections).as_bytes(), true);
    Ok(zip.finish())
}

// The ZIP writer, as fflate's zipSync lays an archive out.

/// The DOS date and time fflate writes: local wall-clock fields, seconds halved.
fn dos_date_time(clock: &Clock) -> Result<u32, String> {
    let (y, m0, d, h, mi, s, _) = fields_of(local_time(clock.zone, clock.now_ms));
    let y = y - 1980;
    if !(0..=119).contains(&y) {
        return Err("date not in range 1980-2099".into());
    }
    Ok(((y as u32) << 25) | (((m0 + 1) as u32) << 21) | ((d as u32) << 16) | ((h as u32) << 11) | ((mi as u32) << 5) | ((s as u32) >> 1))
}

/// CRC-32 (IEEE, reflected), as the ZIP format requires.
fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *slot = c;
    }
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    crc ^ 0xffff_ffff
}

struct Entry {
    name: Vec<u8>,
    method: u16,
    crc: u32,
    size: u32,
    data: Vec<u8>,
    offset: u32,
}

struct ZipWriter {
    dos_time: u32,
    entries: Vec<Entry>,
    offset: u32,
}

impl ZipWriter {
    fn new(dos_time: u32) -> Self {
        ZipWriter { dos_time, entries: Vec::new(), offset: 0 }
    }

    /// Adds an entry: deflated at level 6 (fflate's default), or stored.
    fn add(&mut self, name: &str, content: &[u8], deflate: bool) {
        let data = if deflate { miniz_oxide::deflate::compress_to_vec(content, 6) } else { content.to_vec() };
        let entry = Entry {
            name: name.as_bytes().to_vec(),
            method: if deflate { 8 } else { 0 },
            crc: crc32(content),
            size: content.len() as u32,
            offset: self.offset,
            data,
        };
        self.offset += 30 + entry.name.len() as u32 + entry.data.len() as u32;
        self.entries.push(entry);
    }

    /// The fields a local header and its central record share, from the version needed onward.
    fn common(&self, out: &mut Vec<u8>, e: &Entry) {
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags (all names here are ASCII, so no UTF-8 bit)
        out.extend_from_slice(&e.method.to_le_bytes());
        out.extend_from_slice(&self.dos_time.to_le_bytes());
        out.extend_from_slice(&e.crc.to_le_bytes());
        out.extend_from_slice(&(e.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&e.size.to_le_bytes());
        out.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra length
    }

    fn finish(self) -> Vec<u8> {
        let mut out = Vec::new();
        for e in &self.entries {
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            self.common(&mut out, e);
            out.extend_from_slice(&e.name);
            out.extend_from_slice(&e.data);
        }
        let cd_start = out.len() as u32;
        for e in &self.entries {
            out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            out.extend_from_slice(&[20, 0]); // version made by 2.0, MS-DOS
            self.common(&mut out, e);
            out.extend_from_slice(&0u16.to_le_bytes()); // comment length
            out.extend_from_slice(&0u16.to_le_bytes()); // disk number
            out.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
            out.extend_from_slice(&0u32.to_le_bytes()); // external attributes
            out.extend_from_slice(&e.offset.to_le_bytes());
            out.extend_from_slice(&e.name);
        }
        let cd_len = out.len() as u32 - cd_start;
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]); // disk numbers
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_len.to_le_bytes());
        out.extend_from_slice(&cd_start.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment length
        out
    }
}
