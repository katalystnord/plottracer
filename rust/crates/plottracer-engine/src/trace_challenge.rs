//! Rust port of `engine/traceChallenge.ts`: the Trace Challenge's pure round logic.
//!
//! The truth-file types, the round draw, the pre-calibration builder (a truth `calibration` block turned into the
//! session's adopt-calibration input, so a round starts calibrated), the adapters that feed the scorer
//! (`plottracer_core::algorithms::challenge_score`) and the reveal.
//!
//! Seams: the TypeScript reads a finished round off the live session through four methods; here the caller hands
//! over what those methods return (`RoundReads`). The draw works on pool indices, so it needs no item type. The
//! reveal's projection is a closure.

use plottracer_core::algorithms::challenge_score::{score_ordered_round, score_round, AxisRanges, Pt, RoundScore, ScoreFamily};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::model::math_functions::js::string_to_number;

/// How a round is captured and scored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChallengeFamily {
    Curve,
    Scatter,
    Histogram,
    Bar,
    Box,
    Spider,
    Pie,
}

impl ChallengeFamily {
    pub fn parse(s: &str) -> Option<ChallengeFamily> {
        Some(match s {
            "curve" => ChallengeFamily::Curve,
            "scatter" => ChallengeFamily::Scatter,
            "histogram" => ChallengeFamily::Histogram,
            "bar" => ChallengeFamily::Bar,
            "box" => ChallengeFamily::Box,
            "spider" => ChallengeFamily::Spider,
            "pie" => ChallengeFamily::Pie,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeAnchor {
    pub px: f64,
    pub py: f64,
    /// The number typed at this anchor; None for a value-less step (a pie's outline points).
    pub value: Option<f64>,
    /// A second field the step asks for, after the value (a spider spoke's axis name).
    pub name: Option<String>,
}

/// One anchor, or a REPEATING step's anchors (expanded to `key1 ... keyN`).
#[derive(Clone, Debug, PartialEq)]
pub enum AnchorEntry {
    One(ChallengeAnchor),
    Many(Vec<ChallengeAnchor>),
}

/// A pie slice's own geometry in the truth file (pixels, image-native).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChallengePieSlice {
    pub apex: (f64, f64),
    pub start_edge: (f64, f64),
    pub end_edge: (f64, f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeCalibration {
    pub image_width: f64,
    pub image_height: f64,
    /// In the file's key order.
    pub anchors: Vec<(String, AnchorEntry)>,
    /// Pie only: the true slice edges, as recorded pixels.
    pub slices: Option<Vec<ChallengePieSlice>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeTruthAxis {
    pub label: String,
    pub min: f64,
    pub max: f64,
}

/// A truth point's field: a number or a string (a category name), read with `Number()` where a number is needed.
#[derive(Clone, Debug, PartialEq)]
pub enum TruthField {
    Num(f64),
    Str(String),
}

/// A truth point; its fields depend on the family.
pub type ChallengeTruthPoint = Vec<(String, TruthField)>;

#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeTruthSeries {
    pub name: String,
    pub points: Vec<ChallengeTruthPoint>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeTruth {
    pub graph_type: String,
    /// `x` is absent for bar/box (value axis only), and the whole block for spider and pie, which have no one value
    /// axis.
    pub axes: Option<(Option<ChallengeTruthAxis>, ChallengeTruthAxis)>,
    /// Spider only: one scale per spoke, (centre, max), in spoke order.
    pub spokes: Option<Vec<(f64, f64)>>,
    /// Pie only: the whole the slices are read against.
    pub total: Option<f64>,
    pub calibration: ChallengeCalibration,
    pub series: Vec<ChallengeTruthSeries>,
}

/// `Number(p[key])`: NaN for a missing field.
fn field(p: &ChallengeTruthPoint, key: &str) -> f64 {
    match p.iter().find(|(k, _)| k == key) {
        Some((_, TruthField::Num(v))) => *v,
        Some((_, TruthField::Str(s))) => string_to_number(s),
        None => f64::NAN,
    }
}

/// `x || 1`: 1 where x is 0 or NaN.
fn or_one(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedAnchor {
    pub px: f64,
    pub py: f64,
    pub values: Vec<String>,
}

/// What the session's adopt-calibration takes (its option and global values are empty here).
#[derive(Clone, Debug, PartialEq)]
pub struct AdoptCalibrationInput {
    /// In the order a JavaScript object would list them.
    pub placed: Vec<(String, PlacedAnchor)>,
    /// How many copies of a REPEATING step the placed points need; the caller grows the session first.
    pub repeat_count: usize,
}

/// Whether a key is an array index, which a JavaScript object lists first, ascending.
fn index_key(k: &str) -> Option<u32> {
    if k == "0" || (!k.is_empty() && !k.starts_with('0') && k.chars().all(|c| c.is_ascii_digit())) {
        k.parse::<u32>().ok().filter(|&n| n != u32::MAX)
    } else {
        None
    }
}

fn js_key_order<T>(entries: &mut [(String, T)]) {
    // stable: index keys first, ascending; the rest keep their order
    entries.sort_by_key(|(k, _)| match index_key(k) {
        Some(n) => (0, n),
        None => (1, 0),
    });
}

/// Turn a truth `calibration` block into adopt-calibration input, so a round starts calibrated. Each anchor becomes
/// one placed point with its value, then its optional second field; an anchor with no value is pure geometry. An
/// ARRAY is the only thing that declares a repeat (a bar's `p1`/`p2` are not one).
pub fn calibration_inputs_from_anchors(cal: &ChallengeCalibration) -> AdoptCalibrationInput {
    let mut placed: Vec<(String, PlacedAnchor)> = Vec::new();
    let mut repeat_count = 0;
    let mut put = |key: String, a: &ChallengeAnchor| {
        let mut values: Vec<String> = a.value.map(js::num_to_string).into_iter().collect();
        if let Some(n) = &a.name {
            values.push(n.clone());
        }
        let p = PlacedAnchor { px: a.px, py: a.py, values };
        match placed.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = p,
            None => placed.push((key, p)),
        }
    };
    let mut anchors: Vec<(String, &AnchorEntry)> = cal.anchors.iter().map(|(k, a)| (k.clone(), a)).collect();
    js_key_order(&mut anchors);
    for (key, a) in anchors {
        match a {
            AnchorEntry::Many(list) => {
                for (i, one) in list.iter().enumerate() {
                    put(format!("{key}{}", i + 1), one);
                }
                repeat_count = repeat_count.max(list.len());
            }
            AnchorEntry::One(one) => put(key, one),
        }
    }
    js_key_order(&mut placed);
    AdoptCalibrationInput { placed, repeat_count }
}

/// The value-axis span scoring normalizes against; a pie's whole is its range. 1 for a degenerate span.
pub fn truth_value_range(truth: &ChallengeTruth) -> f64 {
    match &truth.axes {
        None => or_one(truth.total.unwrap_or(0.0)),
        Some((_, y)) => or_one(y.max - y.min),
    }
}

/// Axis spans for curve/scatter/histogram scoring; 1 for a degenerate or absent axis.
pub fn truth_axis_ranges(truth: &ChallengeTruth) -> AxisRanges {
    let x = match &truth.axes {
        Some((Some(x), _)) => x.max - x.min,
        _ => 0.0,
    };
    let y = truth.axes.as_ref().map_or(0.0, |(_, y)| y.max - y.min);
    AxisRanges { x_range: or_one(x), y_range: or_one(y) }
}

/// Curve/scatter truth points grouped per series.
pub fn truth_series_points(truth: &ChallengeTruth) -> Vec<Vec<Pt>> {
    truth.series.iter().map(|s| s.points.iter().map(|p| Pt { x: field(p, "x"), y: field(p, "y") }).collect()).collect()
}

fn first_points(truth: &ChallengeTruth) -> &[ChallengeTruthPoint] {
    truth.series.first().map_or(&[][..], |s| &s.points[..])
}

/// Histogram truth as (bin center, value) points, scored as a scatter.
pub fn truth_histogram_points(truth: &ChallengeTruth) -> Vec<Pt> {
    first_points(truth).iter().map(|p| Pt { x: (field(p, "binStart") + field(p, "binEnd")) / 2.0, y: field(p, "value") }).collect()
}

/// Bar truth as one-value vectors per category, left to right.
pub fn truth_bar_values(truth: &ChallengeTruth) -> Vec<Vec<f64>> {
    first_points(truth).iter().map(|p| vec![field(p, "value")]).collect()
}

/// Box truth as five-number vectors per category, left to right.
pub fn truth_box_values(truth: &ChallengeTruth) -> Vec<Vec<f64>> {
    first_points(truth).iter().map(|p| ["min", "q1", "median", "q3", "max"].iter().map(|k| field(p, k)).collect()).collect()
}

/// One anchor by step key; None where the key names a REPEATING step or nothing.
pub fn single_anchor<'a>(cal: &'a ChallengeCalibration, key: &str) -> Option<&'a ChallengeAnchor> {
    match cal.anchors.iter().find(|(k, _)| k == key) {
        Some((_, AnchorEntry::One(a))) => Some(a),
        _ => None,
    }
}

/// The anchors of a REPEATING step, in order; empty for a key that holds one anchor or nothing.
pub fn anchor_list<'a>(cal: &'a ChallengeCalibration, key: &str) -> &'a [ChallengeAnchor] {
    match cal.anchors.iter().find(|(k, _)| k == key) {
        Some((_, AnchorEntry::Many(a))) => a,
        _ => &[],
    }
}

/// The span of spoke `i`, 1 where it is degenerate or missing.
fn spoke_span(truth: &ChallengeTruth, i: usize) -> (f64, f64) {
    match truth.spokes.as_ref().and_then(|s| s.get(i)) {
        Some(&(centre, max)) => (centre, or_one(max - centre)),
        None => (0.0, 1.0),
    }
}

/// Spider truth as (spoke index, value as a fraction of that spoke) points. A scatter, because the spoke IS the
/// identity (a skipped spoke must be a miss on that spoke, not a shift); a fraction, because each spoke carries its
/// own scale.
pub fn truth_spider_points(truth: &ChallengeTruth) -> Vec<Pt> {
    first_points(truth)
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (centre, span) = spoke_span(truth, i);
            Pt { x: i as f64, y: (field(p, "value") - centre) / span }
        })
        .collect()
}

