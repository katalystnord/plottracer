//! The window's half of the agent server (`useAgentBridge.ts`, and its host in `Workspace.tsx`): the calls that came
//! in, answered between frames; what the connected agent has done, is waiting for and points at.
//!
//! Looking goes straight through, so an agent whose step is held for approval can still look. Everything else is done
//! one at a time, in the order it came: a second step must not start on a figure the first is still changing.

use crate::app::PlotTracerApp;
use crate::documents::{read_bytes, Arrived, Door};
use crate::mcp::args::{as_text, Args};
use crate::mcp::folder::{self, Allowed, Figure};
use crate::mcp::marks::{self, Latch, MarksHeld};
use crate::mcp::picture::Pen;
use crate::mcp::reply::{made, refuse, settled, text, when, Content, Reply, Stage};
use crate::mcp::rounds::{is_step, Mode, Rounds, STILL_WAITING};
use crate::mcp::server::{read_or_create_token, Client, OnCall, Server, ServerSetup, Status, DEFAULT_PORT, QUIET};
use crate::mcp::state::{describe_state, fixed, num, plan_view, NOT_CALIBRATED};
use crate::mcp::steps::StepLog;
use crate::workspace::Workspace;
use egui::Context;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use web_time::Instant;

/// How long a tool call may take: Find lines can read labels for a while.
const CALL_LIMIT: Duration = Duration::from_secs(120);
const LOOKING: [&str; 4] = ["get_state", "view_figure", "point_out", "list_points"];
const TOO_LATE: &str = "This call waited too long and was not taken. Call get_state to see where PlotTracer stands.";
/// What the marks in a picture are, so that a selection ring is not taken for a mark.
const MARKS_IN_PICTURE: &str = "Your point_out marks are the numbered magenta badges; a selected point has a teal ring.";

/// The tools an agent is offered, word for word the web app's (`rust/golden/gen/app_agent_tools.gen.ts`), and what only this app does (`only_the_web_apps`).
pub fn tools() -> &'static Value {
    static TOOLS: OnceLock<Value> = OnceLock::new();
    TOOLS.get_or_init(|| serde_json::from_str(include_str!("tools.json")).unwrap_or_default())
}

/// Leaves out what only this app offers, for the comparison with the web app's tools.
#[doc(hidden)]
pub fn only_the_web_apps(tools: &mut Vec<Value>) {
    tools.retain(|t| !["keep_markers", "add_graph", "go_to_graph", "set_shape", "mark_size_key", "find_error_bars", "check_extraction"].iter().any(|ours| t["name"] == *ours));
    for t in tools.iter_mut().filter(|t| t["name"] == "export") {
        if let Some(p) = t["inputSchema"]["properties"].as_object_mut() {
            for ours in ["x_values", "x_values_of", "x_step"] {
                p.shift_remove(ours);
            }
            p["format"] = json!({ "enum": ["csv", "tsv", "json"] });
        }
    }
}

type Answer = Result<Value, String>;

/// A tool call on its way to the window.
struct Call {
    /// The connection it came over: once that is gone, nobody asks for it any more.
    connection: u64,
    name: String,
    args: Args,
    /// For open_figure: the file, already checked and read.
    figure: Option<(Figure, Option<usize>)>,
    deadline: Instant,
    answer: Sender<Answer>,
}

struct Running {
    stage: Option<Stage>,
    answer: Sender<Answer>,
}

/// What the agent waits for the person to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    Calibrate,
    /// Its calibration points are placed, and to be checked.
    Check,
}

