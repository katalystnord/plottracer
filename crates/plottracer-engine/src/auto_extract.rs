//! Rust port of `engine/autoExtract.ts`: [Auto-extract all series] on the Data extraction card. It is no tool of its
//! own: each series the legend names is read by one of the card's existing tools, on the color beside its name, into
//! a series of that name. This module decides, per legend entry, which tool and which series; the UI runs the tools.
//! Where no legend is marked, the entries come from the figure itself: a bar chart's bar colors
//! (`entries_from_bars`), a line or scatter chart's inks (`entries_from_inks`).

use plottracer_core::reading_record::note;
use serde_json::json;
use plottracer_core::algorithms::detected_bars::DETECTED_BAR_SCORE;
use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::line_style::paper_colour;
use plottracer_core::model::math_functions::js::trim;

use crate::legend_read::{LegendEntry, Rgb, SampleKind};
use crate::tool_mode::{auto_extract_modes_for, find_lines_kind, AutoExtractKind, ToolMode, BY_HAND_REASON};

/// Find lines; Colour trace's Scattered points; Colour trace as the type reads its shapes (bars, a spider's polygon,
/// a curve where Find lines does not read).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoExtractTool {
    Lines,
    Points,
    Shapes,
}

impl AutoExtractTool {
    pub fn as_str(self) -> &'static str {
        match self {
            AutoExtractTool::Lines => "lines",
            AutoExtractTool::Points => "points",
            AutoExtractTool::Shapes => "shapes",
        }
    }
}

/// The series a step reads into: an existing one by its index (emptied first), or a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadInto {
    Series(usize),
    New,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AutoExtractStep {
    Read {
        entry: usize,
        name: String,
        colour: Rgb,
        tool: AutoExtractTool,
        into: ReadInto,
        /// Other entries in the same ink, read by this step and told apart by their line style or marker.
        shares: Option<Vec<usize>>,
    },
    /// An entry read by another entry's step, which shares its ink.
    ReadWith { entry: usize, name: String, read_with: usize },
    Skip { entry: usize, name: String, skip: String },
}

/// The fields of a graph type's config these decisions read (a seam: `AxesTypeConfig` and the tool mode config both
/// carry them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoExtractConfig<'a> {
    pub id: &'a str,
    pub auto_extract_kind: Option<AutoExtractKind>,
}

/// The tools Auto-extract can use on a graph type; none means the button is grayed in its place.
pub fn auto_extract_tools(config: &AutoExtractConfig) -> Vec<AutoExtractTool> {
    use AutoExtractTool::*;
    if config.id == "heatmap" {
        return Vec::new();
    }
    // no tool of the card reads one, as each category is one click; read whole, a line is traced and its height is
    // recorded at each name (new in 3.8)
    if config.id == "categorical" {
        return vec![Lines, Points];
    }
    let kind = config.auto_extract_kind.unwrap_or(AutoExtractKind::Curve);
    if kind == AutoExtractKind::None {
        return Vec::new();
    }
    if kind != AutoExtractKind::Curve {
        return if auto_extract_modes_for(Some(kind), Some(config.id)).contains(&ToolMode::ColorTrace) { vec![Shapes] } else { Vec::new() };
    }
    // where Find lines does not read (polar, ternary, map, CCR), a line is Colour trace's curve reading
    if find_lines_kind(config.id).is_some() {
        vec![Lines, Points]
    } else {
        vec![Shapes, Points]
    }
}

/// Why [Auto-extract all series] is grayed on a type no card tool reads by color, as its hover says it.
pub const AUTO_EXTRACT_ALL_GREYED: &str = "No tool on this card reads a series of this graph type by its color.";

/// Why [Auto-extract all series] is grayed, or None when it applies (the card's hover and an agent both read this).
pub fn auto_extract_all_greyed(config: &AutoExtractConfig, by_hand: bool) -> Option<&'static str> {
    if by_hand {
        return Some(BY_HAND_REASON);
    }
    if auto_extract_tools(config).is_empty() {
        Some(AUTO_EXTRACT_ALL_GREYED)
    } else {
        None
    }
}

/// The tool for one series: a line in the legend is read as a line, a marker as points; with no sample known (a
/// picture's legend), the type's first.
fn tool_for(tools: &[AutoExtractTool], sample: Option<SampleKind>) -> AutoExtractTool {
    let want = match sample {
        Some(SampleKind::Line) => Some(AutoExtractTool::Lines),
        Some(SampleKind::Marker) => Some(AutoExtractTool::Points),
        _ => None,
    };
    match want {
        Some(w) if tools.contains(&w) => w,
        _ => tools[0],
    }
}

/// Closer than this in RGB, two inks are one color to a color reader.
pub const SAME_INK: f64 = 40.0;