/// The ranges spider scoring normalizes against: xRange 1, so one spoke apart is always 1.0, far outside the match
/// threshold, at any spoke count.
pub fn spider_axis_ranges(_truth: &ChallengeTruth) -> AxisRanges {
    AxisRanges { x_range: 1.0, y_range: 1.0 }
}

/// A user reading in the same (spoke index, fraction) space; an empty spoke is dropped, so it counts as a miss.
pub fn spider_user_points(values: &[Option<f64>], truth: &ChallengeTruth) -> Vec<Pt> {
    let mut pts = Vec::new();
    for (i, v) in values.iter().enumerate() {
        let Some(v) = v.filter(|v| v.is_finite()) else { continue };
        let (centre, span) = spoke_span(truth, i);
        pts.push(Pt { x: i as f64, y: (v - centre) / span });
    }
    pts
}

/// A tuple as the scorer reads it: each point's pixel x and data (None for a slot not placed), and the tuple's
/// derived value.
#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeTupleRow {
    pub points: Vec<Option<(f64, Option<Vec<f64>>)>>,
    pub derived: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TupleOrder {
    /// Bar: pixel order along the category axis is the identity.
    LeftToRight,
    /// Pie: a slice's identity is its place in the walk round the circle.
    Capture,
}

/// One reading per TUPLE (a bar is a two-slot interval, so one per click double counts). A tuple with no derived
/// value is dropped, so it counts as a miss instead of a wrong answer.
pub fn derived_tuple_items(rows: &[ChallengeTupleRow], order: TupleOrder) -> Vec<Vec<f64>> {
    let mut kept: Vec<(f64, f64)> = Vec::new();
    for row in rows {
        let Some(value) = row.derived.filter(|v| v.is_finite()) else { continue };
        let placed: Vec<f64> = row.points.iter().flatten().map(|p| p.0).collect();
        let px = if placed.is_empty() { 0.0 } else { placed.iter().fold(0.0, |s, p| s + p) / placed.len() as f64 };
        kept.push((px, value));
    }
    if order == TupleOrder::LeftToRight {
        js::sort_by(&mut kept, |a, b| a.0 - b.0);
    }
    kept.into_iter().map(|k| vec![k.1]).collect()
}

