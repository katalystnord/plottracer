//! Rust port of `engine/projectContainer.ts`: the project ARCHIVE, a ZIP of the project JSON plus the image (and
//! the source document) as binary entries of their own.
//!
//! Why an archive: a base64 data URL in JSON costs a third more bytes and a parse of the whole image as text; as a
//! zip entry the image is stored as itself and any tool can extract it. `project.json` names each binary entry by
//! path and MIME type. Also here: the sniffers that tell our archive, a gzip and a tar apart, and the bounded
//! gunzip every compressed import goes through.
//!
//! The archive is written as fflate's `zipSync` lays it out (deflate at level 6, DOS times in the clock's zone).
//! Deflated bytes are miniz_oxide's, which differ from fflate's while inflating to the same entries.
//!
//! Deviations, for damaged gzip streams only: they report `GunzipError::Damaged` without fflate's message, and a
//! stream cut short is refused here, where fflate's streaming inflater returns what it inflated when the cut happens
//! to fall just after a whole symbol (and refuses otherwise). Damage is located to within a few bytes of the input
//! piece fflate would have been pushed when it found it, so near a piece boundary the two can disagree.

use crate::base64::{base64_to_bytes, bytes_to_base64};
use crate::project_file::{FigureFile, 
    deserialize_multi_figure_project, deserialize_project, is_multi_figure_project, DeserializedMultiFigureProject,
    DeserializedProject, MultiFigureProjectFile, ProjectFile, SourceDocument,
};
use crate::tar_read::utf8_decode;
use crate::bounded_json::{self, JsonError};
use crate::zip_read::{unzip_bounded, unzip_entry, ZipError, MAX_TOTAL_UNCOMPRESSED, ZIP_TOO_LARGE_MESSAGE};
use plottracer_core::model::date_conversion::{fields_of, local_time, Clock};
use plottracer_core::model::plot_data_format::Json;
use serde_json::Value;

const PROJECT_ENTRY: &str = "project.json";

fn mime_to_ext(mime: &str) -> &'static str {
    match mime {
        "application/pdf" => "pdf",
        "image/tiff" => "tiff",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        "image/webp" => "webp",
        "image/svg+xml" => "svg",
        _ => "bin",
    }
}

/// `data:<mime>;base64,<payload>`; anything else is not a data URL we can unpack.
fn parse_data_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("data:")?;
    let semi = rest.find(';')?;
    let mime = &rest[..semi];
    if mime.is_empty() || mime.contains(',') {
        return None;
    }
    let b64 = rest[semi..].strip_prefix(";base64,")?;
    Some((mime, b64))
}

pub fn is_zip_container(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[..4] == [0x50, 0x4b, 0x03, 0x04]
}

/// A gzip member header (ID1, ID2, CM=deflate) and at least the header and trailer's worth of bytes.
pub fn is_gzip(bytes: &[u8]) -> bool {
    bytes.len() >= 18 && bytes[..3] == [0x1f, 0x8b, 0x08]
}