/// The same between fills: neighboring shades of one color are often series of their own.
pub const SAME_FILL: f64 = plottracer_core::algorithms::mosaic_read::OTHER;

fn dist(a: &[f64], b: &[f64]) -> f64 {
    v8::hypot(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

/// A series already in the session, as the plan reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanSeries {
    pub index: usize,
    pub name: String,
    pub point_count: usize,
    pub color: Option<Vec<f64>>,
}

/// One step per legend entry. A color is never read twice (two entries in one ink would each read both series):
/// the second is skipped with the reason, except that lines in one ink are told apart by their style and markers by
/// their shape, so the first entry's step reads the ink for all of them (`shares`). An entry with no name is called
/// after the series it goes into, else the next "Series N" that no series and no entry already has.
pub fn plan_auto_extract(config: &AutoExtractConfig, entries: &[LegendEntry], series: &[PlanSeries]) -> Vec<AutoExtractStep> {
    let tools = auto_extract_tools(config);
    let same = if matches!(config.id, "mosaic" | "bubble") { SAME_FILL } else { SAME_INK };
    if tools.is_empty() {
        return Vec::new();
    }
    let names: Vec<String> = entries.iter().map(|e| trim(&e.name).to_string()).collect();
    let mut claimed: Vec<usize> = Vec::new();
    struct ReadBy {
        colour: Rgb,
        name: String,
        entry: usize,
        tool: AutoExtractTool,
    }
    let mut read_by: Vec<ReadBy> = Vec::new();
    let mut taken: Vec<String> = series.iter().map(|s| trim(&s.name).to_string()).collect();
    taken.extend(names.iter().filter(|n| !n.is_empty()).cloned());
    let next_free = |taken: &mut Vec<String>| -> String {
        let mut k = 1;
        while taken.contains(&format!("Series {k}")) {
            k += 1;
        }
        let name = format!("Series {k}");
        taken.push(name.clone());
        name
    };
    let mut steps: Vec<AutoExtractStep> = Vec::with_capacity(entries.len());
    for (i, e) in entries.iter().enumerate() {
        let mut name = names[i].clone();
        let Some(c) = e.colour else {
            if name.is_empty() {
                name = next_free(&mut taken);
            }
            let skip = format!("No color was found beside “{name}” in the legend, so it was not read. Pick its color from the figure with Find lines or Color trace.");
            steps.push(AutoExtractStep::Skip { entry: i, name, skip });
            continue;
        };
        let first = read_by.iter().find(|q| dist(&q.colour, &c) < same);
        let tool = tool_for(&tools, e.sample);
        if let Some(f) = first {
            if f.tool == tool && (tool == AutoExtractTool::Lines || tool == AutoExtractTool::Points) {
                let read_with = f.entry;
                if name.is_empty() {
                    name = next_free(&mut taken);
                }
                steps.push(AutoExtractStep::ReadWith { entry: i, name, read_with });
                continue;
            }
            let first_name = f.name.clone();
            if name.is_empty() {
                name = next_free(&mut taken);
            }
            let skip = format!("Same color as {first_name}, so color cannot tell them apart: its data was all read into {first_name}. Move each to its own series in the series list.");
            steps.push(AutoExtractStep::Skip { entry: i, name, skip });
            continue;
        }
        // the series of that name (read again, it is replaced); an entry with no name, the series of its color (read
        // again, it is replaced, never a second copy); else an empty series no entry names; else a new one
        let free = |s: &&PlanSeries| !claimed.contains(&s.index);
        let by_name = if !name.is_empty() { series.iter().filter(free).find(|s| trim(&s.name) == name) } else { None };
        let by_colour = if name.is_empty() {
            series.iter().filter(free).find(|s| s.point_count > 0 && s.color.as_deref().is_some_and(|col| dist(col, &c) < same))
        } else {
            None
        };
        let empty = series.iter().filter(free).find(|s| s.point_count == 0 && !names.iter().any(|n| n == trim(&s.name)));
        let into_series = by_name.or(by_colour).or(empty);
        let into = into_series.map_or(ReadInto::New, |s| ReadInto::Series(s.index));
        if let ReadInto::Series(k) = into {
            claimed.push(k);
        }
        if name.is_empty() {
            name = match into_series {
                Some(s) => trim(&s.name).to_string(),
                None => next_free(&mut taken),
            };
        }
        read_by.push(ReadBy { colour: c, name: name.clone(), entry: i, tool });
        steps.push(AutoExtractStep::Read { entry: i, name, colour: c, tool, into, shares: None });
    }
    // the step that reads an ink says which other entries it reads for
    for k in 0..steps.len() {
        if let AutoExtractStep::ReadWith { entry, read_with, .. } = steps[k] {
            if let AutoExtractStep::Read { shares, .. } = &mut steps[read_with] {
                shares.get_or_insert_with(Vec::new).push(entry);
            }
        }
    }
    steps
}

fn counted(n: f64, one: &str, many: &str) -> String {
    format!("{} {}", v8::num_to_string(n), if n == 1.0 { one } else { many })
}

/// A count of a type's record shapes, in the type's own noun (bar, bin, box, ...).
pub fn shapes_counted(n: f64, noun: &str) -> String {
    let many = if noun.ends_with('x') { format!("{noun}es") } else { format!("{noun}s") };
    counted(n, noun, &many)
}

/// What one series' read produced, for its report line.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadCounts<'a> {
    pub points: f64,
    pub lines: Option<f64>,
    pub gaps: Option<f64>,
    /// A type whose record is shapes (a bar is two corners) counts the shapes, not their corners.
    pub shapes: Option<(f64, &'a str)>,
}

/// One series' line in the Auto-extract report: its name and what was read. No places: a problem is said once, in
/// Places to check.
pub fn auto_extract_line(name: &str, read: &ReadCounts) -> String {
    let mut parts = Vec::new();
    if let Some(l) = read.lines {
        parts.push(counted(l, "line", "lines"));
    }
    parts.push(match read.shapes {
        Some((count, noun)) => shapes_counted(count, noun),
        None => counted(read.points, "point", "points"),
    });
    // a zero or NaN gap count is not said
    if let Some(g) = read.gaps.filter(|g| *g != 0.0 && !g.is_nan()) {
        parts.push(format!("{} bridged", counted(g, "gap", "gaps")));
    }
    format!("{name}: {}", parts.join(", "))
}

/// A series that could not be read: a few words, the reason being one entry in Places to check.
pub fn auto_extract_not_read(name: &str) -> String {
    format!("{name}: not read, see Places to check")
}

/// What Auto-extract says where it read markers that carry error bars: not data, and the control that records them.
pub fn error_bars_seen_text(name: &str, count: f64) -> String {
    format!(
        "{name}: {} of its points {}, not read as data. To record them, open Error bars (6), name them as the caption does, and press Find error bars and bands.",
        v8::num_to_string(count),
        if count == 1.0 { "has an error bar" } else { "have error bars" }
    )
}

/// The same for a line with a shaded band around it, whose edges may be drawn as lines and were read as such.
pub fn band_seen_text(name: &str, edges_left_out: usize) -> String {
    let edges = if edges_left_out > 0 { " Its edges are drawn as lines, and were not kept as series." } else { "" };
    format!("{name}: a shaded band lies around it.{edges} To record its edges, open Error bars (6), name them as the caption does, and press Find error bars and bands.")
}

/// Said once under every series' line: where the places to check are, when there are some, and the undo.
pub fn auto_extract_footer(any_places: bool) -> String {
    format!("{}Undo takes the whole read back.", if any_places { "Places to check are listed on the right. " } else { "" })
}

/// A detector's bar box, with its score when it has one (none counts as sure).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoredBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub score: Option<f64>,
}

