//! Rust port of `engine/zipRead.ts`: bounded ZIP reading, the one door every archive we open goes through.
//!
//! Inflating every entry with no ceiling lets a zip bomb (a few kilobytes declaring gigabytes) freeze or kill the
//! app with nothing on screen. The app is offline and local, so the fix is the smallest that works (tenet 10): a
//! budget on the sizes the archive DECLARES. That is a real bound, not a check a liar simply passes: the declared
//! size is the size of the output buffer, so a smaller lie truncates the output and a true huge size is refused
//! before a byte is inflated. The sniffers only want `project.json`, so `unzip_entry` inflates just that one.
//!
//! The TypeScript reads archives with fflate's `unzipSync`; its behavior is reproduced here exactly (the central
//! directory walk, zip64 sizes, the declared-size output buffer, and fflate's inflater with its error messages),
//! because what a malformed archive yields is part of what this module answers. `miniz_oxide` is not used for that
//! reason: it refuses or accepts different damaged streams than fflate does, and says so in different words.

use crate::project_container::crc32;
use crate::tar_read::utf8_decode;

/// Total uncompressed bytes inflated from one archive. Generous on purpose: a project may bundle the whole source
/// PDF, and refusing a real project would be far worse than the defect this guards against.
pub const MAX_TOTAL_UNCOMPRESSED: f64 = 512.0 * 1024.0 * 1024.0;

/// The message of `ZipTooLargeError`.
pub const ZIP_TOO_LARGE_MESSAGE: &str =
    "Could not open project - the archive expands to far more data than a project should contain.";

/// Why an archive could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipError {
    /// `ZipTooLargeError`: the declared sizes exceed the budget.
    TooLarge,
    /// An error fflate throws (`invalid zip data`, `unexpected EOF`, `invalid distance`, ...).
    Flate(String),
    /// A stored block overflowing the declared size: the `RangeError` a typed array's `set` throws.
    Range(String),
}

impl ZipError {
    /// The thrown error's `message`.
    pub fn message(&self) -> &str {
        match self {
            ZipError::TooLarge => ZIP_TOO_LARGE_MESSAGE,
            ZipError::Flate(m) | ZipError::Range(m) => m,
        }
    }
    /// The thrown error's `name`, which callers test to tell a bomb from damage.
    pub fn name(&self) -> &'static str {
        match self {
            ZipError::TooLarge => "ZipTooLargeError",
            ZipError::Flate(_) => "Error",
            ZipError::Range(_) => "RangeError",
        }
    }
}

/// The entries of an archive, in the order they were set (a repeated name keeps its first position and takes the
/// last value, as assigning to an object key does).
pub type ZipFiles = Vec<(String, Vec<u8>)>;

fn set_file(files: &mut ZipFiles, index: &mut std::collections::HashMap<String, usize>, name: String, data: Vec<u8>) {
    match index.get(&name) {
        Some(&i) => files[i].1 = data,
        None => {
            index.insert(name.clone(), files.len());
            files.push((name, data));
        }
    }
}

/// Whether an entry is what was packed: its checksum fits. fflate does not look, so a digit changed on a bad disk
/// reads as another value. True when there is no such entry, or none that can be unpacked: that is said elsewhere.
pub fn entry_is_intact(bytes: &[u8], entry_name: &str) -> bool {
    let mut packed = None;
    let mut at = 0;
    let read = unzip_sync_headers(bytes, |file, header| {
        if file.name == entry_name {
            packed = Some(b4(bytes, header as i64 + 16));
            at = file.original_size as usize;
        }
        false
    });
    let (Ok(_), Some(want)) = (read, packed) else { return true };
    match unzip_entry(bytes, entry_name, MAX_TOTAL_UNCOMPRESSED) {
        Ok(Some(d)) => d.len() == at && crc32(&d) == want,
        _ => true,
    }
}

/// What an archive's entries come to unpacked, as `unzip_bounded` counts them.
pub fn unpacked_size(bytes: &[u8]) -> f64 {
    let mut total = 0.0;
    let _ = unzip_sync(bytes, |f| {
        total += f.original_size;
        false
    });
    total
}

/// What the filter sees of an entry before it is inflated.
pub struct EntryInfo<'a> {
    pub name: &'a str,
    /// Compressed size.
    pub size: f64,
    /// The archive's declared uncompressed size.
    pub original_size: f64,
    pub compression: u32,
}

