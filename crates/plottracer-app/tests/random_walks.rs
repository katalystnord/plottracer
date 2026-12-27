//! The window used by somebody without a plan: clicks, drags, keys and typing by chance, over figures of every type.
//! Nothing may end the program, undoing everything has to give the document as it was opened, doing it all again the
//! document as it was left, and what is saved has to open the same. `BREAK_SEED`, `BREAK_SECONDS` and `BREAK_ONE=1`
//! run other walks, longer ones, or one alone.

mod broken;
mod driver;

use broken::*;
use egui::accesskit::Role;
use egui::{pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::{by, NodeT, Queryable};
use egui_kittest::Harness;
use plottracer_app::app::PlotTracerApp;
use plottracer_app::workspace::Workspace;
use plottracer_engine::base64::bytes_to_base64;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

type Window = Harness<'static, PlotTracerApp>;

/// These start another document or leave the program: a walk stays in the one it is in.
const LEAVES: [&str; 9] = ["Open", "Help", "Capture", "Example", "Challenge", "Start", "Play", "manual", "agents"];

fn folder(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("walks").join(name);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn starts() -> Vec<Value> {
    let all: Value = serde_json::from_slice(&std::fs::read(repo().join("golden/data/engine_project_file.json")).unwrap()).unwrap();
    let url = format!("data:image/png;base64,{}", bytes_to_base64(&std::fs::read(repo().join("samples/errorbar-tensile-cure.png")).unwrap()));
    let mut out: Vec<Value> = Vec::new();
    for c in all["cases"].as_array().unwrap().iter().filter(|c| c["fn"] == "serializeProject") {
        let mut p = c["input"][0].clone();
        p["image"]["dataURL"] = json!(url);
        // Only a file made by hand has points on no spoke. They are left out when it opens, as in the web app, and the
        // series then stays without spokes: what is placed in it is left out the next time.
        if p["plotData"]["axesColl"][0]["type"] == "SpiderAxes" {
            for d in p["plotData"]["datasetColl"].as_array_mut().into_iter().flatten().filter(|d| d["groupNames"].is_null()) {
                d["data"] = json!([]);
            }
        }
        out.push(p);
    }
    out
}

fn window() -> Window {
    let mut h = Harness::builder().with_size(vec2(1440.0, 940.0)).wgpu_setup(driver::gpu()).build_eframe(|cc| PlotTracerApp::new(cc));
    // no dialog is ever shown: every one is closed without an answer
    h.state_mut().dialogs.answer_with(None);
    h.state_mut().agents.port = Some(0);
    h.run_steps(2);
    h
}

/// All of the document that undo brings back.
#[derive(PartialEq)]
struct State {
    session: plottracer_engine::calibration_session::SessionSnapshot,
    config: String,
    measures: plottracer_app::measures::Measures,
    provenance: plottracer_engine::project_file::Provenance,
    picture: usize,
}

fn state(w: &Workspace) -> State {
    State {
        session: w.session.capture_state(),
        config: w.config_id.clone(),
        measures: w.measures.clone(),
        provenance: w.provenance.clone(),
        picture: w.image.as_ref().map_or(0, |i| std::sync::Arc::as_ptr(i) as usize),
    }
}

/// Where two states part.
fn parted(a: &State, b: &State) -> String {
    if a.config != b.config {
        return format!("type {} and {}", a.config, b.config);
    }
    if a.picture != b.picture {
        return "another picture".into();
    }
    let (x, y) = if a.session != b.session { (format!("{:#?}", a.session), format!("{:#?}", b.session)) } else { (format!("{:#?} {:#?}", a.measures, a.provenance), format!("{:#?} {:#?}", b.measures, b.provenance)) };
    let at = x.lines().zip(y.lines()).position(|(p, q)| p != q).unwrap_or(0);
    let some = |t: &str| t.lines().skip(at.saturating_sub(6)).take(10).collect::<Vec<_>>().join("\n");
    format!("line {at}\n{}\n--- and ---\n{}", some(&x), some(&y))
}

fn press(h: &mut Window, at: Pos2, button: PointerButton, times: usize, modifiers: Modifiers) {
    h.event(Event::PointerMoved(at));
    h.step();
    for _ in 0..times {
        for pressed in [true, false] {
            h.event(Event::PointerButton { pos: at, button, pressed, modifiers });
            h.step();
        }
    }
    h.step();
}

fn modifiers(c: &mut Chance) -> Modifiers {
    match c.below(12) {
        0 => Modifiers::SHIFT,
        1 => Modifiers::COMMAND,
        2 => Modifiers::ALT,
        _ => Modifiers::NONE,
    }
}

/// One thing somebody does, and what it was.
fn act(h: &mut Window, c: &mut Chance) -> String {
    let anywhere = |c: &mut Chance| pos2(c.below(1440) as f32, c.below(940) as f32);
    let figure = |h: &Window, c: &mut Chance| {
        let i = h.state().w.image.as_ref().map_or((900, 600), |i| (i.width, i.height));
        // somewhere on it, and now and then a little beside it
        let at = |n: usize, c: &mut Chance| c.part() * n as f64 * 1.1 - n as f64 * 0.05;
        let (x, y) = (at(i.0, c), at(i.1, c));
        let (sx, sy) = plottracer_engine::canvas_view::image_to_screen(h.state().w.view, x, y);
        h.state().canvas_origin() + vec2(sx as f32, sy as f32)
    };
    match c.below(20) {
        0..=6 => {
            let roles = [Role::Button, Role::CheckBox, Role::RadioButton, Role::TextInput, Role::ComboBox, Role::Slider, Role::SpinButton, Role::Label];
            let found: Vec<(String, Pos2)> = h
                .query_all(by().predicate(move |n| roles.contains(&n.role()) && !n.is_disabled()))
                .map(|n| (format!("{:?} {}", n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()), n.rect().center()))
                .filter(|(l, p)| p.x > 0.0 && p.x < 1440.0 && p.y > 0.0 && p.y < 940.0 && !LEAVES.iter().any(|w| l.contains(w)))
                .collect();
            if found.is_empty() {
                return "nothing to press".into();
            }
            let (label, at) = c.of(&found).clone();
            let (times, m) = (if c.below(8) == 0 { 2 } else { 1 }, modifiers(c));
            press(h, at, PointerButton::Primary, times, m);
            format!("press {label:?} x{times}")
        }
        7..=10 => {
            let at = figure(h, c);
            let (b, m) = (if c.below(8) == 0 { PointerButton::Secondary } else { PointerButton::Primary }, modifiers(c));
            press(h, at, b, 1 + usize::from(c.below(10) == 0), m);
            format!("click the figure at {at:?} {b:?}")
        }
        11..=13 => {
            let from = if c.below(4) == 0 { anywhere(c) } else { figure(h, c) };
            let to = figure(h, c);
            let m = modifiers(c);
            h.event(Event::PointerMoved(from));
            h.step();
            h.event(Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: m });
            h.step();
            for t in [0.4, 1.0] {
                h.event(Event::PointerMoved(from + (to - from) * t));
                h.step();
            }
            // a key in the middle of a drag
            if c.below(8) == 0 {
                h.key_press(*c.of(&[Key::Escape, Key::Delete, Key::Z]));
                h.step();
            }
            h.event(Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: m });
            h.run_steps(2);
            format!("drag {from:?} to {to:?}")
        }
        14 | 15 => {
            let k = *c.of(&[Key::Escape, Key::Enter, Key::Delete, Key::Backspace, Key::ArrowLeft, Key::ArrowUp, Key::Tab, Key::Q, Key::W, Key::H, Key::Num0, Key::Num1, Key::Num3, Key::Num5, Key::Num7, Key::Num8]);
            let m = modifiers(c);
            h.key_press_modifiers(m, k);
            h.run_steps(2);
            format!("key {k:?} {m:?}")
        }
        16 | 17 => {
            let t = *c.of(&["1", "0", "-3", "1e5", "1e999", "nan", "abc", "2024/01/02", "12,5", "", " ", "\u{202e}\u{1f600}x", "10^3", "99999999999999999999999", "1e-320", "0,0"]);
            h.key_press_modifiers(Modifiers::COMMAND, Key::A);
            h.step();
            h.event(Event::Text(t.into()));
            h.step();
            if c.below(3) > 0 {
                h.key_press(Key::Enter);
            }
            h.run_steps(2);
            format!("type {t:?}")
        }
        18 => {
            let k = *c.of(&[Key::Z, Key::Z, Key::Y]);
            h.key_press_modifiers(Modifiers::COMMAND, k);
            h.run_steps(2);
            format!("Ctrl+{k:?}")
        }
        _ => {
            let at = anywhere(c);
            h.event(Event::PointerMoved(at));
            h.event(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, c.part() as f32 * 400.0 - 200.0), modifiers: modifiers(c), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
            h.run_steps(2);
            "wheel".into()
        }
    }
}

