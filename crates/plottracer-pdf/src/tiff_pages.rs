//! A TIFF as a document of pages, a scan being often one of many (`ui/src/tiffRender.ts`). Opening it reads only
//! where the pages are; a page is unpacked when it is asked for. The colors are made as utif2's `toRGBA8` makes them.

use hayro_ccitt::{DecodeSettings, EncodingMode};
use std::io::Cursor;
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;
use tiff::ColorType;

pub struct TiffFile {
    bytes: Box<dyn AsRef<[u8]> + Send + Sync>,
    /// Where each page is described.
    pages: Vec<u64>,
}

pub struct TiffPicture {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

/// More pages than this is a file whose list of pages goes round in circles.
const MAX_PAGES: usize = 65_536;
/// What one page may take unpacked.
const MAX_BYTES: usize = 1 << 30;

impl TiffFile {
    pub fn open(bytes: impl AsRef<[u8]> + Send + Sync + 'static) -> Result<TiffFile, String> {
        let pages = pages_of(bytes.as_ref());
        if pages.is_empty() {
            // the decoder's own word for what is wrong
            return Err(Decoder::new(Cursor::new(bytes.as_ref())).err().map_or_else(|| "It has no pages.".into(), |e| e.to_string()));
        }
        Ok(TiffFile { bytes: Box::new(bytes), pages })
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Page `n`, counted from 1.
    pub fn picture(&self, n: usize) -> Result<TiffPicture, String> {
        let at = *n.checked_sub(1).and_then(|i| self.pages.get(i)).ok_or_else(|| format!("TIFF has no page {n}."))?;
        let said = |e: tiff::TiffError| e.to_string();
        let mut limits = Limits::default();
        limits.decoding_buffer_size = MAX_BYTES;
        limits.intermediate_buffer_size = MAX_BYTES;
        let file: &[u8] = (*self.bytes).as_ref();
        fn open<'a>(bytes: &'a [u8], at: u64, limits: &Limits) -> Result<Decoder<Page<'a>>, tiff::TiffError> {
            Ok(Decoder::new(Page::new(bytes, at))?.with_limits(limits.clone()))
        }
        let mut d = open(file, at, &limits).map_err(said)?;
        let whites_first = d.find_tag_unsigned::<u16>(Tag::PhotometricInterpretation).map_err(said)?.unwrap_or(0) == 0;
        // the decoder has no palettes: told that the picture is gray, it hands out the entries' numbers
        let gray_copy = (d.find_tag_unsigned::<u16>(Tag::PhotometricInterpretation).map_err(said)? == Some(PALETTE)).then(|| as_gray(file, &mut d)).flatten();
        let paletted = gray_copy.is_some();
        if let Some(copy) = &gray_copy {
            d = open(copy, at, &limits).map_err(said)?;
        }
        let (w, h) = d.dimensions().map_err(said)?;
        let (width, height) = (w as usize, h as usize);
        let area = width.checked_mul(height).filter(|a| *a > 0 && *a <= MAX_BYTES / 4).ok_or("The page has no size that can be drawn.")?;
        let mut color = d.colortype().map_err(said)?;
        if paletted {
            color = match color {
                ColorType::Gray(bits) => ColorType::Palette(bits),
                _ => return Err("The page's colors are of a kind that cannot be read.".into()),
            };
        }
        let map = d.find_tag_unsigned_vec::<u16>(Tag::ColorMap).map_err(said)?;
        let (data, planes) = if let Some(packed @ (HUFFMAN | FAX_3)) = d.find_tag_unsigned::<u16>(Tag::Compression).map_err(said)? {
            (DecodingResult::U8(fax_rows(&mut d, file, packed, (width, height), whites_first)?), 1)
        } else {
            let mut data = DecodingResult::U8(Vec::new());
            let layout = d.read_image_to_buffer(&mut data).map_err(said)?;
            (data, layout.planes)
        };
        let samples = Samples::new(data, color.bit_depth(), planes, width, channels(color))?;
        let mut rgba = vec![255u8; area * 4];
        for (i, out) in rgba.chunks_exact_mut(4).enumerate() {
            let s = |c: usize| samples.eight(i, c);
            match color {
                ColorType::Gray(_) | ColorType::GrayA(_) | ColorType::Multiband { .. } => out[..3].fill(s(0)),
                ColorType::RGB(_) => out[..3].copy_from_slice(&[s(0), s(1), s(2)]),
                ColorType::RGBA(_) => out.copy_from_slice(&[s(0), s(1), s(2), s(3)]),
                ColorType::Palette(bits) => {
                    let map = map.as_deref().ok_or("The page's colors are missing.")?;
                    let (at, count) = (samples.raw(i, 0), 1usize << bits.min(16));
                    for (c, o) in out[..3].iter_mut().enumerate() {
                        *o = map.get(c * count + at).map_or(0, |v| (v >> 8) as u8);
                    }
                }
                ColorType::CMYK(_) | ColorType::CMYKA(_) => {
                    let k = f64::from(255 - s(3)) * (1.0 / 255.0);
                    for (c, o) in out[..3].iter_mut().enumerate() {
                        *o = (f64::from(255 - s(c)) * k + 0.5) as u8;
                    }
                    if matches!(color, ColorType::CMYKA(_)) {
                        out[3] = s(4);
                    }
                }
                ColorType::YCbCr(_) => {
                    let (y, cb, cr) = (f64::from(s(0)), f64::from(s(1)) - 128.0, f64::from(s(2)) - 128.0);
                    let rgb = [y + 1.402 * cr, y - 0.344_136 * cb - 0.714_136 * cr, y + 1.772 * cb];
                    for (o, v) in out.iter_mut().zip(rgb) {
                        *o = v.round() as u8;
                    }
                }
                _ => return Err("The page's colors are of a kind that cannot be read.".into()),
            }
        }
        Ok(TiffPicture { rgba, width, height })
    }
}