/// Inflate a whole archive, refusing one that declares more than the budget (`unzipBounded`). Entries before the
/// budget runs out are still inflated, so damage in one of them is reported in preference to the size.
pub fn unzip_bounded(bytes: &[u8], max_total: f64) -> Result<ZipFiles, ZipError> {
    let mut budget = max_total;
    let mut refused = false;
    let files = unzip_sync(bytes, |file| {
        // a stored entry is as large as it is stored, whatever it declares: many can name the same bytes
        budget -= if file.compression == 0 { file.size.min(bytes.len() as f64) } else { file.original_size };
        if budget < 0.0 {
            refused = true;
            return false;
        }
        true
    })?;
    if refused {
        return Err(ZipError::TooLarge);
    }
    Ok(files)
}

/// Inflate exactly one named entry (`unzipEntry`). `Ok(None)` when the archive has no such entry, or declares it
/// larger than `max_size` (32 MiB in the TypeScript's default): a normal answer for a sniffer, not an error.
pub fn unzip_entry(bytes: &[u8], entry_name: &str, max_size: f64) -> Result<Option<Vec<u8>>, ZipError> {
    let files = unzip_sync(bytes, |file| file.name == entry_name && file.original_size <= max_size)?;
    Ok(files.into_iter().find(|(n, _)| n == entry_name).map(|(_, d)| d))
}

/// The default `max_size` of `unzip_entry`.
pub const DEFAULT_ENTRY_MAX: f64 = 32.0 * 1024.0 * 1024.0;

// fflate's unzipSync.

/// Little-endian reads where a byte past the end reads as 0 (an `undefined` in a JavaScript bitwise expression).
fn byte(d: &[u8], i: i64) -> u32 {
    if i < 0 { 0 } else { d.get(i as usize).copied().unwrap_or(0) as u32 }
}
fn b2(d: &[u8], b: i64) -> u32 {
    byte(d, b) | byte(d, b + 1) << 8
}
fn b4(d: &[u8], b: i64) -> u32 {
    byte(d, b) | byte(d, b + 1) << 8 | byte(d, b + 2) << 16 | byte(d, b + 3) << 24
}
fn b8(d: &[u8], b: i64) -> f64 {
    b4(d, b) as f64 + b4(d, b + 4) as f64 * 4294967296.0
}

/// `d.subarray(begin, end)` for non-negative indices: both ends clamp.
fn sub(d: &[u8], begin: f64, end: f64) -> &[u8] {
    let len = d.len() as f64;
    let (b, e) = (begin.min(len), end.min(len));
    if e <= b { &[] } else { &d[b as usize..e as usize] }
}

fn invalid_zip() -> ZipError {
    ZipError::Flate("invalid zip data".into())
}

/// `strFromU8(bytes, latin1)`.
fn str_from_u8(d: &[u8], latin1: bool) -> String {
    if latin1 { d.iter().map(|&b| b as char).collect() } else { utf8_decode(d) }
}

fn unzip_sync(data: &[u8], mut filter: impl FnMut(&EntryInfo) -> bool) -> Result<ZipFiles, ZipError> {
    unzip_sync_headers(data, |f, _| filter(f))
}

/// `unzip_sync`, whose filter is told where the entry's header is too.
fn unzip_sync_headers(data: &[u8], mut filter: impl FnMut(&EntryInfo, f64) -> bool) -> Result<ZipFiles, ZipError> {
    let mut files = ZipFiles::new();
    let mut index = std::collections::HashMap::new();
    let len = data.len() as i64;
    // The end-of-central-directory record, searched backwards over at most the comment's maximum length.
    let mut e = len - 22;
    while b4(data, e) != 0x0605_4B50 {
        if e == 0 || len - e > 65558 {
            return Err(invalid_zip());
        }
        e -= 1;
    }
    let mut c = b2(data, e + 8) as f64;
    if c == 0.0 {
        return Ok(files);
    }
    let mut o = b4(data, e + 16) as f64;
    let mut z = b4(data, e - 20) == 0x0706_4B50;
    if z {
        let ze = b4(data, e - 12) as i64;
        z = b4(data, ze) == 0x0606_4B50;
        if z {
            c = b4(data, ze + 32) as f64;
            o = b4(data, ze + 48) as f64;
        }
    }
    let mut i = 0.0;
    while i < c {
        let (method, sc, su, name, next, off) = zip_header(data, o, z)?;
        let b = off + 30.0 + b2(data, off as i64 + 26) as f64 + b2(data, off as i64 + 28) as f64;
        let header = std::mem::replace(&mut o, next);
        if filter(&EntryInfo { name: &name, size: sc, original_size: su, compression: method }, header) {
            if method == 0 {
                let d = sub(data, b, b + sc).to_vec();
                set_file(&mut files, &mut index, name, d);
            } else if method == 8 {
                let d = inflate_into(sub(data, b, b + sc), su)?;
                set_file(&mut files, &mut index, name, d);
            } else {
                return Err(ZipError::Flate(format!("unknown compression type {method}")));
            }
        }
        i += 1.0;
        // past the end every header reads the same, all zeros, however many the archive says there are
        if header >= data.len() as f64 {
            break;
        }
    }
    Ok(files)
}

