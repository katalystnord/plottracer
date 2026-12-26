//! Rust port of `engine/keyboardActions.ts`: WHICH action a keypress means. Performing it stays with the UI.
//!
//! The keydown handler is a PRECEDENCE LADDER, not a lookup table: Enter and Escape each resolve innermost first,
//! and every editing key is gated on the mode that owns it (without the gate a selection left over from Place
//! Point was silently nudged or deleted while the user was in Measure). The order is the behavior, so it is kept
//! branch for branch. This file answers "what did the user ask for", never "how is it carried out".

use crate::canvas_overlays::PointRole;
use crate::tool_mode::ToolMode;

/// The parts of a keyboard event a decision can depend on.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyPress<'a> {
    pub key: &'a str,
    pub shift_key: bool,
    pub ctrl_key: bool,
    pub meta_key: bool,
    /// Focus is in a text field (resolved by the caller, since only the DOM knows).
    pub target_is_text_field: bool,
}

/// What the ladder reads. The two derived inputs are SUPPLIERS, called only by the branch that needs them (Q/W and
/// the `6` key), so an ordinary keystroke does not walk the session. The TypeScript's `autoExtractKind` field is not
/// carried: no branch reads it.
pub struct KeyboardState<'a> {
    pub mode: ToolMode,
    pub measure_tool: Option<&'a str>,
    pub figure_captured: bool,
    pub canvas_has_image: bool,
    /// Every overlay mark is hidden, so the canvas is inert: the keyboard reaches the model without the canvas, so
    /// it must stand down too (only H, the way out, and undo/redo stay live).
    pub marks_hidden: bool,
    pub is_calibrated: bool,
    pub has_crop_rect: bool,
    pub crop_mode: bool,
    pub ctx_menu_open: bool,
    pub setting_scale: bool,
    pub pending_measure_count: usize,
    pub selected_point_count: usize,
    pub active_point_index: Option<usize>,
    pub active_handle_key: Option<&'a str>,
    pub has_active_measure: bool,
    /// Live canvas zoom, so one press is about 0.5 SCREEN px at any magnification.
    pub canvas_scale: f64,
    /// Roles of the active series' points, for the Q/W walk.
    pub data_point_roles: &'a dyn Fn() -> Vec<Option<PointRole>>,
    /// Any series has at least one point: the Error bars button's own guard.
    pub has_any_points: &'a dyn Fn() -> bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum KeyAction {
    Undo,
    Redo,
    ApplyCrop,
    FinishArea,
    CancelCrop,
    CloseContextMenu,
    AbandonPendingMeasure,
    ClearMarquee,
    ClearActivePoint,
    ClearActiveHandle,
    ClearActiveMeasure,
    NudgeHandle { handle_key: String, dx: f64, dy: f64 },
    NudgeMeasure { dx: f64, dy: f64 },
    NudgeSelection { dx: f64, dy: f64 },
    NudgePoint { index: usize, dx: f64, dy: f64 },
    DeleteSelection,
    DeletePoint,
    DeleteMeasurement,
    SelectPoint { index: usize },
    SetMode { mode: ToolMode },
    SelectTool,
    ToggleImageEdit,
    ToggleDataExtraction,
    ToggleLegend,
    ToggleErrorBars,
    ToggleMeasure,
    ToggleMarks,
    /// Fire a rail or panel button by selector, so a disabled one cannot be triggered by key.
    Click { selector: &'static str },
    /// The press belongs to this handler and does nothing further. Distinct from no action: it stops the ladder.
    Consume,
}

