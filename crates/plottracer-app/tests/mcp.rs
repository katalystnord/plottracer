//! An agent working in the window over a real connection on this computer, and the person's side of it by what is on
//! screen only: the walks of `ui/__tests__/workspace.e2e.test.ts` and the cases of `ui/__tests__/electronMcp.test.ts`.
//! Every program here listens on a free port of its own and keeps its files in a throwaway folder.

mod driver;

use driver::{close, on_gpu, repo, truth, App};
use egui::{vec2, Key, Modifiers, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_models::reader::ModelDirs;
use plottracer_models::Models;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{channel, TryRecvError};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// A folder of this test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let at = std::env::temp_dir().join(format!("plottracer-mcp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        Folder(std::fs::canonicalize(at).unwrap())
    }

    fn with(name: &str, files: &[(&str, &str)]) -> Folder {
        let f = Folder::new(name);
        for (from, to) in files {
            std::fs::copy(repo().join(from), f.0.join(to)).unwrap();
        }
        f
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn models() -> Models {
    static M: OnceLock<Models> = OnceLock::new();
    M.get_or_init(|| Models::new(ModelDirs::find(), None)).clone()
}

fn window(own: &Folder) -> App {
    let mut h = on_gpu(Harness::builder().with_size(vec2(1440.0, 940.0)).with_step_dt(1.0 / 60.0)).build_eframe(|cc| PlotTracerApp::new(cc));
    let s = h.state_mut();
    s.agents.port = Some(0);
    s.use_config_dir(own.0.clone());
    s.use_models(models());
    h.run_steps(3);
    App(h)
}

/// What came back over the wire.
struct Http {
    status: u16,
    head: String,
    body: Value,
    /// A refusal is plain words.
    said: String,
}

impl Http {
    fn session(&self) -> String {
        let line = self.head.lines().find(|l| l.to_lowercase().starts_with("mcp-session-id:"));
        line.expect("a session id").split_once(':').unwrap().1.trim().to_string()
    }
}

fn send(to: SocketAddr, raw: &str) -> std::io::Result<Http> {
    let mut s = TcpStream::connect(to)?;
    s.set_read_timeout(Some(Duration::from_secs(150)))?;
    s.write_all(raw.as_bytes())?;
    let mut got = Vec::new();
    s.read_to_end(&mut got)?;
    let got = String::from_utf8(got).unwrap();
    let (head, body) = got.split_once("\r\n\r\n").unwrap_or((&got, ""));
    let status = head.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
    Ok(Http { status, head: head.to_string(), body: serde_json::from_str(body).unwrap_or(Value::Null), said: body.to_string() })
}

/// A client given the address and the token the settings show.
#[derive(Clone)]
struct Client {
    to: SocketAddr,
    token: String,
    session: Option<String>,
}

impl Client {
    fn post(&self, body: Value) -> std::io::Result<Http> {
        let body = body.to_string();
        let session = self.session.as_ref().map(|s| format!("mcp-session-id: {s}\r\n")).unwrap_or_default();
        let head = format!(
            "POST /mcp HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nAuthorization: Bearer {}\r\n{session}Connection: close\r\nContent-Length: {}\r\n\r\n",
            self.to,
            self.token,
            body.len()
        );
        send(self.to, &(head + &body))
    }

    fn hello(&mut self, name: &str) -> Http {
        let r = self.post(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": name, "version": "1" } } })).unwrap();
        if r.status == 200 {
            self.session = Some(r.session());
        }
        r
    }
}

#[derive(Debug)]
struct Told {
    refused: bool,
    text: String,
    picture: Option<Vec<u8>>,
}

fn told(r: std::io::Result<Http>) -> Told {
    let r = r.unwrap();
    let result = &r.body["result"];
    let content = result["content"].as_array().unwrap_or_else(|| panic!("{} {}", r.status, r.body));
    let of = |kind: &str, key: &str| content.iter().filter(|c| c["type"] == kind).map(|c| c[key].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let picture = of("image", "data").first().map(|d| plottracer_engine::base64::base64_to_bytes(d).unwrap());
    Told { refused: result["isError"] == true, text: of("text", "text").join("\n"), picture }
}

/// A call on its way, while the window goes on drawing.
struct OnItsWay(std::sync::mpsc::Receiver<std::io::Result<Http>>);

fn start(c: &Client, name: &str, args: Value) -> OnItsWay {
    let (tx, rx) = channel();
    let c = c.clone();
    let body = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": args } });
    std::thread::spawn(move || tx.send(c.post(body)));
    OnItsWay(rx)
}

/// Draws until this many of the agent's steps have reached the window and wait there, however slow the computer.
fn until_waiting(app: &mut App, n: usize) {
    let end = Instant::now() + Duration::from_secs(60);
    while app.0.state().agents.steps_waiting() < n {
        assert!(Instant::now() < end, "the agent's step never arrived");
        app.0.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    app.0.run_steps(5);
}

fn finish(app: &mut App, call: OnItsWay) -> Told {
    let end = Instant::now() + Duration::from_secs(130);
    loop {
        app.0.step();
        match call.0.try_recv() {
            Ok(r) => {
                app.0.run_steps(2);
                return told(r);
            }
            Err(TryRecvError::Disconnected) => panic!("the client went away"),
            Err(TryRecvError::Empty) => assert!(Instant::now() < end, "no answer"),
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn call(app: &mut App, c: &Client, name: &str, args: Value) -> Told {
    let on = start(c, name, args);
    finish(app, on)
}

/// Calls that all have to go well.
fn steps(app: &mut App, c: &Client, list: &[(&str, Value)]) -> Vec<String> {
    list.iter()
        .map(|(name, args)| {
            let r = call(app, c, name, args.clone());
            assert!(!r.refused, "{name}: {}", r.text);
            r.text
        })
        .collect()
}

/// Turn the wheel over the open settings until this stands on screen; where it is.
fn scrolled_to(app: &mut App, name: &str) -> Pos2 {
    let find = |app: &App| app.0.query_all_by_label_contains(name).map(|n| n.rect().center()).find(|p| p.y > 70.0 && p.y < 890.0);
    app.0.hover_at(egui::pos2(1290.0, 500.0));
    app.0.step();
    for turn in [-120.0, 120.0] {
        for _ in 0..30 {
            if let Some(at) = find(app) {
                return at;
            }
            app.0.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, turn), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
            app.0.run_steps(12);
        }
    }
    panic!("{name:?} is not in the settings")
}

fn press_in_settings(app: &mut App, name: &str) {
    let at = scrolled_to(app, name);
    app.press_at(at, 1);
}

/// The person turns agents on and ticks these, as the settings say; the address and the token are the shown ones.
fn agents_on(app: &mut App, ticks: &[&str], folder: Option<&Folder>) -> Client {
    app.press("Settings");
    press_in_settings(app, "Let agents use PlotTracer");
    let (url, config) = app.0.state().agents.config().expect("listening");
    scrolled_to(app, &url);
    if let Some(f) = folder {
        app.0.state_mut().dialogs.answer_with(Some(f.0.clone()));
        press_in_settings(app, "Choose\u{2026}");
        // the picker answers from a thread of its own
        let shown = f.0.display().to_string();
        wait_for(app, "the folder chosen is shown", |a| a.has(&shown));
    }
    for t in ticks {
        press_in_settings(app, t);
    }
    assert!(url.starts_with("http://127.0.0.1:") && url.ends_with("/mcp"), "{url}");
    let config: Value = serde_json::from_str(&config).unwrap();
    let server = &config["mcpServers"]["plottracer"];
    assert_eq!(server["url"], url);
    let token = server["headers"]["Authorization"].as_str().unwrap().strip_prefix("Bearer ").unwrap().to_string();
    let to = url.trim_start_matches("http://").trim_end_matches("/mcp").parse().unwrap();
    app.press("Settings");
    Client { to, token, session: None }
}

fn wait_for(app: &mut App, what: &str, on: impl Fn(&App) -> bool) {
    for _ in 0..500 {
        if on(app) {
            return;
        }
        app.0.step();
        std::thread::sleep(Duration::from_millis(4));
    }
    panic!("never: {what}");
}

fn connected(name: &str, files: &[(&str, &str)], ticks: &[&str]) -> (App, Client, Folder, Folder) {
    let (own, folder) = (Folder::new(&format!("{name}-own")), Folder::with(name, files));
    let mut app = window(&own);
    let mut c = agents_on(&mut app, ticks, Some(&folder));
    assert_eq!(c.hello("e2e-agent").status, 200);
    wait_for(&mut app, "the strip", |a| a.has("Agent connected: e2e-agent, since "));
    (app, c, own, folder)
}

const MODULUS: (&str, &str) = ("samples/xy-multiseries-modulus.png", "modulus.png");

/// The values list_points gives.
fn values(listed: &str) -> Vec<(f64, f64)> {
    let pair = |l: &str| {
        let (x, y) = l.split_once("\u{2192} (")?.1.split_once(')')?.0.split_once(", ")?;
        Some((x.parse().ok()?, y.parse().ok()?))
    };
    listed.lines().filter_map(pair).collect()
}

/// Every marker of the truth file lies on its own series.
fn on_their_curves(t: &Value, mut points: impl FnMut(&str) -> Vec<(f64, f64)>) {
    let series = t["series"].as_array().unwrap();
    assert!(series.len() > 1);
    for s in series {
        let name = s["name"].as_str().unwrap();
        let pts = points(name);
        assert!(pts.len() > 50, "{name}: {}", pts.len());
        for q in s["points"].as_array().unwrap() {
            let (x, y) = (q["x"].as_f64().unwrap(), q["y"].as_f64().unwrap());
            let near = pts.iter().min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs())).unwrap();
            assert!((near.0 - x).abs() < 1.0, "{name} x {x}: {}", near.0);
            assert!((near.1 - y).abs() < 35.0, "{name} at x {x}: {} vs {y}", near.1);
        }
    }
}

#[test]
fn turning_agents_on_shows_how_to_connect_and_disconnect_keeps_an_agent_out() {
    let own = Folder::new("connect-own");
    let mut app = window(&own);
    app.press("Settings");
    assert!(!app.has("Listening on this computer only"), "nothing to connect to while it is off");
    assert!(!own.0.join("agent-token").exists());
    app.press("Settings");
    let mut c = agents_on(&mut app, &[], None);
    app.press("Settings");
    app.shot("mcp-settings");
    scrolled_to(&mut app, "The token in it is the key: only a client holding it can connect, and a web page never can.");
    app.shot("mcp-settings-token");
    app.press("Settings");

    let wrong = Client { token: "wrong".into(), ..c.clone() };
    assert_eq!(wrong.clone().hello("x").status, 401);
    let r = c.hello("e2e-agent");
    assert_eq!((r.status, r.body["result"]["serverInfo"]["name"].as_str()), (200, Some("plottracer")), "{}", r.body);
    wait_for(&mut app, "the strip names it", |a| a.has("Agent connected: e2e-agent, since "));
    // a second agent is told which one has it
    let second = Client { session: None, ..c.clone() }.hello("other");
    assert_eq!(second.status, 409);
    assert_eq!(second.said, "Another agent (e2e-agent) is connected to PlotTracer. The user can disconnect it there.");

    let listed = c.post(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
    let golden: Value = serde_json::from_slice(&std::fs::read(repo().join("golden/data/app_agent_tools.json")).unwrap()).unwrap();
    // today's tools word for word, and seven for what only this app does
    let mut tools = listed.body["result"]["tools"].as_array().unwrap().clone();
    plottracer_app::mcp::bridge::only_the_web_apps(&mut tools);
    assert_eq!(tools.len() + 7, listed.body["result"]["tools"].as_array().unwrap().len());
    assert_eq!(json!(tools), golden["cases"][0]["output"]);

    let state = call(&mut app, &c, "get_state", json!({}));
    assert!(state.text.contains("No figure is open") || state.text.contains("no figure"), "{}", state.text);
    let unknown = call(&mut app, &c, "press_everything", json!({}));
    assert!(unknown.refused && unknown.text.starts_with("PlotTracer has no tool \"press_everything\". Its tools are: get_state, view_figure,"), "{}", unknown.text);
    app.shot("mcp-strip-connected");

    app.press("Disconnect");
    assert!(app.has("Agent disconnected. No agent can connect again until you let it."));
    app.shot("mcp-strip-disconnected");
    assert_eq!(c.post(json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/list" })).unwrap().status, 404);
    let mut back = Client { session: None, ..c.clone() };
    assert_eq!(back.hello("e2e-agent").status, 403);
    app.press("Let it reconnect");
    assert_eq!(back.hello("e2e-agent").status, 200);

    app.press("Settings");
    press_in_settings(&mut app, "Let agents use PlotTracer");
    assert!(!app.has("Agent connected"), "the strip goes");
    assert!(TcpStream::connect(c.to).is_err(), "nothing listens");
    // on again: the client's settings still hold
    app.press("Settings");
    let again = agents_on(&mut app, &[], None);
    assert_eq!(again.token, c.token);
}

#[test]
fn a_web_page_a_stranger_and_an_oversized_body_are_turned_away() {
    let own = Folder::new("guard-own");
    let mut app = window(&own);
    let c = agents_on(&mut app, &[], None);
    let ask = |head: &str, body: &str| send(c.to, &format!("{head}Authorization: Bearer {}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", c.token, body.len())).unwrap();
    let hello = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let host = c.to;
    assert_eq!(ask(&format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\nOrigin: https://evil.example\r\n"), hello).status, 403);
    assert_eq!(ask("POST /mcp HTTP/1.1\r\nHost: evil.example\r\n", hello).status, 403);
    assert_eq!(ask(&format!("POST /other HTTP/1.1\r\nHost: {host}\r\n"), hello).status, 404);
    assert_eq!(ask(&format!("GET /mcp HTTP/1.1\r\nHost: {host}\r\n"), "").status, 405);
    assert_eq!(ask(&format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\n"), "{nonsense").body["error"]["code"], -32700);
    // no session yet, and one nobody was given
    let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
    assert_eq!(ask(&format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\n"), list).status, 400);
    assert_eq!(ask(&format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\nMcp-Session-Id: nope\r\n"), list).status, 404);
    // a body past the limit is never held in memory: the connection ends
    let mut s = TcpStream::connect(c.to).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    s.write_all(format!("POST /mcp HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {}\r\nTransfer-Encoding: chunked\r\n\r\n", c.token).as_bytes()).unwrap();
    let mb = vec![b' '; 1 << 20];
    let mut sent = 0;
    while sent < 64 && s.write_all(b"100000\r\n").and_then(|_| s.write_all(&mb)).and_then(|_| s.write_all(b"\r\n")).is_ok() {
        sent += 1;
    }
    assert!(sent < 64, "{sent} MB went in");
    app.0.run_steps(2);
    assert!(!app.has("Agent connected"), "none of them is an agent");
}

#[test]
fn a_port_in_use_is_said_in_the_settings() {
    let own = Folder::new("port-own");
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let mut app = window(&own);
    app.0.state_mut().agents.port = Some(port);
    app.press("Settings");
    press_in_settings(&mut app, "Let agents use PlotTracer");
    scrolled_to(&mut app, &format!("Port {port}"));
    app.shot("mcp-port-taken");
    assert!(app.0.state().agents.config().is_none());
}

#[test]
fn an_agent_looks_without_moving_the_persons_view() {
    let (mut app, c, _own, _f) = connected("look", &[MODULUS], &[]);
    assert!(call(&mut app, &c, "view_figure", json!({})).refused, "nothing is open");
    steps(&mut app, &c, &[("open_figure", json!({ "path": "modulus.png" }))]);
    let state = call(&mut app, &c, "get_state", json!({})).text;
    for says in ["Graph type: XY", "Calibration: not done", "not captured yet"] {
        assert!(state.contains(says), "{says}: {state}");
    }
    let before = app.w().view;
    let whole = call(&mut app, &c, "view_figure", json!({}));
    let png = image::load_from_memory(whole.picture.as_ref().unwrap()).unwrap();
    assert!(whole.text.contains(&format!("picture {} \u{d7} {}", png.width(), png.height())), "{}", whole.text);
    let near = call(&mut app, &c, "view_figure", json!({ "region": { "x": 10, "y": 10, "width": 50, "height": 40 }, "zoom": 4 }));
    let png = image::load_from_memory(near.picture.as_ref().unwrap()).unwrap();
    assert_eq!((png.width(), png.height()), (200, 160));
    let now = app.w().view;
    assert_eq!((now.scale, now.offset_x, now.offset_y), (before.scale, before.offset_x, before.offset_y));
}

#[test]
fn an_agent_detects_the_person_calibrates_and_the_agent_extracts() {
    let t = truth("xy-multiseries-modulus");
    let (mut app, c, _own, _f) = connected("walk", &[MODULUS], &[]);
    steps(&mut app, &c, &[("open_figure", json!({ "path": "modulus.png" }))]);
    assert!(app.has("It is waiting for you"));
    let said = steps(&mut app, &c, &[("capture_figure", json!({})), ("set_graph_type", json!({ "type": "xy" }))]);
    assert!(said[0].contains("Captured the figure (900 \u{d7} 700 pixels)"), "{}", said[0]);
    assert!(said[1].contains("The graph type is XY"), "{}", said[1]);
    let early = call(&mut app, &c, "auto_extract", json!({}));
    assert!(early.refused && early.text.contains("not calibrated yet. Run detect_axes"), "{}", early.text);
    let axes = steps(&mut app, &c, &[("detect_axes", json!({}))]).remove(0);
    for says in ["X1 at pixel", "Y2 at pixel", "presses Calibrate"] {
        assert!(axes.contains(says), "{axes}");
    }
    assert!(call(&mut app, &c, "auto_extract", json!({})).refused);
    let not_theirs = call(&mut app, &c, "calibrate", json!({}));
    assert!(not_theirs.refused && not_theirs.text.contains("The user approves the calibration"), "{}", not_theirs.text);
    assert!(app.has("Check them, and press Calibrate"));
    app.shot("mcp-waiting-for-calibrate");
    app.press("Calibrate");
    assert!(app.w().session.is_calibrated());
    let again = call(&mut app, &c, "detect_axes", json!({}));
    assert!(again.refused && again.text.contains("calibration is the user's"), "{}", again.text);

    let legend = steps(&mut app, &c, &[("detect_legend", json!({}))]).remove(0);
    assert!(legend.contains("The legend is x "), "{legend}");
    let ext = steps(&mut app, &c, &[("auto_extract", json!({}))]).remove(0);
    for s in t["series"].as_array().unwrap() {
        let start = format!("{}: 1 line, ", s["name"].as_str().unwrap());
        assert!(ext.lines().any(|l| l.starts_with(&start) && l.ends_with(" points")), "{ext}");
    }
    app.shot("mcp-extracted");
    on_their_curves(&t, |name| values(&call(&mut app, &c, "list_points", json!({ "series": name, "count": 5000 })).text));
    let undone = call(&mut app, &c, "undo", json!({})).text;
    assert!(undone.contains("Undid your last step: Auto-extracted all series"), "{undone}");
    assert!(app.w().session.all_series().iter().all(|d| d.all_points().is_empty()), "all of it");
    assert!(app.w().session.is_calibrated(), "and nothing more");
}

#[test]
fn an_agent_extracts_a_figure_with_no_person_at_all() {
    let t = truth("xy-multiseries-modulus");
    let files = [MODULUS, ("samples/xy-multiseries-modulus.png", "modulus-2.png")];
    let (mut app, c, _own, folder) = connected("auto", &files, &["Agents may calibrate without me", "Agents may save into the folder"]);
    let list = steps(&mut app, &c, &[("list_folder", json!({}))]).remove(0);
    assert!(list.ends_with("  modulus-2.png\n  modulus.png") || list.ends_with("  modulus.png\n  modulus-2.png"), "{list}");
    steps(&mut app, &c, &[("open_figure", json!({ "path": "modulus.png" })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "xy" })), ("detect_axes", json!({}))]);
    let cal = steps(&mut app, &c, &[("calibrate", json!({}))]).remove(0);
    assert!(cal.contains("No person has checked the calibration"), "{cal}");
    assert!(call(&mut app, &c, "get_state", json!({})).text.contains("Calibration: done by the agent, not checked by a person."));
    assert!(app.has("no person has checked the calibration"));
    assert!(call(&mut app, &c, "calibrate", json!({})).text.contains("calibration is the user's"));
    // more steps than a round holds: turned on, agents start Automatic
    steps(&mut app, &c, &[("detect_legend", json!({})), ("auto_extract", json!({}))]);
    app.shot("mcp-autonomous");

    let early = call(&mut app, &c, "open_figure", json!({ "path": "modulus-2.png" }));
    assert!(early.refused && early.text.contains("Export it with save_as"), "{}", early.text);
    steps(&mut app, &c, &[("export", json!({ "format": "csv", "save_as": "modulus.csv" }))]);
    let csv = std::fs::read_to_string(folder.0.join("modulus.csv")).unwrap();
    // the file, read as a person's spreadsheet reads it
    let mut rows = csv.lines().map(|l| l.split(',').collect::<Vec<_>>());
    let titles = rows.next().unwrap();
    let rows: Vec<Vec<&str>> = rows.collect();
    on_their_curves(&t, |name| {
        let column = |of: &str| titles.iter().position(|c| *c == format!("{name} {of}")).unwrap_or_else(|| panic!("{titles:?}"));
        let (x, y) = (column("X"), column("Y"));
        let value = |r: &Vec<&str>, i: usize| r.get(i).and_then(|c| c.parse::<f64>().ok());
        rows.iter().filter_map(|r| Some((value(r, x)?, value(r, y)?))).collect()
    });
    let twice = call(&mut app, &c, "export", json!({ "format": "csv", "save_as": "modulus.csv" }));
    assert!(twice.refused && twice.text.contains("already exists"), "{}", twice.text);
    let next = steps(&mut app, &c, &[("open_figure", json!({ "path": "modulus-2.png" }))]).remove(0);
    assert!(next.contains("Opened modulus-2.png"), "{next}");
}

/// A calibrated figure with nothing on it, the agent connected in rounds.
fn calibrated(name: &str) -> (App, Client, Folder, Folder) {
    let (mut app, c, own, folder) = connected(name, &[MODULUS], &[]);
    steps(&mut app, &c, &[("open_figure", json!({ "path": "modulus.png" })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "xy" })), ("detect_axes", json!({}))]);
    app.press("Calibrate");
    (app, c, own, folder)
}

fn points(app: &App) -> usize {
    app.w().session.all_series().iter().map(|d| d.all_points().len()).sum()
}

#[test]
fn a_round_waits_for_the_person_who_approves_undoes_or_pauses() {
    let (mut app, c, _own, _f) = calibrated("rounds");
    let place = |i: usize| ("place_points", json!({ "series": 1, "points": [{ "x": 200 + 40 * i, "y": 400 }] }));
    let size = app.0.state().settings.now.agent_round_size as usize;
    // running the axis detection was the round's first step
    for i in 1..size {
        assert!(app.has(&format!("Round: {i} of {size} steps.")));
        steps(&mut app, &c, &[place(i)]);
    }
    let first = size - 1;
    assert_eq!(points(&app), first);
    assert!(app.has(&format!("The agent has taken {size} steps and is waiting for you.")));
    app.shot("mcp-round-full");
    // the strip's rows stand under each other: no button is cut by the next row
    let (above, below) = (app.0.get_by_label("Pause").rect(), app.0.get_by_label("Approve and continue").rect());
    let words = app.0.get_by_label_contains("The agent has taken").rect();
    assert!(above.bottom() + 4.0 <= below.top().min(words.top()), "{above:?} {below:?} {words:?}");
    // the next step waits, and looking does not
    let (tool, args) = place(size);
    let held = start(&c, tool, args.clone());
    until_waiting(&mut app, 1);
    assert_eq!(points(&app), first);
    assert!(!call(&mut app, &c, "get_state", json!({})).refused);
    app.press("Approve and continue");
    assert!(!finish(&mut app, held).refused);
    assert_eq!(points(&app), first + 1);

    // the rest of the second round, then all of it taken back
    for i in 1..size {
        steps(&mut app, &c, &[place(size + i)]);
    }
    let held = start(&c, tool, args.clone());
    until_waiting(&mut app, 1);
    app.press("Undo this round");
    let r = finish(&mut app, held);
    assert!(r.refused && r.text == format!("The user undid your last {size} steps. Call get_state to see the figure as it is now."), "{}", r.text);
    assert_eq!(points(&app), first, "the first round stays");

    // paused, the next step waits until the person lets it go
    app.press("Pause");
    assert!(app.has("Paused. The agent's next step waits until you resume."));
    let held = start(&c, tool, args);
    until_waiting(&mut app, 1);
    assert_eq!(points(&app), first);
    app.shot("mcp-paused");
    app.press("Resume");
    assert!(!finish(&mut app, held).refused);
    // Automatic: no round is counted any more
    app.press("Automatic");
    for i in 0..size + 2 {
        steps(&mut app, &c, &[place(i)]);
    }
    assert!(!app.has("is waiting for you"));
}

/// R1 of the 2026-12-23 review: with the agent gone there was no round to hold its steps, so they all ran.
#[test]
fn what_an_agent_still_waits_for_is_not_done_once_it_is_disconnected() {
    let (mut app, c, _own, _f) = calibrated("gone");
    let was = points(&app);
    app.press("Pause");
    let place = |i: usize| start(&c, "place_points", json!({ "series": 1, "points": [{ "x": 200 + 40 * i, "y": 400 }] }));
    let first = place(1);
    until_waiting(&mut app, 1);
    let behind = place(2);
    until_waiting(&mut app, 2);
    app.press("Disconnect");
    assert!(finish(&mut app, first).refused);
    assert!(finish(&mut app, behind).refused);
    assert_eq!(points(&app), was);
}

#[test]
fn a_persons_own_change_is_never_undone_by_the_agent() {
    let (mut app, c, _own, _f) = calibrated("undo");
    assert!(call(&mut app, &c, "undo", json!({})).refused);
    steps(&mut app, &c, &[("place_points", json!({ "series": 1, "points": [{ "x": 300, "y": 400 }] }))]);
    app.place(&[(500.0, 300.0)]);
    assert_eq!(points(&app), 2);
    let r = call(&mut app, &c, "undo", json!({}));
    assert!(r.refused, "{}", r.text);
    assert_eq!(points(&app), 2);
    // and the person's own Undo takes the agent's step like any other
    app.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    app.0.run_steps(3);
    app.0.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    app.0.run_steps(3);
    assert_eq!(points(&app), 0);
}

/// How much of the agents' magenta lies near a place on the screen.
fn magenta(app: &mut App, at: Pos2) -> usize {
    let img = app.0.render().unwrap();
    let k = img.width() as f32 / 1440.0;
    let near = |x: u32, y: u32| (egui::pos2(x as f32 / k, y as f32 / k) - at).length() < 30.0;
    img.enumerate_pixels().filter(|(x, y, p)| p[0] > 220 && p[1] < 60 && p[2] > 160 && near(*x, *y)).count()
}

#[test]
fn what_the_agent_points_at_shows_numbered_until_the_person_takes_it_down() {
    let (mut app, c, _own, _f) = connected("marks", &[("samples/bar-tensile-strength.png", "bars.png")], &[]);
    steps(&mut app, &c, &[("open_figure", json!({ "path": "bars.png" })), ("capture_figure", json!({}))]);
    let (w, h) = app.w().image.as_ref().map(|i| (i.width, i.height)).unwrap();
    let spot = (w as f64 / 2.0).round() as i64;
    let spot = (spot, (h as f64 / 2.0).round() as i64);
    let middle = (spot.0 as f64, spot.1 as f64);
    let at = app.screen(middle.0, middle.1);
    if !driver::draws(&mut app.0) {
        return;
    }
    assert_eq!(magenta(&mut app, at), 0);
    let off = call(&mut app, &c, "point_out", json!({ "marks": [{ "at": { "x": w + 5, "y": 5 }, "say": "off the edge" }] }));
    assert_eq!((off.refused, off.text), (true, format!("Mark 1 is outside the figure (x 0 to {w}, y 0 to {h}); nothing is shown.")));
    assert_eq!(magenta(&mut app, at), 0);

    let two = json!({ "marks": [{ "at": { "x": spot.0, "y": spot.1 }, "say": "the middle of the figure" }, { "region": { "x": 10, "y": 10, "width": 60, "height": 40 }, "say": "the top-left corner" }] });
    let shown = steps(&mut app, &c, &[("point_out", two.clone())]).remove(0);
    assert!(shown.contains(&format!("1. at pixel ({}, {}): \"the middle of the figure\"", spot.0, spot.1)), "{shown}");
    assert!(app.has("The agent is pointing at 2 things on the figure. 1. the middle of the figure \u{b7} 2. the top-left corner"));
    app.shot("mcp-marks");
    assert!(magenta(&mut app, at) > 20);

    // a zoom leaves them up, on their pixel
    app.0.hover_at(at + vec2(-120.0, -90.0));
    app.0.step();
    app.0.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 60.0), modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
    app.0.run_steps(12);
    let moved = app.screen(middle.0, middle.1);
    assert!((moved - at).length() > 3.0, "it zoomed");
    assert!(app.has("The agent is pointing at 2 things"));
    assert!(magenta(&mut app, moved) > 20);
    assert!(call(&mut app, &c, "get_state", json!({})).text.contains("Your marks on the figure: 2, up."));

    // the agent sees them too, and can look without them
    let view = |marks: bool| json!({ "region": { "x": spot.0 - 40, "y": spot.1 - 40, "width": 80, "height": 80 }, "zoom": 4, "marks": marks });
    let ink = |t: Told, name: &str| {
        let p = image::load_from_memory(&t.picture.unwrap()).unwrap().to_rgb8();
        p.save(repo().join(format!("target/screenshots/{name}.png"))).unwrap();
        p.pixels().filter(|p| p[0] > 220 && p[1] < 60 && p[2] > 160).count()
    };
    assert!(ink(call(&mut app, &c, "view_figure", view(true)), "mcp-view-with-marks") > 5);
    assert_eq!(ink(call(&mut app, &c, "view_figure", view(false)), "mcp-view-without"), 0);

    app.0.key_press(Key::Escape);
    app.0.run_steps(3);
    assert!(!app.has("The agent is pointing at"));
    let at = app.screen(middle.0, middle.1);
    if !driver::draws(&mut app.0) {
        return;
    }
    assert_eq!(magenta(&mut app, at), 0);
    assert!(call(&mut app, &c, "get_state", json!({})).text.contains("Your marks on the figure: taken down by the person."));
    // a new call replaces; hidden marks of PlotTracer's own leave the agent's
    steps(&mut app, &c, &[("point_out", two), ("point_out", json!({ "marks": [{ "at": { "x": spot.0, "y": spot.1 }, "say": "only this one" }] }))]);
    assert!(app.has("The agent is pointing at 1 thing on the figure. 1. only this one"));
}

#[test]
fn a_tool_the_card_greys_is_refused_in_the_cards_words() {
    let (mut app, c, _own, _f) = connected("greyed", &[("samples/polar-diffusion-rate.png", "polar.png")], &[]);
    steps(&mut app, &c, &[("open_figure", json!({ "path": "polar.png" })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "polar" }))]);
    let r = call(&mut app, &c, "detect_axes", json!({}));
    assert_eq!((r.refused, r.text.as_str()), (true, "Reads the axes of an XY, contour, heatmap, histogram, bar-family or spider figure and the outline of a pie; this graph type is calibrated by hand. Ask the user to calibrate it."));
    assert!(app.w().session.get_placed_points().0.is_empty());
}

#[test]
fn a_line_chart_greys_the_curve_tools_in_the_cards_words() {
    let (mut app, c, _own, _f) = connected("line", &[("samples/categorical-fiber-modulus.png", "line.png")], &[]);
    steps(&mut app, &c, &[("open_figure", json!({ "path": "line.png" })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "categorical" })), ("detect_axes", json!({}))]);
    assert!(app.has("press Calibrate"));
    app.press("Calibrate");
    let lines_only = "Only where lines are the record (XY, Contour).";
    let reason = "A line over categories is one value at each name, not a curve. Auto-extract all series reads the lines there; or place points by hand.";
    for (tool, args, why) in [("find_lines", json!({ "colour": "#000000" }), lines_only), ("colour_trace", json!({ "colour": "#000000" }), reason)] {
        let r = call(&mut app, &c, tool, args);
        assert_eq!((r.refused, r.text.as_str()), (true, why), "{tool}");
    }
    let state = call(&mut app, &c, "get_state", json!({})).text;
    let says = format!("whose card offers Auto-extract all series, Place points, and grays Find lines (\"{lines_only}\"), Color trace (\"{reason}\")");
    assert!(state.contains(&says), "{state}");
}

#[test]
fn a_fit_a_geometry_and_a_measurement_land_in_the_cards_as_the_agent_is_told() {
    let (mut app, c, _own, _f) = calibrated("analysis");
    app.press("Automatic");
    let state = call(&mut app, &c, "get_state", json!({})).text;
    let tools = state.lines().find(|l| l.contains("The user's tools on screen (the left rail, top to bottom): ")).unwrap_or_else(|| panic!("{state}"));
    assert!(tools.find("Curve Fit").unwrap() < tools.find("Geometry").unwrap());
    let five = json!([{ "x": 200, "y": 500 }, { "x": 300, "y": 450 }, { "x": 400, "y": 410 }, { "x": 500, "y": 350 }, { "x": 600, "y": 300 }]);
    steps(&mut app, &c, &[("place_points", json!({ "series": 1, "points": five }))]);
    let fit = steps(&mut app, &c, &[("curve_fit", json!({ "series": 1, "model": "polynomial", "degree": 1 }))]).remove(0);
    let equation = fit.lines().nth(1).unwrap().to_string();
    assert!(app.has(&equation), "{equation} is on the card");
    assert!(call(&mut app, &c, "get_state", json!({})).text.contains(&format!("curve fit {equation}")));
    let geo = steps(&mut app, &c, &[("geometry", json!({ "series": 1 }))]).remove(0);
    for l in geo.lines().skip(1) {
        assert!(app.has(l), "{l} is on the card");
    }
    let d = steps(&mut app, &c, &[("measure", json!({ "kind": "distance", "points": [{ "x": 100, "y": 100 }, { "x": 400, "y": 100 }] }))]).remove(0);
    assert!(d.starts_with("Measured a distance: 300"), "{d}");
    let s = steps(&mut app, &c, &[("set_scale", json!({ "from": { "x": 100, "y": 100 }, "to": { "x": 400, "y": 100 }, "distance": 30, "unit": "mm" }))]).remove(0);
    assert_eq!(s, "Scale set: 1 px = 0.1 mm. Distances and areas now read in it, those already measured included.");
    app.shot("mcp-analysis");
    let st = call(&mut app, &c, "get_state", json!({})).text;
    assert!(st.contains("Measurements (1, newest first, as the Measurements card lists them):\n  - distance: 30"), "{st}");
    let area = call(&mut app, &c, "measure", json!({ "kind": "area", "points": [{ "x": 1, "y": 1 }, { "x": 5, "y": 5 }] }));
    assert_eq!((area.refused, area.text.as_str()), (true, "Place at least 3 points to close an area."));
    let v = values(&call(&mut app, &c, "list_points", json!({ "series": 1 })).text);
    let there = app.reads(200.0, 500.0);
    close(v[0].0, there[0], 0.01 * there[0].abs().max(1.0));
}

fn over_a_drawing(name: &str, file: &str) -> (App, Client, Folder, Folder) {
    let at = format!("fixtures/engine/vector/{file}");
    let (mut app, c, own, folder) = connected(name, &[(&at, file)], &[]);
    steps(&mut app, &c, &[("open_figure", json!({ "path": file })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "xy" })), ("detect_axes", json!({}))]);
    assert!(app.has("press Calibrate"));
    app.press("Calibrate");
    (app, c, own, folder)
}

#[test]
fn a_drawn_scatter_is_read_from_its_drawing() {
    let (mut app, c, _own, _f) = over_a_drawing("scatter", "markers-scatter.pdf");
    assert!(call(&mut app, &c, "get_state", json!({})).text.contains("The calibration card says: \"Drawn as vectors in the PDF"));
    let traced = steps(&mut app, &c, &[("colour_trace", json!({ "colour": "#d62728", "shape": "scatter" }))]).remove(0);
    assert_eq!(traced, "Read from the figure\u{2019}s drawing: placed 26 points (one per marker).");
}

#[test]
fn a_drawn_line_chart_is_read_from_its_drawing() {
    let (mut app, c, _own, _f) = over_a_drawing("drawn-lines", "lines-legend-colour.pdf");
    let said = steps(&mut app, &c, &[("detect_legend", json!({})), ("auto_extract", json!({}))]).remove(1);
    assert_eq!(said, "Control: 1 line, 80 points\nTreated: 1 line, 80 points\nUndo takes the whole read back.");
    let state = call(&mut app, &c, "get_state", json!({})).text;
    assert!(state.contains("[1] \"Control\" - 80 points") && state.contains("[2] \"Treated\" - 80 points"), "{state}");
}

#[test]
fn an_agent_keeps_only_the_markers_of_a_line_drawn_through_them() {
    let (mut app, c, _own, _f) = over_a_drawing("smoothed", "lines-smoothed.pdf");
    let none = call(&mut app, &c, "check_extraction", json!({}));
    assert!(none.text.contains("Record some points first"), "{}", none.text);
    let not_yet = call(&mut app, &c, "keep_markers", json!({ "series": 1 }));
    assert!(not_yet.refused, "{}", not_yet.text);
    let said = steps(&mut app, &c, &[("find_lines", json!({ "colour": "#000000" })), ("keep_markers", json!({ "series": 1 }))]);
    assert!(said[0].contains("markers at (") && said[0].contains("has 6 markers drawn on it"), "{}", said[0]);
    assert_eq!(said[1], "Kept only the 6 markers of series [1] \"Series 1\" (now 6 points).");
    let checked = call(&mut app, &c, "check_extraction", json!({}));
    assert!(checked.text.starts_with("Checked against the figure: "), "{}", checked.text);
    let again = call(&mut app, &c, "keep_markers", json!({ "series": 1 }));
    assert!(again.refused && again.text.starts_with("No markers are listed on "), "{}", again.text);
    assert_eq!(points(&app), 6);
    call(&mut app, &c, "undo", json!({}));
    assert_eq!(points(&app), 101);
}

#[test]
fn a_region_is_filled_onto_its_curve_and_one_undo_takes_it_back() {
    let t = truth("xy-stress-strain");
    let (mut app, c, _own, _f) = connected("fill", &[("samples/xy-stress-strain.png", "stress.png")], &[]);
    steps(&mut app, &c, &[("open_figure", json!({ "path": "stress.png" })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "xy" })), ("detect_axes", json!({}))]);
    app.press("Calibrate");
    let k = &t["calibration"]["anchors"];
    let n = |a: &str, f: &str| k[a][f].as_f64().unwrap();
    let curve: Vec<(f64, f64)> = t["series"][0]["points"].as_array().unwrap().iter().map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap())).collect();
    let on = curve[curve.len() / 3];
    let x = n("x1", "px") + (on.0 - n("x1", "value")) / (n("x2", "value") - n("x1", "value")) * (n("x2", "px") - n("x1", "px"));
    let y = n("x1", "py") + on.1 / n("y2", "value") * (n("y2", "py") - n("x1", "py"));
    let filled = steps(&mut app, &c, &[("fill_region", json!({ "series": 1, "at": { "x": x.round(), "y": y.round() } }))]).remove(0);
    assert!(filled.starts_with("Filled the region at pixel (") && filled.contains(" points, read as a curve.\nInto series [1]"), "{filled}");
    let v = values(&call(&mut app, &c, "list_points", json!({ "series": 1, "count": 5000 })).text);
    let truth_at = |x: f64| {
        let i = curve.iter().position(|q| q.0 >= x).unwrap_or(curve.len() - 1).max(1);
        let (a, b) = (curve[i - 1], curve[i]);
        a.1 + (x - a.0) / (b.0 - a.0) * (b.1 - a.1)
    };
    // only the frame the curve ends in, at its right, is off it
    let off = v.iter().filter(|p| (p.1 - truth_at(p.0)).abs() >= 0.02 * n("y2", "value")).inspect(|p| assert!(p.0 > 14.95, "{p:?}")).count();
    assert!(v.len() - off > 400);
    assert!(call(&mut app, &c, "undo", json!({})).text.contains("Undid your last step: Filled a region"));
    assert!(call(&mut app, &c, "list_points", json!({ "series": 1 })).text.contains("no points"));
}

#[test]
fn an_axis_detection_that_finds_less_than_all_names_what_is_left_to_the_person() {
    let (mut app, c, _own, folder) = connected("partly", &[], &[]);
    // the numbers beside its value axis wiped out
    let mut figure = image::open(repo().join("samples/bar-stacked-cost.png")).unwrap().to_rgba8();
    let axis = truth("bar-stacked-cost")["calibration"]["anchors"]["p1"]["px"].as_f64().unwrap() as u32;
    let height = figure.height();
    (0..axis - 8).flat_map(|x| (0..height).map(move |y| (x, y))).for_each(|(x, y)| figure.put_pixel(x, y, image::Rgba([255; 4])));
    figure.save(folder.0.join("stacked.png")).unwrap();
    let said = steps(&mut app, &c, &[("open_figure", json!({ "path": "stacked.png" })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "stacked" })), ("detect_axes", json!({}))]).remove(3);
    assert!(said.contains("placed: Cat 1 at pixel"), "{said}");
    assert!(said.contains("Not placed: P1, P2. Detection could not fix them, and no tool places a calibration point: ask the user to place them and press Calibrate."), "{said}");
    assert!(app.w().session.get_placed_points().0.len() == 2);

    // a blank picture: nothing at all
    let (mut app, c, _own, folder) = connected("nothing", &[], &[]);
    image::RgbaImage::from_pixel(400, 300, image::Rgba([255; 4])).save(folder.0.join("blank.png")).unwrap();
    steps(&mut app, &c, &[("open_figure", json!({ "path": "blank.png" })), ("capture_figure", json!({})), ("set_graph_type", json!({ "type": "xy" }))]);
    let r = call(&mut app, &c, "detect_axes", json!({}));
    let none = "No calibration points could be fixed on this figure - place them by hand: click a point\u{2019}s chip, then the figure. If the figure is not of type XY, pick its own under Graph type in the top bar.";
    let next = "No tool places a calibration point: ask the user to calibrate the figure by hand, then call get_state.";
    assert!(r.refused && r.text.starts_with(&format!("The card says: \"{none}\"")) && r.text.ends_with(next), "{}", r.text);
    assert!(app.has("No calibration points could be fixed on this figure"));
    assert!(!call(&mut app, &c, "get_state", json!({})).text.contains("Placed so far"));
}