/// Pie truth as one-value vectors per slice, in the figure's own slice order.
pub fn truth_pie_values(truth: &ChallengeTruth) -> Vec<Vec<f64>> {
    first_points(truth).iter().map(|p| vec![field(p, "value")]).collect()
}

/// The rays a pie's reveal draws, one per BOUNDARY the player had to click: each slice's start edge, and its end edge
/// where the next slice does not share it (a pulled-out slice). Each ray starts at that slice's own apex.
pub fn pie_reveal_rays(slices: &[ChallengePieSlice]) -> Vec<[(f64, f64); 2]> {
    let shared = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5;
    let mut rays = Vec::new();
    for (i, sl) in slices.iter().enumerate() {
        rays.push([sl.apex, sl.start_edge]);
        let next = &slices[(i + 1) % slices.len()];
        if !shared(sl.end_edge, next.start_edge) {
            rays.push([sl.apex, sl.end_edge]);
        }
    }
    rays
}

/// The true point on spoke `index` for `value`, image pixels: straight-line interpolation between the spoke's two
/// recorded anchors (center at its center value, tip at its max).
pub fn spider_point_at(cal: &ChallengeCalibration, truth: &ChallengeTruth, index: usize, value: f64) -> Option<(f64, f64)> {
    let origin = single_anchor(cal, "origin")?;
    let tip = anchor_list(cal, "spoke").get(index)?;
    let &(centre, max) = truth.spokes.as_ref()?.get(index)?;
    let t = (value - centre) / or_one(max - centre);
    Some((origin.px + t * (tip.px - origin.px), origin.py + t * (tip.py - origin.py)))
}

