//! Rust port of `engine/tarRead.ts`: a minimal USTAR reader, enough to open a WebPlotDigitizer `.tar` project.
//!
//! A bare WPD `.json` carries no image; WPD's own "Download Project File (.tar)" is the image-bearing format
//! (`<name>/info.json`, `<name>/wpd.json` and the image files), so importing a real user's project means reading tar.
//! Read-only, and only what a WPD project uses: regular files and directories. GNU long names, sparse files and PAX
//! headers are refused by name rather than silently skipped. Decompression is not this reader's job (the project
//! container inflates `.tar.gz` before handing the tar here).

/// What kind of entry a header describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TarEntryType {
    File,
    Directory,
}

impl TarEntryType {
    pub fn as_str(self) -> &'static str {
        match self {
            TarEntryType::File => "file",
            TarEntryType::Directory => "directory",
        }
    }
}

/// One entry from the archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TarEntry {
    /// The full path as stored, e.g. "myproject/wpd.json".
    pub name: String,
    pub kind: TarEntryType,
    /// The file's contents; empty for a directory.
    pub data: Vec<u8>,
}

const BLOCK: usize = 512;

/// `new TextDecoder('utf-8').decode(bytes)`: invalid sequences become U+FFFD and a leading byte order mark is
/// dropped.
pub(crate) fn utf8_decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

/// A NUL-terminated field (names). Only NUL terminates: a space is a legitimate filename character
/// ("my paper fig3/wpd.json"), and stopping at it would truncate the name and read as a corrupt archive.
fn read_string(buf: &[u8], offset: usize, length: usize) -> String {
    let field = &buf[offset..offset + length];
    let end = field.iter().position(|&b| b == 0).unwrap_or(length);
    utf8_decode(&field[..end])
}

/// `parseInt(s, 8)` on text already trimmed: an optional sign, then the longest run of octal digits; NaN when there
/// are none.
fn parse_int_octal(s: &str) -> f64 {
    let (sign, rest) = match s.as_bytes().first() {
        Some(b'-') => (-1.0, &s[1..]),
        Some(b'+') => (1.0, &s[1..]),
        _ => (1.0, s),
    };
    let digits: Vec<u8> = rest.bytes().take_while(|b| (b'0'..=b'7').contains(b)).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    sign * digits.iter().fold(0.0, |acc, d| acc * 8.0 + (d - b'0') as f64)
}

/// Tar's octal number fields (size, mode, ...). Numeric fields are NUL- and space-padded, so both are trimmed. An
/// empty field reads as 0, which is right: directories and end blocks carry no size.
fn read_octal(buf: &[u8], offset: usize, length: usize) -> f64 {
    let s = read_string(buf, offset, length).replace('\0', "");
    let s = plottracer_core::model::math_functions::js::trim(&s);
    if s.is_empty() {
        return 0.0;
    }
    let n = parse_int_octal(s);
    if n.is_finite() { n } else { 0.0 }
}

/// True when the block at `offset` is all zeros: tar's end marker.
fn is_zero_block(buf: &[u8], offset: usize) -> bool {
    buf[offset..(offset + BLOCK).min(buf.len())].iter().all(|&b| b == 0)
}

/// `bytes.subarray(begin, end)` with JavaScript's index rules: negative counts from the end, both ends clamp, and
/// an end before the start is empty.
fn subarray(bytes: &[u8], begin: f64, end: f64) -> &[u8] {
    let len = bytes.len() as f64;
    let clamp = |i: f64| if i < 0.0 { (len + i).max(0.0) } else { i.min(len) };
    let (b, e) = (clamp(begin), clamp(end));
    if e <= b { &[] } else { &bytes[b as usize..e as usize] }
}

/// Parse a tar archive into its entries. `Err` carries the message the TypeScript throws.
///
/// Strict on purpose: a malformed archive is refused rather than half read, because a partial project would
/// surface later as mysteriously missing data, and this is the import path for someone else's file.
///
/// One deviation: a header declaring a negative size of a block or more moves the TypeScript's cursor backwards,
/// and it re-reads the same headers forever. Rust refuses that archive as malformed instead of hanging.
pub fn read_tar(bytes: &[u8]) -> Result<Vec<TarEntry>, String> {
    let mut entries = Vec::new();
    let mut offset = 0usize;

    while offset + BLOCK <= bytes.len() {
        // Two zero blocks mark the end; one is enough to stop on, since no real header begins with a NUL name.
        if is_zero_block(bytes, offset) {
            break;
        }

        let name = read_string(bytes, offset, 100);
        let size = read_octal(bytes, offset + 124, 12);
        let typeflag = bytes[offset + 156] as char;
        // USTAR splits long paths across prefix (345, 155) and name (0, 100).
        let prefix = read_string(bytes, offset + 345, 155);
        let full_name = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };

        if name.is_empty() {
            return Err("Malformed tar: header with an empty name.".into());
        }
        // '0' and NUL are both "regular file" in the wild; '5' is a directory.
        let is_dir = typeflag == '5' || full_name.ends_with('/');
        let is_file = typeflag == '0' || typeflag == '\0';
        if !is_dir && !is_file {
            return Err(format!(
                "Unsupported tar entry \"{full_name}\" (type '{typeflag}') - this reader handles plain files and directories only."
            ));
        }

        let data_start = offset + BLOCK;
        if data_start as f64 + size > bytes.len() as f64 {
            return Err(format!("Malformed tar: \"{full_name}\" claims {} bytes but the archive ends first.", js_int(size)));
        }

        entries.push(TarEntry {
            name: full_name,
            kind: if is_dir { TarEntryType::Directory } else { TarEntryType::File },
            data: if is_dir { Vec::new() } else { subarray(bytes, data_start as f64, data_start as f64 + size).to_vec() },
        });

        // Data is padded up to the next block boundary.
        let next = data_start as f64 + (size / BLOCK as f64).ceil() * BLOCK as f64;
        if next <= offset as f64 {
            return Err(format!("Malformed tar: \"{}\" has a negative size.", entries.last().unwrap().name));
        }
        offset = next as usize;
    }

    Ok(entries)
}

/// An integer-valued size as `${size}` prints it.
fn js_int(n: f64) -> String {
    plottracer_core::model::math_functions::js::number_to_string(n)
}

/// Decode an entry's bytes as UTF-8 text (for info.json and wpd.json).
pub fn entry_text(entry: &TarEntry) -> String {
    utf8_decode(&entry.data)
}
