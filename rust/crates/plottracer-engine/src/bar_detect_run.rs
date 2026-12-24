//! Rust port of `engine/barDetectRun.ts`: the bar-box detector by color.
//!
//! Every other automatic reduction (Segment Fill's column average, blob detection's centroid) reads the MIDDLE of
//! a filled shape, and a bar's datum is its END. A bar IS its blob's bounding box, so no averaging step throws the
//! end away, and manual and automatic capture produce the identical record: two opposite corners.

use plottracer_core::algorithms::bar_outline::{extend_across_outline, Box as OutlineBox};
use plottracer_core::algorithms::bar_split::{
    reconcile_with_expected, run_columns_from_members, split_run_at_dividers, ExpectationReport, SplitOptions, SplitPiece,
};
use plottracer_core::algorithms::blob_detect::{detect_blobs, Blob, BlobDetectOptions};
use plottracer_core::algorithms::category_axis_from_fragments::{
    fragment_edge_tolerance_px, measure_category_axis_from_fragments, FragmentBox,
};
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::color_filter::{color_filter, ColorFilterMode, FilterRegion, Rgb};
use plottracer_core::algorithms::detected_bars::{with_detected_bars, BarBox, DetectedBarProposal, OWN_COLOUR, OWN_INK};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::hatch_join::join_across_hatch;
use plottracer_core::algorithms::rule_join::{join_across_rule, SeveringRule};
use plottracer_core::algorithms::segment_fill::Point2D;
use plottracer_core::model::banded_axis::{band_index_in, Outside};

/// One bar as opposite corners, in the continuous-pixel space manual capture uses: `start` the box's top-left,
/// `end` one past its bottom-right. Which corner is the baseline is the caller's to measure.
pub type DetectedBarBox = BarBox;

/// Where the chart's BASELINE runs, in image pixels along the value axis, and how far from it still counts as
/// sitting on it (an axis line, its stroke and anti-aliasing sit between a bar's ink and the baseline, so the
/// caller states what it accepts).
///
/// Why a detector is told this: a legend swatch is a filled rectangle in exactly the series ink and comes back as
/// a blob. Restricting the trace to the plot area does not help (inset legends are the common case); the
/// discriminator is that every bar of an unstacked chart is anchored at the baseline and a swatch floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarDetectBaseline {
    pub at_pixel: f64,
    pub tolerance_px: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BarDetectSuccess {
    /// One opposite-corner box per accepted blob, or per PIECE where a merged run was cut at declared dividers.
    pub boxes: Vec<DetectedBarBox>,
    /// Matched-pixel count, for UI feedback.
    pub matched: usize,
    /// The shapes found (after severed bars were made whole); with declared categories it can be fewer than the
    /// boxes, one merged run yielding several bars.
    pub blobs: usize,
    /// How the answer compared with the declared structure; only when categories AND a count were declared.
    pub expectation: Option<ExpectationReport>,
    /// Indices into `boxes` that look like a legend swatch rather than a bar; only when a baseline was given.
    /// This reports and never acts: every box is still returned (see [`partition_swatch_suspects`]).
    pub swatch_suspects: Option<Vec<usize>>,
    /// Bars put back together after the severing rule cut them; only when a rule was given (0 still says "this
    /// build can join, nothing needed it").
    pub joined_across_baseline: Option<usize>,
    /// Bars rebuilt from pieces a hatch fill shredded; absent when none were.
    pub joined_across_hatch: Option<usize>,
}

/// Declared category geometry, when the user has marked it. Absent is exactly the behavior before categories
/// existed.
#[derive(Clone, Debug, PartialEq)]
pub struct BarDetectCategories {
    /// Divider positions along the category axis, ascending, in image pixels.
    pub dividers: Vec<f64>,
    /// Which way the categories run: X upright, Y for horizontal bars.
    pub category_axis: CategoryAxis,
    /// How many bars the declared structure implies: used only to REPORT a short answer.
    pub expected: Option<usize>,
}

const MIN_MATCHED_PIXELS: usize = 3;

