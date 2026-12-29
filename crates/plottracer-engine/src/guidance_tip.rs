//! Rust port of `engine/guidanceTip.ts`: the two sentences that tell a first-run user what to do next, the tips bar
//! (`guidance_tip`) and the empty data table's hint (`no_points_hint`).
//!
//! They live here, not in the UI, because every defect these branches ever had was a CONTRADICTION between two
//! surfaces on screen at once (the tips bar saying "a plain click does nothing" while the table said "click on the
//! image to add data points"; a tip naming a rail slot after the rail was renumbered). Pure string building from a
//! plain record, so the branches are testable; the UI keeps the rendering, not the decision.
//!
//! The sentences are text the user reads and are kept character for character, including the TypeScript's own
//! spelling ("colour") and its " - " clause joiners.

use crate::axes_type_configs::AxesTypeConfig;
use crate::canvas_overlays::{reading_ordinals, CapHandle};
use crate::tool_mode::ToolMode;

/// The subset of the graph type's config these sentences read. Plain data; `from_config` builds it from an
/// `AxesTypeConfig`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuidanceConfig<'a> {
    pub id: &'a str,
    pub axes_kind: &'a str,
    /// `'curve' | 'along-axes' | 'bounding-box' | 'none'`, or None when the type declares none.
    pub auto_extract_kind: Option<&'a str>,
    /// The type declares capture labels (any list, even an empty one: only its presence is read).
    pub has_capture_labels: bool,
}

impl GuidanceConfig<'static> {
    pub fn from_config(c: &AxesTypeConfig) -> Self {
        GuidanceConfig {
            id: c.id,
            axes_kind: c.axes_kind.as_str(),
            auto_extract_kind: c.auto_extract_kind.map(|k| k.as_str()),
            has_capture_labels: c.capture_labels.is_some(),
        }
    }
}

/// The measure tools these sentences know. Narrower than the UI's own list on purpose: a new measure tool must be
/// taught here rather than silently fall through to the Area branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuidanceMeasureTool {
    Distance,
    Angle,
    Area,
    Slope,
    Colour,
}

impl GuidanceMeasureTool {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "distance" => Self::Distance,
            "angle" => Self::Angle,
            "area" => Self::Area,
            "slope" => Self::Slope,
            "colour" => Self::Colour,
            _ => return None,
        })
    }
}

/// Which eyedropper is armed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eyedropper {
    Grid,
    Series,
    Trace,
    FindOne,
}

impl Eyedropper {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "grid" => Self::Grid,
            "series" => Self::Series,
            "trace" => Self::Trace,
            "find-one" => Self::FindOne,
            _ => return None,
        })
    }
}

/// The calibration step in hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuidanceStep<'a> {
    pub label: &'a str,
    pub prompt: &'a str,
    /// The type's own sentence for this step when its pixel was reused from an earlier one.
    pub reused_prompt: Option<&'a str>,
}

