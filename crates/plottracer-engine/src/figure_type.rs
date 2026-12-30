//! Rust port of `engine/figureType.ts`: the graph type suggestion, fused from two image classifiers (Docling's
//! DocumentFigureClassifier, and PlotTracer's own fine-tune, which knows the types Docling's does not).
//!
//! The app switches to the suggestion when a figure is opened, unless the user picked a type for it; the Graph type
//! card highlights it. Today's app's own model says chart, heatmap or other; ours also spider, ternary, polar and
//! contour (2026-12-25).

use plottracer_core::algorithms::find_lines::geom::js;

/// Docling's 26 labels, in its model's output order.
pub const DOCLING_LABELS: [&str; 26] = [
    "logo", "photograph", "icon", "engineering_drawing", "line_chart", "bar_chart", "other", "table",
    "flow_chart", "screenshot_from_computer", "signature", "screenshot_from_manual", "geographical_map",
    "pie_chart", "page_thumbnail", "stamp", "music", "calendar", "qr_code", "bar_code", "full_page_image",
    "scatter_plot", "chemistry_structure", "topographical_map", "crossword_puzzle", "box_plot",
];

/// A model of our own.
pub struct OwnModel {
    /// The figure is squashed to this many pixels each way.
    pub side: usize,
    /// In its output order, each with the shift its score gets. They are graph type ids, besides "chart" (one of
    /// Docling's five) and "other" (none we read).
    pub labels: &'static [(&'static str, f64)],
}

/// The one in `models`. Its shifts were chosen on real figures it was neither trained nor tested on, so that no type
/// is found less often than with today's app's.
pub const OWN: OwnModel = OwnModel {
    // a round grid with degrees and one with names look alike at 224
    side: 320,
    labels: &[("chart", 2.0), ("heatmap", 1.0), ("spider", 0.0), ("ternary", 0.0), ("polar", 0.0), ("contour", 0.0), ("other", 0.0)],
};

/// Today's app's.
pub const TODAYS: OwnModel = OwnModel { side: 224, labels: &[("chart", 0.0), ("heatmap", -1.5), ("other", -3.0)] };

/// Docling's chart labels as PlotTracer's graph types; its other labels are not charts we read.
fn docling_to_type(label: &str) -> Option<&'static str> {
    match label {
        "line_chart" | "scatter_plot" => Some("xy"),
        "bar_chart" => Some("bar"),
        "box_plot" => Some("boxplot"),
        "pie_chart" => Some("pie"),
        "geographical_map" => Some("map"),
        _ => None,
    }
}

/// The suggestion cutoff (David's 70%).
pub const SUGGEST_AT: f64 = 0.7;

#[derive(Debug, Clone, PartialEq)]
pub struct GraphTypeSuggestion {
    /// The graph type id to highlight, or None for no suggestion.
    pub type_id: Option<&'static str>,
    /// The suggested (or the likeliest) type's probability, 0..1.
    pub confidence: f64,
    /// The probability of a spider, for where nothing is suggested: its web may settle it.
    pub spider: f64,
    /// Of a figure with an X and a Y axis: how likely it is a scatter plot and no line chart, 0..1. New in 3.8.
    pub scatter: f64,
}

fn softmax(logits: &[f64]) -> Vec<f64> {
    let m = js::max_of(logits.iter().copied());
    let e: Vec<f64> = logits.iter().map(|&v| js::exp(v - m)).collect();
    let s = e.iter().fold(0.0, |a, &b| a + b);
    e.iter().map(|&v| v / s).collect()
}

/// Fuse the two models: the own model decides on the types only it knows, on "not a chart we read" and on "a chart", and
/// Docling divides "a chart" among xy, bar, box plot, pie and map. Logit lists shorter than the label lists read the
/// missing entries as NaN, as the TypeScript's out-of-range reads do.
pub fn suggest_graph_type(model: &OwnModel, own_logits: &[f64], docling_logits: &[f64]) -> GraphTypeSuggestion {
    let shifted: Vec<f64> = model.labels.iter().enumerate().map(|(i, (_, by))| own_logits.get(i).copied().unwrap_or(f64::NAN) + by).collect();
    let p_own = softmax(&shifted);
    let said = |label: &str| model.labels.iter().position(|(l, _)| *l == label).map_or(0.0, |i| p_own[i]);
    let other = said("other");
    let p_doc = softmax(docling_logits);
    // xy, bar, boxplot, pie, map: the TypeScript's insertion order, which decides ties
    let types = ["xy", "bar", "boxplot", "pie", "map"];
    let mut five = [0.0f64; 5];
    for (i, l) in DOCLING_LABELS.iter().enumerate() {
        if let Some(t) = docling_to_type(l) {
            let k = types.iter().position(|x| *x == t).unwrap();
            five[k] += p_doc.get(i).copied().unwrap_or(f64::NAN);
        }
    }
    let sum0 = five.iter().fold(0.0, |a, &b| a + b);
    // `|| 1`: zero and NaN both fall back
    let sum = if sum0 == 0.0 || sum0.is_nan() { 1.0 } else { sum0 };
    let mut p: Vec<(&'static str, f64)> = model.labels.iter().zip(&p_own).filter(|((l, _), _)| !matches!(*l, "chart" | "other")).map(|((l, _), v)| (*l, *v)).collect();
    // what is left for a chart, as the TypeScript has it: one less the rest
    let chart = p.iter().fold(1.0, |a, (_, v)| a - v) - other;
    p.extend(types.iter().zip(five).map(|(t, v)| (*t, chart * v / sum)));
    let (best, conf) = p.iter().skip(1).fold(p[0], |a, &b| if b.1 > a.1 { b } else { a });
    let of = |label: &str| DOCLING_LABELS.iter().position(|l| *l == label).and_then(|i| p_doc.get(i)).copied().unwrap_or(0.0);
    let (scattered, lines) = (of("scatter_plot"), of("line_chart"));
    let scatter = if scattered > 0.0 { scattered / (scattered + lines) } else { 0.0 };
    GraphTypeSuggestion { type_id: if conf >= SUGGEST_AT && conf > other { Some(best) } else { None }, confidence: conf, spider: said("spider"), scatter }
}
