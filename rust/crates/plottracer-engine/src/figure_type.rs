//! Rust port of `engine/figureType.ts`: the graph type suggestion, fused from two image classifiers (Docling's
//! DocumentFigureClassifier, and PlotTracer's own fine-tune saying chart / heatmap / other).
//!
//! The app switches to the suggestion when a figure is opened, unless the user picked a type for it; the Graph type
//! card highlights it. Neither model knows a spider, ternary or polar chart, so those get no type of their own.

use plottracer_core::algorithms::find_lines::geom::js;

/// Docling's 26 labels, in its model's output order.
pub const DOCLING_LABELS: [&str; 26] = [
    "logo", "photograph", "icon", "engineering_drawing", "line_chart", "bar_chart", "other", "table",
    "flow_chart", "screenshot_from_computer", "signature", "screenshot_from_manual", "geographical_map",
    "pie_chart", "page_thumbnail", "stamp", "music", "calendar", "qr_code", "bar_code", "full_page_image",
    "scatter_plot", "chemistry_structure", "topographical_map", "crossword_puzzle", "box_plot",
];

/// PlotTracer's own model's labels, in its output order.
pub const OWN_LABELS: [&str; 3] = ["chart", "heatmap", "other"];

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

/// Fixed shifts on the own model's logits, chosen on a held-out calibration half and kept as measured.
const SHIFT_OTHER: f64 = -3.0;
const SHIFT_HEATMAP: f64 = -1.5;
/// The suggestion cutoff (David's 70%).
pub const SUGGEST_AT: f64 = 0.7;

#[derive(Debug, Clone, PartialEq)]
pub struct GraphTypeSuggestion {
    /// The graph type id to highlight, or None for no suggestion.
    pub type_id: Option<&'static str>,
    /// The suggested (or the likeliest) type's probability, 0..1.
    pub confidence: f64,
}

fn softmax(logits: &[f64]) -> Vec<f64> {
    let m = js::max_of(logits.iter().copied());
    let e: Vec<f64> = logits.iter().map(|&v| js::exp(v - m)).collect();
    let s = e.iter().fold(0.0, |a, &b| a + b);
    e.iter().map(|&v| v / s).collect()
}

/// Fuse the two models: the own model decides heatmap / not a chart we read / a chart, and Docling divides "a
/// chart" among xy, bar, box plot, pie and map. Logit lists shorter than the label lists read the missing entries
/// as NaN, as the TypeScript's out-of-range reads do.
pub fn suggest_graph_type(own_logits: &[f64], docling_logits: &[f64]) -> GraphTypeSuggestion {
    let mut own = own_logits.to_vec();
    if own.len() < 3 {
        own.resize(3, f64::NAN);
    }
    own[2] += SHIFT_OTHER;
    own[1] += SHIFT_HEATMAP;
    let p_own = softmax(&own);
    let heat = p_own[1];
    let other = p_own[2];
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
    let mut p: Vec<(&'static str, f64)> = vec![("heatmap", heat)];
    for (k, t) in types.iter().enumerate() {
        p.push((t, ((1.0 - heat - other) * five[k]) / sum));
    }
    let (best, conf) = p.iter().skip(1).fold(p[0], |a, &b| if b.1 > a.1 { b } else { a });
    GraphTypeSuggestion { type_id: if conf >= SUGGEST_AT && conf > other { Some(best) } else { None }, confidence: conf }
}