/// Everything the tips bar reads. The optional TypeScript booleans are `false` here when absent: each is tested
/// only for being exactly true.
#[derive(Debug, Clone, PartialEq)]
pub struct GuidanceTipInput<'a> {
    pub canvas_has_image: bool,
    /// Every overlay mark is hidden, so the canvas is inert: checked before everything, since no click does
    /// anything at all, and the sentence carries the way out.
    pub marks_hidden: bool,
    /// The figure has a category axis to place and the walk has not placed it (only ever true for an import):
    /// capture stands down until it is placed.
    pub category_axis_unplaced: bool,
    /// A heatmap has a grid on the figure, so its handles are there to be dragged.
    pub heatmap_has_grid: bool,
    /// The cells have been read, so there are values to correct; the correction is not named before it exists.
    pub heatmap_has_cells: bool,
    /// Exactly one cell is picked, so its caliper is on the color key (it only exists then).
    pub heatmap_cell_picked: bool,
    pub mode: ToolMode,
    pub figure_captured: bool,
    pub eyedropper: Option<Eyedropper>,
    pub crop_mode: bool,
    pub has_crop_rect: bool,
    pub has_active_measure: bool,
    pub setting_scale: bool,
    pub pending_measure_count: usize,
    pub has_scale_draft: bool,
    /// Shown as is; an empty string counts as none.
    pub measure_error: Option<&'a str>,
    pub measure_tool: Option<GuidanceMeasureTool>,
    pub has_colour_key: bool,
    pub measure_scale_unit: Option<&'a str>,
    pub is_calibrated: bool,
    pub config: GuidanceConfig<'a>,
    /// True exactly when `current_step` is Some in the app; a calibrating input without a step is a caller error.
    pub is_calibrating: bool,
    pub has_pending_pixel: bool,
    pub current_step: Option<GuidanceStep<'a>>,
    /// The step whose pixel this step reuses, by label (an empty label counts as none).
    pub pixel_reused_from: Option<&'a str>,
    pub pending_value_field_count: usize,
    pub step_index: usize,
    pub step_count: usize,
    pub selected_point_count: usize,
    pub data_point_count: usize,
    pub active_point_index: Option<usize>,
    /// Which of the active series' pixels are error caps, positionally: the selected point is announced by its
    /// READING's number, not its pixel index.
    pub cap_roles: Option<&'a [Option<CapHandle>]>,
    pub active_point_is_anchor: bool,
    pub has_active_handle: bool,
    pub has_slots: bool,
    pub current_group_label: &'a str,
    pub current_tuple_index: Option<usize>,
    pub tuple_noun: &'a str,
    /// `describe_capture_progress(...).text` for this session; an empty string counts as none.
    pub capture_progress_text: Option<&'a str>,
}

fn nonempty(s: Option<&str>) -> Option<&str> {
    s.filter(|s| !s.is_empty())
}

