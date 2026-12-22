//! Rust port of `engine/xlsxExport.ts`: the XLSX (Excel) export. Each SECTION becomes its own worksheet, the
//! natural Excel form of "keep derived data separate from the record": the traced points are one tab, the
//! measurements another, each curve fit its own. Numbers are written as numbers; a blank stays blank, never 0.
//!
//! The TypeScript drives exceljs 4.4.0 (MIT). This module writes the workbook that exceljs writes for these inputs,
//! part for part: the same entries in the same order (JSZip's folder entries included), the same XML byte for byte,
//! shared strings in first-use order, the bold header style, exceljs's own refusals of a sheet name ("History", a
//! leading or trailing apostrophe), and JSZip's UTC DOS times. Only the deflate streams differ (miniz_oxide).

use crate::table_formats::{Cell, TableSection};
use plottracer_core::model::date_conversion::{fields_of, Clock};
use plottracer_core::model::math_functions::js;
use std::collections::HashMap;
use std::fmt::Write;

/// A UTF-16 slice `[0, n)`, as `String.prototype.slice` cuts it. A cut through a surrogate pair leaves a lone
/// surrogate, which reaches the file as U+FFFD once encoded as UTF-8; that is what this returns for it.
fn utf16_slice(s: &[u16], n: usize) -> Vec<u16> {
    s[..n.min(s.len())].to_vec()
}

fn lossy(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

/// Excel's worksheet-name rules: at most 31 characters, none of `: \ / ? * [ ]`, unique within the workbook
/// (case-insensitively). Sanitize, truncate, then de-duplicate with a ` (n)` suffix.
fn unique_sheet_name(raw: &str, used: &mut Vec<String>) -> String {
    let replaced: String = raw.chars().map(|c| if matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']') { ' ' } else { c }).collect();
    let trimmed: Vec<u16> = js::trim(&replaced).encode_utf16().collect();
    let mut base = utf16_slice(&trimmed, 31);
    if base.is_empty() {
        base = "Sheet".encode_utf16().collect();
    }
    let mut name = base.clone();
    let mut n = 2;
    while used.contains(&lossy(&name).to_lowercase()) {
        let suffix: Vec<u16> = format!(" ({n})").encode_utf16().collect();
        n += 1;
        name = utf16_slice(&base, 31usize.saturating_sub(suffix.len()));
        name.extend(suffix);
    }
    let name = lossy(&name);
    used.push(name.to_lowercase());
    name
}

/// exceljs's own refusals of a worksheet name, checked when the sheet is added.
fn check_sheet_name(name: &str) -> Result<(), String> {
    if name == "History" {
        return Err("The name \"History\" is protected. Please use a different name.".into());
    }
    if name.starts_with('\'') || name.ends_with('\'') {
        return Err(format!("The first or last character of worksheet name cannot be a single quotation mark: {name}"));
    }
    Ok(())
}

/// exceljs's `xmlEncode`: the five entities, and the control characters XML cannot hold (all of C0 but tab, line
/// feed and carriage return, and DEL) dropped.
fn xml_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("&quot;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&apos;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{7f}' => {}
            c if (c as u32) <= 31 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// A column's letters (1 is A), refused outside Excel's 16384 columns as exceljs refuses it.
fn column_letters(n: usize) -> Result<String, String> {
    if !(1..=16384).contains(&n) {
        return Err(format!("{n} is out of bounds. Excel supports columns from 1 to 16384"));
    }
    let mut n = n;
    let mut out = Vec::new();
    while n > 0 {
        let r = (n - 1) % 26;
        out.push(b'A' + r as u8);
        n = (n - 1) / 26;
    }
    out.reverse();
    Ok(String::from_utf8(out).unwrap())
}

/// The shared-string table: each distinct text once, in first-use order, and how many cells used one.
#[derive(Default)]
struct SharedStrings {
    index: HashMap<String, usize>,
    values: Vec<String>,
    count: usize,
}

impl SharedStrings {
    fn add(&mut self, s: &str) -> usize {
        self.count += 1;
        if let Some(&i) = self.index.get(s) {
            return i;
        }
        self.values.push(s.to_string());
        self.index.insert(s.to_string(), self.values.len() - 1);
        self.values.len() - 1
    }
}

/// A blank ('') is an empty cell (null), never a 0.
enum Value<'a> {
    Null,
    Num(f64),
    Str(&'a str),
}

fn to_cell_value(c: &Cell) -> Value<'_> {
    match c {
        Cell::Text(t) if t.is_empty() => Value::Null,
        Cell::Text(t) => Value::Str(t),
        Cell::Num(n) => Value::Num(*n),
    }
}

