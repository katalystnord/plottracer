//! Rust port of `engine/colorTraceReport.ts`: what an auto-extract by color refuses, and what it reports
//! afterwards.
//!
//! A refusal is information, not a failure: the spider trace declines every ray whose evidence is ambiguous, and
//! the axes it left empty become the user's worklist. That works only if the report says WHICH ones and WHY, so
//! this module is mostly sentences, each a promise about what the tool did to the record.
//!
//! Deviation: the TypeScript prints the matched-pixel count with `toLocaleString()`, which follows the process's
//! locale. This prints it as en-US does (the generator refuses to run in another locale); a count is an integer,
//! and a fraction is rounded to three places on its shortest decimal form, as `Intl.NumberFormat` does.

use plottracer_core::algorithms::find_lines::geom::js as v8;
use plottracer_core::model::math_functions::js;

use crate::axes_type_configs::AutoExtractKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadingReason {
    NoneFound,
    Ambiguous,
    Clipped,
}

/// Only what the report needs from a ray's outcome.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportedReading {
    pub index: usize,
    /// The axis's name; empty when the figure's was illegible.
    pub name: String,
    /// Whether a point is offered for this ray.
    pub has_point: bool,
    pub reason: Option<ReadingReason>,
}

/// Why a color trace cannot run, or None to proceed. The slot check is about the SERIES, not the graph type: a
/// bar session can carry a slotted box-plot series; spider and bar declare their own slot-aware kinds.
pub fn color_trace_refusal(is_calibrated: bool, auto_extract_kind: Option<AutoExtractKind>, has_slots: bool, has_image: bool) -> Option<&'static str> {
    if !is_calibrated {
        return Some("Calibrate the axes first - traced points need a coordinate system.");
    }
    let kind = auto_extract_kind.unwrap_or(AutoExtractKind::Curve);
    if kind == AutoExtractKind::None
        || (has_slots && auto_extract_kind != Some(AutoExtractKind::AlongAxes) && auto_extract_kind != Some(AutoExtractKind::BoundingBox))
    {
        return Some("Auto-extract adds ordinary points; it does not apply to a Box Plot / Error Bar series.");
    }
    if !has_image {
        return Some("No image loaded.");
    }
    None
}

/// The share of the image that matched, and a warning when it is over a quarter (it probably grabbed the grid).
pub fn over_broad_note(matched: f64, width: f64, height: f64) -> (f64, &'static str) {
    let pct = (matched / (width * height)) * 100.0;
    let warn = if pct > 25.0 {
        " - that is a lot of the image; if it grabbed the grid/axes, lower the tolerance or run Grid Removal first."
    } else {
        ""
    };
    (pct, warn)
}

/// `Number.prototype.toLocaleString()` in en-US: digits grouped by three, at most three fraction digits.
pub fn locale_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".to_string();
    }
    if x.is_infinite() {
        return if x > 0.0 { "\u{221e}" } else { "-\u{221e}" }.to_string();
    }
    let negative = x < 0.0;
    let s = js::number_to_string(x.abs());
    let (mut int_part, mut frac) = if s.contains('e') {
        // Beyond 1e21: the shortest digits, padded with zeros. Below 1e-6: rounds to 0.
        if x.abs() >= 1.0 {
            let (mantissa, exp) = s.split_once("e+").expect("exponent form");
            let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
            let exp: usize = exp.parse().expect("exponent");
            (format!("{digits}{}", "0".repeat(exp + 1 - digits.len())), String::new())
        } else {
            ("0".to_string(), String::new())
        }
    } else {
        match s.split_once('.') {
            Some((i, f)) => (i.to_string(), f.to_string()),
            None => (s.clone(), String::new()),
        }
    };
    if frac.len() > 3 {
        let round_up = frac.as_bytes()[3] >= b'5';
        frac.truncate(3);
        if round_up {
            let mut digits: Vec<u8> = format!("{int_part}{frac}").into_bytes();
            let mut k = digits.len();
            loop {
                if k == 0 {
                    digits.insert(0, b'1');
                    break;
                }
                k -= 1;
                if digits[k] == b'9' {
                    digits[k] = b'0';
                } else {
                    digits[k] += 1;
                    break;
                }
            }
            let all = String::from_utf8(digits).expect("ascii digits");
            let split = all.len() - 3;
            int_part = all[..split].to_string();
            frac = all[split..].to_string();
        }
        while frac.ends_with('0') {
            frac.pop();
        }
    }
    let bytes = int_part.as_bytes();
    let mut grouped = String::new();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(*b as char);
    }
    let mut out = if negative && (grouped != "0" || !frac.is_empty()) { format!("-{grouped}") } else { grouped };
    if !frac.is_empty() {
        out.push('.');
        out.push_str(&frac);
    }
    out
}