/// The tips bar sentence BEFORE the slot-aim suffix.
///
/// Panics when `is_calibrating` is true with no `current_step`, as the TypeScript throws there.
pub fn guidance_tip_base(input: &GuidanceTipInput) -> String {
    if input.marks_hidden {
        return "Marks are hidden - the figure is shown on its own. Press the eye button, top right, to bring them back.".into();
    }
    // overrides every capture message: while it is true no click can capture anything
    if input.category_axis_unplaced {
        return "This figure has no category axis yet - the import did not bring one. Click where the category axis STARTS and ENDS, then say how many categories, before capturing.".into();
    }
    let i = input;
    let mode = i.mode;
    let config = &i.config;
    let tuple_noun = i.tuple_noun;

    if !i.canvas_has_image {
        return "Open an image to begin - or drag-and-drop / paste one onto the canvas.".into();
    }
    if mode == ToolMode::ImageEdit && !i.figure_captured {
        return "Prep the source: rotate, flip, crop or fine-deskew - then press Capture to freeze the cleaned-up figure.".into();
    }
    // Edit image is tool 1: this first line every user reads once pointed at a renumbered slot
    if !i.figure_captured {
        return "Frame the whole figure in the window (pan / zoom) - rotate / crop / deskew first if needed (tool 1) - then press Capture. What you see is what you capture.".into();
    }
    match i.eyedropper {
        Some(Eyedropper::FindOne) => return "Find this line: click the line on the image - only that line is found and added.".into(),
        Some(Eyedropper::Grid) => return "Eyedropper: click a gridline on the image to sample its color.".into(),
        Some(Eyedropper::Series) => return "Eyedropper: click the series’ curve on the image to take its color.".into(),
        _ => {}
    }
    if mode == ToolMode::ImageEdit {
        if i.crop_mode {
            return if i.has_crop_rect {
                "Crop - Apply to keep the selected area (calibration and points move with it), or adjust the rectangle / Cancel."
            } else {
                "Crop - drag a rectangle over the area to keep."
            }
            .into();
        }
        return "Image - rotate or flip; calibration and points move with the image.".into();
    }
    // measure wins over an in-progress calibration: with the ruler active, the user wants measurement guidance
    if mode == ToolMode::Measure {
        let n = i.pending_measure_count;
        if i.has_active_measure && !i.setting_scale && n == 0 {
            return "Measurement point selected - ↑ ↓ ← → nudge (Shift = coarse); the value updates live. Or click another point.".into();
        }
        if i.setting_scale {
            if i.has_scale_draft {
                return "Set scale - type the real distance between the two points, then Set.".into();
            }
            return if n == 1 { "Set scale - click the second point of a known distance." } else { "Set scale - click the first point of a known distance." }.into();
        }
        if let Some(e) = nonempty(i.measure_error) {
            return e.to_string();
        }
        match i.measure_tool {
            Some(GuidanceMeasureTool::Slope) => {
                // axes_kind, not id: the slope tool works on any XY-class axes (a histogram too)
                if !i.is_calibrated || config.axes_kind != "xy" {
                    return "Slope - calibrate an XY chart first, then click two points on the line.".into();
                }
                return if n == 1 { "Slope - click the second point on the line." } else { "Slope - click the first point on the line." }.into();
            }
            // says which half it can give before the click: a color always, a value only where a key exists
            Some(GuidanceMeasureTool::Colour) => {
                return if i.has_colour_key {
                    "Color - click a pixel to read its color and its value on the key."
                } else {
                    "Color - click a pixel to read its color (no color key calibrated, so there is no value to give)."
                }
                .into();
            }
            Some(GuidanceMeasureTool::Distance) => {
                let unit = i.measure_scale_unit.unwrap_or("pixels - use Set scale for real units");
                return if n == 1 {
                    format!("Distance - click the second point (measuring in {unit}).")
                } else {
                    format!("Distance - click the first point (measuring in {unit}).")
                };
            }
            Some(GuidanceMeasureTool::Angle) => {
                return match n {
                    0 => "Angle - click the vertex.",
                    1 => "Angle - click the first arm.",
                    _ => "Angle - click the second arm.",
                }
                .into();
            }
            _ => {}
        }
        return if n < 3 {
            format!("Area - click polygon corners ({n} placed; need 3+).")
        } else {
            format!("Area - keep clicking corners, then Finish (or Enter) to close ({n} placed).")
        };
    }
    // the Legend card works before calibration too, so it speaks ahead of the walk
    if mode == ToolMode::Legend {
        return "Legend - Mark legend and drag across it corner to corner, or Auto detect legend; Mask an area for anything else that is not data. Drag a corner to adjust it.".into();
    }
    if i.is_calibrating {
        let step = i.current_step.expect("is_calibrating with no current_step");
        let at = format!("Calibration step {}/{} - {}", i.step_index + 1, i.step_count, step.label);
        // the step's own prompt survives a pending pixel: the instruction to confirm is APPENDED, as a new sentence
        let confirm = format!(" Enter the value{}, then press Confirm.", if i.pending_value_field_count > 1 { "s" } else { "" });
        // a reused corner must not tell the user to click it; a type with its own sentence for this state keeps it
        if i.has_pending_pixel {
            if let Some(from) = nonempty(i.pixel_reused_from) {
                let said = match step.reused_prompt {
                    Some(p) => p.to_string(),
                    None => format!("the {from} corner again, reused for you"),
                };
                return format!("{at}: {said}.{confirm}");
            }
            return format!("{at}: {}.{confirm}", step.prompt);
        }
        // do not instruct a click the active tool will drop: only Calibrate places calibration points, so name it
        if mode != ToolMode::Calibrate {
            return format!("{at}: {}. Pick the Calibrate tool first - the active tool does not place calibration points.", step.prompt);
        }
        return format!("{at}: {}", step.prompt);
    }
    if i.is_calibrated {
        let tuple_at = |new: String| match i.current_tuple_index {
            None => new,
            Some(t) => format!(" ({tuple_noun} {})", t + 1),
        };
        match mode {
            ToolMode::Select => {
                let n = i.selected_point_count;
                if n > 0 {
                    return format!(
                        "{n} point{} selected - Del removes them, ↑ ↓ ← → nudge (Shift = coarse), Esc clears. Shift-click adds one.",
                        if n > 1 { "s" } else { "" }
                    );
                }
                if i.data_point_count == 0 {
                    return "No points yet - pick a tool in Data extraction (4) to add some, then come back to Select.".into();
                }
                // a type whose record is LINES: a click on any line picks it
                if config.id == "xy" || config.id == "contour" {
                    return "Click any line to pick it, then click a point or drag a box over its points: Del removes, arrows nudge. To clear wrong bits from several lines at once, drag a box with the Eraser. (Data points only - calibration handles are safe.)".into();
                }
                return "Click a point to select it, or drag a box to select a range. Then Del removes, arrows nudge. (Data points only - calibration handles are safe.)".into();
            }
            ToolMode::PlacePoint => {
                // the point has to exist (the index is UI state and can outlive its points), and it is announced by
                // its READING's number; a cap has none, so selecting one announces no point
                if let Some(idx) = i.active_point_index {
                    let ordinal = reading_ordinals(i.cap_roles)(idx);
                    if idx < i.data_point_count {
                        if let Some(o) = ordinal {
                            return format!("Point {o} selected - ↑ ↓ ← → nudge (Shift = coarse), Q/W step points, Del removes it. Or click to add another.");
                        }
                    }
                }
                // spider: WHERE you click decides the number, so the axis under the cursor is named
                if config.axes_kind == "spider" && i.has_slots {
                    return format!(
                        "Click where the shape crosses the {} axis - how far out along that ray you click IS the number recorded{}.",
                        i.current_group_label,
                        tuple_at(format!(" (starting a new {tuple_noun})"))
                    );
                }
                // bar and span share one gesture, so one sentence with its middle clause swapped; it names neither
                // end (which end is still open is not a fact the gesture needs) but asks for both corners
                if (config.id == "bar" || config.id == "span") && i.has_slots {
                    let middle = if config.id == "bar" {
                        "mark both: the corner away from the baseline gives the value, the other gives the bar’s width. Every bar is measured from the figure’s baseline"
                    } else {
                        "both ends are measured, and neither of them is a baseline: a span IS its two ends"
                    };
                    let tail = match i.current_tuple_index {
                        None => format!(" (starting a new {tuple_noun})"),
                        Some(t) => format!(" ({tuple_noun} {}, one end still to fill)", t + 1),
                    };
                    return format!(
                        "Drag from one corner of the {tuple_noun} to the opposite corner - {middle}{tail}. A single click still works too, filling one end at a time."
                    );
                }
                if config.id == "bubble" {
                    return "Click a bubble: its middle and its width are recorded. One that is not taken whole: drag from one side of it to the other.".into();
                }
                if config.id == "mosaic" && i.has_slots {
                    let open = if i.current_tuple_index.is_some() { " One corner is placed: click the opposite one." } else { "" };
                    return format!("Drag from one corner of a tile to the opposite corner: its width and its height are both recorded.{open}");
                }
                // a type with capture labels already says where to click, so the place is named, not the slot
                if i.has_slots && config.has_capture_labels {
                    return format!("Click to add a point - {}{}.", i.current_group_label, tuple_at(format!(" (new {tuple_noun})")));
                }
                if i.has_slots {
                    return format!("Click to add a point - filling {}{}.", i.current_group_label, tuple_at(format!(" (new {tuple_noun})")));
                }
                if matches!(config.id, "categorical" | "forest") {
                    return "Click each category’s marker in turn - where you click on the value axis IS the number recorded.".into();
                }
                // a heatmap is not captured by clicking the figure: its cells come from a grid
                if config.id == "heatmap" {
                    return if i.heatmap_has_cells {
                        if i.heatmap_cell_picked {
                            "Drag the picked cell’s marker along the color key to set its value, or type over the value itself; right-click it to go back to the key’s number."
                        } else {
                            "Type over a cell’s value to record what you can see; right-click it to go back to the key’s number. Drag a handle beside the figure to move a boundary."
                        }
                    } else if i.heatmap_has_grid {
                        "Press Read cells to record every cell through the color key. Drag a handle beside the figure to move a boundary, or click a cell to inspect it."
                    } else {
                        "Use the Heatmap card to detect the grid and read the cells - a heatmap’s values come from its grid, not from clicking the figure."
                    }
                    .into();
                }
                return "Click anywhere on the image to add a data point. Hold Space or drag the middle button to pan; scroll to zoom.".into();
            }
            ToolMode::Calibrate => {
                if i.has_active_handle {
                    return "Handle selected - ↑ ↓ ← → nudge (Shift = coarse); recalibrates live. Or drag it.".into();
                }
                return "Drag a calibration handle to adjust it (or click one, then ↑ ↓ ← → to nudge), or switch to Place Point to add data.".into();
            }
            ToolMode::SegmentFill => return "Fill a region - click a solid, unbroken curve to trace it automatically.".into(),
            // on a spider or a bar the trace does a different job, and the tip says so
            ToolMode::ColorTrace => {
                return match config.auto_extract_kind {
                    Some("along-axes") => "Color trace - pick the series’ color (or take it from the image with the pipette), set the tolerance, then press Trace: it reads one value per axis, where the color crosses each ray. An axis it can’t read is left for you to place.".to_string(),
                    Some("bounding-box") => format!("Color trace - pick a {tuple_noun} color (or take it from the image with the pipette), set the tolerance, then press Trace: it finds every {tuple_noun} of that color and records its own bounding box. Drag a box on the image to limit the trace to it; a plain click does nothing."),
                    Some("boxes") => format!("Color trace - pick a {tuple_noun} color (or take it from the image with the pipette), set the tolerance, then press Trace: it finds every {tuple_noun} of that color and records each by the marks it is drawn with. Drag a box on the image to limit the trace to it; a plain click does nothing."),
                    _ => "Color trace - pick the series’ color (or take it from the image with the pipette), set the tolerance, then press Trace. Drag a box on the image to limit the trace to it; a plain click does nothing.".to_string(),
                };
            }
            ToolMode::Interpolate => {
                if i.data_point_count == 0 {
                    return "Follow guide points - click a few guide points along one curve; the curve fills in between them.".into();
                }
                if i.active_point_is_anchor {
                    return "Anchor selected - ↑ ↓ ← → nudge (Shift = coarse), Q/W step anchors, Del removes it - the curve refits. Or click to add another.".into();
                }
                return "Follow guide points - click to add a guide point (Q/W to step between anchors); the fill redraws as you go.".into();
            }
            ToolMode::Eraser => {
                return if config.id == "xy" || config.id == "contour" {
                    "Eraser - click a data point to remove it, or drag a box over wrong bits: every point of every line inside it is removed. A click on a selected point removes the whole selection."
                } else {
                    "Eraser - click a data point to remove it, or drag a box: every point inside it is removed. A click on a selected point removes the whole selection."
                }
                .into();
            }
            ToolMode::Extract => return "Data extraction - pick a tool in the card. A click on the figure adds nothing until one is picked.".into(),
            ToolMode::Cut => return "Cut - click a line where it should be cut: it becomes two lines there. A closed line opens at the cut.".into(),
            ToolMode::FindLines => {
                return "Find lines - pick the lines’ color (or take it from the image with the pipette), then press Find lines: every line of that color becomes its own line. A plain click does nothing.".into();
            }
            // without this branch a calibrated chart in this mode fell through to the uncalibrated fallback
            ToolMode::ErrorBars => {
                if i.data_point_count == 0 {
                    return "Error bars - place the data points first (Data extraction, 4), then drag from a point out to its cap.".into();
                }
                return "Error bars - drag from a data point out to its error cap; a cap is placed on each side, the lower one mirrored as a starting position, and either cap can be dragged where the figure draws it. Or press Find error bars to measure them all from the figure.".into();
            }
            ToolMode::Pan => return "Pan and zoom only - pick a tool from the left rail to edit.".into(),
            _ => {}
        }
    }
    // the walk's ending: every step placed, and the axes not built until Calibrate is pressed
    "Every calibration point is placed - press Calibrate to build the axes. Or drag a handle to adjust one first.".into()
}

