//! The agents' server as somebody else on this computer, or a page in a browser, would go at it: who is let in, what a
//! broken or endless request does, and that the token stays with its owner. No window: the calls are answered here.
//! Everything stays on this computer, on a free port of its own.

use plottracer_app::mcp::server::{read_or_create_token, OnCall, Server, ServerSetup, QUIET, TOKEN_FILE};
use serde_json::json;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

struct Place {
    server: Server,
    calls: Arc<AtomicUsize>,
}

fn listening() -> Place {
    keeping_place(QUIET)
}

/// A silent agent keeps its place this long; a call named "slow" takes a second.
fn keeping_place(quiet: Duration) -> Place {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let on_call: OnCall = Arc::new(move |_, name, args| {
        if name == "slow" {
            std::thread::sleep(Duration::from_secs(1));
        }
        c.fetch_add(1, Ordering::SeqCst);
        Ok(args)
    });
    let setup = ServerSetup { token: TOKEN.into(), version: "1".into(), on_call, tools: json!([]), changed: Arc::new(|| {}), quiet };
    Place { server: Server::start(setup, 0).unwrap(), calls }
}

impl Place {
    fn port(&self) -> u16 {
        self.server.address().port()
    }

    fn connect(&self) -> TcpStream {
        let s = TcpStream::connect(self.server.address()).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        s
    }

    /// Send it and close that side: the status, and all that came back.
    fn raw(&self, bytes: &[u8]) -> (u16, String) {
        let mut s = self.connect();
        let _ = s.write_all(bytes);
        let _ = s.shutdown(Shutdown::Write);
        let mut got = Vec::new();
        let _ = s.read_to_end(&mut got);
        let got = String::from_utf8_lossy(&got).into_owned();
        (got.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0), got)
    }

    /// A good request, but for these headers in place of its own.
    fn request(&self, method: &str, change: &[(&str, &str)], body: &str) -> (u16, String) {
        let (host, auth, len) = (format!("127.0.0.1:{}", self.port()), format!("Bearer {TOKEN}"), body.len().to_string());
        let mut headers = vec![("Host", host.as_str()), ("Authorization", auth.as_str()), ("Content-Length", len.as_str()), ("Connection", "close")];
        for (k, v) in change {
            match headers.iter_mut().find(|h| h.0 == *k) {
                Some(h) => h.1 = v,
                None => headers.push((k, v)),
            }
        }
        let head: String = headers.iter().filter(|h| h.1 != "none").map(|(k, v)| format!("{k}: {v}\r\n")).collect();
        self.raw(format!("{method} /mcp HTTP/1.1\r\n{head}\r\n{body}").as_bytes())
    }

    fn hello(&self) -> (u16, String) {
        self.request("POST", &[], &hello("agent"))
    }
}

fn hello(name: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "clientInfo": { "name": name } } }).to_string()
}

#[test]
fn a_page_in_a_browser_is_kept_out_whatever_it_calls_itself() {
    let p = listening();
    let port = p.port();
    // a name of its own pointed at this computer, other spellings of this one, and none
    for host in [format!("evil.example:{port}"), "127.0.0.1".into(), format!("127.0.0.1:{}", port ^ 1), format!("localhost.evil.example:{port}"), format!("127.0.0.1:{port}.evil.example"), format!("127.0.0.1:{port}@evil.example"), format!("0.0.0.0:{port}"), String::new()] {
        assert_eq!(p.request("POST", &[("Host", &host)], &hello("x")).0, 403, "{host:?}");
    }
    assert_eq!(p.request("POST", &[("Host", "none")], &hello("x")).0, 400);
    for origin in ["http://evil.example", "https://evil.example:443", "null", "file://", "http://127.0.0.1.evil.example", "http://localhost@evil.example", "chrome-extension://abc", "http://localhost:80, http://evil.example"] {
        assert_eq!(p.request("POST", &[("Origin", origin)], &hello("x")).0, 403, "{origin}");
    }
    // what a browser asks first is not answered with leave to go on
    let (status, said) = p.request("OPTIONS", &[("Origin", "http://localhost:3000"), ("Authorization", "none"), ("Access-Control-Request-Headers", "authorization")], "");
    assert_eq!(status, 401);
    assert!(!said.to_lowercase().contains("access-control-allow"), "{said}");
    assert!(p.server.status().client.is_none() && p.calls.load(Ordering::SeqCst) == 0);
}