/// A central directory header: (method, compressed size, uncompressed size, name, next header, local offset).
fn zip_header(d: &[u8], b: f64, z: bool) -> Result<(u32, f64, f64, String, f64, f64), ZipError> {
    let bi = b as i64;
    let fnl = b2(d, bi + 28) as f64;
    let efl = b2(d, bi + 30) as f64;
    let name = str_from_u8(sub(d, b + 46.0, b + 46.0 + fnl), b2(d, bi + 8) & 2048 == 0);
    let es = b + 46.0 + fnl;
    let (sc, su, off) = zip64_sizes(d, es, efl, z, b4(d, bi + 20) as f64, b4(d, bi + 24) as f64, b4(d, bi + 42) as f64)?;
    Ok((b2(d, bi + 10), sc, su, name, es + efl + b2(d, bi + 32) as f64, off))
}

/// Sizes from the zip64 extra field where the 32-bit fields say 0xFFFFFFFF.
fn zip64_sizes(d: &[u8], b: f64, l: f64, z: bool, sc: f64, su: f64, off: f64) -> Result<(f64, f64, f64), ZipError> {
    const MAX: f64 = 4294967295.0;
    let (nsc, nsu, noff) = (sc == MAX, su == MAX, off == MAX);
    let nf = nsc as u32 + nsu as u32 + noff as u32;
    if z && nf > 0 {
        let e = b + l;
        let mut b = b;
        while b + 4.0 < e {
            let bi = b as i64;
            if b2(d, bi) == 1 {
                let (ksu, ksc) = (nsu as i64, nsc as i64);
                return Ok((
                    if nsc { b8(d, bi + 4 + 8 * ksu) } else { sc },
                    if nsu { b8(d, bi + 4) } else { su },
                    if noff { b8(d, bi + 4 + 8 * (ksu + ksc)) } else { off },
                ));
            }
            b += 4.0 + b2(d, bi + 2) as f64;
        }
        return Err(invalid_zip());
    }
    Ok((sc, su, off))
}

// fflate's inflater, with a caller-sized output buffer (`inflateSync(data, { out: new Uint8Array(su) })`).

const FLEB: [u32; 32] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0, 0, 0, 0];
const FDEB: [u32; 32] =
    [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 0, 0];
const CLIM: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// Base values from extra-bit counts, stored as 16-bit like fflate's table (31 entries; index 31 is missing, which
/// fflate reads as `undefined`).
fn freb(eb: &[u32; 32], start: i64) -> [u32; 31] {
    let mut b = [0u32; 31];
    let mut start = start;
    for i in 0..31 {
        start += 1 << if i == 0 { 0 } else { eb[i - 1] };
        b[i] = (start & 0xFFFF) as u32;
    }
    b
}

struct Tables {
    fl: [u32; 31],
    fd: [u32; 31],
    rev: Vec<u16>,
    flrm: Vec<u16>,
    fdrm: Vec<u16>,
}

fn tables() -> &'static Tables {
    static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut fl = freb(&FLEB, 2);
        fl[28] = 258;
        let fd = freb(&FDEB, 0);
        let rev: Vec<u16> = (0..32768u32)
            .map(|i| {
                let mut x = ((i & 0xAAAA) >> 1) | ((i & 0x5555) << 1);
                x = ((x & 0xCCCC) >> 2) | ((x & 0x3333) << 2);
                x = ((x & 0xF0F0) >> 4) | ((x & 0x0F0F) << 4);
                ((((x & 0xFF00) >> 8) | ((x & 0x00FF) << 8)) >> 1) as u16
            })
            .collect();
        let mut flt = [0u8; 288];
        flt[..144].fill(8);
        flt[144..256].fill(9);
        flt[256..280].fill(7);
        flt[280..].fill(8);
        let fdt = [5u8; 32];
        let flrm = h_map(&flt, 9, &rev);
        let fdrm = h_map(&fdt, 5, &rev);
        Tables { fl, fd, rev, flrm, fdrm }
    })
}