/// A rectangle in image pixels (the data area).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AreaRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// The 5-bit-a-channel key of a color, and the color at a key's middle.
fn key_of(r: u8, g: u8, b: u8) -> usize {
    ((r as usize >> 3) << 10) | ((g as usize >> 3) << 5) | (b as usize >> 3)
}
fn centre_of(k: usize) -> Rgb {
    [(((k >> 10) & 31) * 8 + 4) as f64, (((k >> 5) & 31) * 8 + 4) as f64, ((k & 31) * 8 + 4) as f64]
}

/// Counts per key, remembering the order keys were first met (JavaScript's `Map` iteration order).
struct KeyCounts {
    count: Vec<u32>,
    order: Vec<usize>,
}
impl KeyCounts {
    fn new() -> Self {
        KeyCounts { count: vec![0; 1 << 15], order: Vec::new() }
    }
    fn add(&mut self, k: usize) {
        if self.count[k] == 0 {
            self.order.push(k);
        }
        self.count[k] += 1;
    }
}

/// The commonest color of a box's middle half: a hatch or an outline leaves the fill the commonest. None for a box with no
/// pixel there.
pub(crate) fn commonest_inside(b: &IBox, data: &[u8], width: usize, height: usize) -> Option<Rgb> {
    let (w, h) = (b.x1 - b.x0, b.y1 - b.y0);
    let x0 = v8::max(0.0, v8::round(b.x0 + w / 4.0));
    let x1 = v8::min(width as f64, v8::round(b.x1 - w / 4.0));
    let y0 = v8::max(0.0, v8::round(b.y0 + h / 4.0));
    let y1 = v8::min(height as f64, v8::round(b.y1 - h / 4.0));
    let mut counts = KeyCounts::new();
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            let i = (y as usize * width + x as usize) * 4;
            counts.add(key_of(data[i], data[i + 1], data[i + 2]));
            x += 1.0;
        }
        y += 1.0;
    }
    let (mut best, mut n) = (None, 0u32);
    for &k in &counts.order {
        if counts.count[k] > n {
            n = counts.count[k];
            best = Some(k);
        }
    }
    best.map(centre_of)
}

