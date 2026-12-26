//! PlotTracer as an MCP server (`ui/electron-mcp.cjs`): the specification's Streamable HTTP, answered with plain JSON,
//! never a stream. What this file decides is WHO may talk: this computer only, the token, no web page, no foreign host
//! name, one agent at a time. WHAT a tool does is the window's business: every call goes to `on_call`.
//!
//! Written on the standard library rather than on the MCP crates: four requests are answered here, in words and status
//! codes today's clients already meet, and a crate brings an async runtime, an HTTP framework and answers of its own.

use crate::mcp::args::as_text;
use crate::mcp::http::{Answer, Connection, Head, Stop};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::Write;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const TOKEN_FILE: &str = "agent-token";
pub const HOST: &str = "127.0.0.1";
pub const DEFAULT_PORT: u16 = 47821;
/// An agent whose program ended without signing off keeps its place this long. After that the next one gets it.
pub const QUIET: Duration = Duration::from_secs(600);
const SUPPORTED_VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const MAX_BODY: usize = 1024 * 1024;
/// The longest name an agent goes by, in characters.
const MAX_NAME: usize = 100;
/// Each connection has a thread here, which it has not in the web app: more than this many at once are not taken.
const MAX_CONNECTIONS: usize = 128;

pub const INSTRUCTIONS: &str = "PlotTracer extracts data from figures. You work in the window the user is looking at; every step you take appears on screen. The user picks the graph type and calibrates the figure themselves. Until they have, tools that add or change data are refused - ask the user to calibrate in PlotTracer, then call get_state. Call get_state first to see where the work stands, and view_figure to see the figure.";

/// `n` random bytes from the system, as hexadecimal.
fn random_hex(n: usize) -> Result<String, String> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|b| format!("{b:02x}")).collect())
}

fn session_id() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]))
}

/// No other user of this computer may read it: a copy put back or a file made by hand can be open to all.
fn only_mine(_file: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::set_permissions(_file, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    Ok(())
}

/// The token is made once and kept beside the settings, so a configuration pasted into a client keeps working.
pub fn read_or_create_token(dir: &Path) -> Result<String, String> {
    let file = dir.join(TOKEN_FILE);
    if let Ok(t) = std::fs::read_to_string(&file) {
        let t = t.trim();
        if t.len() == 48 && t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            only_mine(&file).map_err(|e| e.to_string())?;
            return Ok(t.to_string());
        }
    }
    let t = random_hex(24)?;
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
        let mut f = o.open(&file)?;
        // the mode counts only for a file that was not there
        only_mine(&file)?;
        f.write_all(t.as_bytes())
    };
    write().map_err(|e| e.to_string())?;
    Ok(t)
}

/// Every byte is looked at, however early they differ.
fn same_token(given: &str, token: &str) -> bool {
    let (a, b) = (given.as_bytes(), token.as_bytes());
    a.len() == b.len() && std::hint::black_box(a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y))) == 0
}

/// An Origin, when one is sent at all, must be this computer: a web page in a browser always sends its own.
fn origin_allowed(origin: Option<&str>) -> bool {
    let Some(o) = origin.filter(|o| !o.is_empty()) else { return true };
    let Some((scheme, rest)) = o.split_once("://") else { return false };
    if scheme.is_empty() || !scheme.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b)) {
        return false;
    }
    let host = match rest.strip_prefix("[::1]") {
        Some(after) => ("[::1]", after),
        None => rest.split_at(rest.find(':').unwrap_or(rest.len())),
    };
    let port = host.1.trim_end_matches('/');
    let port_ok = port.is_empty() || port.strip_prefix(':').is_some_and(|p| p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    let name = host.0.trim_end_matches('/').to_ascii_lowercase();
    port_ok && matches!(name.as_str(), "127.0.0.1" | "localhost" | "[::1]")
}

/// A page on another site whose name was pointed at 127.0.0.1 still says that site's name.
fn host_allowed(host: Option<&str>, port: u16) -> bool {
    host.is_some_and(|h| h == format!("{HOST}:{port}") || h == format!("localhost:{port}"))
}

/// Who is connected.
#[derive(Debug, Clone, PartialEq)]
pub struct Client {
    pub name: String,
    pub since: SystemTime,
    /// Tells one connection from the next, also one by the same client.
    pub connection: u64,
}