#[derive(Default)]
pub struct Agents {
    server: Option<Server>,
    /// Why nothing listens although it should. Kept until the switch is turned.
    error: Option<String>,
    /// The port to listen on instead of the usual one; 0 takes a free one.
    pub port: Option<u16>,
    allowed: Arc<Mutex<Allowed>>,
    calls: Option<Receiver<Call>>,
    queue: VecDeque<Call>,
    doing: Option<Running>,
    looks: Vec<Running>,
    /// One per connection, starting as Settings says.
    pub(crate) rounds: Option<(u64, Rounds)>,
    pub(crate) steps: StepLog,
    /// The connection and the document it waits on, so it ends by itself when either changes.
    waiting_on: Option<(u64, u64)>,
    marks: Option<MarksHeld>,
    latch: Latch,
    /// The figure all this was about.
    figure: u64,
    pub(crate) pen: Pen,
    /// What the last card action raised.
    pub(crate) tip: Option<String>,
    /// The settings ask for the folder picker; it is put up at the next frame.
    pub(crate) choose_folder: bool,
    /// The folder being chosen for the settings.
    folder: Option<Receiver<Option<PathBuf>>>,
}

fn on_call(calls: Sender<Call>, allowed: Arc<Mutex<Allowed>>, wake: impl Fn() + Send + Sync + 'static) -> OnCall {
    let calls = Mutex::new(calls);
    // held from reading a figure until it is open: many asked for at once would all lie in memory
    let opening = Mutex::new(());
    Arc::new(move |connection: u64, name: &str, args: Value| {
        let folder = || allowed.lock().unwrap_or_else(|e| e.into_inner()).folder.clone();
        let args = Args::new(args);
        let deadline = Instant::now() + CALL_LIMIT;
        let too_late = || "PlotTracer did not answer in time. Call get_state to see where it stands.".to_string();
        let mut figure = None;
        let mut _alone = None;
        // the folder's files are this side's: the window never reads one an agent named
        match name {
            "list_folder" => return folder::list(&folder()).map(|t| text(t).to_json()),
            "open_figure" => {
                _alone = Some(loop {
                    match opening.try_lock() {
                        Ok(g) => break g,
                        Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
                        Err(_) if Instant::now() >= deadline => return Err(too_late()),
                        Err(_) => std::thread::sleep(Duration::from_millis(20)),
                    }
                });
                let page = args.number("page").filter(|p| p.fract() == 0.0 && *p != 0.0);
                figure = Some((folder::read_figure(&folder(), args.text("path").unwrap_or(""))?, page.filter(|p| *p >= 1.0).map(|p| p as usize)));
            }
            _ => {}
        }
        let (tx, rx) = channel();
        let call = Call { connection, name: name.to_string(), args, figure, deadline, answer: tx };
        let closing = || "PlotTracer is closing, so this call was not taken.".to_string();
        calls.lock().unwrap_or_else(|e| e.into_inner()).send(call).map_err(|_| closing())?;
        wake();
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now())).map_err(|e| match e {
            RecvTimeoutError::Timeout => too_late(),
            RecvTimeoutError::Disconnected => closing(),
        })?
    })
}

impl Agents {
    pub fn status(&self) -> Status {
        match &self.server {
            Some(s) => s.status(),
            None => Status { error: self.error.clone(), ..Status::default() },
        }
    }

    pub fn client(&self) -> Option<Client> {
        self.status().client
    }

    fn connection(&self) -> Option<u64> {
        self.client().map(|c| c.connection)
    }

    /// Where an agent connects, and what to paste into it.
    pub fn config(&self) -> Option<(String, String)> {
        let s = self.server.as_ref()?;
        let url = format!("http://{}/mcp", s.address());
        let json = json!({ "mcpServers": { "plottracer": { "type": "http", "url": url, "headers": { "Authorization": format!("Bearer {}", s.token()) } } } });
        Some((url, serde_json::to_string_pretty(&json).unwrap_or_default()))
    }

    pub fn disconnect(&self) {
        if let Some(s) = &self.server {
            s.disconnect();
        }
    }

    pub fn allow_reconnect(&self) {
        if let Some(s) = &self.server {
            s.allow_reconnect();
        }
    }

