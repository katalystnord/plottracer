//! Rust port of `core/heatmapLabels.ts`: the NAMES on a heatmap's axes ("the label is the coordinate").
//!
//! On a category axis the coordinate is the printed name; without it an export hands back `1, 2, 3` for what the
//! figure calls `BRCA1, TP53, EGFR`. Typing a printed name is recording, like typing a calibration tick's value;
//! inventing one would be interpretation, and nothing here does: an unnamed cell keeps its numeric coordinates and
//! exports an empty label.
//!
//! One list per axis, indexed by cell, deliberately not `model::category_axis`: that is the name list a bar chart's
//! datasets bind to, and a heatmap's two independent axes sharing it would let one rename the other.
//!
//! Cell counts are `f64` because the TypeScript takes any number and answers fractional, negative and NaN counts in
//! specific ways, which this port keeps.

use super::color::js_number_string;
use super::dataset::is_js_whitespace;

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// Split what the user typed into one label per cell.
///
/// Commas separate and double quotes protect a comma inside a name (the CSV convention, because `Treatment A, 10 mg`
/// is an ordinary label). A doubled quote inside quotes is one literal quote. Position is meaning: `A,,C` leaves the
/// second cell unnamed rather than shifting C onto it. A wholly blank string is no labels at all.
pub fn parse_label_list(text: &str) -> Vec<String> {
    if js_trim(text).is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' && chars.peek() == Some(&'"') {
                field.push('"');
                chars.next();
            } else if ch == '"' {
                quoted = false;
            } else {
                field.push(ch);
            }
        } else if ch == '"' {
            quoted = true;
        } else if ch == ',' {
            out.push(js_trim(&field).to_string());
            field.clear();
        } else {
            field.push(ch);
        }
    }
    out.push(js_trim(&field).to_string());
    out
}

/// The labels back as one editable line, quoting only where needed so a reopened list does not accumulate
/// punctuation. Trailing empties are dropped (`reindex_labels` pads a short list, and the user never typed those);
/// empties between names are kept, since those are positions.
pub fn format_label_list(labels: &[String]) -> String {
    let mut end = labels.len();
    while end > 0 && labels[end - 1].is_empty() {
        end -= 1;
    }
    labels[..end]
        .iter()
        .map(|l| if l.contains(',') || l.contains('"') { format!("\"{}\"", l.replace('"', "\"\"")) } else { l.clone() })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The label for one cell index, or empty when that cell has none. A short list is not an error: naming three of
/// twelve columns records three true things. Any index that is not a whole number in range reads as empty.
pub fn label_at(labels: &[String], index: f64) -> String {
    if index.fract() == 0.0 && index >= 0.0 && index < labels.len() as f64 {
        labels[index as usize].clone()
    } else {
        String::new()
    }
}

/// Line up a typed list with the CELLS it names, reversed when the figure reads the opposite way to the cell
/// indices.
///
/// Cell row 0 is the BOTTOM of the plot while people copy names top-down, so without this the first name typed
/// landed on the last row: every value right, every name filed wrong. Padded FIRST, then reversed, so three names on
/// a five-row figure belong to the top three rows. Labels beyond the grid have no cell to reverse against and stay
/// where they are. Its own inverse for a given count. A count that is not a whole number of zero or more returns the
/// list unchanged.
pub fn reindex_labels(labels: &[String], cell_count: f64, reversed: bool) -> Vec<String> {
    if !(cell_count.is_finite() && cell_count.fract() == 0.0 && cell_count >= 0.0) {
        return labels.to_vec();
    }
    let count = cell_count as usize;
    let mut padded = labels.to_vec();
    if padded.len() < count {
        padded.resize(count, String::new());
    }
    if reversed {
        padded[..count].reverse();
    }
    padded
}

/// JavaScript's `slice` end for a number: NaN is 0, fractions truncate toward zero, then it clamps to the length.
fn slice_end(end: f64, len: usize) -> usize {
    if end.is_nan() {
        0
    } else if end >= len as f64 {
        len
    } else if end <= 0.0 {
        0
    } else {
        end.trunc() as usize
    }
}

/// JavaScript's `Math.max(0, x)`: NaN stays NaN.
fn js_max0(x: f64) -> f64 {
    if x.is_nan() { f64::NAN } else { x.max(0.0) }
}

/// How many of an axis's cells are named: the sentence the card shows, or empty when nothing is named and nothing
/// is surplus. It counts rather than validates, because both mismatches are steps on the way to finished.
pub fn label_coverage(labels: &[String], cell_count: f64) -> String {
    let within = js_max0(cell_count);
    let named = labels[..slice_end(within, labels.len())].iter().filter(|l| !l.is_empty()).count();
    let extra = js_max0(labels.len() as f64 - within);
    if named == 0 && extra == 0.0 {
        return String::new();
    }
    let head = format!("{named} of {} named", js_number_string(cell_count));
    if extra == 0.0 {
        head
    } else {
        format!("{head}; {} more label{} than cells", js_number_string(extra), if extra == 1.0 { "" } else { "s" })
    }
}