impl Client {
    pub fn since_ms(&self) -> f64 {
        self.since.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis() as f64
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    pub port: Option<u16>,
    pub client: Option<Client>,
    pub blocked: bool,
    pub error: Option<String>,
}

impl Status {
    pub fn listening(&self) -> bool {
        self.port.is_some()
    }
}

/// The connection it came over, the tool and its arguments.
pub type OnCall = Arc<dyn Fn(u64, &str, Value) -> Result<Value, String> + Send + Sync>;

struct Shared {
    token: String,
    version: String,
    on_call: OnCall,
    tools: Value,
    /// Something of the status changed.
    changed: Arc<dyn Fn() + Send + Sync>,
    quiet: Duration,
    state: Mutex<State>,
    /// Every connection, and whether it has shown the token.
    open: Mutex<HashMap<u64, (TcpStream, bool)>>,
    stopping: AtomicBool,
}

#[derive(Default)]
struct State {
    session: Option<(String, Client)>,
    connections: u64,
    blocked: bool,
    /// Calls of the connected agent being answered now, and when it last said something.
    busy: usize,
    heard: Option<Instant>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A server that listens. Dropped or stopped, nothing listens and every connection is closed.
pub struct Server {
    shared: Arc<Shared>,
    address: SocketAddr,
    listening: Option<std::thread::JoinHandle<()>>,
}

pub struct ServerSetup {
    pub token: String,
    pub version: String,
    pub on_call: OnCall,
    pub tools: Value,
    pub changed: Arc<dyn Fn() + Send + Sync>,
    /// How long a silent agent keeps its place: QUIET.
    pub quiet: Duration,
}

impl Server {
    pub fn start(setup: ServerSetup, port: u16) -> Result<Server, String> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AddrInUse {
                format!("Port {port} is already in use on this computer, so agents cannot connect.")
            } else {
                e.to_string()
            }
        })?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let ServerSetup { token, version, on_call, tools, changed, quiet } = setup;
        let shared = Arc::new(Shared { token, version, on_call, tools, changed, quiet, state: Mutex::default(), open: Mutex::default(), stopping: AtomicBool::new(false) });
        let s = shared.clone();
        let listening = std::thread::Builder::new().name("agents".into()).spawn(move || accept(&listener, &s, address.port())).map_err(|e| e.to_string())?;
        Ok(Server { shared, address, listening: Some(listening) })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn token(&self) -> &str {
        &self.shared.token
    }

    pub fn status(&self) -> Status {
        let s = lock(&self.shared.state);
        Status { port: Some(self.address.port()), client: s.session.as_ref().map(|(_, c)| c.clone()), blocked: s.blocked, error: None }
    }

    /// The person's Disconnect: the agent is out, and stays out until it is let in again.
    pub fn disconnect(&self) {
        let mut s = lock(&self.shared.state);
        s.session = None;
        s.blocked = true;
    }

    pub fn allow_reconnect(&self) {
        lock(&self.shared.state).blocked = false;
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        // the thread that listens sleeps until somebody comes
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(1));
        if let Some(t) = self.listening.take() {
            let _ = t.join();
        }
        lock(&self.shared.state).session = None;
        for (_, (s, _)) in lock(&self.shared.open).drain() {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>, port: u16) {
    let mut next = 0u64;
    loop {
        let got = listener.accept();
        if shared.stopping.load(Ordering::SeqCst) {
            return;
        }
        let Ok((stream, from)) = got else {
            // out of files, say: wait rather than spin
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        next += 1;
        let id = next;
        let Ok(copy) = stream.try_clone() else { continue };
        {
            let mut open = lock(&shared.open);
            if !from.ip().is_loopback() {
                continue;
            }
            if open.len() >= MAX_CONNECTIONS {
                // somebody who never says the token must not keep the agent out: the oldest such one goes
                let Some(oldest) = open.iter().filter(|(_, (_, known))| !known).map(|(id, _)| *id).min() else { continue };
                if let Some((s, _)) = open.remove(&oldest) {
                    let _ = s.shutdown(Shutdown::Both);
                }
            }
            open.insert(id, (copy, false));
        }
        let s = shared.clone();
        let started = std::thread::Builder::new().name("agent".into()).spawn(move || {
            serve(stream, &s, port, id);
            lock(&s.open).remove(&id);
        });
        if started.is_err() {
            lock(&shared.open).remove(&id);
        }
    }
}

fn serve(stream: TcpStream, shared: &Shared, port: u16, id: u64) {
    let mut c = Connection::new(stream);
    loop {
        let stop = match c.head() {
            Ok(head) => match one(&mut c, &head, shared, port, id) {
                Ok(true) => continue,
                Ok(false) => return,
                Err(stop) => stop,
            },
            Err(stop) => stop,
        };
        if let Stop::Status(code) = stop {
            c.end_with(code);
        }
        return;
    }
}

fn say(status: u16, text: &str) -> Answer {
    Answer { status, kind: "text/plain; charset=utf-8", extra: Vec::new(), body: text.as_bytes().to_vec() }
}

fn give(status: u16, v: &Value) -> Answer {
    Answer { status, kind: "application/json", extra: Vec::new(), body: v.to_string().into_bytes() }
}

fn rpc_error(id: Option<&Value>, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id.cloned().unwrap_or(Value::Null), "error": { "code": code, "message": message } })
}

