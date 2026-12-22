mod common;
use common::*;
use plottracer_core::model::date_conversion::{Clock, Utc};
use plottracer_engine::table_formats::{Cell, TableSection};
use plottracer_engine::xlsx_export::*;
use plottracer_engine::zip_read::{unzip_bounded, MAX_TOTAL_UNCOMPRESSED};
use serde_json::{json, Value};

fn cell(v: &Value) -> Cell {
    match v.get("s") {
        Some(s) => Cell::Text(s.as_str().unwrap().to_string()),
        None => Cell::Num(num(&v["n"])),
    }
}

fn sections(v: &Value) -> Vec<TableSection> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| TableSection {
            title: s.get("title").map(|t| t.as_str().unwrap().to_string()),
            header: s["header"].as_array().unwrap().iter().map(cell).collect(),
            rows: s["rows"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(cell).collect()).collect(),
        })
        .collect()
}

fn u16_at(b: &[u8], o: usize) -> usize {
    u16::from_le_bytes([b[o], b[o + 1]]) as usize
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// What the generator's `describe` reads: entries from the local headers, then names and uncompressed texts through
/// the engine's own unzip (the theme by reference once it matches exceljs's).
fn describe(bytes: &[u8], theme: &str) -> Value {
    let mut entries = Vec::new();
    let mut o = 0;
    while o + 30 <= bytes.len() && u32_at(bytes, o) == 0x0403_4b50 {
        let csize = u32_at(bytes, o + 18) as usize;
        let (nl, el) = (u16_at(bytes, o + 26), u16_at(bytes, o + 28));
        entries.push(json!({
            "name": String::from_utf8(bytes[o + 30..o + 30 + nl].to_vec()).unwrap(),
            "method": u16_at(bytes, o + 8),
            "flags": u16_at(bytes, o + 6),
            "time": u16_at(bytes, o + 10),
            "date": u16_at(bytes, o + 12),
        }));
        o += 30 + nl + el + csize;
    }
    let files = unzip_bounded(bytes, MAX_TOTAL_UNCOMPRESSED).unwrap();
    json!({
        "entries": entries,
        "names": files.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
        "texts": files
            .iter()
            .map(|(n, d)| {
                let t = String::from_utf8(d.clone()).unwrap();
                if n == "xl/theme/theme1.xml" && t == theme { "=THEME".to_string() } else { t }
            })
            .collect::<Vec<_>>(),
    })
}

#[test]
fn matches_the_typescript() {
    let theme = load("engine_xlsx_export").into_iter().find(|c| c.fn_name == "theme1").unwrap().output.as_str().unwrap().to_string();
    // Exact: entry names, order, methods, flags, DOS stamps and every uncompressed byte.
    replay("engine_xlsx_export", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "theme1" => {
                let bytes = sections_to_xlsx(&[], &Clock::new(0.0, &Utc)).unwrap();
                let files = unzip_bounded(&bytes, MAX_TOTAL_UNCOMPRESSED).unwrap();
                json!(String::from_utf8(files.into_iter().find(|(n, _)| n == "xl/theme/theme1.xml").unwrap().1).unwrap())
            }
            "sectionsToXlsx" => match sections_to_xlsx(&sections(&i[0]), &Clock::new(num(&i[1]), &Utc)) {
                Ok(bytes) => describe(&bytes, &theme),
                Err(e) => json!({ "__throws__": e }),
            },
            _ => return None,
        })
    });
}
