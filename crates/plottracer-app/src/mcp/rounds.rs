//! Rounds of steps the person approves (`agentRounds.ts`): the gate stands before every STEP, a tool call that changes
//! the figure, and before nothing else. A step is applied and seen as it happens; the round only decides when the agent
//! may take the next one.

use std::time::Duration;
use web_time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Rounds,
    Automatic,
}

/// How long a held call waits before it answers that the agent should call again, well inside a call's own limit.
pub const HOLD_LIMIT: Duration = Duration::from_secs(60);
pub const STILL_WAITING: &str = "Waiting for the user; call again to keep waiting.";

const STEPS: [&str; 37] = [
    "find_error_bars", "add_graph", "add_series", "rename_series", "remove_series", "place_points", "place_guide_points", "move_point", "delete_points", "split_line", "keep_markers", "join_lines", "move_to_line", "set_level", "set_shape",
    "use_label_read", "find_lines", "mask_area", "capture_figure", "set_graph_type", "mark_data_area", "detect_axes", "calibrate", "detect_legend", "mark_legend", "mark_size_key", "auto_extract", "colour_trace",
    "fill_region", "erase", "use_category_names", "curve_fit", "clear_curve_fit", "geometry", "clear_geometry", "measure", "set_scale",
];

pub fn is_step(name: &str) -> bool {
    STEPS.contains(&name)
}

/// The step that waits: until when, and the answer once there is one.
struct Held {
    until: Instant,
    answer: Option<Result<(), String>>,
}

/// What the strip shows.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub mode: Mode,
    pub size: usize,
    /// The steps taken this round, oldest first.
    pub steps: Vec<String>,
    pub waiting: bool,
    pub paused: bool,
}

pub struct Rounds {
    mode: Mode,
    size: usize,
    steps: Vec<String>,
    paused: bool,
    held: Option<Held>,
    notice: Option<String>,
}

fn undone(n: usize) -> String {
    format!("The user undid your last {n} {}. Call get_state to see the figure as it is now.", if n == 1 { "step" } else { "steps" })
}

impl Rounds {
    pub fn new(size: usize, mode: Mode) -> Self {
        Rounds { mode, size: size.max(1), steps: Vec::new(), paused: false, held: None, notice: None }
    }

    fn must_hold(&self) -> bool {
        self.paused || (self.mode == Mode::Rounds && self.steps.len() >= self.size)
    }

    /// May the next step go? If not it waits, and `held_answer` gives its answer.
    pub fn before_step(&mut self, now: Instant) -> bool {
        if !self.must_hold() {
            return true;
        }
        self.held = Some(Held { until: now + HOLD_LIMIT, answer: None });
        false
    }

    /// The held step's answer: it may go, or why not. None while the person has not answered.
    pub fn held_answer(&mut self, now: Instant) -> Option<Result<(), String>> {
        let Some(h) = &mut self.held else { return Some(Ok(())) };
        let answer = match h.answer.take() {
            Some(a) => a,
            None if now >= h.until => Err(STILL_WAITING.into()),
            None => return None,
        };
        self.held = None;
        Some(answer)
    }

    fn release(&mut self, a: Result<(), String>) -> bool {
        match &mut self.held {
            Some(h) if h.answer.is_none() => {
                h.answer = Some(a);
                true
            }
            _ => false,
        }
    }

    fn holding(&self) -> bool {
        self.held.as_ref().is_some_and(|h| h.answer.is_none())
    }

    /// A step was applied. In automatic mode there is no round to keep it in.
    pub fn after_step(&mut self, label: &str) {
        if self.mode == Mode::Rounds {
            self.steps.push(label.to_string());
        }
    }

    /// The agent's own undo took its latest step back, so it leaves the round.
    pub fn step_undone(&mut self) {
        self.steps.pop();
        if !self.must_hold() {
            self.release(Ok(()));
        }
    }

    pub fn approve(&mut self) {
        self.steps.clear();
        if !self.paused {
            self.release(Ok(()));
        }
    }

    /// The round is over and its steps are the caller's to take back. The held step does not run.
    pub fn undo_round(&mut self) {
        let n = self.steps.len();
        self.steps.clear();
        if n > 0 && !self.release(Err(undone(n))) {
            self.notice = Some(undone(n));
        }
    }

