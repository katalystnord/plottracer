//! Rust port of `engine/toolMode.ts`: the tool rail's vocabulary, and the pure decisions that read it.
//!
//! The graph type is taken as plain data ([`ToolModeConfig`], the fields of `AxesTypeConfig` these read), since the
//! config types live with `calibration_session` / `axes_type_configs`.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolMode {
    Pan,
    Calibrate,
    PlacePoint,
    Select,
    Eraser,
    SegmentFill,
    ColorTrace,
    Measure,
    ImageEdit,
    ErrorBars,
    Interpolate,
    FindLines,
    Cut,
    /// The Data extraction card is open and none of its tools is picked: a click adds nothing.
    Extract,
    /// The Legend card is open: legend and masked areas are marked by a drag, never a click.
    Legend,
}

impl ToolMode {
    pub const ALL: [ToolMode; 15] = [
        ToolMode::Pan,
        ToolMode::Calibrate,
        ToolMode::PlacePoint,
        ToolMode::Select,
        ToolMode::Eraser,
        ToolMode::SegmentFill,
        ToolMode::ColorTrace,
        ToolMode::Measure,
        ToolMode::ImageEdit,
        ToolMode::ErrorBars,
        ToolMode::Interpolate,
        ToolMode::FindLines,
        ToolMode::Cut,
        ToolMode::Extract,
        ToolMode::Legend,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ToolMode::Pan => "pan",
            ToolMode::Calibrate => "calibrate",
            ToolMode::PlacePoint => "place-point",
            ToolMode::Select => "select",
            ToolMode::Eraser => "eraser",
            ToolMode::SegmentFill => "segment-fill",
            ToolMode::ColorTrace => "color-trace",
            ToolMode::Measure => "measure",
            ToolMode::ImageEdit => "image-edit",
            ToolMode::ErrorBars => "error-bars",
            ToolMode::Interpolate => "interpolate",
            ToolMode::FindLines => "find-lines",
            ToolMode::Cut => "cut",
            ToolMode::Extract => "extract",
            ToolMode::Legend => "legend",
        }
    }

    pub fn parse(s: &str) -> Option<ToolMode> {
        ToolMode::ALL.into_iter().find(|m| m.as_str() == s)
    }
}

/// A graph type's declared auto-extract capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoExtractKind {
    Curve,
    AlongAxes,
    BoundingBox,
    Boxes,
    None,
}

impl AutoExtractKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "curve" => Some(Self::Curve),
            "along-axes" => Some(Self::AlongAxes),
            "bounding-box" => Some(Self::BoundingBox),
            "boxes" => Some(Self::Boxes),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// The fields of a graph type's config these decisions read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ToolModeConfig {
    pub id: String,
    pub auto_extract_kind: Option<AutoExtractKind>,
    pub auto_extract_refusal: Option<String>,
    pub tuple_noun: Option<String>,
}

use ToolMode as T;

/// The modes fronted by the single Auto-extract tool; Find lines first, because where it applies it does the whole
/// job in one press.
pub const AUTO_EXTRACT_MODES: [ToolMode; 4] = [T::FindLines, T::SegmentFill, T::ColorTrace, T::Interpolate];

/// The Data extraction card's tools, in the order David settled.
pub const DATA_EXTRACTION_TOOLS: [ToolMode; 6] = [T::FindLines, T::ColorTrace, T::SegmentFill, T::Interpolate, T::PlacePoint, T::Cut];
/// The card's modes: open with none picked, then its tools.
pub const DATA_EXTRACTION_MODES: [ToolMode; 7] =
    [T::Extract, T::FindLines, T::ColorTrace, T::SegmentFill, T::Interpolate, T::PlacePoint, T::Cut];

/// Which of the card's tools apply to a graph type; the others are greyed in their place. A Trace Challenge round
/// (`by_hand`) is traced by hand, so the automatic tools are greyed. A heatmap's cells are read at the end of the
/// calibration card, so it has none.
pub fn data_extraction_tools_for(config: &ToolModeConfig, by_hand: bool) -> Vec<ToolMode> {
    if config.id == "heatmap" {
        return Vec::new();
    }
    let auto = if by_hand { Vec::new() } else { auto_extract_modes_for(config.auto_extract_kind, Some(&config.id)) };
    DATA_EXTRACTION_TOOLS
        .into_iter()
        .filter(|&m| auto.contains(&m) || m == T::PlacePoint || (m == T::Cut && find_lines_kind(&config.id).is_some()))
        .collect()
}

/// Why an automatic tool is greyed during a Trace Challenge round.
pub const BY_HAND_REASON: &str = "The Trace Challenge is traced by hand.";