#[test]
fn nothing_is_told_or_done_without_the_token() {
    let p = listening();
    let nearly = format!("Bearer {}0", &TOKEN[..47]);
    let longer = format!("Bearer {TOKEN}0");
    for auth in ["none", "", "Bearer ", "Bearer", TOKEN, &nearly, &longer, &format!("bearer {TOKEN}"), &format!("Basic {TOKEN}")] {
        for method in ["POST", "GET", "DELETE", "PUT", "OPTIONS"] {
            let (status, said) = p.request(method, &[("Authorization", auth)], &hello("x"));
            assert_eq!(status, 401, "{method} {auth:?}");
            assert!(!said.contains(TOKEN));
        }
    }
    assert_eq!(p.hello().0, 200);
    // the token alone, without the session, does nothing either
    let call = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "undo" } }).to_string();
    assert_eq!(p.request("POST", &[], &call).0, 400);
    assert_eq!(p.request("POST", &[("Mcp-Session-Id", "guess")], &call).0, 404);
    assert_eq!(p.request("DELETE", &[("Mcp-Session-Id", "guess")], "").0, 200);
    assert!(p.server.status().client.is_some(), "a wrong session ends nobody's");
    assert_eq!(p.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn broken_requests_are_refused_and_the_next_is_served() {
    let p = listening();
    let host = format!("Host: 127.0.0.1:{}\r\nAuthorization: Bearer {TOKEN}\r\n", p.port());
    let b = hello("x");
    let cases: Vec<(Vec<u8>, &[u16])> = vec![
        (b"\x16\x03\x01\x02\0\x01\0\x01\xfc\x03\x03".to_vec(), &[0]),
        (b"\r\n\r\n\r\n".to_vec(), &[0]),
        (b"GET\r\n\r\n".to_vec(), &[400]),
        (vec![b'A'; 200_000], &[431, 0]),
        (format!("POST /mcp HTTP/1.1\r\n{host}X: {}\r\n\r\n", "y".repeat(40_000)).into_bytes(), &[431, 0]),
        (format!("POST /mcp HTTP/1.1\r\n{host}Content-Length: 99999999999999999999\r\n\r\n").into_bytes(), &[400]),
        (format!("POST /mcp HTTP/1.1\r\n{host}Content-Length: -1\r\n\r\n").into_bytes(), &[400]),
        (format!("POST /mcp HTTP/1.1\r\n{host}Content-Length: 900000000000\r\n\r\n").into_bytes(), &[0]),
        // two ways of saying where the body ends
        (format!("POST /mcp HTTP/1.1\r\n{host}Content-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n").into_bytes(), &[400]),
        (format!("POST /mcp HTTP/1.1\r\n{host}Transfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\n").into_bytes(), &[400]),
        (format!("POST /mcp HTTP/1.1\r\n{host}Transfer-Encoding: chunked\r\n\r\nffffffff\r\n").into_bytes(), &[0]),
        (format!("POST /mcp HTTP/1.1\r\n{host}Transfer-Encoding: chunked\r\n\r\n-1\r\n").into_bytes(), &[400]),
        // cut short
        (format!("POST /mcp HTTP/1.1\r\n{host}Content-Length: {}\r\n\r\n{}", b.len() + 5, b).into_bytes(), &[0]),
    ];
    for (raw, may) in cases {
        let (status, _) = p.raw(&raw);
        assert!(may.contains(&status), "{status} to {:?}", String::from_utf8_lossy(&raw[..raw.len().min(300)]));
        assert!(p.server.status().client.is_none());
    }
    for (body, status) in [("", 400), ("{", 400), ("[]", 400), ("null", 400), ("[{\"method\":\"initialize\"}]", 400), ("\u{0}", 400), (&"[".repeat(500_000), 400), (&format!("{}1{}", "{\"a\":".repeat(100_000), "}".repeat(100_000)), 400)] {
        assert_eq!(p.request("POST", &[], body).0, status, "{:?}", &body[..body.len().min(40)]);
    }
    assert_eq!(p.hello().0, 200);
    let session = p.server.status().client.unwrap();
    assert_eq!(session.name, "agent");
}

/// Requests of chance bytes, and good ones damaged: the server answers the next good one all the same.
#[test]
fn it_outlives_anything_sent_to_it() {
    let p = listening();
    let good = format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {TOKEN}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", p.port(), hello("agent").len(), hello("agent")).into_bytes();
    let mut x = 88172645463325252u64;
    let mut next = move |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 20) as usize % n
    };
    for _ in 0..1500 {
        let mut b = good.clone();
        for _ in 0..1 + next(4) {
            let at = next(b.len());
            match next(4) {
                0 => b[at] = next(256) as u8,
                1 => b.truncate(at.max(1)),
                2 => drop(b.drain(at..(at + 9).min(b.len() - 1).max(at))),
                _ => b.insert(at, *[b'\r', b'\n', b':', 0, b' '].get(next(5)).unwrap()),
            }
        }
        p.raw(&b);
    }
    assert!(p.hello().0 == 200 || p.server.status().client.is_some_and(|c| c.name != "agent"));
}