const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

/// One worksheet's XML, adding its strings to the table. `bold` records that a header cell exists, which is what
/// registers the bold style.
fn worksheet_xml(section: &TableSection, strings: &mut SharedStrings, bold: &mut bool) -> Result<String, String> {
    let mut rows_xml = String::new();
    let mut dims: Option<(usize, usize, usize, usize)> = None; // top, left, bottom, right
    let all_rows = std::iter::once(&section.header).chain(section.rows.iter());
    for (ri, row) in all_rows.enumerate() {
        if row.is_empty() {
            continue;
        }
        let r = ri + 1;
        let header = ri == 0;
        let width = row.len();
        dims = Some(match dims {
            None => (r, 1, r, width),
            Some((t, l, b, w)) => (t.min(r), l.min(1), b.max(r), w.max(width)),
        });
        let mut cells = String::new();
        for (ci, c) in row.iter().enumerate() {
            let value = to_cell_value(c);
            if header {
                *bold = true;
            } else if matches!(value, Value::Null) {
                continue;
            }
            let address = format!("{}{}", column_letters(ci + 1)?, r);
            let style = if header { " s=\"1\"" } else { "" };
            match value {
                Value::Null => write!(cells, "<c r=\"{address}\"{style}/>").unwrap(),
                Value::Num(n) => write!(cells, "<c r=\"{address}\"{style}><v>{}</v></c>", js::number_to_string(n)).unwrap(),
                Value::Str(s) => write!(cells, "<c r=\"{address}\"{style} t=\"s\"><v>{}</v></c>", strings.add(s)).unwrap(),
            }
        }
        let style = if header { " s=\"1\" customFormat=\"1\"" } else { "" };
        if cells.is_empty() {
            write!(rows_xml, "<row r=\"{r}\" spans=\"1:{width}\"{style} x14ac:dyDescent=\"0.25\"/>").unwrap();
        } else {
            write!(rows_xml, "<row r=\"{r}\" spans=\"1:{width}\"{style} x14ac:dyDescent=\"0.25\">{cells}</row>").unwrap();
        }
    }
    let dimension = match dims {
        None => "A1:A1".to_string(),
        Some((t, l, b, w)) => format!("{}{t}:{}{b}", column_letters(l)?, column_letters(w)?),
    };
    let sheet_data = if rows_xml.is_empty() { "<sheetData/>".to_string() } else { format!("<sheetData>{rows_xml}</sheetData>") };
    Ok(format!(
        "{XML_DECL}<worksheet xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"x14ac\" xmlns:x14ac=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac\"><dimension ref=\"{dimension}\"/><sheetFormatPr defaultRowHeight=\"15\" outlineLevelRow=\"0\" outlineLevelCol=\"0\" x14ac:dyDescent=\"55\"/>{sheet_data}<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/><pageSetup orientation=\"portrait\" horizontalDpi=\"4294967295\" verticalDpi=\"4294967295\" scale=\"100\" fitToWidth=\"1\" fitToHeight=\"1\"/></worksheet>"
    ))
}