pub const NO_MATCH: &str = "No pixels matched that colour. Repick the bar colour, or raise the tolerance.";
pub const NO_BARS: &str = "No bars of that size were found. Lower the minimum blob size, or adjust the colour / tolerance.";
pub const NONE_INSIDE: &str = "No bars of that colour were found inside the data area. Check the colour, or move the data area\u{2019}s corners on the calibration card.";

/// Which boxes look like a legend SWATCH rather than a bar. Both readings must say so: it does not reach the
/// baseline (its near end is further than the tolerance), and it is small (its category extent under half the
/// median of the boxes that do reach the baseline). Measured against the figure's own bars, not a constant.
/// Nothing is reported when no box reaches the baseline (a floating-bar chart has no reference). The size test is
/// what keeps a stack's upper segments, which float exactly like swatches, out of it.
pub fn swatch_suspects_in(boxes: &[DetectedBarBox], category_axis: CategoryAxis, baseline: BarDetectBaseline) -> Vec<usize> {
    let x = category_axis == CategoryAxis::X;
    let along_category = |b: &DetectedBarBox| if x { (b.end.x - b.start.x).abs() } else { (b.end.y - b.start.y).abs() };
    let gap_to_baseline = |b: &DetectedBarBox| {
        let (lo, hi) =
            if x { (js::min(b.start.y, b.end.y), js::max(b.start.y, b.end.y)) } else { (js::min(b.start.x, b.end.x), js::max(b.start.x, b.end.x)) };
        // zero for a shape the baseline passes through (a bar drawn across zero)
        if baseline.at_pixel >= lo && baseline.at_pixel <= hi {
            return 0.0;
        }
        js::min((lo - baseline.at_pixel).abs(), (hi - baseline.at_pixel).abs())
    };
    let mut widths: Vec<f64> = boxes.iter().filter(|b| gap_to_baseline(b) <= baseline.tolerance_px).map(along_category).collect();
    if widths.is_empty() {
        return Vec::new();
    }
    js::sort_numbers(&mut widths);
    let median = widths[widths.len() / 2];
    if !(median > 0.0) {
        return Vec::new();
    }
    boxes
        .iter()
        .enumerate()
        .filter(|(_, b)| gap_to_baseline(b) > baseline.tolerance_px && along_category(b) < median / 2.0)
        .map(|(i, _)| i)
        .collect()
}

/// Split a detect result into what to FILE and what to HOLD BACK (and offer). The detector stays a measurement;
/// which shapes reach the record is a product decision made here. Nothing is held back without evidence: no
/// suspects means file everything, in the detector's order.
pub fn partition_swatch_suspects(result: &BarDetectSuccess) -> (Vec<DetectedBarBox>, Vec<DetectedBarBox>) {
    let suspects = result.swatch_suspects.as_deref().unwrap_or(&[]);
    if suspects.is_empty() {
        return (result.boxes.clone(), Vec::new());
    }
    let (mut file, mut hold_back) = (Vec::new(), Vec::new());
    for (i, b) in result.boxes.iter().enumerate() {
        if suspects.contains(&i) { hold_back.push(*b) } else { file.push(*b) }
    }
    (file, hold_back)
}

/// How much of the wider one's width two bars of one stack share.
const SAME_COLUMN: f64 = 0.8;

