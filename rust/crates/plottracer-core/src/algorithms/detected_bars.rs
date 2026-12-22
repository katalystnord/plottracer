//! Rust port of `algorithms/detectedBars.ts`: the detector decides what is a bar.
//!
//! A hatch line is drawn in a color the bar's filter drops, so the color read returns a hatched bar in pieces,
//! and it returns every shape of the bars' color (a legend swatch, a tick label) as a bar. The detector sees each
//! drawn bar as one box, whatever its fill, and only bars. So where it is sure of any bar, the bars are its boxes
//! and the color only says which series a box belongs to; where it is sure of none, the color read stands.
//! Measured on CHART-Info's test figures (PMC / Adobe), F-measure at IoU 0.5: the color read with the detector's
//! boxes put in 30.7 / 20.4, this rule 86.6 / 85.5.

use super::segment_fill::{js_max, js_min, js_round, Point2D};

/// One bar box from the detector, in image pixels, with its confidence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectedBarProposal {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub score: f64,
}

/// A box as the color read gives it: `end` one past the last pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarBox {
    pub start: Point2D,
    pub end: Point2D,
}

/// How sure the detector must be of a bar (measured: at 0.5 the read found the most bars on real figures).
pub const DETECTED_BAR_SCORE: f64 = 0.5;
/// Two detector boxes overlapping this much (IoU) are one bar, given twice.
pub const SAME_BAR: f64 = 0.5;
/// The share of a detector box that must be within the traced color's tolerance.
pub const OWN_COLOUR: f64 = 0.3;
/// How near (largest channel difference) a box's commonest color must be to the traced color for the box to be
/// that color's: within tolerance alone, two close series both claimed a bar (precision 79% against 94% on PMC).
pub const OWN_INK: f64 = 30.0;

fn area(b: &BarBox) -> f64 {
    js_max(0.0, b.end.x - b.start.x) * js_max(0.0, b.end.y - b.start.y)
}

fn iou(a: &BarBox, b: &BarBox) -> f64 {
    let w = js_min(a.end.x, b.end.x) - js_max(a.start.x, b.start.x);
    let h = js_min(a.end.y, b.end.y) - js_max(a.start.y, b.start.y);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let i = w * h;
    i / (area(a) + area(b) - i)
}

/// The bars of one color. `boxes` are the color read's boxes, returned as they are when the detector is sure of
/// no bar; `detected` the detector's boxes for the figure; `belongs` whether a box is this color's (its middle
/// mostly this color, see [`OWN_COLOUR`] and [`OWN_INK`]); `in_data_area` whether a box's center lies in the data
/// area; `make` builds the caller's box type. Sure boxes are taken in descending score (ties keep their order),
/// rounded to whole pixels, and a box overlapping one already kept by [`SAME_BAR`] is dropped.
pub fn with_detected_bars<B: Clone>(
    boxes: &[B],
    detected: &[DetectedBarProposal],
    belongs: impl Fn(&BarBox) -> bool,
    in_data_area: impl Fn(&BarBox) -> bool,
    make: impl Fn(&BarBox) -> B,
) -> Vec<B> {
    let mut sure: Vec<&DetectedBarProposal> = detected.iter().filter(|d| d.score >= DETECTED_BAR_SCORE).collect();
    // Stable insertion sort, descending score; scores here are never NaN (the filter rejects it).
    for i in 1..sure.len() {
        let item = sure[i];
        let mut j = i;
        while j > 0 && item.score - sure[j - 1].score > 0.0 {
            sure[j] = sure[j - 1];
            j -= 1;
        }
        sure[j] = item;
    }
    if sure.is_empty() {
        return boxes.to_vec();
    }
    let mut kept: Vec<BarBox> = Vec::new();
    for d in sure {
        let b = BarBox {
            start: Point2D { x: js_round(d.x0), y: js_round(d.y0) },
            end: Point2D { x: js_round(d.x1), y: js_round(d.y1) },
        };
        if area(&b) <= 0.0 || !in_data_area(&b) || !belongs(&b) {
            continue;
        }
        // a bar the detector gives twice is placed once
        if kept.iter().any(|k| iou(k, &b) >= SAME_BAR) {
            continue;
        }
        kept.push(b);
    }
    kept.iter().map(make).collect()
}