/// A bar chart's series where no legend is marked: one entry per bar color the detector's sure bars show
/// (`DETECTED_BAR_SCORE`, center in the data area), in the order the bars stand, each with no name, for
/// `plan_auto_extract`. The color is the commonest of each box's middle half (a hatch or an outline leaves the fill
/// the commonest); a box whose middle is the paper (or a masked area, blanked to it) is no bar of a color.
///
/// Each entry's `text_box` is its bar's box (the TypeScript passes the detector's object through, score included;
/// only the box is carried here).
pub fn entries_from_bars(bars: &[ScoredBox], data: &[u8], width: usize, height: usize, data_area: Option<AreaRect>) -> Vec<LegendEntry> {
    let paper = paper_colour(data, width, height);
    let fill_of = |b: &ScoredBox| commonest_inside(&IBox { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 }, data, width, height).filter(|c| dist(c, &paper) >= SAME_INK);
    let in_area = |b: &ScoredBox| match data_area {
        None => true,
        Some(a) => {
            let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
            cx >= a.x && cx <= a.x + a.width && cy >= a.y && cy <= a.y + a.height
        }
    };
    let mut sure: Vec<ScoredBox> = bars.iter().filter(|b| b.score.unwrap_or(1.0) >= DETECTED_BAR_SCORE && in_area(b)).copied().collect();
    v8::sort_by(&mut sure, |p, q| {
        let d = p.x0 - q.x0;
        if d != 0.0 && !d.is_nan() {
            d
        } else {
            p.y0 - q.y0
        }
    });
    let mut colours: Vec<(Rgb, ScoredBox)> = Vec::new();
    for b in sure {
        let Some(c) = fill_of(&b) else { continue };
        if colours.iter().any(|(q, _)| dist(q, &c) < SAME_INK) {
            continue;
        }
        colours.push((c, b));
    }
    colours
        .into_iter()
        .map(|(colour, b)| LegendEntry {
            name: String::new(),
            colour: Some(colour),
            sample: Some(SampleKind::Swatch),
            text_box: IBox { x0: b.x0, y0: b.y0, x1: b.x1, y1: b.y1 },
            sample_box: None,
        })
        .collect()
}

/// The markers of an ink that carry an error bar of their own ink, counted, and where the first is. Not data; said,
/// so they can be recorded with Error bars.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ErrorBarsSeen {
    pub count: usize,
    pub at: [f64; 2],
}

/// An entry read from the inks: the legend entry, and the error bars its markers carry when there are some (the
/// TypeScript's `LegendEntry.errorBars`; `legend_read::LegendEntry` does not carry that field, so it travels here).
#[derive(Debug, Clone, PartialEq)]
pub struct InkEntry {
    pub entry: LegendEntry,
    pub error_bars: Option<ErrorBarsSeen>,
}

/// Whether one piece of an ink is a marker on its error bar: along its long side a narrow stem (at most 4 px) for
/// most of its length, with exactly one compact wide stretch (the marker, at least 4 px each way); a cap is wide but
/// at most 3 px thick, so caps do not count as a second marker. `own` holds the piece's pixels as indices into a
/// `w`-wide grid.
fn marker_on_bar(own: &[usize], w: usize, across: usize, tall: usize, px0: usize, py0: usize) -> bool {
    let vertical = tall >= across;
    let long = if vertical { tall } else { across };
    if long < 2 * tall.min(across) || long < 16 {
        return false;
    }
    let mut width = vec![0usize; long];
    for &q in own {
        let (x, y) = (q % w, q / w);
        width[if vertical { y - py0 } else { x - px0 }] += 1;
    }
    let mut sorted = width.clone();
    sorted.sort_unstable();
    let stem = sorted[long / 2];
    if !(1..=4).contains(&stem) {
        return false;
    }
    let wide = stem + 3;
    let (mut runs, mut run, mut marker_runs, mut marker_rows) = (0, 0, 0, 0);
    for i in 0..=long {
        if i < long && width[i] >= wide {
            run += 1;
        } else {
            if run > 0 {
                runs += 1;
            }
            if run >= 4 {
                marker_runs += 1;
                marker_rows = run;
            }
            run = 0;
        }
    }
    marker_runs == 1 && marker_rows * 2 < long && runs <= 3
}