/// Which of a figure's boxes stand as bars do: on the baseline, or in a stack, over a bar as wide that does, or near it.
/// What floats is an error bar's cap, a bracket between two bars, or the paper between two gridlines: on 273
/// published charts 170 of the 171 boxes left were no bar. All true where none reaches the baseline, as then nothing
/// says where bars stand. `slack` is how far from the baseline, px, a bar on it may be read. New in the Rust app.
pub fn standing_bars(boxes: &[DetectedBarBox], category_axis: CategoryAxis, baseline_at: f64, slack: f64) -> Vec<bool> {
    struct Bar {
        side: (f64, f64),
        near: f64,
        far: f64,
    }
    let bars: Vec<Bar> = boxes
        .iter()
        .map(|b| {
            let (c, v) = if category_axis == CategoryAxis::X { ((b.start.x, b.end.x), (b.start.y, b.end.y)) } else { ((b.start.y, b.end.y), (b.start.x, b.end.x)) };
            let (p, q) = (v.0 - baseline_at, v.1 - baseline_at);
            let (near, far) = if p.abs() <= q.abs() { (p, q) } else { (q, p) };
            Bar { side: (js::min(c.0, c.1), js::max(c.0, c.1)), near, far }
        })
        .collect();
    let stands: Vec<bool> = bars.iter().map(|b| b.near.abs() <= slack || b.near * b.far < 0.0).collect();
    if !stands.contains(&true) {
        return vec![true; boxes.len()];
    }
    // in the column of a bar that stands, further out: the part of the stack between them may not have been read
    let over = |b: &Bar, o: &Bar| {
        let shared = js::min(b.side.1, o.side.1) - js::max(b.side.0, o.side.0);
        b.near * o.far > 0.0 && b.far.abs() > o.far.abs() && shared >= SAME_COLUMN * js::max(b.side.1 - b.side.0, o.side.1 - o.side.0)
    };
    let columns: Vec<&Bar> = bars.iter().zip(&stands).filter(|x| *x.1).map(|x| x.0).collect();
    // nearer the baseline than it is long, it is a bar read short
    let read_short = |b: &Bar| b.near.abs() < (b.far - b.near).abs();
    bars.iter().zip(&stands).map(|(b, &s)| s || read_short(b) || columns.iter().any(|o| over(b, o))).collect()
}

/// Would cutting this run produce a SLIVER, a piece far narrower than the bars this figure draws? Such a cut is a
/// misplaced divider (a value spine outside where the categories start puts every divider inside a bar), so the
/// cut is refused and the bar kept whole. The reference is the median of the blobs that needed no cutting; with
/// none there is nothing to compare against and nothing is refused.
fn cut_makes_a_sliver(pieces: &[SplitPiece], uncut_extents: &[f64]) -> bool {
    if uncut_extents.is_empty() || pieces.len() < 2 {
        return false;
    }
    let mut sorted = uncut_extents.to_vec();
    js::sort_numbers(&mut sorted);
    let median = sorted[sorted.len() / 2];
    if !(median > 0.0) {
        return false;
    }
    pieces.iter().any(|p| (p.at_to - p.at_from).abs() < median / 2.0)
}

/// How far from a data area's edge a line along it is looked for, px.
const EDGE_REACH: i64 = 3;
/// The share of an edge's length the ink must cover, along one row or column, to be a line along it.
const EDGE_LINE_COVER: f64 = 0.6;
/// The share of that ink with paper a few pixels further in. Bars standing on a line cover the rest; matplotlib's
/// default bars leave 23% of it bare.
const EDGE_LINE_BARE: f64 = 0.15;