/// A value on the value axis as an image `py`, from the p1/p2 anchors; 0 where they cannot say.
pub fn value_to_py(cal: &ChallengeCalibration, value: f64) -> f64 {
    let (Some(p1), Some(p2)) = (single_anchor(cal, "p1"), single_anchor(cal, "p2")) else { return 0.0 };
    let (Some(v1), Some(v2)) = (p1.value, p2.value) else { return 0.0 };
    if v2 == v1 {
        return 0.0;
    }
    let t = (value - v1) / (v2 - v1);
    p1.py + t * (p2.py - p1.py)
}

/// How much WORK a round is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChallengeGrade {
    Easy,
    Medium,
    Hard,
}

impl ChallengeGrade {
    pub fn parse(s: &str) -> Option<ChallengeGrade> {
        Some(match s {
            "easy" => ChallengeGrade::Easy,
            "medium" => ChallengeGrade::Medium,
            "hard" => ChallengeGrade::Hard,
            _ => return None,
        })
    }
}

/// How many rounds of each grade one game is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradePlan {
    pub easy: f64,
    pub medium: f64,
    pub hard: f64,
}

/// The shape of a game: two easy, one medium, one hard.
pub const DEFAULT_GRADE_PLAN: GradePlan = GradePlan { easy: 2.0, medium: 1.0, hard: 1.0 };

/// How many figures one game is, read from the plan the game is drawn with.
pub fn rounds_per_game(plan: &GradePlan) -> f64 {
    plan.easy + plan.medium + plan.hard
}

/// A shuffled subset of the pool (indices), size `min(target, len)`.
pub fn draw_rounds(len: usize, target: f64, rng: &mut impl FnMut() -> f64) -> Vec<usize> {
    let mut a: Vec<usize> = (0..len).collect();
    for i in (1..len).rev() {
        let j = (rng() * (i as f64 + 1.0)).floor() as usize;
        a.swap(i, j);
    }
    let n = js::max(0.0, js::min(target, len as f64));
    // slice(0, NaN) is empty
    let n = if n.is_nan() { 0 } else { n as usize };
    a.truncate(n);
    a
}