fn shared_strings_xml(s: &SharedStrings) -> String {
    let mut out = format!("{XML_DECL}<sst xmlns=\"{NS_MAIN}\" count=\"{}\" uniqueCount=\"{}\">", s.count, s.values.len());
    for v in &s.values {
        // `/^\s|\n|\s$/`: leading or trailing whitespace, or a line feed anywhere
        let preserve = v.chars().next().is_some_and(js::is_space) || v.contains('\n') || v.chars().last().is_some_and(js::is_space);
        let space = if preserve { " xml:space=\"preserve\"" } else { "" };
        write!(out, "<si><t{space}>{}</t></si>", xml_encode(v)).unwrap();
    }
    out.push_str("</sst>");
    out
}

fn styles_xml(bold: bool) -> String {
    let (fonts, xfs) = if bold {
        (
            "<fonts count=\"2\" x14ac:knownFonts=\"1\"><font><color theme=\"1\"/><family val=\"2\"/><scheme val=\"minor\"/><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/></font></fonts>",
            "<cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs>",
        )
    } else {
        (
            "<fonts count=\"1\" x14ac:knownFonts=\"1\"><font><color theme=\"1\"/><family val=\"2\"/><scheme val=\"minor\"/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>",
            "<cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs>",
        )
    };
    format!(
        "{XML_DECL}<styleSheet xmlns=\"{NS_MAIN}\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"x14ac x16r2\" xmlns:x14ac=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac\" xmlns:x16r2=\"http://schemas.microsoft.com/office/spreadsheetml/2015/02/main\">{fonts}<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>{xfs}<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles><dxfs count=\"0\"/><tableStyles count=\"0\" defaultTableStyle=\"TableStyleMedium2\" defaultPivotStyle=\"PivotStyleLight16\"/><extLst><ext uri=\"{{EB79DEF2-80B8-43e5-95BD-54CBDDF9020C}}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:slicerStyles defaultSlicerStyle=\"SlicerStyleLight1\"/></ext><ext uri=\"{{9260A510-F301-46a8-8635-F512D64BE5F5}}\" xmlns:x15=\"http://schemas.microsoft.com/office/spreadsheetml/2010/11/main\"><x15:timelineStyles defaultTimelineStyle=\"TimeSlicerStyleLight1\"/></ext></extLst></styleSheet>"
    )
}

fn content_types_xml(sheets: usize, has_strings: bool) -> String {
    let mut out = format!(
        "{XML_DECL}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>"
    );
    for id in 1..=sheets {
        write!(out, "<Override PartName=\"/xl/worksheets/sheet{id}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>").unwrap();
    }
    out.push_str("<Override PartName=\"/xl/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    if has_strings {
        out.push_str("<Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>");
    }
    out.push_str("<Default Extension=\"vml\" ContentType=\"application/vnd.openxmlformats-officedocument.vmlDrawing\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/></Types>");
    out
}

fn relationships_xml(rels: &[(String, &str, String)]) -> String {
    let mut out = format!("{XML_DECL}<Relationships xmlns=\"{NS_PKG_REL}\">");
    for (id, ty, target) in rels {
        write!(out, "<Relationship Id=\"{id}\" Type=\"{ty}\" Target=\"{target}\"/>").unwrap();
    }
    out.push_str("</Relationships>");
    out
}

fn app_xml(names: &[String]) -> String {
    let n = names.len();
    let titles = if n == 0 {
        "<vt:vector size=\"0\" baseType=\"lpstr\"/>".to_string()
    } else {
        let mut t = format!("<vt:vector size=\"{n}\" baseType=\"lpstr\">");
        for name in names {
            write!(t, "<vt:lpstr>{}</vt:lpstr>", xml_encode(name)).unwrap();
        }
        t.push_str("</vt:vector>");
        t
    };
    format!(
        "{XML_DECL}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\" xmlns:vt=\"http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes\"><Application>Microsoft Excel</Application><DocSecurity>0</DocSecurity><ScaleCrop>false</ScaleCrop><HeadingPairs><vt:vector size=\"2\" baseType=\"variant\"><vt:variant><vt:lpstr>Worksheets</vt:lpstr></vt:variant><vt:variant><vt:i4>{n}</vt:i4></vt:variant></vt:vector></HeadingPairs><TitlesOfParts>{titles}</TitlesOfParts><Company></Company><Manager></Manager><LinksUpToDate>false</LinksUpToDate><SharedDoc>false</SharedDoc><HyperlinksChanged>false</HyperlinksChanged><AppVersion>16.0300</AppVersion></Properties>"
    )
}

