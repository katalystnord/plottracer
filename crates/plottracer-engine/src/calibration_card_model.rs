//! Rust port of `engine/calibrationCardModel.ts`: what the calibration card shows, decided here and rendered in the
//! UI, so every case is a unit test rather than a screenshot.
//!
//! Every calibrated type is two stages: calibrate the axes (ending with Calibrate), then read what those axes make
//! readable (Read cells / Read categories). A type with no second stage finishes at stage 1; which types have one
//! is DECLARED, never asked by id. One stage at a time while working, both at once when reviewing a finished card.

/// Which stage the card is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardStage {
    /// No figure captured: nothing to calibrate yet.
    Capture,
    /// Walking the calibration steps.
    Calibrating,
    /// Axes calibrated; the second stage is unfinished.
    SecondStage,
    /// Everything this type asks for is done.
    Done,
}

impl CardStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Capture => "capture",
            Self::Calibrating => "calibrating",
            Self::SecondStage => "second-stage",
            Self::Done => "done",
        }
    }
}

/// A type's declared second stage.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SecondStage {
    pub label: String,
    pub ending: String,
    /// What the FOLDED line calls the finished stage where that is not a count of readings.
    pub done: Option<String>,
    pub precondition: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationCardInput {
    pub second_stage: Option<SecondStage>,
    pub figure_captured: bool,
    pub calibrated: bool,
    /// How many calibration points are placed, and how many the walk asks for.
    pub placed: f64,
    pub steps: f64,
    /// Has the second stage produced its reading? False when there is no second stage.
    pub second_stage_complete: bool,
    /// What the second stage reports once complete ("25 cells read"), from the caller.
    pub second_stage_summary: Option<String>,
    /// Has the user opened the card? A finished card is folded by default.
    pub expanded: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoldedLine {
    pub title: &'static str,
    /// "Calibrated ✓", or "3/8 set" while walking.
    pub status: String,
    /// "25 cells read ✓", or None for a type with no second stage.
    pub second_stage: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationCardModel {
    pub stage: CardStage,
    pub folded_line: FoldedLine,
    /// Which sections the body shows; nothing under a folded card, so the arrow and the content cannot disagree.
    pub shows_walk: bool,
    pub shows_second_stage: bool,
    /// Whether the heading carries the second stage's count beside "Calibrated ✓".
    pub heading_shows_count: bool,
    /// The grey line naming the next stage while the axes are calibrated: one stage at a time must not mean a
    /// hidden next step.
    pub next_stage_line: Option<String>,
    /// The button ending the CURRENT stage, worded by the type, or None with nothing to end.
    pub ending: Option<String>,
}

/// The card, from the session's own state.
pub fn calibration_card_model(input: &CalibrationCardInput) -> CalibrationCardModel {
    let ss = input.second_stage.as_ref();
    let stage = if !input.figure_captured {
        CardStage::Capture
    } else if !input.calibrated {
        CardStage::Calibrating
    } else if ss.is_some() && !input.second_stage_complete {
        CardStage::SecondStage
    } else {
        CardStage::Done
    };
    // a type with no second stage is DONE at calibration: it never shows a stage it does not have
    let done = stage == CardStage::Done;
    let expanded = input.expanded;
    let js_str = |x: f64| plottracer_core::algorithms::find_lines::geom::js::num_to_string(x);
    CalibrationCardModel {
        stage,
        folded_line: FoldedLine {
            title: "Calibration",
            // the WALK, not just the axes: a figure can arrive calibrated with steps unplaced (an import), and the
            // card must not say Calibrated while the tips bar says step 3/4
            status: if input.calibrated && input.placed >= input.steps {
                "Calibrated \u{2713}".to_string()
            } else {
                format!("{}/{} set", js_str(input.placed), js_str(input.steps))
            },
            // only once the stage has produced something; the type's own word first, the label last
            second_stage: match ss {
                Some(s) if input.second_stage_complete => Some(format!(
                    "{} \u{2713}",
                    input.second_stage_summary.as_deref().or(s.done.as_deref()).unwrap_or(&s.label)
                )),
                _ => None,
            },
        },
        shows_walk: expanded && (stage == CardStage::Calibrating || done),
        shows_second_stage: expanded && (stage == CardStage::SecondStage || (done && ss.is_some())),
        heading_shows_count: stage == CardStage::SecondStage || (done && expanded && ss.is_some()),
        next_stage_line: match ss {
            Some(s) if stage == CardStage::Calibrating && expanded => Some(format!(
                "{}: next, after Calibrate{}",
                s.label,
                match s.precondition.as_deref() {
                    Some(p) if !p.is_empty() => format!(". {p}"),
                    _ => String::new(),
                }
            )),
            _ => None,
        },
        // and a finished card you have opened offers its ending again: you opened it to change something
        ending: if stage == CardStage::Calibrating {
            Some("Calibrate".into())
        } else if stage == CardStage::SecondStage || (done && expanded && ss.is_some()) {
            ss.map(|s| s.ending.clone())
        } else {
            None
        },
    }
}

/// Does Calibrate leave the card open? Yes when it opens a second stage still to do.
pub fn keeps_card_open_after_calibrate(second_stage: Option<&SecondStage>, second_stage_complete: bool) -> bool {
    second_stage.is_some() && !second_stage_complete
}

/// Whether automatic axis detection can fill this type's walk: X1, X2, Y1, Y2 on x/y axes, and the color key's four
/// points where the walk goes on to them (a heatmap; a contour with a key), or the bar family's category ticks. Asked
/// of the walk, not of the type's id.
/// `has_category_ticks` is the truthiness of the config's `categoryTicks` (the config type lives with
/// `axes_type_configs`).
pub fn auto_axes_applies<S: AsRef<str>>(axes_kind: &str, has_category_ticks: bool, step_keys: &[S]) -> bool {
    let has = |keys: &[&str]| keys.iter().all(|k| step_keys.iter().any(|s| s.as_ref() == *k));
    let key = if has(&["k1", "k2", "kv1", "kv2"]) { 4 } else { 0 };
    if axes_kind == "xy" && has(&["x1", "x2", "y1", "y2"]) && step_keys.len() == 4 + key {
        return true;
    }
    ["pie", "spider", "ternary"].contains(&axes_kind) || (has_category_ticks && has(&["c1", "c2"]))
}