/// A line or scatter chart's series where no legend is marked: the inks in the data area (searched 3 px inside it,
/// clear of its frame), each an entry with no name, the most ink first.
///
/// - An ink is a color within SAME_INK of the commonest color of its pixels. A color on the way from the paper to a
///   stronger ink is that ink's anti-aliased edge, and no series.
/// - An ink that fills an area is the shade of a band, or of bands over each other, and no series where there is another.
/// - A color between two inks that each have ten times its pixels, and in short pieces on one of them, is where they cross.
/// - A series spreads across the data area: its ink spans at least a fifth of its width or height (ink in one small
///   part is a legend's text inside the plot, or an annotation).
/// - A marker and its error bar are one piece: an ink of pieces that are a narrow stem with one compact wide part,
///   and no other long piece, is markers, and its bars are counted to be said, not read.
/// - Otherwise an ink with one long piece (a fifth of the larger side) is a line; one in small compact pieces at least
///   4 px across is markers; anything else (dashes, dots) a line.
///
/// A thin line may leave no ink by that: its shades are each the edge of a darker one, and the darkest is a few pixels
/// that spread nowhere. Then only an ink that spreads itself counts as the darker one.
pub fn entries_from_inks(data: &[u8], width: usize, height: usize, data_area: AreaRect) -> Vec<InkEntry> {
    let found = inks_in(data, width, height, data_area, false);
    if found.is_empty() { inks_in(data, width, height, data_area, true) } else { found }
}

/// An edge is this near its ink.
const BESIDE: usize = 2;
/// A line is no more than twice this thick.
const THICK_LINE: usize = 4;
/// This much of a shaded area lies deeper than that inside it.
const SHADED: f64 = 0.4;

/// A color this near the way between two inks, of which each has this many times its pixels, is where they cross.
const MIX: f64 = 16.0;
const CROSSED: u32 = 10;
/// Lines cross on no more than this many pixels.
const CROSSING: usize = 16;
/// And no more often: a thin line in a compressed picture falls into many more pieces.
const CROSSINGS: usize = 8;