/// `Date.prototype.toISOString` without the milliseconds, as exceljs writes the core properties' dates.
fn iso_seconds(t: f64) -> String {
    let (y, m0, d, h, mi, s, _) = fields_of(t);
    let year = if (0..=9999).contains(&y) { format!("{y:04}") } else { format!("{}{:06}", if y < 0 { '-' } else { '+' }, y.abs()) };
    format!("{year}-{:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z", m0 + 1)
}

fn core_xml(now_ms: f64) -> String {
    let t = iso_seconds(now_ms);
    format!(
        "{XML_DECL}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:dcmitype=\"http://purl.org/dc/dcmitype/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:creator>PlotTracer</dc:creator><dc:title></dc:title><dc:subject></dc:subject><dc:description></dc:description><cp:keywords></cp:keywords><cp:category></cp:category><cp:lastModifiedBy>Unknown</cp:lastModifiedBy><dcterms:created xsi:type=\"dcterms:W3CDTF\">{t}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{t}</dcterms:modified></cp:coreProperties>"
    )
}

fn workbook_xml(names: &[String], first_rid: usize) -> String {
    let sheets = if names.is_empty() {
        String::new()
    } else {
        let mut s = String::from("<sheets>");
        for (i, name) in names.iter().enumerate() {
            write!(s, "<sheet sheetId=\"{}\" name=\"{}\" state=\"visible\" r:id=\"rId{}\"/>", i + 1, xml_encode(name), first_rid + i).unwrap();
        }
        s.push_str("</sheets>");
        s
    };
    format!(
        "{XML_DECL}<workbook xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" mc:Ignorable=\"x15\" xmlns:x15=\"http://schemas.microsoft.com/office/spreadsheetml/2010/11/main\"><fileVersion appName=\"xl\" lastEdited=\"5\" lowestEdited=\"5\" rupBuild=\"9303\"/><workbookPr defaultThemeVersion=\"164011\" filterPrivacy=\"1\"/>{sheets}<calcPr calcId=\"171027\"/></workbook>"
    )
}