/// One game's rounds (indices), `plan` many of each grade, without repeats. A grade with too few members tops up from
/// whatever is left, deterministically in the shuffled order, so a player is owed the full game.
pub fn draw_graded_rounds(len: usize, grade_of: impl Fn(usize) -> ChallengeGrade, plan: &GradePlan, rng: &mut impl FnMut() -> f64) -> Vec<usize> {
    let shuffled = draw_rounds(len, len as f64, rng);
    let mut picked: Vec<usize> = Vec::new();
    for (grade, want) in [(ChallengeGrade::Easy, plan.easy), (ChallengeGrade::Medium, plan.medium), (ChallengeGrade::Hard, plan.hard)] {
        let mut taken = 0.0;
        for &item in &shuffled {
            if taken >= want {
                break;
            }
            if grade_of(item) == grade && !picked.contains(&item) {
                picked.push(item);
                taken += 1.0;
            }
        }
    }
    let target = plan.easy + plan.medium + plan.hard;
    for &item in &shuffled {
        if picked.len() as f64 >= target {
            break;
        }
        if !picked.contains(&item) {
            picked.push(item);
        }
    }
    // slice(0, target): a negative end counts from the back, NaN is 0
    let end = if target.is_nan() {
        0
    } else if target < 0.0 {
        (picked.len() as f64 + target.ceil()).max(0.0) as usize
    } else {
        (target.floor() as usize).min(picked.len())
    };
    picked.truncate(end);
    picked
}

/// What a finished round reads off the live session, in DATA space: what its four reads return.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RoundReads {
    /// Every dataset's points' data (None where a point has none).
    pub datasets: Vec<Vec<Option<Vec<f64>>>>,
    /// Histogram bins: (binStart, binEnd, value), None for a bin not captured.
    pub histogram_bins: Vec<Option<(f64, f64, f64)>>,
    /// The spider table's first column (None if the table has no column).
    pub spider_values: Option<Vec<Option<f64>>>,
    pub tuple_rows: Vec<ChallengeTupleRow>,
}

/// Score a completed round: read the player's extraction per family and grade it against the truth.
pub fn score_completed_round(reads: &RoundReads, family: ChallengeFamily, truth: &ChallengeTruth, raw_seconds: f64) -> RoundScore {
    let at = |d: &[f64], i: usize| d.get(i).copied().unwrap_or(f64::NAN);
    match family {
        ChallengeFamily::Curve | ChallengeFamily::Scatter => {
            let user: Vec<Vec<Pt>> = reads
                .datasets
                .iter()
                .map(|ds| ds.iter().flatten().map(|d| Pt { x: at(d, 0), y: at(d, 1) }).collect::<Vec<_>>())
                .filter(|s| !s.is_empty())
                .collect();
            let f = if family == ChallengeFamily::Curve { ScoreFamily::Curve } else { ScoreFamily::Scatter };
            score_round(f, &user, &truth_series_points(truth), &truth_axis_ranges(truth), raw_seconds)
        }
        ChallengeFamily::Histogram => {
            let user: Vec<Pt> = reads.histogram_bins.iter().flatten().map(|b| Pt { x: (b.0 + b.1) / 2.0, y: b.2 }).collect();
            score_round(ScoreFamily::Scatter, &[user], &[truth_histogram_points(truth)], &truth_axis_ranges(truth), raw_seconds)
        }
        ChallengeFamily::Spider => {
            let values = reads.spider_values.as_deref().unwrap_or(&[]);
            score_round(ScoreFamily::Scatter, &[spider_user_points(values, truth)], &[truth_spider_points(truth)], &spider_axis_ranges(truth), raw_seconds)
        }
        ChallengeFamily::Pie => score_ordered_round(&derived_tuple_items(&reads.tuple_rows, TupleOrder::Capture), &truth_pie_values(truth), truth_value_range(truth), raw_seconds),
        ChallengeFamily::Bar => score_ordered_round(&derived_tuple_items(&reads.tuple_rows, TupleOrder::LeftToRight), &truth_bar_values(truth), truth_value_range(truth), raw_seconds),
        ChallengeFamily::Box => {
            // complete five-point tuples only, ranked by px
            let mut tuples: Vec<(f64, Vec<f64>)> = reads
                .tuple_rows
                .iter()
                .filter_map(|t| {
                    let pts: Option<Vec<(f64, &Vec<f64>)>> = t.points.iter().map(|p| p.as_ref().and_then(|(px, d)| d.as_ref().map(|d| (*px, d)))).collect();
                    let pts = pts?;
                    let px = pts.iter().fold(0.0, |s, p| s + p.0) / t.points.len() as f64;
                    Some((px, pts.iter().map(|p| at(p.1, 0)).collect()))
                })
                .collect();
            js::sort_by(&mut tuples, |a, b| a.0 - b.0);
            let items: Vec<Vec<f64>> = tuples.into_iter().map(|t| t.1).collect();
            score_ordered_round(&items, &truth_box_values(truth), truth_value_range(truth), raw_seconds)
        }
    }
}