/// The tips bar sentence as rendered: the branch above, plus the capture cursor's slot where that adds information
/// (one location for the hint). The note is left off when the sentence already names the slot, before
/// calibration, on the Legend card (which captures nothing) and in Data extraction with no tool picked.
pub fn guidance_tip(input: &GuidanceTipInput) -> String {
    let base = guidance_tip_base(input);
    let note = match nonempty(input.capture_progress_text) {
        Some(text)
            if input.is_calibrated
                && input.has_slots
                && input.mode != ToolMode::Legend
                && input.mode != ToolMode::Extract
                && !base.contains(input.current_group_label) =>
        {
            format!(" - {}", text.strip_prefix("Next: ").unwrap_or(text))
        }
        _ => String::new(),
    };
    base + &note
}

/// The empty data table's hint, matched to the ACTIVE TOOL, so it never contradicts the tips bar (a plain click is
/// inert in the auto-extract modes) nor names a gesture the type does not have.
pub fn no_points_hint(mode: ToolMode, config: &GuidanceConfig, heatmap_has_grid: bool) -> String {
    // true in every mode: a heatmap's cells are never placed by hand; and it stops naming work already done
    if config.id == "heatmap" {
        return if heatmap_has_grid {
            "No cells yet - press Read cells to record every cell through the color key. Drag a boundary handle first if the grid needs adjusting."
        } else {
            "No points yet - a heatmap is read from its grid: use the Heatmap card to detect the grid, then Read cells."
        }
        .into();
    }
    match mode {
        ToolMode::ColorTrace => return "No points yet - pick the series’ color, then press Trace. A plain click on the image does nothing here.".into(),
        ToolMode::FindLines => return "No lines yet - pick the lines’ color, then press Find lines. A plain click on the image does nothing here.".into(),
        ToolMode::SegmentFill => return "No points yet - click the curve on the image to flood-fill it.".into(),
        ToolMode::Interpolate => return "No points yet - click a few guide points along one curve.".into(),
        _ => {}
    }
    // a categorical line has no bars, and mirrors the tips bar's wording for its gesture
    if matches!(config.id, "categorical" | "forest") {
        return if mode == ToolMode::PlacePoint {
            "No points yet - click each category’s marker in turn to record its value."
        } else {
            "No points yet - pick Place points in Data extraction (4) and click each category’s marker."
        }
        .into();
    }
    // a span is dragged exactly as a bar is
    if mode == ToolMode::PlacePoint {
        return if config.id == "bar" || config.id == "span" {
            format!(
                "No points yet - drag from one corner of a {} to the opposite corner (or click twice) to record it.",
                if config.id == "span" { "span" } else { "bar" }
            )
        } else if config.axes_kind == "bar" {
            "No points yet - click the end of each bar to record its value.".into()
        } else {
            "No points yet - click on the image to add data points.".into()
        };
    }
    // a canvas click adds nothing in the remaining modes, so point at the card that does capture, naming no tool
    if mode == ToolMode::Extract {
        return "No points yet - pick a tool in the Data extraction card.".into();
    }
    "No points yet - pick a tool in Data extraction (4).".into()
}