/// Put down whatever is being asked, so that the document stands still.
fn put_down(h: &mut Window) {
    let w = &mut h.state_mut().w;
    w.answer(false);
    w.documents.wanted = None;
    for _ in 0..3 {
        h.key_press(Key::Escape);
        h.step();
    }
    let start = std::time::Instant::now();
    while (h.state().w.extraction.busy() || h.state().errand.is_out()) && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(3));
        h.step();
    }
    h.run_steps(2);
}

/// Points of a spider plot on no spoke: opening the saved project would drop them.
fn loose(w: &Workspace) -> usize {
    if w.config_id != "spider" {
        return 0;
    }
    let one = |d: &plottracer_core::model::dataset::Dataset| {
        let owned: std::collections::HashSet<i64> = d.tuples_snapshot().iter().flatten().flat_map(|t| t.iter().flatten().copied()).collect();
        d.get_count() - owned.len()
    };
    w.session.all_series().iter().map(|d| one(d)).sum()
}

fn walk(starts: &[Value], seed: u64, log: &mut Vec<String>) -> Result<(), String> {
    let mut c = Chance::new(seed);
    let start = c.below(starts.len());
    log.push(format!("start {start}"));
    let at = folder("start").join(format!("{seed}.json"));
    std::fs::write(&at, starts[start].to_string()).unwrap();
    let mut h = window();
    h.state_mut().open_path(&at);
    let _ = std::fs::remove_file(&at);
    if h.state().w.image.is_none() {
        return Ok(());
    }
    h.run_steps(3);
    let before = state(&h.state().w);
    let opened = h.state().w.image_name.clone();
    for _ in 0..70 {
        let was = loose(&h.state().w);
        let did = act(&mut h, &mut c);
        log.push(did);
        if loose(&h.state().w) > was {
            return Err("a point that belongs to no spoke, which opening the project drops".into());
        }
    }
    put_down(&mut h);
    // another picture was opened, or this one closed
    if h.state().w.image.is_none() || h.state().w.image_name != opened || h.state().w.challenge.by_hand() {
        return Ok(());
    }
    let left = document(h.state());
    let end = state(&h.state().w);
    let w = &mut h.state_mut().w;
    let mut n = 0;
    while w.can_undo() {
        w.undo();
        n += 1;
        if n > 10_000 {
            return Err("undo never ends".into());
        }
    }
    let first = state(w);
    if n > 0 && first != before {
        return Err(format!("undoing all of it is not the start: {}", parted(&before, &first)));
    }
    while w.can_redo() {
        w.redo();
    }
    h.run_steps(2);
    let again = document(h.state());
    // a redo that was open when the walk ended goes further than the walk did
    if !log.iter().rev().take(70).any(|l| l.contains("Ctrl+Z") || l.contains("Undo")) {
        if let Some(d) = difference(&left, &again) {
            return Err(format!("undone and redone it is another document: {d}\n{}", parted(&end, &state(&h.state().w))));
        }
    }
    let Some(saved) = again.as_ref() else { return Ok(()) };
    let at = folder("saved").join(format!("{seed}.zip"));
    std::fs::write(&at, h.state().w.project_to_save().unwrap().bytes().unwrap()).unwrap();
    let mut second = window();
    second.state_mut().open_path(&at);
    if let Some(e) = &second.state().w.error {
        return Err(format!("what it saved does not open: {e}"));
    }
    second.run_steps(3);
    let _ = std::fs::remove_file(&at);
    difference(&Some(saved.clone()), &document(second.state())).map_or(Ok(()), |d| Err(format!("saved and opened again it is another document: {d}")))
}