fn matched_tail(matched: f64, width: f64, height: f64) -> String {
    let (pct, warn) = over_broad_note(matched, width, height);
    // `toFixed` gives up at 1e21 and prints the number as `String` does.
    let pct_text = if pct.abs() >= 1e21 { js::number_to_string(pct) } else { v8::to_fixed(pct, 1) };
    format!("{} matching pixels ({pct_text}% of the image).{warn}", locale_string(matched))
}

fn named(list: &[&ReportedReading]) -> String {
    list.iter()
        .map(|r| if r.name.is_empty() { format!("Axis {}", r.index + 1) } else { r.name.clone() })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The spider trace's report: how many axes were read, then which were declined and why (ambiguous, nothing
/// found, clipped at the axis end), which already had a point, and how much of the image matched.
pub fn spider_trace_report(readings: &[ReportedReading], placed: usize, matched: f64, width: f64, height: f64) -> String {
    let offered = readings.iter().filter(|r| r.has_point).count();
    let with = |reason: ReadingReason| readings.iter().filter(|r| r.reason == Some(reason)).collect::<Vec<_>>();
    let (ambiguous, missing, clipped) = (with(ReadingReason::Ambiguous), with(ReadingReason::NoneFound), with(ReadingReason::Clipped));
    let it_them = |n: usize| if n == 1 { "it" } else { "them" };
    let mut parts = vec![format!("Read {placed} of {} {}.", readings.len(), if readings.len() == 1 { "axis" } else { "axes" })];
    if !ambiguous.is_empty() {
        parts.push(format!(
            "{}: the colour crosses that ray more than once, so nothing was recorded - place {} yourself.",
            named(&ambiguous),
            it_them(ambiguous.len())
        ));
    }
    if !missing.is_empty() {
        parts.push(format!("Nothing of that colour crosses {}.", named(&missing)));
    }
    if !clipped.is_empty() {
        parts.push(format!(
            "{}: the colour runs past the end of that axis, so nothing was recorded - check the axis's known point, or place {} yourself.",
            named(&clipped),
            it_them(clipped.len())
        ));
    }
    if offered > placed {
        let left = offered - placed;
        parts.push(format!(
            "{left} {} already had a point and {} left alone.",
            if left == 1 { "axis" } else { "axes" },
            if left == 1 { "was" } else { "were" }
        ));
    }
    parts.push(matched_tail(matched, width, height));
    parts.join(" ")
}

pub fn bar_trace_report(added: usize, noun: &str, matched: f64, width: f64, height: f64) -> String {
    format!(
        "Placed {added} {noun}{} (one box per detected {noun}) from {}",
        if added == 1 { "" } else { "s" },
        matched_tail(matched, width, height)
    )
}

/// The categories no bar was found for, as a tail for the bar report; empty when none is missing.
pub fn category_miss_report(missing_names: &[String]) -> String {
    if missing_names.is_empty() {
        return String::new();
    }
    let names = missing_names.join(", ");
    if missing_names.len() == 1 {
        format!(" - no bar found for {names}.")
    } else {
        format!(" - no bar found for {} categories: {names}.", missing_names.len())
    }
}

pub fn blob_trace_report(blobs: usize, matched: f64, width: f64, height: f64) -> String {
    format!("Placed {blobs} point{} (one per marker) from {}", if blobs == 1 { "" } else { "s" }, matched_tail(matched, width, height))
}

pub fn curve_trace_report(points: usize, matched: f64, width: f64, height: f64) -> String {
    format!("Traced {points} points from {}", matched_tail(matched, width, height))
}

/// The offer for shapes held back as likely legend swatches: the sentence and its button, from one count so they
/// cannot disagree. None when nothing was held back.
pub fn swatch_hold_back_offer(held: i64) -> Option<(String, &'static str)> {
    if held <= 0 {
        return None;
    }
    Some(if held == 1 {
        (
            "One shape was held back: it does not reach the baseline and is much smaller than the bars that do, which is what a legend swatch looks like.".to_string(),
            "Add it anyway",
        )
    } else {
        (
            format!("{held} shapes were held back: they do not reach the baseline and are much smaller than the bars that do, which is what legend swatches look like."),
            "Add them anyway",
        )
    })
}

/// The name of each band's category, or `Category <n>` where the category has none (or does not exist).
pub fn empty_category_names(bands: &[f64], category_index_of_band: &dyn Fn(f64) -> i64, categories: &[String]) -> Vec<String> {
    bands
        .iter()
        .map(|&band| {
            let idx = category_index_of_band(band);
            match usize::try_from(idx).ok().and_then(|i| categories.get(i)) {
                Some(name) if !name.is_empty() => name.clone(),
                _ => format!("Category {}", idx + 1),
            }
        })
        .collect()
}
