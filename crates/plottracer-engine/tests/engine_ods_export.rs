mod common;
use common::*;
use plottracer_core::model::date_conversion::{Clock, TimeZone};
use plottracer_engine::ods_export::*;
use plottracer_engine::table_formats::{Cell, TableSection};
use plottracer_engine::zip_read::{unzip_bounded, MAX_TOTAL_UNCOMPRESSED};
use serde_json::{json, Value};

/// A zone with one offset, the generator's local offset at the pinned instant.
struct Fixed(f64);
impl TimeZone for Fixed {
    fn offset_ms(&self, _utc_ms: f64) -> f64 {
        self.0
    }
}

const NOW: Clock<'static> = Clock { now_ms: 1_797_901_379_500.0, zone: &Fixed(3_600_000.0) };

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

/// What the generator's `describe` reads: entries and their methods from the local headers, then names and
/// uncompressed texts through the engine's own unzip, and the bytes at the offset a sniffer reads.
fn describe(bytes: &[u8]) -> Value {
    let mut entries = Vec::new();
    let mut o = 0;
    while o + 30 <= bytes.len() && u32_at(bytes, o) == 0x0403_4b50 {
        let method = u16_at(bytes, o + 8);
        let csize = u32_at(bytes, o + 18) as usize;
        let (nl, el) = (u16_at(bytes, o + 26), u16_at(bytes, o + 28));
        entries.push(json!({ "name": String::from_utf8(bytes[o + 30..o + 30 + nl].to_vec()).unwrap(), "method": method }));
        o += 30 + nl + el + csize;
    }
    let files = unzip_bounded(bytes, MAX_TOTAL_UNCOMPRESSED).unwrap();
    json!({
        "entries": entries,
        "names": files.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(),
        "texts": files.iter().map(|(_, d)| String::from_utf8(d.clone()).unwrap()).collect::<Vec<_>>(),
        "sniff": bytes[30..38 + 47].iter().map(|&b| b as char).collect::<String>(),
    })
}

#[test]
fn matches_the_typescript() {
    // Exact: entry names, order, methods and every uncompressed byte.
    replay("engine_ods_export", 0.0, |c| {
        let i = &c.input;
        Some(match c.fn_name.as_str() {
            "sectionsToOds" => describe(&sections_to_ods(&sections(&i[0]), &NOW).unwrap()),
            "dosTime" => {
                let zone = Fixed(num(&i[1]));
                match sections_to_ods(&[TableSection { title: None, header: vec![Cell::Text("a".into())], rows: vec![] }], &Clock::new(num(&i[0]), &zone)) {
                    Ok(bytes) => json!(u32_at(&bytes, 10)),
                    Err(e) => json!({ "__throws__": e }),
                }
            }
            _ => return None,
        })
    });
}

/// The archive is a well-formed ZIP beyond what the replay compares: central directory and end record agree with
/// the local headers, and each CRC is the CRC of the inflated content.
#[test]
fn central_directory_agrees_with_the_local_headers() {
    let doc = vec![TableSection { title: Some("Fit".into()), header: vec![Cell::Text("x".into())], rows: vec![vec![Cell::Num(1.5)]] }];
    let bytes = sections_to_ods(&doc, &NOW).unwrap();
    let files = unzip_bounded(&bytes, MAX_TOTAL_UNCOMPRESSED).unwrap();
    let eocd = bytes.len() - 22;
    assert_eq!(u32_at(&bytes, eocd), 0x0605_4b50);
    assert_eq!(u16_at(&bytes, eocd + 10), 3);
    let (cd_len, cd_start) = (u32_at(&bytes, eocd + 12) as usize, u32_at(&bytes, eocd + 16) as usize);
    assert_eq!(cd_start + cd_len, eocd);
    let mut o = cd_start;
    for _ in 0..3 {
        assert_eq!(u32_at(&bytes, o), 0x0201_4b50);
        let local = u32_at(&bytes, o + 42) as usize;
        assert_eq!(u32_at(&bytes, local), 0x0403_4b50);
        // the shared fields (version needed through name length) match byte for byte
        assert_eq!(bytes[o + 6..o + 30], bytes[local + 4..local + 28]);
        let name = String::from_utf8(bytes[o + 46..o + 46 + u16_at(&bytes, o + 28)].to_vec()).unwrap();
        let content = &files.iter().find(|(n, _)| *n == name).unwrap().1;
        assert_eq!(u32_at(&bytes, o + 16), crc32_bitwise(content), "{name}");
        assert_eq!(u32_at(&bytes, o + 24) as usize, content.len(), "{name}");
        o += 46 + u16_at(&bytes, o + 28);
    }
    assert_eq!(o, eocd);
}

/// CRC-32 bit by bit, independent of the table-driven one in the writer.
fn crc32_bitwise(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}