    /// What the agent has to hear on its next call, once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
        if !self.must_hold() {
            self.release(Ok(()));
        }
    }

    /// Another figure was opened: a held step is not taken on it.
    pub fn new_figure(&mut self) {
        self.steps.clear();
        self.release(Err("The user opened another figure, so that step was not taken. Call get_state.".into()));
    }

    /// Switching starts a fresh round.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.steps.clear();
        if !self.must_hold() {
            self.release(Ok(()));
        }
    }

    pub fn view(&self) -> View {
        // a full round waits for the person whether or not a call is held right now
        let full = self.mode == Mode::Rounds && self.steps.len() >= self.size;
        View { mode: self.mode, size: self.size, steps: self.steps.clone(), waiting: full || self.holding(), paused: self.paused }
    }

    /// For get_state. Never the round's size or the steps taken: told those, an agent rations its steps to fit.
    pub fn describe(&self) -> String {
        let base = match self.mode {
            Mode::Automatic => "Working mode: automatic, chosen by the user; your steps are not held for approval.",
            Mode::Rounds => "Working mode: the user checks your steps now and then, as they chose. Work as you would without it: take the steps the task needs, and do not save up, ration or bundle them. When the user is checking, your next step waits and you are told; call again to keep waiting.",
        };
        if self.paused {
            format!("{base} Paused by the user: your next step waits until they resume.")
        } else if self.view().waiting {
            format!("{base} Your next step is waiting for the user to check this round.")
        } else {
            base.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(size: usize) -> Rounds {
        let mut r = Rounds::new(size, Mode::Rounds);
        for i in 0..size {
            assert!(r.before_step(Instant::now()), "step {i} goes");
            r.after_step(&format!("step {}", i + 1));
        }
        r
    }

    #[test]
    fn a_full_round_holds_the_next_step_until_it_is_approved() {
        let (mut r, t) = (full(2), Instant::now());
        assert!(r.view().waiting, "also before a step is held");
        assert!(!r.before_step(t));
        assert_eq!(r.held_answer(t), None);
        r.approve();
        assert_eq!(r.held_answer(t), Some(Ok(())));
        assert_eq!(r.view(), View { mode: Mode::Rounds, size: 2, steps: vec![], waiting: false, paused: false });
    }

    #[test]
    fn a_step_held_too_long_is_answered_and_not_taken() {
        let (mut r, t) = (full(1), Instant::now());
        r.before_step(t);
        assert_eq!(r.held_answer(t + HOLD_LIMIT - Duration::from_millis(1)), None);
        assert_eq!(r.held_answer(t + HOLD_LIMIT), Some(Err(STILL_WAITING.into())));
        assert!(!r.before_step(t), "called again it waits again");
    }

    #[test]
    fn an_undone_round_is_told_once_to_the_held_step_or_else_to_the_next_call() {
        let t = Instant::now();
        let mut r = full(2);
        r.before_step(t);
        r.undo_round();
        let told = "The user undid your last 2 steps. Call get_state to see the figure as it is now.";
        assert_eq!(r.held_answer(t), Some(Err(told.into())));
        assert_eq!(r.take_notice(), None);
        let mut r = full(1);
        r.undo_round();
        assert_eq!(r.take_notice().as_deref(), Some("The user undid your last 1 step. Call get_state to see the figure as it is now."));
        assert_eq!(r.take_notice(), None);
    }

    #[test]
    fn pause_holds_in_both_modes_and_approving_does_not_end_it() {
        let t = Instant::now();
        let mut r = Rounds::new(5, Mode::Automatic);
        r.pause();
        assert!(!r.before_step(t));
        r.approve();
        assert_eq!(r.held_answer(t), None);
        r.resume();
        assert_eq!(r.held_answer(t), Some(Ok(())));
        let mut r = full(1);
        r.pause();
        r.before_step(t);
        r.resume();
        assert_eq!(r.held_answer(t), None, "the round is still full");
    }

    #[test]
    fn automatic_lets_the_held_step_go_and_counts_no_more() {
        let (mut r, t) = (full(1), Instant::now());
        r.before_step(t);
        r.set_mode(Mode::Automatic);
        assert_eq!(r.held_answer(t), Some(Ok(())));
        r.after_step("x");
        assert_eq!(r.view().steps.len(), 0);
    }

    #[test]
    fn the_agents_own_undo_makes_room_and_a_new_figure_takes_no_held_step() {
        let t = Instant::now();
        let mut r = full(2);
        r.before_step(t);
        r.step_undone();
        assert_eq!(r.held_answer(t), Some(Ok(())));
        assert_eq!(r.view().steps, ["step 1"]);
        let mut r = full(1);
        r.before_step(t);
        r.new_figure();
        assert!(matches!(r.held_answer(t), Some(Err(w)) if w.contains("another figure")));
    }

    #[test]
    fn looking_and_undoing_are_no_steps() {
        for n in ["check_extraction", "get_state", "view_figure", "point_out", "list_folder", "open_figure", "list_points", "select_points", "export", "undo"] {
            assert!(!is_step(n), "{n}");
        }
        let all = crate::mcp::bridge::tools().as_array().unwrap().len();
        assert_eq!(STEPS.len() + 11, all, "every tool is one or the other");
    }
}