impl KeyAction {
    /// The TypeScript's `type` tag.
    pub fn type_name(&self) -> &'static str {
        match self {
            KeyAction::Undo => "undo",
            KeyAction::Redo => "redo",
            KeyAction::ApplyCrop => "apply-crop",
            KeyAction::FinishArea => "finish-area",
            KeyAction::CancelCrop => "cancel-crop",
            KeyAction::CloseContextMenu => "close-context-menu",
            KeyAction::AbandonPendingMeasure => "abandon-pending-measure",
            KeyAction::ClearMarquee => "clear-marquee",
            KeyAction::ClearActivePoint => "clear-active-point",
            KeyAction::ClearActiveHandle => "clear-active-handle",
            KeyAction::ClearActiveMeasure => "clear-active-measure",
            KeyAction::NudgeHandle { .. } => "nudge-handle",
            KeyAction::NudgeMeasure { .. } => "nudge-measure",
            KeyAction::NudgeSelection { .. } => "nudge-selection",
            KeyAction::NudgePoint { .. } => "nudge-point",
            KeyAction::DeleteSelection => "delete-selection",
            KeyAction::DeletePoint => "delete-point",
            KeyAction::DeleteMeasurement => "delete-measurement",
            KeyAction::SelectPoint { .. } => "select-point",
            KeyAction::SetMode { .. } => "set-mode",
            KeyAction::SelectTool => "select-tool",
            KeyAction::ToggleImageEdit => "toggle-image-edit",
            KeyAction::ToggleDataExtraction => "toggle-data-extraction",
            KeyAction::ToggleLegend => "toggle-legend",
            KeyAction::ToggleErrorBars => "toggle-error-bars",
            KeyAction::ToggleMeasure => "toggle-measure",
            KeyAction::ToggleMarks => "toggle-marks",
            KeyAction::Click { .. } => "click",
            KeyAction::Consume => "consume",
        }
    }
}

/// Whether the browser default must be suppressed; `IfPresent` defers to the caller, for the branches that act only
/// when their target exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreventDefault {
    Yes,
    No,
    IfPresent,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedKey {
    pub action: KeyAction,
    pub prevent_default: PreventDefault,
}

fn is_arrow(key: &str) -> bool {
    matches!(key, "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight")
}

fn is_delete(key: &str) -> bool {
    key == "Delete" || key == "Backspace"
}

/// Ctrl on Windows and Linux, Cmd on macOS.
fn primary_mod(e: &KeyPress) -> bool {
    e.ctrl_key || e.meta_key
}

/// The arrow-key step, scaled to zoom so one press is about 0.5 SCREEN px at any magnification; Shift is the COARSE
/// step (10x). A zero or NaN scale counts as 1.
pub fn nudge_delta(key: &str, shift_key: bool, canvas_scale: f64) -> (f64, f64) {
    let scale = if canvas_scale == 0.0 || canvas_scale.is_nan() { 1.0 } else { canvas_scale };
    let step = (if shift_key { 5.0 } else { 0.5 }) / scale;
    let dx = match key {
        "ArrowLeft" => -step,
        "ArrowRight" => step,
        _ => 0.0,
    };
    let dy = match key {
        "ArrowUp" => -step,
        "ArrowDown" => step,
        _ => 0.0,
    };
    (dx, dy)
}

/// Q/W walk the selection between points, previous (-1) and next (+1), wrapping around. Interpolation samples are
/// skipped (they are never nudged), so on an interpolation-assist curve this steps anchor to anchor. A current
/// index that is not selectable starts the walk from the end the direction points at. None when nothing can be
/// walked.
pub fn step_selectable_point(roles: &[Option<PointRole>], current: Option<usize>, dir: i32) -> Option<usize> {
    let selectable: Vec<usize> = (0..roles.len()).filter(|&i| roles[i] != Some(PointRole::Interpolated)).collect();
    if selectable.is_empty() {
        return None;
    }
    let n = selectable.len() as i64;
    let cur = current.and_then(|c| selectable.iter().position(|&s| s == c));
    let next = match cur {
        None => {
            if dir == 1 {
                0
            } else {
                selectable.len() - 1
            }
        }
        Some(c) => (c as i64 + dir as i64 + n).rem_euclid(n) as usize,
    };
    Some(selectable[next])
}