/// Build an .xlsx workbook from the export sections. Returns the file bytes, or exceljs's refusal of a sheet name.
pub fn sections_to_xlsx(sections: &[TableSection], clock: &Clock) -> Result<Vec<u8>, String> {
    let mut used = Vec::new();
    let mut names = Vec::new();
    for (i, section) in sections.iter().enumerate() {
        let raw = section.title.clone().unwrap_or_else(|| if i == 0 { "Data".into() } else { format!("Sheet {}", i + 1) });
        let name = unique_sheet_name(&raw, &mut used);
        check_sheet_name(&name)?;
        names.push(name);
    }
    let mut strings = SharedStrings::default();
    let mut bold = false;
    let mut sheets = Vec::new();
    for section in sections {
        sheets.push(worksheet_xml(section, &mut strings, &mut bold)?);
    }
    let has_strings = strings.count > 0;
    const RT: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let office_rels = relationships_xml(&[
        ("rId1".into(), &format!("{RT}/officeDocument"), "xl/workbook.xml".into()),
        ("rId2".into(), "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties", "docProps/core.xml".into()),
        ("rId3".into(), &format!("{RT}/extended-properties"), "docProps/app.xml".into()),
    ]);
    let (styles_t, theme_t, strings_t, sheet_t) = (format!("{RT}/styles"), format!("{RT}/theme"), format!("{RT}/sharedStrings"), format!("{RT}/worksheet"));
    let mut rels: Vec<(String, &str, String)> = vec![("rId1".into(), &styles_t, "styles.xml".into()), ("rId2".into(), &theme_t, "theme/theme1.xml".into())];
    if has_strings {
        rels.push(("rId3".into(), &strings_t, "sharedStrings.xml".into()));
    }
    let first_rid = rels.len() + 1;
    for i in 0..sheets.len() {
        rels.push((format!("rId{}", first_rid + i), &sheet_t, format!("worksheets/sheet{}.xml", i + 1)));
    }

    let mut zip = JsZip::new(clock.now_ms);
    zip.file("[Content_Types].xml", content_types_xml(sheets.len(), has_strings).as_bytes());
    zip.file("_rels/.rels", office_rels.as_bytes());
    zip.file("xl/_rels/workbook.xml.rels", relationships_xml(&rels).as_bytes());
    for (i, sheet) in sheets.iter().enumerate() {
        zip.file(&format!("xl/worksheets/sheet{}.xml", i + 1), sheet.as_bytes());
    }
    if has_strings {
        zip.file("xl/sharedStrings.xml", shared_strings_xml(&strings).as_bytes());
    }
    zip.file("xl/theme/theme1.xml", THEME1_XML.as_bytes());
    zip.file("xl/styles.xml", styles_xml(bold).as_bytes());
    zip.file("docProps/app.xml", app_xml(&names).as_bytes());
    zip.file("docProps/core.xml", core_xml(clock.now_ms).as_bytes());
    zip.file("xl/workbook.xml", workbook_xml(&names, first_rid).as_bytes());
    Ok(zip.finish())
}

// The ZIP writer, as JSZip lays an archive out: a folder entry (stored, empty) before the first file in each new
// folder, files deflated, every entry stamped with the same UTC DOS time.

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xedb8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    crc ^ 0xffff_ffff
}

struct ZipEntry {
    name: String,
    dir: bool,
    crc: u32,
    size: u32,
    data: Vec<u8>,
    offset: u32,
}

struct JsZip {
    time: u16,
    date: u16,
    entries: Vec<ZipEntry>,
    offset: u32,
}

impl JsZip {
    /// JSZip's DOS fields come from the UTC clock fields (and are not range-checked).
    fn new(now_ms: f64) -> Self {
        let (y, m0, d, h, mi, s, _) = fields_of(now_ms);
        let time = ((((h as i32) << 6) | mi as i32) << 5) | (s as i32 / 2);
        let date = (((((y - 1980) as i32) << 4) | (m0 as i32 + 1)) << 5) | d as i32;
        JsZip { time: time as u16, date: date as u16, entries: Vec::new(), offset: 0 }
    }

    fn push(&mut self, name: String, dir: bool, content: &[u8]) {
        let data = if dir { Vec::new() } else { miniz_oxide::deflate::compress_to_vec(content, 6) };
        let e = ZipEntry { name, dir, crc: if dir { 0 } else { crc32(content) }, size: content.len() as u32, offset: self.offset, data };
        self.offset += 30 + e.name.len() as u32 + e.data.len() as u32;
        self.entries.push(e);
    }

    fn file(&mut self, name: &str, content: &[u8]) {
        let mut at = 0;
        while let Some(i) = name[at..].find('/') {
            let folder = &name[..at + i + 1];
            if !self.entries.iter().any(|e| e.name == folder) {
                self.push(folder.to_string(), true, &[]);
            }
            at += i + 1;
        }
        self.push(name.to_string(), false, content);
    }