/// Clear the rows and columns along the data area's edges that are LINES: the ink covers most of the edge, and at
/// least [`EDGE_LINE_BARE`] of that ink has paper a few pixels further in. The whole row is cleared, under the bars
/// too, or a tick mark hanging below the axis stays joined to the bars through it. Touching bars (a histogram)
/// covering an edge go on inside, so they keep their rows. In place. The region is taken as finite.
pub fn cut_edge_lines(mask: &mut [u8], width: usize, height: usize, region: &FilterRegion) {
    let (w, h) = (width as i64, height as i64);
    let x0 = 0i64.max(region.x.floor() as i64);
    let x1 = (w - 1).min((region.x + region.width).ceil() as i64);
    let y0 = 0i64.max(region.y.floor() as i64);
    let y1 = (h - 1).min((region.y + region.height).ceil() as i64);
    let at = |m: &[u8], x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h && m[(y * w + x) as usize] == 1;
    // Along one row (horizontal) or column, from a to b, with the data area lying `inward` (+1 / -1) across it.
    let line = |m: &[u8], fixed: i64, a: i64, b: i64, horizontal: bool, inward: i64| -> bool {
        let (mut ink, mut thin) = (0i64, 0i64);
        for t in a..=b {
            if !(if horizontal { at(m, t, fixed) } else { at(m, fixed, t) }) {
                continue;
            }
            ink += 1;
            for k in 2..=2 * EDGE_REACH + 2 {
                let v = fixed + inward * k;
                if !(if horizontal { at(m, t, v) } else { at(m, v, t) }) {
                    thin += 1;
                    break;
                }
            }
        }
        ink as f64 >= EDGE_LINE_COVER * (b - a + 1) as f64 && thin as f64 >= EDGE_LINE_BARE * ink as f64
    };
    let mut cut: Vec<(i64, bool)> = Vec::new();
    for (edge, inward) in [(y0, 1), (y1, -1)] {
        for y in edge - EDGE_REACH..=edge + EDGE_REACH {
            if line(mask, y, x0, x1, true, inward) {
                cut.push((y, true));
            }
        }
    }
    for (edge, inward) in [(x0, 1), (x1, -1)] {
        for x in edge - EDGE_REACH..=edge + EDGE_REACH {
            if line(mask, x, y0, y1, false, inward) {
                cut.push((x, false));
            }
        }
    }
    // every line is found on the mask as matched, then all are cut
    for (fixed, horizontal) in cut {
        if horizontal {
            if fixed < 0 || fixed >= h {
                continue;
            }
            for x in 0i64.max(x0 - EDGE_REACH)..=(w - 1).min(x1 + EDGE_REACH) {
                mask[(fixed * w + x) as usize] = 0;
            }
        } else {
            if fixed < 0 || fixed >= w {
                continue;
            }
            for y in 0i64.max(y0 - EDGE_REACH)..=(h - 1).min(y1 + EDGE_REACH) {
                mask[(y * w + fixed) as usize] = 0;
            }
        }
    }
}

/// `[lo, hi)` as whole pixel indices; empty where either end is NaN (a JavaScript loop over NaN runs no step).
fn span(lo: f64, hi: f64) -> std::ops::Range<usize> {
    if lo.is_nan() || hi.is_nan() || hi <= lo {
        return 0..0;
    }
    lo as usize..hi as usize
}

fn box_of(b: &Blob) -> DetectedBarBox {
    BarBox { start: Point2D { x: b.bbox.min_x, y: b.bbox.min_y }, end: Point2D { x: b.bbox.max_x, y: b.bbox.max_y } }
}