/// Digit hotkeys run straight down the rail: 0 Pan, 1 Edit image, 2 Calibrate, 3 Legend, 4 Data extraction,
/// 5 Select, 6 Error bars, 7 Measure, 8 Curve fit, 9 Geometry. Each guard matches its button's `disabled`, so a key
/// cannot do what the grayed button cannot; the fly-outs (8, 9) open through their own button. Clear-all and the
/// Eraser have no key: both are destructive.
pub fn resolve_digit(key: &str, s: &KeyboardState) -> Option<KeyAction> {
    Some(match key {
        "0" => KeyAction::SetMode { mode: ToolMode::Pan },
        "1" if s.canvas_has_image => KeyAction::ToggleImageEdit,
        "2" if s.figure_captured => KeyAction::SetMode { mode: ToolMode::Calibrate },
        // the legend can be marked before the axes are calibrated
        "3" if s.figure_captured => KeyAction::ToggleLegend,
        "4" if s.is_calibrated => KeyAction::ToggleDataExtraction,
        // activates Select with its current sub-mode, without opening the picker
        "5" if s.is_calibrated => KeyAction::SelectTool,
        "6" if (s.has_any_points)() => KeyAction::ToggleErrorBars,
        "7" if s.figure_captured => KeyAction::ToggleMeasure,
        "8" => KeyAction::Click { selector: "[data-testid=\"curve-fit-trigger\"]:not([disabled])" },
        "9" => KeyAction::Click { selector: "[data-testid=\"geometry-trigger\"]:not([disabled])" },
        _ => return None,
    })
}

fn resolved(action: KeyAction, prevent_default: PreventDefault) -> Option<ResolvedKey> {
    Some(ResolvedKey { action, prevent_default })
}