fn inks_in(data: &[u8], width: usize, height: usize, data_area: AreaRect, spread_alone: bool) -> Vec<InkEntry> {
    let paper = paper_colour(data, width, height);
    let x0 = v8::max(0.0, v8::round(data_area.x) + 3.0);
    let y0 = v8::max(0.0, v8::round(data_area.y) + 3.0);
    let x1 = v8::min(width as f64 - 1.0, v8::round(data_area.x + data_area.width) - 3.0);
    let y1 = v8::min(height as f64 - 1.0, v8::round(data_area.y + data_area.height) - 3.0);
    if !(x1 > x0) || !(y1 > y0) {
        return Vec::new();
    }
    let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let rgb_at = |x: usize, y: usize| -> Rgb {
        let i = (y * width + x) * 4;
        [data[i] as f64, data[i + 1] as f64, data[i + 2] as f64]
    };
    // the commonest colors, 5 bits a channel, of everything clearly not paper
    let mut counts = KeyCounts::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = rgb_at(x, y);
            if dist(&c, &paper) <= 60.0 {
                continue;
            }
            counts.add(key_of(c[0] as u8, c[1] as u8, c[2] as u8));
        }
    }
    let mut by_count: Vec<(usize, u32)> = counts.order.iter().map(|&k| (k, counts.count[k])).collect();
    by_count.sort_by(|a, b| b.1.cmp(&a.1));
    struct Ink {
        colour: Rgb,
        n: u32,
    }
    let mut inks: Vec<Ink> = Vec::new();
    for (k, n) in by_count {
        let c = centre_of(k);
        match inks.iter_mut().find(|q| dist(&q.colour, &c) < SAME_INK) {
            Some(same) => same.n += n,
            None => inks.push(Ink { colour: c, n }),
        }
    }
    // an edge tint lies on the way from the paper to a stronger ink
    let towards = |c: &Rgb, ink: &Rgb| -> f64 {
        let d = [ink[0] - paper[0], ink[1] - paper[1], ink[2] - paper[2]];
        let len2 = v8::pow(d[0], 2.0) + v8::pow(d[1], 2.0) + v8::pow(d[2], 2.0);
        let t = v8::max(0.0, v8::min(1.0, ((c[0] - paper[0]) * d[0] + (c[1] - paper[1]) * d[1] + (c[2] - paper[2]) * d[2]) / len2));
        dist(c, &[paper[0] + t * d[0], paper[1] + t * d[1], paper[2] + t * d[2]])
    };
    let spreads: Vec<bool> = inks
        .iter()
        .map(|ink| {
            if !spread_alone {
                return true;
            }
            let (mut bx0, mut by0, mut bx1, mut by1, mut n) = (usize::MAX, usize::MAX, 0usize, 0usize, 0usize);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if dist(&rgb_at(x, y), &ink.colour) < SAME_INK {
                        (bx0, bx1, by0, by1, n) = (bx0.min(x), bx1.max(x), by0.min(y), by1.max(y), n + 1);
                    }
                }
            }
            n * 5 >= w.min(h) && ((bx1 - bx0) as f64 >= w as f64 / 5.0 || (by1 - by0) as f64 >= h as f64 / 5.0)
        })
        .collect();
    // where two lines cross their colors mix
    let between = |c: &Rgb, a: &Rgb, b: &Rgb| -> bool {
        let d: Rgb = std::array::from_fn(|k| b[k] - a[k]);
        let t = (0..3).map(|k| (c[k] - a[k]) * d[k]).sum::<f64>() / d.iter().map(|q| q * q).sum::<f64>().max(1e-9);
        (0.0..=1.0).contains(&t) && dist(c, &[0, 1, 2].map(|k| a[k] + t * d[k])) < MIX
    };
    // a few dark pixels where a line crosses a darker one of another ink, too few to run across the plot, are no ink that the line could be the edge of
    let crossed = |c: &Ink, k: &Ink| (k.n as usize) * 5 < w.min(h) && c.n as usize * 5 >= w.min(h) && c.n >= CROSSED * k.n && inks.iter().any(|j| j.n >= CROSSED * k.n && dist(&j.colour, &paper) > dist(&k.colour, &paper) && towards(&c.colour, &j.colour) >= SAME_INK && between(&k.colour, &c.colour, &j.colour));
    // a color that fills an area is the shade of a band, or of two where they overlap: no line is this thick
    let fills = |mine: &[u8]| {
        let (mut all, mut inner) = (0usize, 0usize);
        for (p, _) in mine.iter().enumerate().filter(|(_, m)| **m != 0) {
            let (x, y) = (p % w, p / w);
            all += 1;
            let deep = x >= THICK_LINE && y >= THICK_LINE && x + THICK_LINE < w && y + THICK_LINE < h;
            inner += usize::from(deep && [p - THICK_LINE, p + THICK_LINE, p - THICK_LINE * w, p + THICK_LINE * w].iter().all(|&q| mine[q] != 0));
        }
        inner as f64 >= SHADED * all as f64
    };
    let edge_by_color = |c: &Ink, k: &Ink| dist(&k.colour, &paper) > dist(&c.colour, &paper) + 30.0 && towards(&c.colour, &k.colour) < SAME_INK;
    // an edge lies against its ink: this much of the first ink's pixels does, to one of the others
    let against = |c: &Rgb, others: &[Rgb]| -> f64 {
        let (mut all, mut near) = (0usize, 0usize);
        for y in y0..=y1 {
            for x in x0..=x1 {
                if dist(&rgb_at(x, y), c) >= SAME_INK {
                    continue;
                }
                all += 1;
                let around = |r: usize| (y.saturating_sub(r).max(y0)..=(y + r).min(y1)).flat_map(move |v| (x.saturating_sub(r).max(x0)..=(x + r).min(x1)).map(move |u| (u, v)));
                near += usize::from(around(BESIDE).any(|(u, v)| {
                    let q = rgb_at(u, v);
                    others.iter().any(|o| dist(&q, o) < SAME_INK && dist(&q, o) < dist(&q, c))
                }));
            }
        }
        near as f64 / all.max(1) as f64
    };
    // An ink that could be the edge of a darker one, yet is no paler shade of the most of them, has more pixels, lies mostly
    // by itself and fills no area, is one of its own.
    let own: Vec<bool> = inks
        .iter()
        .map(|c| {
            let over: Vec<&Ink> = inks.iter().filter(|k| edge_by_color(c, k)).collect();
            let main = over.iter().max_by_key(|k| k.n);
            // nothing is the edge of an ink with so few pixels
            let colors: Vec<Rgb> = over.iter().filter(|k| k.n * CROSSED > c.n).map(|k| k.colour).collect();
            let pixels = || -> Vec<u8> { (0..w * h).map(|p| u8::from(dist(&rgb_at(x0 + p % w, y0 + p / w), &c.colour) < SAME_INK)).collect() };
            c.n as usize * 2 >= w.min(h) && main.is_some_and(|k| c.n >= k.n && towards(&c.colour, &k.colour) >= MIX) && against(&c.colour, &colors) < 0.5 && !fills(&pixels())
        })
        .collect();
    note("inks", || {
        let of = |(ci, c): (usize, &Ink)| {
            let edge_of = inks.iter().enumerate().find(|(ki, k)| *ki != ci && spreads[*ki] && !own[ci] && edge_by_color(c, k) && !crossed(c, k)).map(|(_, k)| k.colour);
            json!({ "color": c.colour, "pixels": c.n, "edge of": edge_of })
        };
        json!({ "paper": paper, "inks": inks.iter().enumerate().take(40).map(of).collect::<Vec<_>>() })
    });
    let strong: Vec<&Ink> = inks
        .iter()
        .enumerate()
        .filter(|(ci, c)| {
            let edge = !own[*ci] && inks.iter().enumerate().any(|(ki, k)| ki != *ci && spreads[ki] && edge_by_color(c, k) && !crossed(c, k));
            // and the few darkest pixels of such an ink are no other
            let core = inks.iter().enumerate().any(|(ki, k)| own[ki] && k.n >= CROSSED * c.n && edge_by_color(k, c) && against(&c.colour, &[k.colour]) >= 0.5);
            !edge && !core
        })
        .map(|(_, c)| c)
        .collect();
    struct Piece {
        across: usize,
        tall: usize,
        on_bar: Option<[f64; 2]>,
        /// Its first pixel across and down, in the picture.
        at: (usize, usize),
    }
    let mut out: Vec<(InkEntry, u32)> = Vec::new();
    let mut shades = 0;
    let long_side = w.max(h) as f64;
    let mut seen = vec![0u8; w * h];
    let mut stack: Vec<usize> = Vec::new();
    for &ink in &strong {
        // its pixels, as pieces (8-connected)
        let mut mine = vec![0u8; w * h];
        let (mut bx0, mut by0, mut bx1, mut by1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let mut any = false;
        for y in y0..=y1 {
            for x in x0..=x1 {
                if dist(&rgb_at(x, y), &ink.colour) >= SAME_INK {
                    continue;
                }
                mine[(y - y0) * w + (x - x0)] = 1;
                any = true;
                bx0 = bx0.min(x);
                bx1 = bx1.max(x);
                by0 = by0.min(y);
                by1 = by1.max(y);
            }
        }
        if !any || (((bx1 - bx0) as f64) < w as f64 / 5.0 && ((by1 - by0) as f64) < h as f64 / 5.0) {
            note("ink left out", || json!({ "color": ink.colour, "why": "reaches across less than a fifth of the plot" }));
            continue;
        }
        seen.fill(0);
        let mut pieces: Vec<Piece> = Vec::new();
        for p in 0..w * h {
            if mine[p] == 0 || seen[p] != 0 {
                continue;
            }
            let (mut px0, mut py0, mut px1, mut py1, mut size) = (usize::MAX, usize::MAX, 0usize, 0usize, 0usize);
            let mut own: Vec<usize> = Vec::new();
            stack.push(p);
            seen[p] = 1;
            while let Some(q) = stack.pop() {
                let (qx, qy) = (q % w, q / w);
                size += 1;
                own.push(q);
                px0 = px0.min(qx);
                px1 = px1.max(qx);
                py0 = py0.min(qy);
                py1 = py1.max(qy);
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (qx as i64 + dx, qy as i64 + dy);
                        if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                            continue;
                        }
                        let r = ny as usize * w + nx as usize;
                        if mine[r] != 0 && seen[r] == 0 {
                            seen[r] = 1;
                            stack.push(r);
                        }
                    }
                }
            }
            if size >= 4 {
                let (across, tall) = (px1 - px0 + 1, py1 - py0 + 1);
                let on_bar = if marker_on_bar(&own, w, across, tall, px0, py0) {
                    Some([x0 as f64 + (px0 + px1) as f64 / 2.0, y0 as f64 + (py0 + py1) as f64 / 2.0])
                } else {
                    None
                };
                pieces.push(Piece { across, tall, on_bar, at: (x0 + px0, y0 + py0) });
            }
        }
        if pieces.is_empty() {
            continue;
        }
        let box_ = IBox { x0: bx0 as f64, y0: by0 as f64, x1: bx1 as f64, y1: by1 as f64 };
        let extent = |q: &Piece| q.across.max(q.tall);
        let on_bar: Vec<&Piece> = pieces.iter().filter(|q| q.on_bar.is_some()).collect();
        let other_longest = pieces.iter().filter(|q| q.on_bar.is_none()).map(extent).max().unwrap_or(0);
        let big = pieces.iter().filter(|q| extent(q) >= 4).count();
        if on_bar.len() >= 2 && on_bar.len() * 2 >= big && (other_longest as f64) < long_side / 5.0 {
            let entry = LegendEntry { name: String::new(), colour: Some(ink.colour), sample: Some(SampleKind::Marker), text_box: box_, sample_box: None };
            out.push((InkEntry { entry, error_bars: Some(ErrorBarsSeen { count: on_bar.len(), at: on_bar[0].on_bar.unwrap() }) }, ink.n));
            continue;
        }
        let longest = pieces.iter().map(extent).max().unwrap();
        let more: Vec<&&Ink> = strong.iter().filter(|k| k.n >= CROSSED * ink.n).collect();
        // a crossing lies on one of its lines; a marker of a color like it stands by itself
        let touches = |q: &Piece, c: &Rgb| {
            let (x, y) = q.at;
            (y.saturating_sub(2).max(y0)..=(y + q.tall + 1).min(y1)).any(|y| (x.saturating_sub(2).max(x0)..=(x + q.across + 1).min(x1)).any(|x| dist(&rgb_at(x, y), c) < SAME_INK))
        };
        let crossing = |a: &Rgb, b: &Rgb| between(&ink.colour, a, b) && pieces.iter().filter(|q| touches(q, a) || touches(q, b)).count() * 2 > pieces.len();
        if longest <= CROSSING && pieces.len() <= CROSSINGS && more.iter().enumerate().any(|(i, a)| more[i + 1..].iter().any(|b| crossing(&a.colour, &b.colour))) {
            note("ink left out", || json!({ "color": ink.colour, "why": "where two others cross" }));
            continue;
        }
        let mut sizes: Vec<usize> = pieces.iter().map(extent).collect();
        sizes.sort_unstable();
        // stable, so equal pieces keep the order they were found in
        let mut by_size: Vec<&Piece> = pieces.iter().collect();
        by_size.sort_by_key(|q| extent(q));
        let median = by_size[pieces.len() / 2];
        let compact = median.across.min(median.tall) as f64 / median.across.max(median.tall) as f64 >= 0.5;
        // a band runs across the plot, a bar or a big marker does not; the shades go to the end, and stay only where the figure has nothing else
        let shade = pieces.iter().any(|q| q.across as f64 >= w as f64 / 5.0) && fills(&mine);
        let sample = if longest as f64 >= long_side / 5.0 {
            SampleKind::Line
        } else if compact && sizes[sizes.len() / 2] >= 4 {
            SampleKind::Marker
        } else {
            SampleKind::Line
        };
        let entry = LegendEntry { name: String::new(), colour: Some(ink.colour), sample: Some(sample), text_box: box_, sample_box: None };
        if shade {
            shades += 1;
        }
        out.push((InkEntry { entry, error_bars: None }, if shade { 0 } else { ink.n }));
    }
    note("inks kept", || json!(out.iter().map(|(e, n)| json!({ "color": e.entry.colour, "as": e.entry.sample.map(|s| s.as_str()), "fills an area": *n == 0 })).collect::<Vec<_>>()));
    if shades < out.len() {
        out.retain(|e| e.1 > 0);
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    // two shades of one hue that lie against each other all the way are one line: its color is the one there is most of
    // the markers of a scatter plot stay apart: which of them are one series is asked where they are read
    let found: Vec<(Rgb, bool)> = out.iter().filter_map(|e| Some((e.0.entry.colour?, e.0.entry.sample == Some(SampleKind::Line)))).collect();
    let mut shade_of_another = found.iter().enumerate().map(|(i, (c, _))| found[..i].iter().any(|(k, line)| *line && one_hue(c, k) && against(c, &[*k]) >= ALONG));
    let (kept, shade): (Vec<_>, Vec<_>) = out.into_iter().partition(|_| !shade_of_another.next().unwrap_or(false));
    for (e, _) in &shade {
        note("ink left out", || json!({ "color": e.entry.colour, "why": "another shade of a line" }));
    }
    kept.into_iter().map(|(e, _)| e).collect()
}

/// This much of a shade lies against the line it is a shade of. On published figures the two kinds are well apart.
const ALONG: f64 = 0.75;

/// Whether two colors differ in how light or strong they are and not in hue; grays are of one hue.
fn one_hue(a: &Rgb, b: &Rgb) -> bool {
    const GRAY: f64 = 25.0;
    let of = |c: &Rgb| -> Rgb { std::array::from_fn(|k| c[k] - (c[0] + c[1] + c[2]) / 3.0) };
    let (a, b) = (of(a), of(b));
    let (p, q) = (dist(&a, &[0.0; 3]), dist(&b, &[0.0; 3]));
    if p.min(q) <= GRAY {
        return p.max(q) <= GRAY;
    }
    // within 25 degrees
    (0..3).map(|k| a[k] * b[k]).sum::<f64>() >= 0.906 * p * q
}