/// fflate's `hMap(cd, mb, 1)`: a lookup from `mb` reversed bits to (symbol << 4 | length). Counters are 16-bit and a
/// reverse-table read past its end yields 0, both as in fflate, so oversubscribed code sets decode as it decodes them.
fn h_map(cd: &[u8], mb: u32, rev: &[u16]) -> Vec<u16> {
    let mb = mb as usize;
    let mut l = vec![0u16; mb];
    for &c in cd {
        if c != 0 && (c as usize - 1) < mb {
            l[c as usize - 1] = l[c as usize - 1].wrapping_add(1);
        }
    }
    let mut le = vec![0u16; mb];
    for i in 1..mb {
        le[i] = (le[i - 1].wrapping_add(l[i - 1]) as u32).wrapping_shl(1) as u16;
    }
    let mut co = vec![0u16; 1 << mb];
    let rvb = 15 - mb as u32;
    for (i, &c) in cd.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let c = c as usize;
        let sv = ((i << 4) | c) as u16;
        let r = mb as i64 - c as i64;
        let start = le[c - 1];
        le[c - 1] = start.wrapping_add(1);
        let mut v = (start as i64) << r;
        let m = v | ((1i64 << r) - 1);
        while v <= m {
            let rv = rev.get(v as usize).copied().unwrap_or(0) as usize;
            co[rv >> rvb] = sv;
            v += 1;
        }
    }
    co
}

fn dbyte(d: &[u8], i: usize) -> u32 {
    d.get(i).copied().unwrap_or(0) as u32
}
fn bits(d: &[u8], p: usize, m: u32) -> u32 {
    let o = p / 8;
    ((dbyte(d, o) | dbyte(d, o + 1) << 8) >> (p & 7)) & m
}
fn bits16(d: &[u8], p: usize) -> u32 {
    let o = p / 8;
    (dbyte(d, o) | dbyte(d, o + 1) << 8 | dbyte(d, o + 2) << 16) >> (p & 7)
}

fn flate(i: usize) -> ZipError {
    ZipError::Flate(["unexpected EOF", "invalid block type", "invalid length/literal", "invalid distance"][i].into())
}

/// A fixed-size output buffer: writes past its end are dropped and reads past it give 0, as a typed array does.
/// Allocated lazily so a large declared size costs only what is actually written.
struct Out {
    cap: usize,
    buf: Vec<u8>,
}

impl Out {
    fn put(&mut self, at: usize, v: u8) {
        if at < self.cap {
            if at >= self.buf.len() {
                self.buf.resize(at + 1, 0);
            }
            self.buf[at] = v;
        }
    }
    fn get(&self, at: usize) -> u8 {
        self.buf.get(at).copied().unwrap_or(0)
    }
    /// The first `n` bytes (clamped to the buffer), zero-filled where nothing was written.
    fn take(mut self, n: usize) -> Vec<u8> {
        let n = n.min(self.cap);
        self.buf.resize(n, 0);
        self.buf
    }
}