#[test]
fn a_document_opens_at_the_page_the_agent_asks_for() {
    let (mut app, c, _own, _f) = connected("pages", &[("samples/multipage-figures.pdf", "paper.pdf")], &[]);
    let said = steps(&mut app, &c, &[("open_figure", json!({ "path": "paper.pdf", "page": 2 }))]).remove(0);
    assert!(said.contains("Opened paper.pdf, page 2 of 3 ("), "{said}");
    assert!(app.has("Page 2 / 3"));
    let r = call(&mut app, &c, "open_figure", json!({ "path": "paper.pdf", "page": 9 }));
    assert!(r.refused && r.text.contains("has no page 9; it has 3"), "{}", r.text);
}

#[test]
fn guide_points_laid_by_an_agent_draw_the_curve_and_a_drawing_answers_find_lines() {
    let t = truth("xy-multiseries-modulus");
    let (mut app, c, _own, _f) = calibrated("guides");
    app.press("Automatic");
    let k = &t["calibration"]["anchors"];
    let n = |a: &str, f: &str| k[a][f].as_f64().unwrap();
    let blend = t["series"].as_array().unwrap().iter().find(|s| s["name"] == "Blend C").unwrap();
    let points: Vec<Value> = blend["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let (x, y) = (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
            json!({ "x": n("x1", "px") + (x - n("x1", "value")) * (n("x2", "px") - n("x1", "px")) / (n("x2", "value") - n("x1", "value")), "y": n("y1", "py") + (y - n("y1", "value")) * (n("y2", "py") - n("y1", "py")) / (n("y2", "value") - n("y1", "value")) })
        })
        .collect();
    let said = steps(&mut app, &c, &[("add_series", json!({ "name": "Blend C" })), ("place_guide_points", json!({ "series": "Blend C", "points": points }))]);
    assert!(said[1].starts_with("Laid 9 guide points in series [2] \"Blend C\" (now ") && said[1].contains("PlotTracer drew the curve through them"), "{}", said[1]);

    let (mut app, c, _own, _f) = over_a_drawing("cross", "lines-cross.pdf");
    let said = steps(&mut app, &c, &[("find_lines", json!({ "colour": "#000000" }))]).remove(0);
    assert!(said.contains("The Find lines card says: \"Read from the figure\u{2019}s drawing: 3 lines found, 0 gaps bridged"), "{said}");
}
