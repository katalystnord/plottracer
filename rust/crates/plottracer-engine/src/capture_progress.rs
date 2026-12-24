//! Rust port of `engine/captureProgress.ts`: the capture-progress sentence, "where you ARE" (which slot is next, how
//! many of the tuple's slots are filled, whether anything was left incomplete). Pure string building, so the
//! strings are testable; the tips bar appends it where its own sentence does not already name the slot.

use plottracer_core::algorithms::error_extent::own_slot_count;
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::model::dataset::{Dataset, Tuple};

#[derive(Debug, Clone, PartialEq)]
pub struct CaptureProgress {
    /// The finished sentence, or None when this type has no slots to report on.
    pub text: Option<String>,
    pub filled: usize,
    pub slots: usize,
    /// Partly filled tuples OTHER than the one being worked on.
    pub incomplete_elsewhere: usize,
}

/// Tuples started and left unfinished, EXCLUDING the one in hand (a pie always has an open, pre-chained tuple)
/// and wholly empty ones (unstarted, not abandoned). A hole in the list is skipped, as `filter` skips it.
fn count_incomplete_elsewhere(tuples: &[Option<Tuple>], current: Option<i64>, own: usize) -> usize {
    tuples
        .iter()
        .enumerate()
        .filter(|(i, t)| {
            let Some(t) = t else { return false };
            if Some(*i as i64) == current {
                return false;
            }
            let mine: Vec<Option<i64>> = (0..own).map(|k| t.get(k).copied().flatten()).collect();
            mine.iter().any(|v| v.is_none()) && mine.iter().any(|v| v.is_some())
        })
        .count()
}

/// "2 profiles", "1 profile".
pub fn plural(n: f64, noun: &str) -> String {
    format!("{} {noun}{}", js::num_to_string(n), if n == 1.0 { "" } else { "s" })
}

/// The sentence, from a series' slot names and tuples (what the TypeScript asks of the dataset; see
/// [`describe_capture_progress_of`] for a `Dataset`).
///
/// Only the series' OWN slots count: the error-bar slots are optional by design, and counting them read "0 of 6
/// filled" on a new bar and "3 bars incomplete" on complete ones. `tuple_index` None means the next click starts a
/// fresh tuple, which is named "new X" rather than numbered ahead of the click.
pub fn describe_capture_progress<S: AsRef<str>>(
    slot_label: &str,
    tuple_index: Option<i64>,
    tuple_noun: &str,
    slot_names: &[S],
    tuples: &[Option<Tuple>],
) -> CaptureProgress {
    let slots = own_slot_count(slot_names);
    if slots == 0 {
        return CaptureProgress { text: None, filled: 0, slots: 0, incomplete_elsewhere: 0 };
    }
    let current = tuple_index.and_then(|i| if i >= 0 { tuples.get(i as usize) } else { None }).and_then(|t| t.as_ref());
    let filled = current.map(|t| t.iter().take(slots).filter(|v| v.is_some()).count()).unwrap_or(0);
    let incomplete_elsewhere = count_incomplete_elsewhere(tuples, tuple_index, slots);

    let place = match tuple_index {
        None => format!("new {tuple_noun}"),
        Some(i) => format!("{tuple_noun} {}", js::num_to_string(i as f64 + 1.0)),
    };
    let mut text = format!("Next: {slot_label} - {place} ({filled} of {slots} filled)");
    // only when true: a clause that is always present is furniture, not a signal
    if incomplete_elsewhere > 0 {
        text += &format!(" \u{b7} {} incomplete", plural(incomplete_elsewhere as f64, tuple_noun));
    }
    CaptureProgress { text: Some(text), filled, slots, incomplete_elsewhere }
}

/// [`describe_capture_progress`] on a series.
pub fn describe_capture_progress_of(slot_label: &str, tuple_index: Option<i64>, tuple_noun: &str, dataset: &Dataset) -> CaptureProgress {
    describe_capture_progress(slot_label, tuple_index, tuple_noun, dataset.get_slot_names(), dataset.tuples_snapshot())
}