    pub(crate) fn allowed(&self) -> Allowed {
        self.allowed.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    #[cfg(test)]
    pub(crate) fn allowed_mut(&mut self) -> std::sync::MutexGuard<'_, Allowed> {
        self.allowed.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn step_undone(&mut self) {
        self.steps.pop();
        if let Some((_, r)) = &mut self.rounds {
            r.step_undone();
        }
    }

    pub(crate) fn calibrated_by_agent(&self, w: &Workspace) -> bool {
        w.session.get_axes().is_some() && w.calibrated_by_agent == Some(w.session.generation())
    }

    fn marks_for(&self, w: &Workspace) -> (usize, usize, Option<u64>) {
        let (x, y) = w.image.as_ref().map_or((0, 0), |i| (i.width, i.height));
        (x, y, self.connection())
    }

    pub(crate) fn marks_held(&self, w: &Workspace) -> Option<&MarksHeld> {
        self.marks.as_ref().filter(|m| m.of == self.marks_for(w))
    }

    pub(crate) fn marks_up(&self, w: &Workspace) -> Option<&MarksHeld> {
        self.marks_held(w).filter(|m| m.up)
    }

    /// How many of the agent's steps have arrived and are not done yet.
    pub fn steps_waiting(&self) -> usize {
        self.queue.len() + usize::from(self.doing.is_some())
    }

    fn idle(&self) -> bool {
        self.queue.is_empty() && self.doing.is_none() && self.looks.is_empty()
    }
}

impl PlotTracerApp {
    /// Between frames: listen or stop as the settings say, and carry the agent's calls on.
    pub(crate) fn agents_frame(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if std::mem::take(&mut self.agents.choose_folder) {
            self.choose_agent_folder(ctx, frame);
        }
        self.follow_agent_switch(ctx);
        if let Some(rx) = &self.agents.folder {
            match rx.try_recv() {
                Ok(picked) => {
                    self.agents.folder = None;
                    if let Some(p) = picked {
                        self.change_setting("agentFolder", &json!(p.to_string_lossy()));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.agents.folder = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let a = &mut self.agents;
        let allowed = Allowed { folder: self.settings.now.agent_folder.clone(), may_save: self.settings.now.agent_may_save };
        *a.allowed.lock().unwrap_or_else(|e| e.into_inner()) = allowed;
        self.follow_connection();
        if self.agents.marks_up(&self.w).is_some() {
            if self.agents.latch.takes_down(ctx) {
                if let Some(m) = &mut self.agents.marks {
                    m.up = false;
                }
            }
        }
        self.w.canvas.agent_marks = self.agents.marks_up(&self.w).map(|m| marks::drawn(&m.marks));
        while let Some(c) = self.agents.calls.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.agents.queue.push_back(c);
        }
        // a question on screen stops everything, the agent's work too, until the person has answered it
        if self.w.confirm.is_none() {
            self.carry_agent_calls(ctx);
        }
        if !self.agents.idle() {
            // what waits for the person has its own end, which no event brings
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn follow_agent_switch(&mut self, ctx: &Context) {
        let a = &mut self.agents;
        if !self.settings.now.agents_enabled {
            if a.server.take().is_some() || a.error.take().is_some() {
                *a = Agents { port: a.port, folder: a.folder.take(), ..Agents::default() };
            }
            return;
        }
        if a.server.is_some() || a.error.is_some() {
            return;
        }
        let started = self.settings.dir.as_deref().ok_or_else(|| "This computer has no folder for PlotTracer's own files, so agents cannot connect.".to_string());
        let started = started.and_then(read_or_create_token).and_then(|token| {
            let (tx, rx) = channel();
            let wake = {
                let ctx = ctx.clone();
                move || ctx.request_repaint()
            };
            let port = a.port.or_else(|| std::env::var("PLOTTRACER_MCP_PORT").ok()?.parse().ok().filter(|p| *p != 0)).unwrap_or(DEFAULT_PORT);
            let setup = ServerSetup {
                token,
                version: crate::help::VERSION.into(),
                on_call: on_call(tx, a.allowed.clone(), wake.clone()),
                tools: tools().clone(),
                changed: Arc::new(wake),
                quiet: QUIET,
            };
            Server::start(setup, port).map(|s| (s, rx))
        });
        match started {
            Ok((s, rx)) => (a.server, a.calls) = (Some(s), Some(rx)),
            Err(why) => a.error = Some(why),
        }
    }

    /// Steps, rounds and marks are one connection's, on one figure.
    fn follow_connection(&mut self) {
        let now = self.agents.connection();
        let of = self.agents.rounds.as_ref().map(|(c, _)| *c);
        if now != of {
            self.agents.steps.clear();
            let s = &self.settings.now;
            let mode = if s.agent_start_mode == "automatic" { Mode::Automatic } else { Mode::Rounds };
            self.agents.rounds = now.map(|c| (c, Rounds::new(s.agent_round_size as usize, mode)));
        }
        if self.agents.figure != self.w.figures_opened {
            self.agents.figure = self.w.figures_opened;
            self.agents.marks = None;
            if let Some((_, r)) = &mut self.agents.rounds {
                r.new_figure();
            }
        }
    }

    fn carry_agent_calls(&mut self, ctx: &Context) {
        let (looking, mut rest): (VecDeque<Call>, VecDeque<Call>) = std::mem::take(&mut self.agents.queue).into_iter().partition(|c| LOOKING.contains(&c.name.as_str()));
        for c in looking {
            let answer = c.answer.clone();
            let stage = self.begin_call(c, ctx);
            self.agents.looks.push(Running { stage: Some(stage), answer });
        }
        let mut looks = std::mem::take(&mut self.agents.looks);
        looks.retain_mut(|r| !self.carry_on(r, ctx));
        self.agents.looks = looks;
        loop {
            if self.agents.doing.is_none() {
                let Some(c) = rest.pop_front() else { break };
                let answer = c.answer.clone();
                let stage = self.begin_call(c, ctx);
                self.agents.doing = Some(Running { stage: Some(stage), answer });
            }
            let Some(mut r) = self.agents.doing.take() else { break };
            if !self.carry_on(&mut r, ctx) {
                self.agents.doing = Some(r);
                break;
            }
        }
        self.agents.queue = rest;
    }

    /// As far as it goes now. True once it is answered.
    fn carry_on(&mut self, r: &mut Running, ctx: &Context) -> bool {
        while let Some(stage) = r.stage.take() {
            match stage {
                Stage::Done(reply) => {
                    let _ = r.answer.send(Ok(reply.to_json()));
                    // what it did is on the screen from this frame on
                    ctx.request_repaint();
                }
                Stage::Wait { mut ready, then, frames } => {
                    if !ready(self) {
                        if frames {
                            ctx.request_repaint();
                        }
                        r.stage = Some(Stage::Wait { ready, then, frames });
                        return false;
                    }
                    r.stage = Some(then(self, ctx));
                }
            }
        }
        true
    }

    fn begin_call(&mut self, c: Call, ctx: &Context) -> Stage {
        let Call { connection, name, args, figure, deadline, .. } = c;
        if self.agents.connection() != Some(connection) {
            return refuse("The user disconnected this agent before the call was taken.").into();
        }
        match name.as_str() {
            "get_state" => {
                // an Undo this round the agent has not heard about yet comes first
                let notice = self.agents.rounds.as_mut().and_then(|(_, r)| r.take_notice()).map(|n| format!("{n}\n\n")).unwrap_or_default();
                text(notice + &describe_state(&self.agent_facts())).into()
            }
            "view_figure" => self.agent_view(&args, ctx),
            "point_out" => match self.agent_marks(&args) {
                Err(why) => refuse(why).into(),
                Ok(marks) => {
                    let said = marks::point_out_result(&marks);
                    let of = self.agents.marks_for(&self.w);
                    self.agents.latch = Latch::default();
                    self.agents.marks = Some(MarksHeld { marks, up: true, of });
                    text(said).into()
                }
            },
            // the agent has been told this call failed
            "open_figure" if Instant::now() >= deadline => refuse(TOO_LATE).into(),
            "open_figure" => match figure {
                Some((f, page)) => self.agent_open(f, page),
                None => refuse("open_figure is answered through the folder chosen in Settings; call list_folder.").into(),
            },
            _ => {
                let step = is_step(&name);
                let go = move |app: &mut PlotTracerApp| {
                    // the agent has been told this call failed, so it is not taken behind its back
                    if Instant::now() >= deadline {
                        return refuse(TOO_LATE).into();
                    }
                    app.agent_do(&name, args).unwrap_or_else(|| {
                        let names: Vec<String> = tools().as_array().into_iter().flatten().map(|t| as_text(t.get("name"))).collect();
                        refuse(format!("PlotTracer has no tool \"{name}\". Its tools are: {}.", names.join(", "))).into()
                    })
                };
                self.through_the_gate(step, go)
            }
        }
    }

    /// A step waits its turn in the round; looking never does.
    fn through_the_gate(&mut self, is_step: bool, go: impl FnOnce(&mut PlotTracerApp) -> Stage + 'static) -> Stage {
        let calibrated = self.w.session.get_axes().is_some();
        let Some((of, r)) = self.agents.rounds.as_mut().filter(|_| is_step && calibrated) else { return go(self) };
        if let Some(notice) = r.take_notice() {
            return refuse(notice).into();
        }
        if r.before_step(Instant::now()) {
            return go(self);
        }
        let of = *of;
        let answer = std::rc::Rc::new(std::cell::RefCell::new(None));
        let put = answer.clone();
        when(
            move |app| {
                let a = match &mut app.agents.rounds {
                    Some((c, r)) if *c == of => r.held_answer(Instant::now()),
                    // the one it was held for has gone
                    _ => Some(Err(STILL_WAITING.into())),
                };
                *put.borrow_mut() = a;
                put.borrow().is_some()
            },
            move |app, _| match answer.borrow_mut().take() {
                Some(Err(why)) => refuse(why).into(),
                _ => go(app),
            },
        )
    }

    fn agent_view(&mut self, args: &Args, ctx: &Context) -> Stage {
        let Some((w, h)) = self.w.image.as_ref().map(|i| (i.width as f64, i.height as f64)) else {
            return refuse("No figure is open in PlotTracer. Ask the user to open one.").into();
        };
        let region = args.region("region");
        if args.get("region").is_some() && region.is_none() {
            return refuse("region needs x, y, width and height as numbers, with width and height above 0, in figure pixels.").into();
        }
        let zoom = args.number("zoom").filter(|z| *z > 0.0);
        if args.get("zoom").is_some() && zoom.is_none() {
            return refuse("zoom has to be a number above 0.").into();
        }
        let plan = match plan_view(w, h, region, zoom) {
            Ok(p) => p,
            Err(why) => return refuse(why).into(),
        };
        if args.get("marks").is_some_and(|m| !m.is_boolean()) {
            return refuse("marks has to be true or false.").into();
        }
        let with_marks = args.get("marks") != Some(&Value::Bool(false));
        const NOT_DRAWN: &str = "PlotTracer could not draw the figure just now. Call get_state, then try again.";
        let Some(rx) = self.agent_picture(ctx, &plan, with_marks) else { return refuse(NOT_DRAWN).into() };
        made(rx, move |_, png| {
            let Some(png) = png.flatten() else { return refuse(NOT_DRAWN).into() };
            let s = fixed(plan.scale, 3);
            let t = format!(
                "Figure pixels x {} to {}, y {} to {}, at zoom {s} (one figure pixel is {s} picture {}; picture {} \u{d7} {}).{}{}",
                num(plan.x),
                num(plan.x + plan.width),
                num(plan.y),
                num(plan.y + plan.height),
                if s == "1" { "pixel" } else { "pixels" },
                plan.out_width,
                plan.out_height,
                plan.note.as_ref().map(|n| format!(" {n}")).unwrap_or_default(),
                if with_marks { format!(" {MARKS_IN_PICTURE}") } else { " Without PlotTracer's marks.".into() }
            );
            Reply { content: vec![Content::Picture(png), Content::Text(t)], refused: false }.into()
        })
    }

    /// Open a figure. An agent never discards the person's work: where they would be asked, it is refused.
    fn agent_open(&mut self, f: Figure, page: Option<usize>) -> Stage {
        const UNSAVED: &str = "This figure's work is not saved or exported yet, and opening another figure would discard it. Export it with save_as (Settings \u{25b8} Agents \u{25b8} Agents may save into the folder), or ask the user to save or export it.";
        if self.w.is_dirty() {
            return refuse(UNSAVED).into();
        }
        let name = f.name.clone();
        when(
            |app| !app.errand.is_out(),
            move |app, ctx| {
                if app.w.is_dirty() {
                    return refuse(UNSAVED).into();
                }
                let before = app.w.figures_opened;
                app.w.error = None;
                app.send_out(ctx, move || match read_bytes(f.bytes, f.name, Door::Image) {
                    // a picture alone may come in this way: a project is the person's to open
                    a @ (Arrived::Image { .. } | Arrived::Page(_) | Arrived::Refused(_)) => a,
                    _ => Arrived::Nothing,
                });
                when(|app| !app.errand.is_out(), move |app, ctx| app.agent_opened(name, page, before, ctx))
            },
        )
    }

    fn agent_opened(&mut self, name: String, page: Option<usize>, before: u64, ctx: &Context) -> Stage {
        if self.w.figures_opened == before {
            // changed while the file was read: the person is being asked, and it is theirs to answer
            let why = self.w.error.clone().unwrap_or_else(|| format!("PlotTracer did not open {name}. Call get_state."));
            return refuse(why).into();
        }
        self.agents.steps.clear();
        let count = self.w.documents.pager.as_ref().map(|p| p.file.count());
        if let Some(n) = page.filter(|n| *n != 1) {
            if count.is_none_or(|c| n > c) {
                let has = count.map_or_else(|| " - it is a single image".to_string(), |c| format!("; it has {c}"));
                return refuse(format!("Opened {name}, but it has no page {n}{has}. Page 1 is shown.")).into();
            }
            self.draw_page(ctx, n);
        }
        when(
            |app| !app.errand.is_out(),
            move |_, _| {
                settled(move |app, _| {
                    let shown = app.w.documents.pager.as_ref().map(|p| p.page);
                    if let Some(n) = page.filter(|n| shown.is_some_and(|s| s != *n)) {
                        return refuse(app.w.error.clone().unwrap_or_else(|| format!("Page {n} of {name} could not be shown."))).into();
                    }
                    app.agent_waits_for_calibration();
                    let size = app.w.image.as_ref().map(|i| format!(" ({} \u{d7} {} pixels)", i.width, i.height)).unwrap_or_default();
                    let pages = shown.zip(count).map(|(p, c)| format!(", page {p} of {c}")).unwrap_or_default();
                    text(format!("Opened {name}{pages}{size}. {NOT_CALIBRATED}")).into()
                })
            },
        )
    }

    // ---------------------------------------------------------------- what the tools report

    /// The document as it now stands is the agent's step.
    pub(crate) fn agent_step(&mut self, label: impl Into<String>) {
        self.agent_step_at(self.w.stamp(), label);
    }

    pub(crate) fn agent_step_if_changed(&mut self, before: u64, label: impl Into<String>) {
        if self.w.stamp() != before {
            self.agent_step(label);
        }
    }

    pub(crate) fn agent_step_at(&mut self, stamp: u64, label: impl Into<String>) {
        let label = label.into();
        if let Some((_, r)) = &mut self.agents.rounds {
            r.after_step(&label);
        }
        self.agents.steps.record(stamp, label);
    }

    pub(crate) fn agent_waits_for_calibration(&mut self) {
        self.agents.waiting_on = self.agents.connection().map(|c| (c, self.w.session.generation()));
    }

    /// What the strip says the agent waits for.
    pub fn agent_waiting(&self) -> Option<Waiting> {
        let s = &self.w.session;
        let on = self.agents.waiting_on.filter(|_| s.get_axes().is_none())?;
        if Some(on) != self.agents.connection().map(|c| (c, s.generation())) {
            return None;
        }
        let placed = s.get_placed_points();
        Some(if s.get_steps().iter().all(|st| placed.has(&st.key)) { Waiting::Check } else { Waiting::Calibrate })
    }

    // ---------------------------------------------------------------- the person's answers

    /// Why Undo this round cannot be pressed.
    pub fn undo_round_refusal(&self) -> Option<&'static str> {
        let n = self.agents.rounds.as_ref().map_or(0, |(_, r)| r.view().steps.len());
        if n == 0 {
            Some("There is nothing in this round to undo.")
        } else if self.w.extraction.busy() {
            Some("Find lines is still reading the figure; undo once it has finished.")
        } else if self.agents.steps.overtaken(self.w.stamp()) {
            Some("You have changed the figure since the agent\u{2019}s last step, so Undo this round could take back your own work. Use Undo in the top bar instead.")
        } else if self.agents.steps.count() < n {
            Some("Some of this round\u{2019}s steps can no longer be undone here; use Undo in the top bar.")
        } else {
            None
        }
    }

    pub fn undo_agent_round(&mut self) {
        if self.undo_round_refusal().is_some() {
            return;
        }
        let n = self.agents.rounds.as_ref().map_or(0, |(_, r)| r.view().steps.len());
        for _ in 0..n {
            self.w.undo();
            self.agents.steps.pop();
        }
        if let Some((_, r)) = &mut self.agents.rounds {
            r.undo_round();
        }
    }

    /// A browser has no folder to give an agent, and no agents.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn choose_agent_folder(&mut self, _: &Context, _: &eframe::Frame) {}

    /// The system's folder picker, for the folder agents may open from.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn choose_agent_folder(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if self.agents.folder.is_some() {
            return;
        }
        let asked = self.dialogs.pick_folder("Folder agents may open from", frame);
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(asked.wait());
            ctx.request_repaint();
        });
        self.agents.folder = Some(rx);
    }

