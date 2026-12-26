//! Rust port of `engine/workRegister.ts`: the register of work behind the status bar's ring.
//!
//! Anything that takes time says it started (out of how many, when it knows), how far it is, and that it ended.
//! The ring runs once work has gone on for [`SHOW_AFTER_MS`], filling to the share done when a total is known.
//! A busy PERIOD, not each piece of work: work starting within [`IDLE_AFTER_MS`] of the last ending belongs to the
//! same period, so reads that follow one another do not stop and restart the ring.
//!
//! The clock and the timer are handed in, so the timing is testable. Rust has no closures that reach back into
//! their owner, so a piece of work is named by a [`WorkId`] rather than holding closures, and the timer is a
//! request: `set_timer(ms)` asks the host to call [`WorkRegister::timer_fired`] after `ms`. The TypeScript's
//! `track(promise)` is the host's: `start(None)`, then `end` when the future settles.

/// How long work runs before the ring runs; shorter work never moves it.
pub const SHOW_AFTER_MS: f64 = 250.0;
/// How long nothing must run before the ring stops.
pub const IDLE_AFTER_MS: f64 = 150.0;

/// What the ring shows while it runs: how far, when a total is known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkView {
    pub done: Option<f64>,
    pub total: Option<f64>,
}

/// One piece of work, as its owner holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorkId(u64);

struct Work {
    id: u64,
    done: Option<f64>,
    total: Option<f64>,
}

pub struct WorkRegister {
    running: Vec<Work>,
    ended: std::collections::HashSet<u64>,
    next_id: u64,
    listeners: Vec<(u64, Box<dyn FnMut()>)>,
    next_listener: u64,
    /// When the current busy period began, or None when idle.
    busy_since: Option<f64>,
    /// When the last piece of work ended with nothing else running, or None while something runs.
    idle_since: Option<f64>,
    now: Box<dyn Fn() -> f64>,
    set_timer: Box<dyn FnMut(f64)>,
}

impl WorkRegister {
    pub fn new(now: Box<dyn Fn() -> f64>, set_timer: Box<dyn FnMut(f64)>) -> Self {
        WorkRegister {
            running: Vec::new(),
            ended: Default::default(),
            next_id: 0,
            listeners: Vec::new(),
            next_listener: 0,
            busy_since: None,
            idle_since: None,
            now,
            set_timer,
        }
    }

    /// Work started, out of `total` when it is known.
    pub fn start(&mut self, total: Option<f64>) -> WorkId {
        self.settle();
        let t = (self.now)();
        if self.busy_since.is_none() {
            self.busy_since = Some(t);
        }
        self.idle_since = None;
        let id = self.next_id;
        self.next_id += 1;
        self.running.push(Work { id, done: total.map(|_| 0.0), total });
        // the ring starts when the quarter second has passed, without anyone having to ask
        let wait = SHOW_AFTER_MS - (t - self.busy_since.unwrap());
        if wait > 0.0 {
            (self.set_timer)(wait);
        } else {
            self.emit();
        }
        WorkId(id)
    }

    /// How far a piece of work is, out of the total given to `start`. Ignored once it has ended.
    pub fn progress(&mut self, work: WorkId, done: f64) {
        if self.ended.contains(&work.0) {
            return;
        }
        if let Some(w) = self.running.iter_mut().find(|w| w.id == work.0) {
            w.done = Some(done);
        }
        self.emit();
    }

    /// It ended, by success or failure; a second call does nothing.
    pub fn end(&mut self, work: WorkId) {
        if !self.ended.insert(work.0) {
            return;
        }
        if let Some(i) = self.running.iter().position(|w| w.id == work.0) {
            self.running.remove(i);
        }
        if self.running.is_empty() {
            self.idle_since = Some((self.now)());
            (self.set_timer)(IDLE_AFTER_MS);
        }
        self.emit();
    }

    /// What the ring shows: None when it stands still. Between two reads the ring keeps running only if it already
    /// ran before the gap. The latest piece of work with a total gives the share.
    pub fn view(&mut self) -> Option<WorkView> {
        self.settle();
        let busy_since = self.busy_since?;
        let busy_for = self.idle_since.unwrap_or_else(|| (self.now)()) - busy_since;
        if busy_for < SHOW_AFTER_MS {
            return None;
        }
        for w in self.running.iter().rev() {
            if w.total.is_some() {
                return Some(WorkView { done: w.done, total: w.total });
            }
        }
        Some(WorkView { done: None, total: None })
    }

    /// Call `f` whenever the view may have changed; returns the id `unsubscribe` takes.
    pub fn subscribe(&mut self, f: Box<dyn FnMut()>) -> u64 {
        let id = self.next_listener;
        self.next_listener += 1;
        self.listeners.push((id, f));
        id
    }

    pub fn unsubscribe(&mut self, id: u64) {
        self.listeners.retain(|(k, _)| *k != id);
    }

    /// A timer requested through `set_timer` has run out.
    pub fn timer_fired(&mut self) {
        self.emit();
    }

    /// Ends the busy period once nothing has run for IDLE_AFTER_MS.
    fn settle(&mut self) {
        if let Some(idle) = self.idle_since {
            if (self.now)() - idle >= IDLE_AFTER_MS {
                self.busy_since = None;
                self.idle_since = None;
            }
        }
    }

    fn emit(&mut self) {
        for (_, f) in self.listeners.iter_mut() {
            f();
        }
    }
}