/// Detect bars by color: filter the image to the bar color, then reduce each connected blob to its bounding
/// box's opposite corners. The diameter window in `opts` drops specks and merged grid or axis blobs. Refuses with
/// a message when nothing matches or every blob was filtered out.
///
/// `region` is the data area, and a bar counts when its CENTER is inside it: the color is matched over the whole
/// figure, so a bar running past a hand-dragged edge is read to its true end. The matched count is taken inside
/// it, and the lines running along its edges are cut out of the match ([`cut_edge_lines`]).
///
/// `categories` (declared dividers) let a merged run of touching bars be cut; `baseline` enables the swatch
/// report; `severed_by` is the rule a span chart draws across the plot, which can cut a datum in two (separate from
/// the baseline: a bar stands on its origin and cannot be severed by it); `detected` are the vision detector's bar
/// boxes, placing a bar the color read returns in pieces whole.
///
/// Order matters: the hatch join runs first (a hatched bar crossing the rule arrives as two shredded stacks), and
/// only where the category axis is declared or measured from the fragments, never assumed (an ungated join cost
/// real bars on dense horizontal charts). Bars are measured to the outside of their own outline, on the blobs
/// themselves so every path below sees it.
pub fn run_bar_detect(
    data: &[u8],
    width: usize,
    height: usize,
    target: Rgb,
    tolerance: f64,
    mode: ColorFilterMode,
    region: Option<&FilterRegion>,
    opts: BlobDetectOptions,
    categories: Option<&BarDetectCategories>,
    baseline: Option<BarDetectBaseline>,
    severed_by: Option<SeveringRule>,
    detected: &[DetectedBarProposal],
) -> Result<BarDetectSuccess, String> {
    let f = color_filter(data, width, height, target, tolerance, mode, None);
    let mut mask = f.mask;
    let mut count = f.count;
    if let Some(r) = region {
        count = 0;
        let xs = span(js::max(0.0, r.x.floor()), js::min(width as f64, (r.x + r.width).floor()));
        let ys = span(js::max(0.0, r.y.floor()), js::min(height as f64, (r.y + r.height).floor()));
        for y in ys {
            for x in xs.clone() {
                count += (mask[y * width + x] != 0) as usize;
            }
        }
    }
    if count < MIN_MATCHED_PIXELS {
        return Err(NO_MATCH.to_string());
    }
    if let Some(r) = region {
        cut_edge_lines(&mut mask, width, height, r);
    }
    let mask = mask;

    // The detector's bars, put in at the end of either path, or alone where the color read finds no bar. A box is
    // this color's when enough of it is within tolerance AND its middle's commonest color is the color itself.
    let belongs = |b: &BarBox| -> bool {
        let x0 = js::max(0.0, b.start.x.floor());
        let x1 = js::min(width as f64, b.end.x.ceil());
        let y0 = js::max(0.0, b.start.y.floor());
        let y1 = js::min(height as f64, b.end.y.ceil());
        let mut n = 0usize;
        for y in span(y0, y1) {
            for x in span(x0, x1) {
                n += (mask[y * width + x] != 0) as usize;
            }
        }
        if n as f64 / js::max(1.0, (x1 - x0) * (y1 - y0)) < OWN_COLOUR {
            return false;
        }
        let (bw, bh) = (x1 - x0, y1 - y0);
        let mut order: Vec<u32> = Vec::new();
        let mut counts: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
        for y in span(js::round(y0 + bh / 4.0), js::round(y1 - bh / 4.0)) {
            for x in span(js::round(x0 + bw / 4.0), js::round(x1 - bw / 4.0)) {
                let i = (y * width + x) * 4;
                let k = (((data[i] >> 3) as u32) << 10) | (((data[i + 1] >> 3) as u32) << 5) | (data[i + 2] >> 3) as u32;
                let c = counts.entry(k).or_insert(0);
                if *c == 0 {
                    order.push(k);
                }
                *c += 1;
            }
        }
        let (mut top, mut most) = (None, 0usize);
        for k in order {
            if counts[&k] > most {
                most = counts[&k];
                top = Some(k);
            }
        }
        let Some(top) = top else { return false };
        let rgb = [((top >> 10) & 31) as f64 * 8.0 + 4.0, ((top >> 5) & 31) as f64 * 8.0 + 4.0, (top & 31) as f64 * 8.0 + 4.0];
        js::max_of([(rgb[0] - target[0]).abs(), (rgb[1] - target[1]).abs(), (rgb[2] - target[2]).abs()]) <= OWN_INK
    };
    let in_area = |b: &BarBox| -> bool {
        let Some(r) = region else { return true };
        let cx = (b.start.x + b.end.x) / 2.0;
        let cy = (b.start.y + b.end.y) / 2.0;
        cx >= r.x && cx <= r.x + r.width && cy >= r.y && cy <= r.y + r.height
    };
    let with_detected = |bs: Vec<DetectedBarBox>| -> Vec<DetectedBarBox> {
        if detected.is_empty() {
            return bs;
        }
        with_detected_bars(&bs, detected, belongs, in_area, |b| *b)
    };
    // What the boxes say against the declared categories and the baseline: one report for every path that places
    // bars, the detector's alone included.
    let category_report = |bs: &[DetectedBarBox]| -> (Option<ExpectationReport>, Option<Vec<usize>>) {
        let axis = categories.map_or(CategoryAxis::X, |c| c.category_axis);
        let dv = categories.filter(|c| c.dividers.len() >= 2).map(|c| &c.dividers[..]);
        let mut expectation = None;
        if let (Some(dv), Some(expected)) = (dv, categories.and_then(|c| c.expected)) {
            let band_of = |b: &DetectedBarBox| -> usize {
                let (lo, hi) = if axis == CategoryAxis::X { (b.start.x, b.end.x) } else { (b.start.y, b.end.y) };
                band_index_in(dv, (lo + hi) / 2.0, Outside::Clamp).unwrap_or(dv.len() - 2)
            };
            let filled: std::collections::HashSet<usize> = bs.iter().map(band_of).collect();
            let empty: Vec<usize> = (0..dv.len() - 1).filter(|i| !filled.contains(i)).collect();
            expectation = Some(reconcile_with_expected(bs.len(), &empty, expected));
        }
        (expectation, baseline.map(|bl| swatch_suspects_in(bs, axis, bl)))
    };
    let detected_alone = || -> Option<BarDetectSuccess> {
        let only = with_detected(Vec::new());
        if only.is_empty() {
            return None;
        }
        let (expectation, swatch_suspects) = category_report(&only);
        Some(BarDetectSuccess {
            boxes: only,
            matched: count,
            blobs: 0,
            expectation,
            swatch_suspects,
            joined_across_baseline: None,
            joined_across_hatch: None,
        })
    };

    let declared = categories.filter(|c| c.dividers.len() >= 2);
    let touches = |b: &Blob| match region {
        None => true,
        Some(r) => b.bbox.max_x > r.x && b.bbox.min_x < r.x + r.width && b.bbox.max_y > r.y && b.bbox.min_y < r.y + r.height,
    };
    let blobs: Vec<Blob> = detect_blobs(
        &mask,
        width,
        height,
        BlobDetectOptions { track_membership: opts.track_membership || declared.is_some(), ..opts },
    )
    .into_iter()
    .filter(touches)
    .collect();
    if blobs.is_empty() {
        return detected_alone().ok_or_else(|| NO_BARS.to_string());
    }
    let measured = if categories.is_some() {
        None
    } else {
        let boxes: Vec<FragmentBox> =
            blobs.iter().map(|b| FragmentBox { min_x: b.bbox.min_x, min_y: b.bbox.min_y, max_x: b.bbox.max_x, max_y: b.bbox.max_y }).collect();
        measure_category_axis_from_fragments(&boxes, fragment_edge_tolerance_px(width as f64, height as f64))
    };
    let hatch_axis = categories.map(|c| c.category_axis).or(measured.map(|m| m.category_axis));
    let (hatch_blobs, hatch_joined) = match hatch_axis {
        Some(axis) => {
            let r = join_across_hatch(&blobs, axis, categories.map(|c| &c.dividers[..]));
            (r.blobs, r.joined)
        }
        None => (blobs.clone(), 0),
    };
    let (joined, rule_joined) = match severed_by {
        Some(rule) => join_across_rule(&hatch_blobs, hatch_axis.unwrap_or(CategoryAxis::X), rule),
        None => (hatch_blobs, 0),
    };
    let joined_across_baseline = severed_by.map(|_| rule_joined);
    let joined_across_hatch = if hatch_joined > 0 { Some(hatch_joined) } else { None };

    let fill_luma = 0.299 * target[0] + 0.587 * target[1] + 0.114 * target[2];
    let axis_for_outline = categories.map_or(CategoryAxis::X, |c| c.category_axis);
    let centre_inside = |b: &Blob| match region {
        None => true,
        Some(r) => {
            let cx = (b.bbox.min_x + b.bbox.max_x) / 2.0;
            let cy = (b.bbox.min_y + b.bbox.max_y) / 2.0;
            cx >= r.x && cx <= r.x + r.width && cy >= r.y && cy <= r.y + r.height
        }
    };
    let inside: Vec<Blob> = joined.into_iter().filter(|b| centre_inside(b)).collect();
    if inside.is_empty() {
        return detected_alone().ok_or_else(|| NONE_INSIDE.to_string());
    }
    let whole: Vec<Blob> = inside
        .into_iter()
        .map(|mut b| {
            let e = extend_across_outline(
                data,
                width,
                height,
                OutlineBox { min_x: b.bbox.min_x, min_y: b.bbox.min_y, max_x: b.bbox.max_x, max_y: b.bbox.max_y },
                axis_for_outline,
                fill_luma,
            );
            b.bbox.min_x = e.min_x;
            b.bbox.min_y = e.min_y;
            b.bbox.max_x = e.max_x;
            b.bbox.max_y = e.max_y;
            b
        })
        .collect();

    let Some(cats) = declared else {
        // Without declared categories the swatch reading still works along the baseline's axis; an unmarked
        // figure is the upright chart the caller drew the baseline for.
        let placed = with_detected(whole.iter().map(box_of).collect());
        let swatch_suspects = baseline.map(|bl| swatch_suspects_in(&placed, CategoryAxis::X, bl));
        return Ok(BarDetectSuccess {
            boxes: placed,
            matched: count,
            // the shapes found after severed bars were made whole, not the flood's components
            blobs: whole.len(),
            expectation: None,
            swatch_suspects,
            joined_across_baseline,
            joined_across_hatch,
        });
    };

    // With the categories declared, a blob spanning more than one band is a MERGED RUN of touching bars, cut at
    // the dividers the user placed; each piece is re-measured by the MEDIAN of its own columns. Interior dividers
    // only: the outermost bands are unbounded, and cutting at an edge sliced a run past the last band onto the
    // last category.
    let dividers = &cats.dividers;
    let category_axis = cats.category_axis;
    let along = |b: &Blob| if category_axis == CategoryAxis::X { (b.bbox.min_x, b.bbox.max_x) } else { (b.bbox.min_y, b.bbox.max_y) };
    let interior = &dividers[1..dividers.len() - 1];
    let uncut_extents: Vec<f64> = whole
        .iter()
        .filter(|b| {
            let (lo, hi) = along(b);
            !interior.iter().any(|&d| d > lo && d < hi)
        })
        .map(|b| {
            let (lo, hi) = along(b);
            hi - lo
        })
        .collect();
    let mut boxes: Vec<DetectedBarBox> = Vec::new();
    for blob in &whole {
        let (lo, hi) = along(blob);
        let crossed: Vec<f64> = interior.iter().copied().filter(|&d| d > lo && d < hi).collect();
        if crossed.is_empty() {
            // wholly inside one band: re-measuring would only risk moving a reading that was right
            boxes.push(box_of(blob));
            continue;
        }
        let columns = run_columns_from_members(blob.members.as_deref().unwrap_or(&[]), width, category_axis);
        let mut cuts = vec![lo];
        cuts.extend(crossed);
        cuts.push(hi);
        let report = split_run_at_dividers(&columns, &cuts, SplitOptions::default());
        if cut_makes_a_sliver(&report.pieces, &uncut_extents) {
            boxes.push(box_of(blob));
            continue;
        }
        for piece in &report.pieces {
            // The INK's extent, not the band's: a bar is narrower than its band. A piece with no columns (which
            // the default options never yield) reads NaN where the TypeScript has undefined.
            let (mn, mx) = (piece.min.unwrap_or(f64::NAN), piece.max.unwrap_or(f64::NAN));
            boxes.push(if category_axis == CategoryAxis::X {
                BarBox { start: Point2D { x: piece.at_from, y: mn }, end: Point2D { x: piece.at_to, y: mx } }
            } else {
                BarBox { start: Point2D { x: mn, y: piece.at_from }, end: Point2D { x: mx, y: piece.at_to } }
            });
        }
    }
    // Which declared bands ended up with no bar, across the whole figure, computed from the boxes returned.
    let boxes = with_detected(boxes);
    let (expectation, swatch_suspects) = category_report(&boxes);
    Ok(BarDetectSuccess { boxes, matched: count, blobs: whole.len(), expectation, swatch_suspects, joined_across_baseline, joined_across_hatch })
}