const PALETTE: u16 = 3;
const HUFFMAN: u16 = 2;
const FAX_3: u16 = 3;

/// A number of the file's own, in its own byte order.
fn number(file: &[u8], at: usize, len: usize) -> Option<usize> {
    let b = file.get(at..at.checked_add(len)?)?;
    let add = |n: usize, b: &u8| n << 8 | usize::from(*b);
    Some(if file.starts_with(b"II") { b.iter().rev().fold(0, add) } else { b.iter().fold(0, add) })
}

/// A larger file's layout has other widths: the count's, an entry's and an offset's.
fn widths(file: &[u8]) -> (usize, usize, usize) {
    if number(file, 2, 2) == Some(43) { (8, 20, 8) } else { (2, 12, 4) }
}

/// Where each page is described. Followed here and not by the decoder, which reads each page on its way to the next
/// and stops at the first that is damaged.
fn pages_of(file: &[u8]) -> Vec<u64> {
    let (mut pages, mut seen) = (Vec::new(), std::collections::HashSet::new());
    if !(file.starts_with(b"II") || file.starts_with(b"MM")) || !matches!(number(file, 2, 2), Some(42 | 43)) {
        return pages;
    }
    let (count, entry, offset) = widths(file);
    let mut next = number(file, if offset == 8 { 8 } else { 4 }, offset);
    while let Some(at) = next.filter(|at| *at != 0 && pages.len() < MAX_PAGES && seen.insert(*at)) {
        let Some(entries) = number(file, at, count) else { break };
        pages.push(at as u64);
        next = entries.checked_mul(entry).and_then(|n| n.checked_add(at)?.checked_add(count)).and_then(|end| number(file, end, offset));
    }
    pages
}

/// The file as if one page were its first.
struct Page<'a> {
    file: Cursor<&'a [u8]>,
    head: [u8; 16],
    len: usize,
}