/// The ladder. None when the press is not this handler's business. Every early return outranks everything below it.
pub fn resolve_key_down(e: &KeyPress, s: &KeyboardState) -> Option<ResolvedKey> {
    use PreventDefault::{IfPresent, No, Yes};
    // inside a text field the field's own undo and typed digits win
    if e.target_is_text_field {
        return None;
    }
    // Ctrl/Cmd+Z undoes; Ctrl/Cmd+Shift+Z or Ctrl/Cmd+Y redoes
    if primary_mod(e) && (e.key == "z" || e.key == "Z") {
        return resolved(if e.shift_key { KeyAction::Redo } else { KeyAction::Undo }, Yes);
    }
    if primary_mod(e) && (e.key == "y" || e.key == "Y") {
        return resolved(KeyAction::Redo, Yes);
    }
    // every other modified key belongs to the native menu accelerators (keyboard zoom); a copy here would double
    // fire, and the modified digit would fall through to the tool chain
    if primary_mod(e) {
        return None;
    }
    // H hides and shows every mark; above the inert gate, because the way out must never be what the state disables
    if e.key == "h" || e.key == "H" {
        return if s.canvas_has_image { resolved(KeyAction::ToggleMarks, Yes) } else { None };
    }
    // while the marks are hidden nothing else acts: consumed, so no branch below can claim the key
    if s.marks_hidden {
        return resolved(KeyAction::Consume, No);
    }
    // Enter accepts the primary action of whatever step is on screen, innermost first
    if e.key == "Enter" {
        if s.has_crop_rect {
            return resolved(KeyAction::ApplyCrop, Yes);
        }
        if s.mode == ToolMode::Measure && s.measure_tool == Some("area") {
            return resolved(KeyAction::FinishArea, No);
        }
        // the Calibrate button, triggered through itself: it is only present when a run is available
        if s.figure_captured && !s.is_calibrated {
            return resolved(KeyAction::Click { selector: "[data-testid=\"run-calibration\"]" }, IfPresent);
        }
        return resolved(KeyAction::Consume, No);
    }
    // Escape backs out one layer of in-progress state, innermost first; it never discards recorded data
    if e.key == "Escape" {
        if s.ctx_menu_open {
            return resolved(KeyAction::CloseContextMenu, Yes);
        }
        if s.crop_mode || s.has_crop_rect {
            return resolved(KeyAction::CancelCrop, Yes);
        }
        if s.setting_scale || s.pending_measure_count > 0 {
            return resolved(KeyAction::AbandonPendingMeasure, Yes);
        }
        if s.mode == ToolMode::Select && s.selected_point_count > 0 {
            return resolved(KeyAction::ClearMarquee, Yes);
        }
        if s.active_point_index.is_some() {
            return resolved(KeyAction::ClearActivePoint, Yes);
        }
        if s.active_handle_key.is_some() {
            return resolved(KeyAction::ClearActiveHandle, Yes);
        }
        if s.has_active_measure {
            return resolved(KeyAction::ClearActiveMeasure, Yes);
        }
        return resolved(KeyAction::Consume, No);
    }
    // the selected calibration handle, before the data point (the two selections are exclusive)
    if let Some(handle) = s.active_handle_key {
        if is_arrow(e.key) {
            let (dx, dy) = nudge_delta(e.key, e.shift_key, s.canvas_scale);
            return resolved(KeyAction::NudgeHandle { handle_key: handle.to_string(), dx, dy }, IfPresent);
        }
    }
    if s.has_active_measure && is_arrow(e.key) {
        let (dx, dy) = nudge_delta(e.key, e.shift_key, s.canvas_scale);
        return resolved(KeyAction::NudgeMeasure { dx, dy }, Yes);
    }
    // the Select tool acts on the whole selection; any other key falls through (Q/W must still work)
    if s.mode == ToolMode::Select && s.selected_point_count > 0 {
        if is_arrow(e.key) {
            let (dx, dy) = nudge_delta(e.key, e.shift_key, s.canvas_scale);
            return resolved(KeyAction::NudgeSelection { dx, dy }, Yes);
        }
        if is_delete(e.key) {
            return resolved(KeyAction::DeleteSelection, Yes);
        }
    }
    // the Eraser keeps the selection, so Del deletes it there too
    if s.mode == ToolMode::Eraser && s.selected_point_count > 0 && is_delete(e.key) {
        return resolved(KeyAction::DeleteSelection, Yes);
    }
    // data-point nudge and Del only where data points are edited, so a lingering selection never acts elsewhere
    let data_point_editing = s.mode == ToolMode::PlacePoint || s.mode == ToolMode::Interpolate;
    if let (true, Some(index)) = (data_point_editing, s.active_point_index) {
        if is_arrow(e.key) {
            let (dx, dy) = nudge_delta(e.key, e.shift_key, s.canvas_scale);
            return resolved(KeyAction::NudgePoint { index, dx, dy }, IfPresent);
        }
        if is_delete(e.key) {
            return resolved(KeyAction::DeletePoint, Yes);
        }
    }
    if s.mode == ToolMode::Measure && s.has_active_measure && is_delete(e.key) {
        return resolved(KeyAction::DeleteMeasurement, Yes);
    }
    if s.is_calibrated && matches!(e.key, "q" | "Q" | "w" | "W") {
        let dir = if e.key == "w" || e.key == "W" { 1 } else { -1 };
        return match step_selectable_point(&(s.data_point_roles)(), s.active_point_index, dir) {
            None => resolved(KeyAction::Consume, No),
            Some(index) => resolved(KeyAction::SelectPoint { index }, Yes),
        };
    }
    // the digit chain does not suppress the default: these keys carry none worth suppressing
    resolve_digit(e.key, s).map(|action| ResolvedKey { action, prevent_default: No })
}

/// Commit the nudge once, on release: one undo step per gesture, not per event.
pub fn is_nudge_release(key: &str, nudge_pending: bool) -> bool {
    nudge_pending && is_arrow(key)
}