/// `inflateSync(dat, { out: new Uint8Array(size) })`.
fn inflate_into(dat: &[u8], size: f64) -> Result<Vec<u8>, ZipError> {
    let t = tables();
    let cap = size as usize;
    let mut out = Out { cap, buf: Vec::new() };
    let sl = dat.len();
    if sl == 0 {
        // fflate returns the caller's buffer untouched: `size` zero bytes.
        return Ok(out.take(cap));
    }
    let tbts = sl * 8;
    let mut pos = 0usize;
    let mut bt = 0usize;
    let mut fin;
    loop {
        fin = bits(dat, pos, 1);
        let kind = bits(dat, pos + 1, 3);
        pos += 3;
        let (lm, dm, lbt, dbt): (std::borrow::Cow<[u16]>, std::borrow::Cow<[u16]>, u32, u32);
        if kind == 0 {
            // Stored: skip to the byte boundary, read LEN (NLEN is not checked), copy.
            let s = pos.div_ceil(8) + 4;
            let l = dbyte(dat, s - 4) as usize | (dbyte(dat, s - 3) as usize) << 8;
            let tt = s + l;
            if tt > sl {
                return Err(flate(0));
            }
            if bt + l > cap {
                return Err(ZipError::Range("offset is out of bounds".into()));
            }
            for (k, &v) in dat[s..tt].iter().enumerate() {
                out.put(bt + k, v);
            }
            bt += l;
            pos = tt * 8;
            if fin != 0 {
                break;
            }
            continue;
        } else if kind == 1 {
            lm = std::borrow::Cow::Borrowed(&t.flrm);
            dm = std::borrow::Cow::Borrowed(&t.fdrm);
            lbt = 9;
            dbt = 5;
        } else if kind == 2 {
            let h_lit = bits(dat, pos, 31) as usize + 257;
            let hc_len = bits(dat, pos + 10, 15) as usize + 4;
            let tl = h_lit + bits(dat, pos + 5, 31) as usize + 1;
            pos += 14;
            let mut ldt = vec![0u8; tl];
            let mut clt = [0u8; 19];
            for (i, &ci) in CLIM.iter().enumerate().take(hc_len) {
                clt[ci] = bits(dat, pos + i * 3, 7) as u8;
            }
            pos += hc_len * 3;
            let clb = *clt.iter().max().unwrap() as u32;
            let clbmsk = (1u32 << clb) - 1;
            let clm = h_map(&clt, clb, &t.rev);
            let mut i = 0usize;
            while i < tl {
                let r = clm[bits(dat, pos, clbmsk) as usize] as usize;
                pos += r & 15;
                let s = r >> 4;
                if s < 16 {
                    ldt[i] = s as u8;
                    i += 1;
                } else {
                    let (mut n, mut c) = (0usize, 0u8);
                    if s == 16 {
                        n = 3 + bits(dat, pos, 3) as usize;
                        pos += 2;
                        c = if i == 0 { 0 } else { ldt[i - 1] };
                    } else if s == 17 {
                        n = 3 + bits(dat, pos, 7) as usize;
                        pos += 3;
                    } else if s == 18 {
                        n = 11 + bits(dat, pos, 127) as usize;
                        pos += 7;
                    }
                    while n > 0 {
                        if i < tl {
                            ldt[i] = c;
                        }
                        i += 1;
                        n -= 1;
                    }
                }
            }
            let (lt, dt) = ldt.split_at(h_lit);
            lbt = lt.iter().copied().max().unwrap_or(0) as u32;
            dbt = dt.iter().copied().max().unwrap_or(0) as u32;
            lm = std::borrow::Cow::Owned(h_map(lt, lbt, &t.rev));
            dm = std::borrow::Cow::Owned(h_map(dt, dbt, &t.rev));
        } else {
            return Err(flate(1));
        }
        if pos > tbts {
            return Err(flate(0));
        }
        let lms = (1u32 << lbt) - 1;
        let dms = (1u32 << dbt) - 1;
        loop {
            let c = lm[(bits16(dat, pos) & lms) as usize] as usize;
            let sym = c >> 4;
            pos += c & 15;
            if pos > tbts {
                return Err(flate(0));
            }
            if c == 0 {
                return Err(flate(2));
            }
            if sym < 256 {
                out.put(bt, sym as u8);
                bt += 1;
            } else if sym == 256 {
                break;
            } else {
                let mut add = sym - 254;
                if sym > 264 {
                    let i = sym - 257;
                    let b = FLEB[i];
                    add = bits(dat, pos, (1 << b) - 1) as usize + t.fl[i] as usize;
                    pos += b as usize;
                }
                let d = dm[(bits16(dat, pos) & dms) as usize] as usize;
                let dsym = d >> 4;
                if d == 0 {
                    return Err(flate(3));
                }
                pos += d & 15;
                // fflate's distance table has no entry 31; the `undefined` it reads makes the distance NaN, which
                // copies zeros.
                let mut dist = t.fd.get(dsym).map(|&v| v as usize);
                if dsym > 3 {
                    let b = FDEB[dsym];
                    dist = dist.map(|v| v + (bits16(dat, pos) & ((1 << b) - 1)) as usize);
                    pos += b as usize;
                }
                if pos > tbts {
                    return Err(flate(0));
                }
                let end = bt + add;
                match dist {
                    Some(dt) => {
                        if bt < dt {
                            // No preset dictionary: a distance reaching before the start.
                            return Err(flate(3));
                        }
                        while bt < end {
                            let v = out.get(bt - dt);
                            out.put(bt, v);
                            bt += 1;
                        }
                    }
                    None => {
                        while bt < end {
                            out.put(bt, 0);
                            bt += 1;
                        }
                    }
                }
            }
        }
        if fin != 0 {
            break;
        }
    }
    Ok(out.take(bt))
}
