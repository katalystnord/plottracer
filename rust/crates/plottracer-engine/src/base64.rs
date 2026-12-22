//! Rust port of `engine/base64.ts`: base64 to and from bytes, once.
//!
//! A leaf module on purpose: there used to be four copies of these two functions (the project container and two
//! import filters), each locally reasonable because borrowing one converter from a heavier module is a worse
//! dependency than a short copy. A module that imports nothing removes the reason for the copies.
//!
//! The TypeScript chunks its `String.fromCharCode` calls so a large image does not overflow the argument limit; Rust
//! has no such limit, so the chunking has no counterpart here.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `btoa` of the bytes as a binary string: standard base64 with `=` padding.
pub fn bytes_to_base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

/// The message `atob` throws for a character outside the forgiving-base64 alphabet, or a misplaced `=`.
pub const INVALID_CHARACTER: &str = "Invalid character";
/// The message `atob` throws when the significant characters leave a single dangling sextet.
pub const NOT_CORRECTLY_ENCODED: &str = "The string to be decoded is not correctly encoded.";

fn sextet(c: u8) -> Option<u8> {
    match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// `atob` (Node's forgiving-base64 decoder, simdutf) to bytes. `Err` carries the message `atob` throws.
///
/// ASCII whitespace (tab, LF, FF, CR, space) is ignored anywhere; `=` may only end the input, at most two of them.
/// A single dangling sextet is reported before misplaced padding; padding is otherwise accepted only where it
/// completes a group of four. Leftover bits of a final partial group are discarded.
pub fn base64_to_bytes(b64: &str) -> Result<Vec<u8>, String> {
    let mut significant = 0usize;
    let mut equals = 0usize;
    for c in b64.chars() {
        match c {
            '\t' | '\n' | '\u{c}' | '\r' | ' ' => {}
            '=' => {
                equals += 1;
                if equals > 2 {
                    return Err(INVALID_CHARACTER.into());
                }
            }
            c if c.is_ascii() && sextet(c as u8).is_some() => {
                significant += 1;
                if equals > 0 {
                    return Err(INVALID_CHARACTER.into());
                }
            }
            _ => return Err(INVALID_CHARACTER.into()),
        }
    }
    if significant % 4 == 1 {
        return Err(NOT_CORRECTLY_ENCODED.into());
    }
    if equals > 0 && (significant + equals) % 4 != 0 {
        return Err(INVALID_CHARACTER.into());
    }
    let mut out = Vec::with_capacity(significant * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in b64.bytes() {
        if let Some(v) = sextet(c) {
            acc = (acc << 6) | v as u32;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
                acc &= (1 << bits) - 1;
            }
        }
    }
    Ok(out)
}