fn go(starts: &[Value], seed: u64) -> Result<(), String> {
    let mut log = Vec::new();
    let r = survives("the walk", Duration::from_secs(120), || walk(starts, seed, &mut log)).and_then(|r| r);
    r.map_err(|why| format!("seed {seed}: {}\n  {}", why.chars().take(1800).collect::<String>(), log.join("\n  ")))
}

#[test]
fn walks_by_chance_break_nothing() {
    let starts = starts();
    let mut wrong = std::collections::BTreeMap::<String, String>::new();
    let mut walked = 0;
    for seed in seeds(40) {
        walked += 1;
        if let Err(e) = go(&starts, seed) {
            let key: String = e.split_once(": ").unwrap().1.chars().filter(|c| !c.is_ascii_digit()).take(160).collect();
            wrong.entry(key).or_insert(e);
        }
    }
    eprintln!("{walked} walks");
    assert!(wrong.is_empty(), "{} kinds\n{}", wrong.len(), wrong.values().cloned().collect::<Vec<_>>().join("\n\n====\n"));
}

/// 87: a series without a bar plot's columns, in its table (`index out of bounds`).
/// 261: two graphs on one figure, which the walks compared wrongly.
/// 139: Close pressed on a figure without a name: another document, and its undo does not lead back.
#[test]
fn walks_that_once_broke_it() {
    let starts = starts();
    for seed in [87, 261, 139] {
        go(&starts, seed).unwrap_or_else(|e| panic!("{e}"));
    }
}
