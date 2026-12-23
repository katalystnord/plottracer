//! As much of HTTP/1.1 as one MCP client on this computer needs: a request read with limits on its size and on how
//! long it may take (node's own: 16 KB of headers in 60 s, the whole request in 300 s, 5 s between two on one
//! connection), and an answer with its length. Only how, never who: that is `server.rs`.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;
use web_time::Instant;

const MAX_HEAD: usize = 16 * 1024;
const HEAD_TIME: Duration = Duration::from_secs(60);
const REQUEST_TIME: Duration = Duration::from_secs(300);
const IDLE_TIME: Duration = Duration::from_secs(5);

/// What was asked, before its body is read.
pub struct Head {
    pub method: String,
    pub target: String,
    headers: Vec<(String, String)>,
    keep: bool,
    body: Body,
    until: Instant,
}

#[derive(Clone, Copy, PartialEq)]
enum Body {
    Length(u64),
    Chunked,
}

/// Why there is nothing more to answer on this connection.
#[derive(Debug, PartialEq)]
pub enum Stop {
    /// The other side is done, or took too long, or sent too much: the connection ends without a word.
    Silent,
    /// It gets this status first.
    Status(u16),
}

impl Head {
    /// A header by its lowercase name. Of one sent twice the first counts where HTTP allows only one; others are joined,
    /// as node does, so a second Origin can only make the request refused.
    pub fn header(&self, name: &str) -> Option<String> {
        let mut all = self.headers.iter().filter(|(n, _)| n == name).map(|(_, v)| v.as_str());
        let first = all.next()?;
        if matches!(name, "host" | "authorization") {
            return Some(first.to_string());
        }
        Some(all.fold(first.to_string(), |a, v| a + ", " + v))
    }
}

pub struct Answer {
    pub status: u16,
    pub kind: &'static str,
    pub extra: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        417 => "Expectation Failed",
        431 => "Request Header Fields Too Large",
        _ => "Internal Server Error",
    }
}

pub struct Connection {
    stream: TcpStream,
    /// Read, and not yet used.
    held: Vec<u8>,
    fresh: bool,
}

impl Connection {
    pub fn new(stream: TcpStream) -> Self {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_write_timeout(Some(HEAD_TIME));
        Connection { stream, held: Vec::new(), fresh: true }
    }

    /// Wait for more bytes, until then at most.
    fn more(&mut self, until: Instant) -> Result<(), Stop> {
        let mut buf = [0u8; 16 * 1024];
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Stop::Status(408));
            }
            let _ = self.stream.set_read_timeout(Some(left));
            match self.stream.read(&mut buf) {
                Ok(0) => return Err(Stop::Silent),
                Ok(n) => {
                    self.held.extend_from_slice(&buf[..n]);
                    return Ok(());
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(_) => return Err(Stop::Silent),
            }
        }
    }

    /// The next request's first part.
    pub fn head(&mut self) -> Result<Head, Stop> {
        if self.held.is_empty() {
            let wait = if std::mem::take(&mut self.fresh) { HEAD_TIME } else { IDLE_TIME };
            // nothing was asked, so nothing is answered
            self.more(Instant::now() + wait).map_err(|_| Stop::Silent)?;
        }
        let started = Instant::now();
        let end = loop {
            while self.held.starts_with(b"\r\n") {
                self.held.drain(..2);
            }
            if let Some(i) = self.held.windows(4).position(|w| w == b"\r\n\r\n") {
                if i > MAX_HEAD {
                    return Err(Stop::Status(431));
                }
                break i;
            }
            if self.held.len() > MAX_HEAD {
                return Err(Stop::Status(431));
            }
            self.more(started + HEAD_TIME)?;
        };
        let text: Vec<u8> = self.held.drain(..end + 4).take(end).collect();
        parse_head(&text, started + REQUEST_TIME).ok_or(Stop::Status(400))
    }

    /// The request's body, at most `most` bytes of it: one longer ends the connection without an answer.
    pub fn body(&mut self, head: &Head, most: usize) -> Result<Vec<u8>, Stop> {
        if let Some(e) = head.header("expect") {
            if !e.eq_ignore_ascii_case("100-continue") {
                return Err(Stop::Status(417));
            }
            self.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|_| Stop::Silent)?;
        }
        match head.body {
            Body::Length(n) => {
                if n > most as u64 {
                    return Err(Stop::Silent);
                }
                self.take(n as usize, head.until)
            }
            Body::Chunked => {
                let mut out = Vec::new();
                loop {
                    let line = self.line(head.until)?;
                    let size = line.split(|&b| b == b';').next().unwrap_or_default().trim_ascii();
                    if size.is_empty() || size.len() > 8 || !size.iter().all(u8::is_ascii_hexdigit) {
                        return Err(Stop::Status(400));
                    }
                    let n = usize::from_str_radix(std::str::from_utf8(size).unwrap_or(""), 16).map_err(|_| Stop::Status(400))?;
                    if n == 0 {
                        while !self.line(head.until)?.is_empty() {}
                        return Ok(out);
                    }
                    if out.len() + n > most {
                        return Err(Stop::Silent);
                    }
                    out.extend(self.take(n, head.until)?);
                    if !self.line(head.until)?.is_empty() {
                        return Err(Stop::Status(400));
                    }
                }
            }
        }
    }

    fn take(&mut self, n: usize, until: Instant) -> Result<Vec<u8>, Stop> {
        while self.held.len() < n {
            self.more(until)?;
        }
        Ok(self.held.drain(..n).collect())
    }

    fn line(&mut self, until: Instant) -> Result<Vec<u8>, Stop> {
        loop {
            if let Some(i) = self.held.windows(2).position(|w| w == b"\r\n") {
                return Ok(self.held.drain(..i + 2).take(i).collect());
            }
            if self.held.len() > MAX_HEAD {
                return Err(Stop::Status(431));
            }
            self.more(until)?;
        }
    }

    /// Whether another request may follow on this connection.
    pub fn answer(&mut self, head: &Head, a: &Answer) -> bool {
        self.write(a, head.keep, head.method != "HEAD").is_ok() && head.keep
    }

    /// The last word on a connection that ends.
    pub fn end_with(&mut self, status: u16) {
        let _ = self.write(&Answer { status, kind: "text/plain; charset=utf-8", extra: Vec::new(), body: Vec::new() }, false, true);
    }

    fn write(&mut self, a: &Answer, keep: bool, with_body: bool) -> std::io::Result<()> {
        let mut out = format!("HTTP/1.1 {} {}\r\ncontent-type: {}\r\n", a.status, reason(a.status), a.kind);
        for (n, v) in &a.extra {
            out += &format!("{n}: {v}\r\n");
        }
        out += if keep { "connection: keep-alive\r\nkeep-alive: timeout=5\r\n" } else { "connection: close\r\n" };
        out += &format!("content-length: {}\r\n\r\n", a.body.len());
        let mut out = out.into_bytes();
        if with_body {
            out.extend_from_slice(&a.body);
        }
        self.stream.write_all(&out)
    }
}