impl Page<'_> {
    fn new(file: &[u8], at: u64) -> Page<'_> {
        let mut head = [0; 16];
        let len = file.len().min(16);
        head[..len].copy_from_slice(&file[..len]);
        let (from, width) = if widths(file).2 == 8 { (8, 8) } else { (4, 4) };
        for i in 0..width {
            let shift = 8 * if file.starts_with(b"II") { i } else { width - 1 - i };
            head[from + i] = (at >> shift) as u8;
        }
        // in the smaller layout what follows the offset is the file's own already
        Page { file: Cursor::new(file), head, len }
    }
}

impl std::io::Read for Page<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let at = self.file.position() as usize;
        let n = std::io::Read::read(&mut self.file, buf)?;
        if at < self.len {
            let k = n.min(self.len - at);
            buf[..k].copy_from_slice(&self.head[at..at + k]);
        }
        Ok(n)
    }
}

impl std::io::Seek for Page<'_> {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        std::io::Seek::seek(&mut self.file, to)
    }
}

/// The file with this page's colors said to be gray.
fn as_gray(file: &[u8], d: &mut Decoder<Page<'_>>) -> Option<Vec<u8>> {
    let little = file.starts_with(b"II");
    let (count, entry, offset) = widths(file);
    let value = 4 + offset;
    let at = usize::try_from(d.ifd_pointer()?.0).ok()?;
    let first = at + count;
    let of = (0..number(file, at, count)?.min(4096)).map(|i| first + i * entry).find(|e| number(file, *e, 2) == Some(262))?;
    let mut copy = file.to_vec();
    let gray = if little { [1, 0] } else { [0, 1] };
    copy.get_mut(of + value..of + value + 2)?.copy_from_slice(&gray);
    Some(copy)
}

/// A page packed as a fax is sent (Group 3, or its codes alone), which the decoder does not know.
fn fax_rows(d: &mut Decoder<Page<'_>>, file: &[u8], packed: u16, (width, height): (usize, usize), whites_first: bool) -> Result<Vec<u8>, String> {
    let said = |e: tiff::TiffError| e.to_string();
    let from_the_row_above = packed == FAX_3 && d.find_tag_unsigned::<u32>(Tag::Unknown(T4_OPTIONS)).map_err(said)?.unwrap_or(0) & 1 != 0;
    let turned = d.find_tag_unsigned::<u16>(Tag::FillOrder).map_err(said)? == Some(2);
    let starts = d.get_tag_u64_vec(Tag::StripOffsets).map_err(said)?;
    let lengths = d.get_tag_u64_vec(Tag::StripByteCounts).map_err(said)?;
    let rows = d.find_tag_unsigned::<u32>(Tag::RowsPerStrip).map_err(said)?.map_or(height, |r| r as usize).max(1);
    let columns = u32::try_from(width).map_err(|_| "The page is too wide.")?;
    let row = width.div_ceil(8);
    // white, until a row says otherwise
    let mut out = vec![if whites_first { 0xff } else { 0 }; row * height];
    for ((start, len), strip_rows) in starts.iter().zip(&lengths).zip(out.chunks_mut(row * rows)) {
        let (start, len) = (*start as usize, *len as usize);
        let Some(strip) = file.get(start..start.saturating_add(len).min(file.len())) else { continue };
        let strip = if turned { strip.iter().map(|b| b.reverse_bits()).collect() } else { strip.to_vec() };
        let settings = DecodeSettings {
            columns,
            rows: (strip_rows.len() / row) as u32,
            end_of_block: packed == FAX_3,
            end_of_line: packed == FAX_3,
            // the codes alone have no mark between rows: each starts on a byte of its own
            rows_are_byte_aligned: packed == HUFFMAN,
            encoding: if from_the_row_above { EncodingMode::Group3_2D } else { EncodingMode::Group3_1D },
            strict: false,
            cancel: None,
        };
        // of a damaged strip, the rows before the damage
        let _ = hayro_ccitt::decode(&strip, &mut FaxRows { left: strip_rows.chunks_mut(row), width }, &settings);
    }
    Ok(out)
}