/// Each Data extraction tool's name in the card.
pub fn data_extraction_label(m: ToolMode) -> Option<&'static str> {
    match m {
        T::FindLines => Some("Find lines"),
        T::ColorTrace => Some("Color trace"),
        T::SegmentFill => Some("Fill a region"),
        T::Interpolate => Some("Follow guide points"),
        T::PlacePoint => Some("Place points"),
        T::Cut => Some("Split a line"),
        _ => None,
    }
}

/// Why the Data extraction card greys one of its tools, as its hover says it, or None when the tool applies. The
/// card and an agent's refusal both read this, so they cannot say different things. By the type's KIND, so a new
/// type of that kind says why without being remembered; there is no generic fallback.
pub fn data_extraction_tool_greyed(m: ToolMode, config: &ToolModeConfig, by_hand: bool) -> Option<String> {
    if data_extraction_tools_for(config, by_hand).contains(&m) {
        return None;
    }
    if by_hand {
        return Some(BY_HAND_REASON.into());
    }
    if config.id == "heatmap" {
        return Some("A heatmap is read from its grid: Read cells, at the end of the calibration card.".into());
    }
    if (m == T::FindLines || m == T::Cut) && find_lines_kind(&config.id).is_none() {
        return Some("Only where lines are the record (XY, Contour).".into());
    }
    if config.id == "bubble" {
        return Some("A bubble is recorded by its middle and its width, and a fill or a guide curve gives neither. Color trace reads every bubble of one color; Place points takes the one you click.".into());
    }
    let noun = config.tuple_noun.as_deref().unwrap_or("bar");
    Some(match config.auto_extract_kind.unwrap_or(AutoExtractKind::Curve) {
        AutoExtractKind::BoundingBox => format!(
            "A {noun} is recorded by its ends, and a fill or a guide curve gives a shape\u{2019}s middle. Color trace reads every {noun} of one color whole; Place points marks one by hand."
        ),
        AutoExtractKind::Boxes => format!(
            "A {noun} is recorded by the marks it is drawn with, and a fill or a guide curve gives a shape\u{2019}s middle. Color trace reads every {noun} of one color whole; Place points marks one by hand."
        ),
        AutoExtractKind::AlongAxes => format!(
            "A {noun} is read where it crosses each spoke, and a fill or a guide curve does not follow the spokes. Color trace reads a color once per spoke; Place points marks the crossings by hand."
        ),
        _ => config.auto_extract_refusal.clone().unwrap_or_default(),
    })
}

/// What Find lines finds on a graph type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindLinesKind {
    Curves,
    Contours,
}

impl FindLinesKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Curves => "curves",
            Self::Contours => "contours",
        }
    }
}

/// Does Find lines apply to this graph type, and as what? Only where the record is LINES on a plain x/y plane: XY
/// curves (which may cross) and contour lines (which never cross). By id, because Histogram and Heatmap spread XY's
/// config and would silently inherit a flag.
pub fn find_lines_kind(config_id: &str) -> Option<FindLinesKind> {
    match config_id {
        "xy" => Some(FindLinesKind::Curves),
        "contour" => Some(FindLinesKind::Contours),
        _ => None,
    }
}

/// Which Auto-extract modes apply to a declared kind: a curve (the default) offers all (Find lines only where it
/// applies), along-axes and bounding-box have exactly one sensible path (By colour), and none offers none.
pub fn auto_extract_modes_for(kind: Option<AutoExtractKind>, config_id: Option<&str>) -> Vec<ToolMode> {
    match kind.unwrap_or(AutoExtractKind::Curve) {
        AutoExtractKind::None => Vec::new(),
        AutoExtractKind::Curve => AUTO_EXTRACT_MODES
            .into_iter()
            .filter(|&m| m != T::FindLines || config_id.is_some_and(|id| find_lines_kind(id).is_some()))
            .collect(),
        _ => vec![T::ColorTrace],
    }
}

/// The tools that open a card of their own: the left fold-outs, and Calibrate.
const TOOLS_WITH_A_CARD: [ToolMode; 12] = [
    T::Legend,
    T::ImageEdit,
    T::ErrorBars,
    T::Measure,
    T::Calibrate,
    T::Extract,
    T::FindLines,
    T::ColorTrace,
    T::SegmentFill,
    T::Interpolate,
    T::PlacePoint,
    T::Cut,
];

/// The tool left picked when a card is closed by clicking its rail icon again: the tool used before, unless that
/// tool has a card of its own, then Pan. Closing a card never opens another one.
pub fn tool_after_closing_card(before: ToolMode) -> ToolMode {
    if TOOLS_WITH_A_CARD.contains(&before) { T::Pan } else { before }
}