/// Many connections that say nothing are no way to keep the agent out.
#[test]
fn silent_connections_do_not_keep_the_agent_out() {
    let p = listening();
    let mut held: Vec<TcpStream> = (0..200).map(|_| p.connect()).collect();
    for s in held.iter_mut().skip(100) {
        let _ = s.write_all(b"POST /mcp HTTP/1.1\r\nX: ");
    }
    std::thread::sleep(Duration::from_millis(300));
    let start = Instant::now();
    assert_eq!(p.hello().0, 200);
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    // and turning agents off closes them all at once
    let start = Instant::now();
    drop(p);
    assert!(start.elapsed() < Duration::from_secs(5));
    let mut b = [0; 1];
    assert!(matches!(held.last_mut().unwrap().read(&mut b), Ok(0) | Err(_)));
}

#[test]
fn a_name_of_a_megabyte_is_cut() {
    let p = listening();
    assert_eq!(p.request("POST", &[], &hello(&format!("a\n\u{0}{}", "b".repeat(900_000)))).0, 200);
    let name = p.server.status().client.unwrap().name;
    assert!(name.starts_with("abb") && name.len() == 100, "{} {:?}", name.len(), &name[..10]);
}

/// A program that ended without signing off does not keep the next agent out for good.
#[test]
fn an_agent_silent_for_long_loses_its_place_to_the_next() {
    let p = keeping_place(Duration::from_millis(400));
    let session = |said: &str| said.lines().find_map(|l| l.strip_prefix("mcp-session-id: ").or(l.strip_prefix("Mcp-Session-Id: "))).unwrap().trim().to_string();
    let first = session(&p.hello().1);
    let ping = json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }).to_string();
    let slow = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "slow" } }).to_string();
    // one that goes on talking keeps it, however long ago it came
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(p.request("POST", &[("Mcp-Session-Id", &first)], &ping).0, 200);
    }
    assert_eq!(p.request("POST", &[], &hello("next")).0, 409);
    // and so does one whose call is being answered
    std::thread::scope(|s| {
        let call = s.spawn(|| p.request("POST", &[("Mcp-Session-Id", &first)], &slow).0);
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(p.request("POST", &[], &hello("next")).0, 409);
        assert_eq!(call.join().unwrap(), 200);
    });
    assert_eq!(p.request("POST", &[], &hello("next")).0, 409, "it has just been answered");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(p.request("POST", &[], &hello("next")).0, 200);
    assert_eq!(p.server.status().client.unwrap().name, "next");
    assert_eq!(p.request("POST", &[("Mcp-Session-Id", &first)], &ping).0, 404, "the first is told, should it come back");
}

/// A line end in what an agent says must not start a header in what is answered.
#[test]
fn what_is_answered_has_one_head() {
    let p = listening();
    p.hello();
    let (status, said) = p.request("POST", &[], &hello("two\r\nSet-Cookie: a=b\r\n\r\n"));
    assert_eq!(status, 409);
    assert!(!said.contains("Set-Cookie"));
}

#[cfg(unix)]
#[test]
fn only_its_owner_reads_the_token_even_from_a_file_that_was_open_to_all() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("token-open");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(TOKEN_FILE);
    let mode = || std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    // a good one restored from a copy, and one that has to be made again
    for held in [TOKEN, "short"] {
        std::fs::write(&file, held).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        let t = read_or_create_token(&dir).unwrap();
        assert_eq!((t == TOKEN, mode()), (held == TOKEN, 0o600));
    }
}
