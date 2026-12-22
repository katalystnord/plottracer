//! Rust port of `engine/marksVisibility.ts`: hiding every overlay mark at once, a VIEW control orthogonal to the
//! tool mode. One function answers both the rail (grey a button) and the canvas (ignore a gesture), so they cannot
//! disagree.

/// The one tool that still works while the marks are hidden: panning places, grabs and selects nothing, it moves
/// the eye, which is the point of hiding the marks. (Zoom is not a mode, and stays live for the same reason.)
const WORKS_WHILE_MARKS_HIDDEN: [&str; 1] = ["pan"];

/// Why a greyed tool is greyed, as the hover says it: a greyed tool must name what revives it.
pub const MARKS_HIDDEN_REASON: &str = "Marks are hidden - show them to use this tool";

/// Is this tool inert because the marks it works on are not on screen? The canvas needs this beside Konva's
/// `listening={false}`: that stops a hidden mark being grabbed, this stops a bare-stage click placing a new one.
pub fn inert_while_marks_hidden(mode: &str, marks_hidden: bool) -> bool {
    marks_hidden && !WORKS_WHILE_MARKS_HIDDEN.contains(&mode)
}

/// The button's label, saying the state and the action at once.
pub fn marks_toggle_label(marks_hidden: bool) -> &'static str {
    if marks_hidden { "Marks hidden - click to show them" } else { "Hide all marks on the figure" }
}
