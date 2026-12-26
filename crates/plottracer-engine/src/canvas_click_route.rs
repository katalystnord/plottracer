//! Rust port of `engine/canvasClickRoute.ts`: what a bare click on the figure MEANS; carrying it out stays in the
//! UI. Place Point is the router's fallthrough, and a mode with no branch of its own once silently fabricated raw
//! points in the active series, so every `Ignore` here is a defensive no-add guard. The property that matters:
//! only Place Point may add.

use crate::tool_mode::ToolMode;

/// The eyedropper's targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EyedropperTarget {
    Grid,
    Series,
    Trace,
    FindOne,
}

impl EyedropperTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Series => "series",
            Self::Trace => "trace",
            Self::FindOne => "find-one",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanvasClickRoute {
    /// One sampler, routed by target: it intercepts before any tool.
    SampleColour(EyedropperTarget),
    /// The click does nothing, deliberately.
    Ignore,
    /// Select never adds; a click on empty canvas clears instead.
    ClearSelection,
    Measure,
    /// Capture is mandatory step 1: refuse, and say what to do.
    CaptureFirst { message: String },
    Calibrate,
    SegmentFill,
    Interpolate,
    /// Pick the CELL under the cursor: a heatmap's values come from its grid, so a click there identifies a cell and
    /// never reaches the add-point fallthrough.
    SelectCell,
    /// Cut the line nearest the click there.
    Cut,
    AddPoint,
}

impl CanvasClickRoute {
    /// The TypeScript's `kind`.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::SampleColour(_) => "sample-colour",
            Self::Ignore => "ignore",
            Self::ClearSelection => "clear-selection",
            Self::Measure => "measure",
            Self::CaptureFirst { .. } => "capture-first",
            Self::Calibrate => "calibrate",
            Self::SegmentFill => "segment-fill",
            Self::Interpolate => "interpolate",
            Self::SelectCell => "select-cell",
            Self::Cut => "cut",
            Self::AddPoint => "add-point",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasClickInput {
    /// Armed eyedropper, or None. Outranks every tool.
    pub eyedropper: Option<EyedropperTarget>,
    pub mode: ToolMode,
    /// The figure of record has been frozen.
    pub figure_captured: bool,
    /// Is there an image at all? None assumes there is (what every caller before this meant). Distinct from
    /// `figure_captured`, as the rail's own two refusals are.
    pub has_image: Option<bool>,
    /// This type's record is a matrix read from a grid, so a click identifies a cell.
    pub reads_cells_from_a_grid: Option<bool>,
}

/// The one mode a bare canvas click may turn into a data point.
pub const ADDS_POINT_ON_CLICK: [ToolMode; 1] = [ToolMode::PlacePoint];

/// The refusal while the figure is not yet captured.
pub const CAPTURE_FIRST: &str =
    "Capture the figure first - frame the whole figure in the window, then press \u{201c}Capture figure\u{201d}. What you see is what you capture.";

pub fn route_canvas_click(input: &CanvasClickInput) -> CanvasClickRoute {
    use CanvasClickRoute as R;
    if let Some(t) = input.eyedropper {
        return R::SampleColour(t);
    }
    let cells = input.reads_cells_from_a_grid == Some(true);
    match input.mode {
        // pan, the Data extraction card with nothing picked, the Legend card (drag only), error bars (a drag),
        // By colour (its Trace button), Find lines (its button), the eraser (a marker click) and image edit (card
        // buttons): a bare click must not add
        ToolMode::Pan
        | ToolMode::Extract
        | ToolMode::Legend
        | ToolMode::ErrorBars
        | ToolMode::ColorTrace
        | ToolMode::FindLines
        | ToolMode::Eraser
        | ToolMode::ImageEdit => R::Ignore,
        ToolMode::Cut => R::Cut,
        // Select never adds; except on a matrix type, where Select is the one tool that must select
        ToolMode::Select => {
            if cells {
                R::SelectCell
            } else {
                R::ClearSelection
            }
        }
        ToolMode::Measure => R::Measure,
        ToolMode::Calibrate => {
            // an empty app has nothing to refuse: the canvas's empty state already says what to do
            if input.has_image == Some(false) {
                R::Ignore
            } else if !input.figure_captured {
                R::CaptureFirst { message: CAPTURE_FIRST.into() }
            } else {
                R::Calibrate
            }
        }
        ToolMode::SegmentFill => R::SegmentFill,
        ToolMode::Interpolate => R::Interpolate,
        // last, so every mode above keeps its meaning: a matrix type only changes what the fallthrough means
        ToolMode::PlacePoint => {
            if cells {
                R::SelectCell
            } else {
                R::AddPoint
            }
        }
    }
}

/// Which index is the point just placed at this pixel? Not "the last one": insert-in-place can splice a new point
/// into the middle. `fallback_last` is the snapped case (a spider capture lands on its ray and always appends), and
/// then the last index is right; without it the answer is None rather than a guess. (An empty list with the
/// fallback answers -1, as the TypeScript's `length - 1` does.)
pub fn index_of_placed_point(points: &[(f64, f64)], px: f64, py: f64, fallback_last: bool) -> Option<i64> {
    if let Some(i) = points.iter().position(|&(x, y)| x == px && y == py) {
        return Some(i as i64);
    }
    if fallback_last { Some(points.len() as i64 - 1) } else { None }
}