/// The rows of a strip still to be filled.
struct FaxRows<'a> {
    left: std::slice::ChunksMut<'a, u8>,
    width: usize,
}

impl hayro_ccitt::Decoder for FaxRows<'_> {
    fn push_row(&mut self, changes: &[u32]) {
        let Some(row) = self.left.next() else { return };
        // white to the first change, black to the second, and so on
        for black in changes.chunks(2) {
            let to = black.get(1).map_or(self.width, |c| *c as usize).min(self.width);
            for x in black[0] as usize..to {
                row[x / 8] ^= 0x80 >> (x % 8);
            }
        }
    }
}

const T4_OPTIONS: u16 = 292;

fn channels(c: ColorType) -> usize {
    match c {
        ColorType::Gray(_) | ColorType::Palette(_) => 1,
        ColorType::GrayA(_) => 2,
        ColorType::RGB(_) | ColorType::YCbCr(_) | ColorType::Lab(_) => 3,
        ColorType::RGBA(_) | ColorType::CMYK(_) => 4,
        ColorType::CMYKA(_) => 5,
        ColorType::Multiband { num_samples, .. } => usize::from(num_samples).max(1),
        _ => 1,
    }
}

/// The unpacked numbers of a page, looked up by pixel and channel.
struct Samples {
    data: DecodingResult,
    bits: usize,
    /// Each channel kept as a picture of its own.
    apart: bool,
    width: usize,
    channels: usize,
    plane: usize,
}

impl Samples {
    fn new(data: DecodingResult, bits: u8, planes: usize, width: usize, channels: usize) -> Result<Self, String> {
        if !matches!(bits, 1 | 2 | 4 | 8 | 16 | 32) {
            return Err(format!("A page of {bits} bits a sample cannot be read."));
        }
        let len = match &data {
            DecodingResult::U8(v) => v.len(),
            DecodingResult::U16(v) => v.len(),
            DecodingResult::F32(v) => v.len(),
            _ => return Err("The page's samples are of a kind that cannot be read.".into()),
        };
        Ok(Samples { data, bits: bits.into(), apart: planes > 1, width, channels, plane: len / planes.max(1) })
    }

    fn at(&self, i: usize, c: usize) -> usize {
        if self.apart { c * self.plane + i } else { i * self.channels + c }
    }

    /// As the file has it: an entry of the palette.
    fn raw(&self, i: usize, c: usize) -> usize {
        match &self.data {
            DecodingResult::U8(v) if self.bits < 8 => {
                // rows start on a whole byte
                let (across, per_row) = if self.apart { (i % self.width, self.width) } else { ((i % self.width) * self.channels + c, self.width * self.channels) };
                let row = (per_row * self.bits).div_ceil(8);
                let at = (i / self.width) * row + across * self.bits / 8 + if self.apart { c * self.plane } else { 0 };
                let shift = 8 - self.bits - (across * self.bits) % 8;
                v.get(at).map_or(0, |b| usize::from(b >> shift) & ((1 << self.bits) - 1))
            }
            DecodingResult::U8(v) => v.get(self.at(i, c)).map_or(0, |b| usize::from(*b)),
            DecodingResult::U16(v) => v.get(self.at(i, c)).map_or(0, |b| usize::from(*b)),
            _ => 0,
        }
    }

    /// From 0 to 255.
    fn eight(&self, i: usize, c: usize) -> u8 {
        match &self.data {
            DecodingResult::U8(_) if self.bits < 8 => (self.raw(i, c) * (255 / ((1 << self.bits) - 1))) as u8,
            DecodingResult::U16(_) => (self.raw(i, c) >> 8) as u8,
            DecodingResult::F32(v) => v.get(self.at(i, c)).map_or(0, |f| (0.5 + 255.0 * f64::from(*f)) as u8),
            _ => self.raw(i, c) as u8,
        }
    }
}