/// The truth answer drawn on the figure, image pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeReveal {
    pub curves: Vec<Vec<(f64, f64)>>,
    pub markers: Vec<(f64, f64)>,
}

/// The round's TRUE answer for the on-figure overlay. Curve/scatter/histogram truth is projected through the axes
/// (`data_to_pixel`; None when not calibrated, and then there is nothing to draw). Spider and pie are revealed from
/// recorded pixels; bar and box values as horizontal lines at their own height.
pub fn challenge_reveal_for(family: ChallengeFamily, truth: &ChallengeTruth, data_to_pixel: Option<&dyn Fn(f64, f64) -> (f64, f64)>) -> Option<ChallengeReveal> {
    match family {
        ChallengeFamily::Curve | ChallengeFamily::Scatter | ChallengeFamily::Histogram => {
            let xy = data_to_pixel?;
            if family == ChallengeFamily::Histogram {
                return Some(ChallengeReveal { curves: Vec::new(), markers: truth_histogram_points(truth).iter().map(|p| xy(p.x, p.y)).collect() });
            }
            let series: Vec<Vec<(f64, f64)>> = truth.series.iter().map(|s| s.points.iter().map(|p| xy(field(p, "x"), field(p, "y"))).collect()).collect();
            Some(if family == ChallengeFamily::Scatter {
                ChallengeReveal { curves: Vec::new(), markers: series.concat() }
            } else {
                ChallengeReveal { curves: series, markers: Vec::new() }
            })
        }
        ChallengeFamily::Spider => {
            let ring: Vec<(f64, f64)> = first_points(truth).iter().enumerate().filter_map(|(i, p)| spider_point_at(&truth.calibration, truth, i, field(p, "value"))).collect();
            // the closed profile, plus each true reading as its own marker
            let curves = if ring.len() > 1 {
                let mut c = ring.clone();
                c.push(ring[0]);
                vec![c]
            } else {
                Vec::new()
            };
            Some(ChallengeReveal { curves, markers: ring })
        }
        ChallengeFamily::Pie => Some(ChallengeReveal {
            curves: pie_reveal_rays(truth.calibration.slices.as_deref().unwrap_or(&[])).into_iter().map(|r| r.to_vec()).collect(),
            markers: Vec::new(),
        }),
        ChallengeFamily::Bar | ChallengeFamily::Box => {
            let cal = &truth.calibration;
            let x0 = single_anchor(cal, "p1").map_or(0.0, |a| a.px);
            let x1 = cal.image_width - 20.0;
            let hline = |v: f64| vec![(x0, value_to_py(cal, v)), (x1, value_to_py(cal, v))];
            let curves = if family == ChallengeFamily::Bar {
                truth_bar_values(truth).iter().map(|v| hline(v[0])).collect()
            } else {
                // box: the median line
                truth_box_values(truth).iter().map(|v| hline(v[2])).collect()
            };
            Some(ChallengeReveal { curves, markers: Vec::new() })
        }
    }
}

/// A deterministic random source, so a game can be replayed exactly: a linear congruential generator, enough for a
/// shuffle of a few dozen examples.
pub fn seeded_rng(seed: f64) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s = (s * 1103515245.0 + 12345.0) % 2147483648.0;
        s / 2147483648.0
    }
}