    fn header(&self, out: &mut Vec<u8>, e: &ZipEntry) {
        out.extend_from_slice(&10u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&(if e.dir { 0u16 } else { 8u16 }).to_le_bytes());
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.date.to_le_bytes());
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
            self.header(&mut out, e);
            out.extend_from_slice(e.name.as_bytes());
            out.extend_from_slice(&e.data);
        }
        let cd_start = out.len() as u32;
        for e in &self.entries {
            out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            out.extend_from_slice(&0x0014u16.to_le_bytes()); // made by DOS, version 2.0
            self.header(&mut out, e);
            out.extend_from_slice(&0u16.to_le_bytes()); // comment length
            out.extend_from_slice(&0u16.to_le_bytes()); // disk number
            out.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
            out.extend_from_slice(&(if e.dir { 0x10u32 } else { 0 }).to_le_bytes()); // external: the DOS folder flag
            out.extend_from_slice(&e.offset.to_le_bytes());
            out.extend_from_slice(e.name.as_bytes());
        }
        let cd_len = out.len() as u32 - cd_start;
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_len.to_le_bytes());
        out.extend_from_slice(&cd_start.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }
}

/// exceljs's built-in theme (`lib/xlsx/xml/theme1.js`), written verbatim.
const THEME1_XML: &str = r###"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"> <a:themeElements> <a:clrScheme name="Office"> <a:dk1> <a:sysClr val="windowText" lastClr="000000"/> </a:dk1> <a:lt1> <a:sysClr val="window" lastClr="FFFFFF"/> </a:lt1> <a:dk2> <a:srgbClr val="1F497D"/> </a:dk2> <a:lt2> <a:srgbClr val="EEECE1"/> </a:lt2> <a:accent1> <a:srgbClr val="4F81BD"/> </a:accent1> <a:accent2> <a:srgbClr val="C0504D"/> </a:accent2> <a:accent3> <a:srgbClr val="9BBB59"/> </a:accent3> <a:accent4> <a:srgbClr val="8064A2"/> </a:accent4> <a:accent5> <a:srgbClr val="4BACC6"/> </a:accent5> <a:accent6> <a:srgbClr val="F79646"/> </a:accent6> <a:hlink> <a:srgbClr val="0000FF"/> </a:hlink> <a:folHlink> <a:srgbClr val="800080"/> </a:folHlink> </a:clrScheme> <a:fontScheme name="Office"> <a:majorFont> <a:latin typeface="Cambria"/> <a:ea typeface=""/> <a:cs typeface=""/> <a:font script="Jpan" typeface="ＭＳ Ｐゴシック"/> <a:font script="Hang" typeface="맑은 고딕"/> <a:font script="Hans" typeface="宋体"/> <a:font script="Hant" typeface="新細明體"/> <a:font script="Arab" typeface="Times New Roman"/> <a:font script="Hebr" typeface="Times New Roman"/> <a:font script="Thai" typeface="Tahoma"/> <a:font script="Ethi" typeface="Nyala"/> <a:font script="Beng" typeface="Vrinda"/> <a:font script="Gujr" typeface="Shruti"/> <a:font script="Khmr" typeface="MoolBoran"/> <a:font script="Knda" typeface="Tunga"/> <a:font script="Guru" typeface="Raavi"/> <a:font script="Cans" typeface="Euphemia"/> <a:font script="Cher" typeface="Plantagenet Cherokee"/> <a:font script="Yiii" typeface="Microsoft Yi Baiti"/> <a:font script="Tibt" typeface="Microsoft Himalaya"/> <a:font script="Thaa" typeface="MV Boli"/> <a:font script="Deva" typeface="Mangal"/> <a:font script="Telu" typeface="Gautami"/> <a:font script="Taml" typeface="Latha"/> <a:font script="Syrc" typeface="Estrangelo Edessa"/> <a:font script="Orya" typeface="Kalinga"/> <a:font script="Mlym" typeface="Kartika"/> <a:font script="Laoo" typeface="DokChampa"/> <a:font script="Sinh" typeface="Iskoola Pota"/> <a:font script="Mong" typeface="Mongolian Baiti"/> <a:font script="Viet" typeface="Times New Roman"/> <a:font script="Uigh" typeface="Microsoft Uighur"/> <a:font script="Geor" typeface="Sylfaen"/> </a:majorFont> <a:minorFont> <a:latin typeface="Calibri"/> <a:ea typeface=""/> <a:cs typeface=""/> <a:font script="Jpan" typeface="ＭＳ Ｐゴシック"/> <a:font script="Hang" typeface="맑은 고딕"/> <a:font script="Hans" typeface="宋体"/> <a:font script="Hant" typeface="新細明體"/> <a:font script="Arab" typeface="Arial"/> <a:font script="Hebr" typeface="Arial"/> <a:font script="Thai" typeface="Tahoma"/> <a:font script="Ethi" typeface="Nyala"/> <a:font script="Beng" typeface="Vrinda"/> <a:font script="Gujr" typeface="Shruti"/> <a:font script="Khmr" typeface="DaunPenh"/> <a:font script="Knda" typeface="Tunga"/> <a:font script="Guru" typeface="Raavi"/> <a:font script="Cans" typeface="Euphemia"/> <a:font script="Cher" typeface="Plantagenet Cherokee"/> <a:font script="Yiii" typeface="Microsoft Yi Baiti"/> <a:font script="Tibt" typeface="Microsoft Himalaya"/> <a:font script="Thaa" typeface="MV Boli"/> <a:font script="Deva" typeface="Mangal"/> <a:font script="Telu" typeface="Gautami"/> <a:font script="Taml" typeface="Latha"/> <a:font script="Syrc" typeface="Estrangelo Edessa"/> <a:font script="Orya" typeface="Kalinga"/> <a:font script="Mlym" typeface="Kartika"/> <a:font script="Laoo" typeface="DokChampa"/> <a:font script="Sinh" typeface="Iskoola Pota"/> <a:font script="Mong" typeface="Mongolian Baiti"/> <a:font script="Viet" typeface="Arial"/> <a:font script="Uigh" typeface="Microsoft Uighur"/> <a:font script="Geor" typeface="Sylfaen"/> </a:minorFont> </a:fontScheme> <a:fmtScheme name="Office"> <a:fillStyleLst> <a:solidFill> <a:schemeClr val="phClr"/> </a:solidFill> <a:gradFill rotWithShape="1"> <a:gsLst> <a:gs pos="0"> <a:schemeClr val="phClr"> <a:tint val="50000"/> <a:satMod val="300000"/> </a:schemeClr> </a:gs> <a:gs pos="35000"> <a:schemeClr val="phClr"> <a:tint val="37000"/> <a:satMod val="300000"/> </a:schemeClr> </a:gs> <a:gs pos="100000"> <a:schemeClr val="phClr"> <a:tint val="15000"/> <a:satMod val="350000"/> </a:schemeClr> </a:gs> </a:gsLst> <a:lin ang="16200000" scaled="1"/> </a:gradFill> <a:gradFill rotWithShape="1"> <a:gsLst> <a:gs pos="0"> <a:schemeClr val="phClr"> <a:tint val="100000"/> <a:shade val="100000"/> <a:satMod val="130000"/> </a:schemeClr> </a:gs> <a:gs pos="100000"> <a:schemeClr val="phClr"> <a:tint val="50000"/> <a:shade val="100000"/> <a:satMod val="350000"/> </a:schemeClr> </a:gs> </a:gsLst> <a:lin ang="16200000" scaled="0"/> </a:gradFill> </a:fillStyleLst> <a:lnStyleLst> <a:ln w="9525" cap="flat" cmpd="sng" algn="ctr"> <a:solidFill> <a:schemeClr val="phClr"> <a:shade val="95000"/> <a:satMod val="105000"/> </a:schemeClr> </a:solidFill> <a:prstDash val="solid"/> </a:ln> <a:ln w="25400" cap="flat" cmpd="sng" algn="ctr"> <a:solidFill> <a:schemeClr val="phClr"/> </a:solidFill> <a:prstDash val="solid"/> </a:ln> <a:ln w="38100" cap="flat" cmpd="sng" algn="ctr"> <a:solidFill> <a:schemeClr val="phClr"/> </a:solidFill> <a:prstDash val="solid"/> </a:ln> </a:lnStyleLst> <a:effectStyleLst> <a:effectStyle> <a:effectLst> <a:outerShdw blurRad="40000" dist="20000" dir="5400000" rotWithShape="0"> <a:srgbClr val="000000"> <a:alpha val="38000"/> </a:srgbClr> </a:outerShdw> </a:effectLst> </a:effectStyle> <a:effectStyle> <a:effectLst> <a:outerShdw blurRad="40000" dist="23000" dir="5400000" rotWithShape="0"> <a:srgbClr val="000000"> <a:alpha val="35000"/> </a:srgbClr> </a:outerShdw> </a:effectLst> </a:effectStyle> <a:effectStyle> <a:effectLst> <a:outerShdw blurRad="40000" dist="23000" dir="5400000" rotWithShape="0"> <a:srgbClr val="000000"> <a:alpha val="35000"/> </a:srgbClr> </a:outerShdw> </a:effectLst> <a:scene3d> <a:camera prst="orthographicFront"> <a:rot lat="0" lon="0" rev="0"/> </a:camera> <a:lightRig rig="threePt" dir="t"> <a:rot lat="0" lon="0" rev="1200000"/> </a:lightRig> </a:scene3d> <a:sp3d> <a:bevelT w="63500" h="25400"/> </a:sp3d> </a:effectStyle> </a:effectStyleLst> <a:bgFillStyleLst> <a:solidFill> <a:schemeClr val="phClr"/> </a:solidFill> <a:gradFill rotWithShape="1"> <a:gsLst> <a:gs pos="0"> <a:schemeClr val="phClr"> <a:tint val="40000"/> <a:satMod val="350000"/> </a:schemeClr> </a:gs> <a:gs pos="40000"> <a:schemeClr val="phClr"> <a:tint val="45000"/> <a:shade val="99000"/> <a:satMod val="350000"/> </a:schemeClr> </a:gs> <a:gs pos="100000"> <a:schemeClr val="phClr"> <a:shade val="20000"/> <a:satMod val="255000"/> </a:schemeClr> </a:gs> </a:gsLst> <a:path path="circle"> <a:fillToRect l="50000" t="-80000" r="50000" b="180000"/> </a:path> </a:gradFill> <a:gradFill rotWithShape="1"> <a:gsLst> <a:gs pos="0"> <a:schemeClr val="phClr"> <a:tint val="80000"/> <a:satMod val="300000"/> </a:schemeClr> </a:gs> <a:gs pos="100000"> <a:schemeClr val="phClr"> <a:shade val="30000"/> <a:satMod val="200000"/> </a:schemeClr> </a:gs> </a:gsLst> <a:path path="circle"> <a:fillToRect l="50000" t="50000" r="50000" b="50000"/> </a:path> </a:gradFill> </a:bgFillStyleLst> </a:fmtScheme> </a:themeElements> <a:objectDefaults> <a:spDef> <a:spPr/> <a:bodyPr/> <a:lstStyle/> <a:style> <a:lnRef idx="1"> <a:schemeClr val="accent1"/> </a:lnRef> <a:fillRef idx="3"> <a:schemeClr val="accent1"/> </a:fillRef> <a:effectRef idx="2"> <a:schemeClr val="accent1"/> </a:effectRef> <a:fontRef idx="minor"> <a:schemeClr val="lt1"/> </a:fontRef> </a:style> </a:spDef> <a:lnDef> <a:spPr/> <a:bodyPr/> <a:lstStyle/> <a:style> <a:lnRef idx="2"> <a:schemeClr val="accent1"/> </a:lnRef> <a:fillRef idx="0"> <a:schemeClr val="accent1"/> </a:fillRef> <a:effectRef idx="1"> <a:schemeClr val="accent1"/> </a:effectRef> <a:fontRef idx="minor"> <a:schemeClr val="tx1"/> </a:fontRef> </a:style> </a:lnDef> </a:objectDefaults> <a:extraClrSchemeLst/> </a:theme>"###;