/// One request. Whether another may follow it.
fn one(c: &mut Connection, head: &Head, shared: &Shared, port: u16, id: u64) -> Result<bool, Stop> {
    let refused = refuse(head, shared, port);
    // a request turned away is answered before its body is looked at
    if let Some(a) = refused {
        let more = c.answer(head, &a);
        return Ok(more && head.header("expect").is_none() && c.body(head, MAX_BODY).is_ok());
    }
    if let Some((_, known)) = lock(&shared.open).get_mut(&id) {
        *known = true;
    }
    let body = c.body(head, MAX_BODY)?;
    let a = message(&body, head, shared);
    Ok(c.answer(head, &a))
}

/// Everything asked of a request before a word of it is read; and DELETE, which has no more to say.
fn refuse(head: &Head, shared: &Shared, port: u16) -> Option<Answer> {
    if head.target != "/mcp" && !head.target.starts_with("/mcp?") {
        return Some(say(404, "Not found"));
    }
    if !host_allowed(head.header("host").as_deref(), port) {
        return Some(say(403, "Wrong host"));
    }
    if !origin_allowed(head.header("origin").as_deref()) {
        return Some(say(403, "Requests from web pages are refused"));
    }
    let auth = head.header("authorization").unwrap_or_default();
    if !auth.strip_prefix("Bearer ").is_some_and(|t| same_token(t, &shared.token)) {
        let mut a = say(401, "The token is missing or wrong. Copy the configuration from PlotTracer \u{25b8} Settings.");
        a.extra.push(("www-authenticate", "Bearer".into()));
        return Some(a);
    }
    if head.method == "DELETE" {
        let ended = {
            let mut s = lock(&shared.state);
            let its = head.header("mcp-session-id").is_some_and(|id| s.session.as_ref().is_some_and(|(mine, _)| *mine == id));
            if its {
                s.session = None;
            }
            its
        };
        if ended {
            (shared.changed)();
        }
        return Some(say(200, ""));
    }
    if head.method != "POST" {
        let mut a = say(405, "Only POST");
        a.extra.push(("allow", "POST, DELETE".into()));
        return Some(a);
    }
    None
}