    /// An agent works on while the window is behind another or minimized: its calls need whole frames.
    pub(crate) fn agents_while_hidden(&mut self, ctx: &Context) {
        while let Some(c) = self.agents.calls.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.agents.queue.push_back(c);
        }
        if !self.agents.idle() && ctx.input(|i| i.viewport().visible()) == Some(false) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many asked for at once would all lie in memory: the next one is read when this one has been answered.
    #[test]
    fn one_figure_is_read_at_a_time() {
        let dir = std::env::temp_dir().join(format!("plottracer-one-figure-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"a picture").unwrap();
        let (tx, calls) = channel();
        let allowed = Arc::new(Mutex::new(Allowed { folder: dir.display().to_string(), may_save: false }));
        let ask = on_call(tx, allowed, || {});
        let agents: Vec<_> = (0..5).map(|_| {
            let ask = ask.clone();
            std::thread::spawn(move || ask(1, "open_figure", json!({ "path": "a.png" })))
        }).collect();
        for _ in 0..5 {
            let call = calls.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(call.figure.is_some() && calls.recv_timeout(Duration::from_millis(100)).is_err(), "two in memory");
            call.answer.send(Ok(json!({}))).unwrap();
        }
        agents.into_iter().for_each(|a| assert!(a.join().unwrap().is_ok()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