/// `ustar` at offset 257: POSIX and GNU tar both write it.
pub fn is_tar_archive(bytes: &[u8]) -> bool {
    bytes.len() >= 262 && &bytes[257..262] == b"ustar"
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GunzipMode {
    /// Stop once past the limit and return what was inflated (a sniffer that wants only the first bytes).
    StopAt,
    /// Refuse a stream that inflates past the limit.
    RefuseOver,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GunzipError {
    /// `ZipTooLargeError`.
    TooLarge,
    /// fflate threw (a damaged or truncated stream).
    Damaged,
}

impl GunzipError {
    pub fn message(&self) -> &str {
        match self {
            GunzipError::TooLarge => ZIP_TOO_LARGE_MESSAGE,
            GunzipError::Damaged => "invalid gzip data",
        }
    }
}

/// The length of a gzip member header starting at `d` (fflate's `gzs`); `Err` when it is not one.
fn gzip_header_len(d: &[u8]) -> Result<usize, GunzipError> {
    if d.len() < 3 || d[..3] != [0x1f, 0x8b, 0x08] {
        return Err(GunzipError::Damaged);
    }
    let at = |i: usize| d.get(i).copied().unwrap_or(0) as usize;
    let flg = at(3);
    let mut st = 10;
    if flg & 4 != 0 {
        st += (at(10) | at(11) << 8) + 2;
    }
    // FNAME and FCOMMENT are NUL-terminated; a missing byte reads as the terminator.
    let mut zs = (flg >> 3 & 1) + (flg >> 4 & 1);
    while zs > 0 {
        if at(st) == 0 {
            zs -= 1;
        }
        st += 1;
    }
    Ok(st + (flg & 2))
}

/// Inflates one raw deflate stream; gives the output appended to `out`, the input bytes it used, and whether it
/// stopped early because `out` grew past `limit`.
/// `offset` is where `input` starts in the whole stream and `slice` the size of the pieces fflate is pushed in:
/// damage is reported only if fflate would have pushed the piece holding it before passing the limit.
fn inflate_member(input: &[u8], out: &mut Vec<u8>, limit: usize, offset: usize, slice: usize) -> Result<(usize, bool), GunzipError> {
    use miniz_oxide::inflate::core::{decompress, inflate_flags, DecompressorOxide};
    use miniz_oxide::inflate::TINFLStatus;
    if input.is_empty() {
        return Ok((0, false));
    }
    let mut d = DecompressorOxide::new();
    let start = out.len();
    let mut buf = vec![0u8; 64 * 1024];
    let (mut pos_in, mut pos_out) = (0usize, 0usize);
    loop {
        let (status, n_in, n_out) =
            decompress(&mut d, &input[pos_in..], &mut buf, pos_out, inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF);
        pos_in += n_in;
        pos_out += n_out;
        match status {
            TINFLStatus::Done => {
                if out.is_empty() {
                    buf.truncate(pos_out);
                    *out = buf;
                } else {
                    out.extend_from_slice(&buf[..pos_out]);
                }
                return Ok((pos_in, false));
            }
            TINFLStatus::HasMoreOutput => {
                if start + pos_out > limit {
                    out.extend_from_slice(&buf[..pos_out]);
                    return Ok((pos_in, true));
                }
                // never more room than it takes to pass the limit
                let enough = (limit - start).saturating_add(1);
                buf.resize((buf.len() * 2).min(enough.max(buf.len() + 1)), 0);
            }
            _ => {
                // What fflate had inflated before pushing the piece holding the damage: if that was already past
                // the limit, it stopped there and never saw the damage.
                let piece = (offset + pos_in.saturating_sub(1)) / slice * slice;
                let before = if piece <= offset { 0 } else { inflated_from(&input[..(piece - offset).min(input.len())]) };
                if start + before > limit {
                    out.extend_from_slice(&buf[..pos_out.min(before.max(limit.saturating_sub(start) + 1))]);
                    return Ok((pos_in, true));
                }
                return Err(GunzipError::Damaged);
            }
        }
    }
}

/// How many bytes the whole symbols in a cut-short deflate stream inflate to.
fn inflated_from(input: &[u8]) -> usize {
    use miniz_oxide::inflate::core::{decompress, inflate_flags, DecompressorOxide};
    use miniz_oxide::inflate::TINFLStatus;
    let mut d = DecompressorOxide::new();
    let mut buf = vec![0u8; 64 * 1024];
    let (mut pos_in, mut pos_out) = (0usize, 0usize);
    loop {
        let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF | inflate_flags::TINFL_FLAG_HAS_MORE_INPUT;
        let (status, n_in, n_out) = decompress(&mut d, &input[pos_in..], &mut buf, pos_out, flags);
        pos_in += n_in;
        pos_out += n_out;
        if status == TINFLStatus::HasMoreOutput {
            buf.resize(buf.len() * 2, 0);
        } else {
            return pos_out;
        }
    }
}

/// Gunzip with a ceiling, reading concatenated members as one stream (as fflate does). `StopAt` returns at least
/// the first `limit` bytes when there are that many.
pub fn gunzip_bounded(bytes: &[u8], limit: f64, mode: GunzipMode) -> Result<Vec<u8>, GunzipError> {
    let limit_at = if limit < 0.0 { 0 } else { limit.min(usize::MAX as f64) as usize };
    let mut out = Vec::new();
    let mut at = 0usize;
    loop {
        let rest = &bytes[at..];
        // Fewer than four bytes after a member are ignored, as fflate ignores them.
        let header = if rest.len() > 3 { gzip_header_len(rest)? } else { 4 };
        if header > rest.len() {
            break;
        }
        let slice = if mode == GunzipMode::StopAt { 1024 } else { 64 * 1024 };
        let (used, stopped) = inflate_member(&rest[header..], &mut out, limit_at, at + header, slice)?;
        if stopped {
            break;
        }
        if used == 0 {
            break;
        }
        at += header + used + 8;
        if at >= bytes.len() {
            break;
        }
    }
    if out.len() > limit_at && mode == GunzipMode::RefuseOver {
        return Err(GunzipError::TooLarge);
    }
    Ok(out)
}

pub fn gunzip_if_gzip(bytes: &[u8]) -> Result<Vec<u8>, GunzipError> {
    if is_gzip(bytes) { gunzip_bounded(bytes, MAX_TOTAL_UNCOMPRESSED, GunzipMode::RefuseOver) } else { Ok(bytes.to_vec()) }
}

/// A tar, or a gzip whose first inflated bytes are a tar header. Inflates only that prefix: a sniffer must not
/// inflate a whole archive to answer yes or no.
pub fn is_tar_or_gzipped_tar(bytes: &[u8]) -> bool {
    if is_tar_archive(bytes) {
        return true;
    }
    if !is_gzip(bytes) {
        return false;
    }
    gunzip_bounded(bytes, 512.0, GunzipMode::StopAt).is_ok_and(|b| is_tar_archive(&b))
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

pub(crate) fn crc32(data: &[u8]) -> u32 {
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

/// fflate's `zipSync(entries)`: every entry deflated at level 6, in the order given.
fn zip_sync(entries: &[(String, Vec<u8>)], clock: &Clock) -> Result<Vec<u8>, String> {
    let dos = dos_date_time(clock)?;
    struct E {
        name: Vec<u8>,
        utf8: bool,
        crc: u32,
        size: u32,
        data: Vec<u8>,
        offset: u32,
    }
    let mut list = Vec::new();
    let mut offset = 0u32;
    for (name, content) in entries {
        let data = miniz_oxide::deflate::compress_to_vec(content, 6);
        let e = E {
            name: name.as_bytes().to_vec(),
            utf8: name.len() != name.encode_utf16().count(),
            crc: crc32(content),
            size: content.len() as u32,
            data,
            offset,
        };
        offset += 30 + e.name.len() as u32 + e.data.len() as u32;
        list.push(e);
    }
    let common = |out: &mut Vec<u8>, e: &E| {
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&(if e.utf8 { 0x800u16 } else { 0 }).to_le_bytes());
        out.extend_from_slice(&8u16.to_le_bytes());
        out.extend_from_slice(&dos.to_le_bytes());
        out.extend_from_slice(&e.crc.to_le_bytes());
        out.extend_from_slice(&(e.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&e.size.to_le_bytes());
        out.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
    };
    let mut out = Vec::new();
    for e in &list {
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        common(&mut out, e);
        out.extend_from_slice(&e.name);
        out.extend_from_slice(&e.data);
    }
    let cd_start = out.len() as u32;
    for e in &list {
        out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        out.extend_from_slice(&[20, 0]);
        common(&mut out, e);
        out.extend_from_slice(&[0; 6]); // comment length, disk number, internal attributes
        out.extend_from_slice(&0u32.to_le_bytes()); // external attributes
        out.extend_from_slice(&e.offset.to_le_bytes());
        out.extend_from_slice(&e.name);
    }
    let cd_len = out.len() as u32 - cd_start;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(list.len() as u16).to_le_bytes());
    out.extend_from_slice(&(list.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_start.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(out)
}

/// What a container's binary entry is called: `{path, mime, <key>?}`.
fn entry_ref(path: &str, mime: &str, key: &str, value: Option<&str>) -> Json {
    let mut o = Json::Obj(vec![("path".into(), Json::Str(path.into())), ("mime".into(), Json::Str(mime.into()))]);
    if let Some(v) = value.filter(|v| !v.is_empty()) {
        o.set(key, Json::Str(v.into()));
    }
    o
}

fn add_source(json: &mut Json, entries: &mut Vec<(String, Vec<u8>)>, src: Option<&SourceDocument>) {
    if let Some(s) = src {
        let path = format!("source.{}", mime_to_ext(&s.mime));
        entries.push((path.clone(), s.bytes.clone()));
        json.set("sourceDocument", entry_ref(&path, &s.mime, "name", s.name.as_deref()));
    }
}

/// A single-figure project as an archive. `Err` when the image is not a base64 data URL, or (fflate's refusal)
/// when its payload or the clock cannot be written.
pub fn serialize_project_zip(file: &ProjectFile, clock: &Clock) -> Result<Vec<u8>, String> {
    let Some((mime, b64)) = parse_data_url(&file.image_data_url) else {
        return Err("Could not package the image for the project archive.".into());
    };
    let image_path = format!("image.{}", mime_to_ext(mime));
    let mut json = file.to_json();
    json.set("image", entry_ref(&image_path, mime, "fileName", file.image_file_name.as_deref()));
    let mut entries = vec![(image_path, base64_to_bytes(b64)?)];
    add_source(&mut json, &mut entries, file.source_document.as_ref());
    entries.push((PROJECT_ENTRY.into(), json.stringify().into_bytes()));
    zip_sync(&entries, clock)
}

fn open_archive(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    unzip_bounded(bytes, MAX_TOTAL_UNCOMPRESSED).map_err(|e| match e {
        ZipError::TooLarge => e.message().to_string(),
        _ => "Could not open project - the archive is unreadable.".into(),
    })
}

fn find<'a>(files: &'a [(String, Vec<u8>)], name: &str) -> Option<&'a Vec<u8>> {
    files.iter().find(|(n, _)| n == name).map(|(_, d)| d)
}

fn read_project_json(files: &[(String, Vec<u8>)]) -> Result<Value, String> {
    let Some(bytes) = find(files, PROJECT_ENTRY) else {
        return Err("Not a PlotTracer project archive (no project.json).".into());
    };
    bounded_json::parse(&utf8_decode(bytes)).map_err(|e| match e {
        JsonError::TooMuch => bounded_json::TOO_MUCH.into(),
        JsonError::NotJson => "Could not open project - project.json is not valid JSON.".into(),
    })
}

/// A binary entry reference: `{path, mime}` with a truthy path and a string MIME type.
fn entry_of(r: Option<&Value>) -> Option<(String, String)> {
    let r = r?.as_object()?;
    let path = r.get("path").filter(|p| plottracer_core::model::plot_data_format::js_truthy(Some(p)))?;
    let mime = r.get("mime")?.as_str()?;
    Some((plottracer_core::model::plot_data_format::js_string(Some(path)), mime.to_string()))
}

/// The inline image object for a container's image reference.
fn inline_image(files: &[(String, Vec<u8>)], r: &Value, missing: impl Fn(&str) -> String, no_ref: &str) -> Result<Value, String> {
    let Some((path, mime)) = entry_of(Some(r)) else { return Err(no_ref.into()) };
    let Some(bytes) = find(files, &path) else { return Err(missing(&path)) };
    let mut image = serde_json::Map::new();
    image.insert("dataURL".into(), Value::String(format!("data:{mime};base64,{}", bytes_to_base64(bytes))));
    if let Some(f) = r.get("fileName").filter(|f| plottracer_core::model::plot_data_format::js_truthy(Some(f))) {
        image.insert("fileName".into(), f.clone());
    }
    Ok(Value::Object(image))
}

fn source_of(files: &[(String, Vec<u8>)], r: Option<&Value>) -> Option<SourceDocument> {
    let (path, mime) = entry_of(r)?;
    let bytes = find(files, &path)?;
    let name = r.and_then(|r| r.get("name")).and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string);
    Some(SourceDocument { name, mime, bytes: bytes.clone() })
}

pub fn deserialize_project_zip(bytes: &[u8], clock: &Clock) -> Result<DeserializedProject, String> {
    let files = open_archive(bytes)?;
    let mut json = read_project_json(&files)?;
    let image_ref = json.get("image").cloned().unwrap_or(Value::Null);
    let image = inline_image(
        &files,
        &image_ref,
        |p| format!("Project archive is missing its image ({p})."),
        "Project archive is missing its image reference.",
    )?;
    let src_ref = json.as_object_mut().and_then(|o| o.shift_remove("sourceDocument"));
    if let Some(o) = json.as_object_mut() {
        o.insert("image".into(), image);
    }
    let mut result = deserialize_project(&json, clock)?;
    result.source_document = source_of(&files, src_ref.as_ref());
    Ok(result)
}

/// A multi-figure project as an archive: each figure's image under `figures/<i>/`.
pub fn serialize_multi_figure_zip(file: &MultiFigureProjectFile, clock: &Clock) -> Result<Vec<u8>, String> {
    let mut entries = Vec::new();
    let mut json = file.to_json();
    let mut figures = Vec::new();
    for (i, fig) in file.figures.iter().enumerate() {
        let Some((mime, b64)) = parse_data_url(&fig.image_data_url) else {
            return Err(format!("Could not package figure {}'s image for the project archive.", i + 1));
        };
        // the graphs of one figure stand on one picture, which is in the file once
        let same = fig.graph.as_ref().and_then(|g| {
            let on_it = |f: &FigureFile| f.graph.as_ref().is_some_and(|o| o.picture == g.picture) && f.image_data_url == fig.image_data_url;
            file.figures[..i].iter().position(on_it)
        });
        let path = format!("figures/{}/image.{}", same.unwrap_or(i), mime_to_ext(mime));
        if same.is_none() {
            entries.push((path.clone(), base64_to_bytes(b64)?));
        }
        // `{ image, ...rest }` then `{ ...rest, image }`: the reference goes last.
        let mut f = fig.to_json();
        if let Json::Obj(e) = &mut f {
            e.retain(|(k, _)| k != "image");
        }
        f.set("image", entry_ref(&path, mime, "fileName", fig.image_file_name.as_deref()));
        figures.push(f);
    }
    if let Json::Obj(e) = &mut json {
        e.retain(|(k, _)| k != "figures");
    }
    json.set("figures", Json::Arr(figures));
    add_source(&mut json, &mut entries, file.source_document.as_ref());
    if !file.other_sources.is_empty() {
        let mut others = Vec::new();
        for (i, s) in file.other_sources.iter().enumerate() {
            let path = format!("source-{}.{}", i + 2, mime_to_ext(&s.mime));
            entries.push((path.clone(), s.bytes.clone()));
            others.push(entry_ref(&path, &s.mime, "name", s.name.as_deref()));
        }
        json.set("otherSourceDocuments", Json::Arr(others));
    }
    entries.push((PROJECT_ENTRY.into(), json.stringify().into_bytes()));
    zip_sync(&entries, clock).map_err(|_| "Could not package the project archive.".into())
}

pub fn deserialize_multi_figure_zip(bytes: &[u8], clock: &Clock) -> Result<DeserializedMultiFigureProject, String> {
    let files = open_archive(bytes)?;
    let mut json = read_project_json(&files)?;
    let Some(Value::Array(figs)) = json.get("figures").cloned() else {
        return Err("Project archive is not a multi-figure project.".into());
    };
    let mut figures = Vec::new();
    // each figure takes a copy of its picture, and all of them can name the same one
    let mut unpacked = 0.0;
    for mut fig in figs {
        let image_ref = fig.get("image").cloned().unwrap_or(Value::Null);
        unpacked += entry_of(Some(&image_ref)).and_then(|(path, _)| find(&files, &path)).map_or(0.0, |b| b.len() as f64);
        if unpacked > MAX_TOTAL_UNCOMPRESSED {
            return Err(ZipError::TooLarge.message().into());
        }
        let image = inline_image(
            &files,
            &image_ref,
            |p| format!("Project archive is missing a figure image ({p})."),
            "A figure is missing its image reference.",
        )?;
        if let Some(o) = fig.as_object_mut() {
            o.insert("image".into(), image);
        }
        figures.push(fig);
    }
    let src_ref = json.as_object_mut().and_then(|o| o.shift_remove("sourceDocument"));
    if let Some(o) = json.as_object_mut() {
        o.insert("figures".into(), Value::Array(figures));
    }
    let other_refs = json.as_object_mut().and_then(|o| o.shift_remove("otherSourceDocuments"));
    let mut result = deserialize_multi_figure_project(&json, clock)?;
    result.source_document = source_of(&files, src_ref.as_ref());
    // no more than the figures that can name them, and each entry once: many names of one large entry fill the memory
    let mut taken: Vec<String> = Vec::new();
    for r in other_refs.as_ref().and_then(Value::as_array).into_iter().flatten().take(result.figures.len()) {
        let new = entry_of(Some(r)).is_some_and(|(path, _)| !taken.contains(&path) && { taken.push(path); true });
        result.other_sources.push(source_of(&files, Some(r)).filter(|_| new));
    }
    Ok(result)
}

/// Whether an archive's `project.json` is a multi-figure project, inflating only that entry.
pub fn is_multi_figure_container(bytes: &[u8]) -> bool {
    // the limit is the one the project itself is opened under: a lower one here made a large project of several
    // figures look like one figure, and refused it
    match unzip_entry(bytes, PROJECT_ENTRY, MAX_TOTAL_UNCOMPRESSED) {
        Ok(Some(b)) => bounded_json::parse(&utf8_decode(&b)).is_ok_and(|v| is_multi_figure_project(&v)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zip_read::DEFAULT_ENTRY_MAX;

    fn clock() -> Clock<'static> {
        Clock::new(1.7e12, &plottracer_core::model::date_conversion::Utc)
    }

    #[test]
    fn a_large_project_of_several_figures_is_still_one_of_several() {
        let long = "a".repeat(DEFAULT_ENTRY_MAX as usize);
        let zip = zip_sync(&[(PROJECT_ENTRY.into(), format!("{{\"figures\":[],\"pad\":\"{long}\"}}").into_bytes())], &clock()).unwrap();
        assert!(is_multi_figure_container(&zip));
    }

    #[test]
    fn unpacking_stops_at_its_limit() {
        let mut z = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
        z.extend(miniz_oxide::deflate::compress_to_vec(&vec![0u8; 5_000_000], 1));
        z.extend([0u8; 8]);
        let got = gunzip_bounded(&z, 1_000_000.0, GunzipMode::StopAt).unwrap();
        assert!((1_000_000..=1_000_001).contains(&got.len()), "{}", got.len());
        assert_eq!(gunzip_bounded(&z, 1_000_000.0, GunzipMode::RefuseOver), Err(GunzipError::TooLarge));
        assert_eq!(gunzip_bounded(&z, 5_000_000.0, GunzipMode::RefuseOver).unwrap().len(), 5_000_000);
    }
}