fn is_token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b)
}

fn parse_head(text: &[u8], until: Instant) -> Option<Head> {
    // a bare end of line inside a header is how one request is made to look like two
    let mut lines = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.windows(2).position(|w| w == b"\r\n") {
        lines.push(&rest[..i]);
        rest = &rest[i + 2..];
    }
    lines.push(rest);
    if lines.iter().any(|l| l.iter().any(|&b| (b < 0x20 && b != b'\t') || b == 0x7f)) {
        return None;
    }
    let mut first = lines[0].split(|&b| b == b' ');
    let (method, target, version) = (first.next()?, first.next()?, first.next()?);
    if first.next().is_some() || method.is_empty() || !method.iter().all(|&b| is_token(b)) || target.is_empty() {
        return None;
    }
    let newer = match version {
        b"HTTP/1.1" => true,
        b"HTTP/1.0" => false,
        _ => return None,
    };
    let latin = |b: &[u8]| b.iter().map(|&b| b as char).collect::<String>();
    let mut headers = Vec::new();
    for l in &lines[1..] {
        let colon = l.iter().position(|&b| b == b':')?;
        let name = &l[..colon];
        if name.is_empty() || !name.iter().all(|&b| is_token(b)) {
            return None;
        }
        headers.push((latin(name).to_ascii_lowercase(), latin(l[colon + 1..].trim_ascii())));
    }
    let all = |n: &str| headers.iter().filter(|(k, _)| k == n).map(|(_, v)| v.clone()).collect::<Vec<_>>();
    if newer && all("host").is_empty() {
        return None;
    }
    let body = match (all("content-length").as_slice(), all("transfer-encoding").as_slice()) {
        ([], []) => Body::Length(0),
        ([n], []) if !n.is_empty() && n.len() <= 15 && n.bytes().all(|b| b.is_ascii_digit()) => Body::Length(n.parse().ok()?),
        ([], [t]) if t.eq_ignore_ascii_case("chunked") => Body::Chunked,
        // both, or either twice: two readers could disagree about where the request ends
        _ => return None,
    };
    let connection = all("connection").join(",").to_ascii_lowercase();
    let says = |w: &str| connection.split(',').any(|c| c.trim() == w);
    let keep = if newer { !says("close") } else { says("keep-alive") };
    Some(Head { method: latin(method), target: latin(target), headers, keep, body, until })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(t: &str) -> Option<Head> {
        parse_head(t.as_bytes(), Instant::now())
    }

    #[test]
    fn a_request_is_read_and_a_malformed_one_is_not() {
        let h = parse("POST /mcp HTTP/1.1\r\nHost: localhost:1\r\nContent-Length: 12\r\nX-A:  b ").unwrap();
        assert_eq!((h.method.as_str(), h.target.as_str(), h.header("x-a").as_deref()), ("POST", "/mcp", Some("b")));
        assert!(h.keep && h.body == Body::Length(12));
        for bad in [
            "POST /mcp HTTP/1.1",
            "POST /mcp HTTP/2\r\nHost: a",
            "POST /mcp x HTTP/1.1\r\nHost: a",
            "POST /mcp HTTP/1.1\r\nHost: a\r\nHost x: b",
            "POST /mcp HTTP/1.1\r\nHost: a\nX: b",
            "POST /mcp HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\nTransfer-Encoding: chunked",
            "POST /mcp HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\nContent-Length: 2",
            "POST /mcp HTTP/1.1\r\nHost: a\r\nContent-Length: +1",
            "POST /mcp HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: gzip, chunked",
        ] {
            assert!(parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_second_origin_or_session_is_joined_and_a_second_host_ignored() {
        let h = parse("POST / HTTP/1.1\r\nHost: a\r\nHost: b\r\nOrigin: http://localhost\r\nOrigin: http://evil").unwrap();
        assert_eq!(h.header("host").as_deref(), Some("a"));
        assert_eq!(h.header("origin").as_deref(), Some("http://localhost, http://evil"));
    }
}