fn message(body: &[u8], head: &Head, shared: &Shared) -> Answer {
    let Ok(msg) = serde_json::from_str::<Value>(&String::from_utf8_lossy(body)) else { return give(400, &rpc_error(None, -32700, "Not JSON")) };
    let Value::Object(msg) = msg else { return give(400, &rpc_error(None, -32600, "One JSON-RPC message per request")) };
    let method = msg.get("method");
    if method.and_then(Value::as_str) == Some("initialize") {
        return initialize(&msg, shared);
    }
    let id = msg.get("id");
    let Some(sid) = head.header("mcp-session-id").filter(|s| !s.is_empty()) else { return give(400, &rpc_error(id, -32000, "No session: call initialize first")) };
    let connection = {
        let mut s = lock(&shared.state);
        let its = s.session.as_ref().filter(|(mine, _)| *mine == sid).map(|(_, c)| c.connection);
        if its.is_some() {
            s.heard = Some(Instant::now());
        }
        its
    };
    let Some(connection) = connection else { return give(404, &rpc_error(id, -32001, "This session has ended")) };
    let Some(id) = id else { return Answer { status: 202, kind: "application/json", extra: Vec::new(), body: Vec::new() } };
    let result = match method.and_then(Value::as_str) {
        Some("ping") => json!({}),
        Some("tools/list") => json!({ "tools": shared.tools }),
        Some("tools/call") => {
            let params = msg.get("params");
            let name = as_text(params.and_then(|p| p.get("name")));
            let args = params.and_then(|p| p.get("arguments")).filter(|a| !a.is_null()).cloned().unwrap_or_else(|| json!({}));
            let _busy = Busy::with(shared);
            (shared.on_call)(connection, &name, args).unwrap_or_else(|e| json!({ "isError": true, "content": [{ "type": "text", "text": e }] }))
        }
        _ => return give(200, &rpc_error(Some(id), -32601, &format!("PlotTracer has no method \"{}\".", as_text(method)))),
    };
    give(200, &json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// While it lives a call is being answered, also one that ends in a panic.
struct Busy<'a>(&'a Shared);

impl<'a> Busy<'a> {
    fn with(shared: &'a Shared) -> Self {
        lock(&shared.state).busy += 1;
        Busy(shared)
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        let mut s = lock(&self.0.state);
        s.busy -= 1;
        s.heard = Some(Instant::now());
    }
}

fn initialize(msg: &Map<String, Value>, shared: &Shared) -> Answer {
    let params = msg.get("params");
    let name = params
        .and_then(|p| p.get("clientInfo")?.get("name"))
        .filter(|n| !matches!(n, Value::Null | Value::Bool(false)) && n.as_str() != Some("") && n.as_f64() != Some(0.0))
        .map_or("an agent".into(), |n| as_text(Some(n)));
    // it is drawn in every frame, on one line
    let name: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    let sid = {
        let mut s = lock(&shared.state);
        if s.blocked {
            return say(403, "Disconnected in PlotTracer. The user has to press \"Let it reconnect\" before an agent can connect again.");
        }
        let gone = s.busy == 0 && s.heard.is_none_or(|t| t.elapsed() >= shared.quiet);
        if let Some((_, c)) = s.session.as_ref().filter(|(_, c)| c.name != name && !gone) {
            return say(409, &format!("Another agent ({}) is connected to PlotTracer. The user can disconnect it there.", c.name));
        }
        // the same client starting over replaces its own stale session
        let sid = match session_id() {
            Ok(s) => s,
            Err(e) => return give(500, &rpc_error(msg.get("id"), -32603, &e)),
        };
        s.connections += 1;
        let client = Client { name, since: SystemTime::now(), connection: s.connections };
        s.session = Some((sid.clone(), client));
        s.heard = Some(Instant::now());
        sid
    };
    (shared.changed)();
    let asked = params.and_then(|p| p.get("protocolVersion")).and_then(Value::as_str);
    let version = asked.filter(|v| SUPPORTED_VERSIONS.contains(v)).unwrap_or(SUPPORTED_VERSIONS[0]);
    let mut out = Map::new();
    out.insert("jsonrpc".into(), json!("2.0"));
    if let Some(id) = msg.get("id") {
        out.insert("id".into(), id.clone());
    }
    out.insert(
        "result".into(),
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "plottracer", "version": shared.version },
            "instructions": INSTRUCTIONS,
        }),
    );
    let mut a = give(200, &Value::Object(out));
    a.extra.push(("mcp-session-id", sid));
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_is_an_origin() {
        for ok in ["http://localhost", "http://127.0.0.1:47821", "https://LOCALHOST:3000/", "http://[::1]:80"] {
            assert!(origin_allowed(Some(ok)), "{ok}");
        }
        assert!(origin_allowed(None));
        for no in ["http://evil.example", "null", "http://localhost.evil.example", "http://127.0.0.1@evil.example", "http://localhost, http://evil", "http://localhost:80@evil", "localhost", "http://", "http://[::1].evil"] {
            assert!(!origin_allowed(Some(no)), "{no}");
        }
    }

    #[test]
    fn a_token_is_made_once_and_only_its_owner_reads_it() {
        let d = std::env::temp_dir().join(format!("plottracer-token-{}", std::process::id()));
        let a = read_or_create_token(&d).unwrap();
        assert!(a.len() == 48 && a == read_or_create_token(&d).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(d.join(TOKEN_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::write(d.join(TOKEN_FILE), "short").unwrap();
        let b = read_or_create_token(&d).unwrap();
        assert!(b.len() == 48 && b != a);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_session_id_is_a_version_4_uuid() {
        let id = session_id().unwrap();
        assert!(id.len() == 36 && id.as_bytes()[14] == b'4' && id != session_id().unwrap(), "{id}");
    }
}
