//! Rust port of `engine/exportNaming.ts`: what an exported file is called, and which filter the save dialog offers.
//!
//! The default name comes from the source image (`figure.png` becomes `figure.csv`) rather than a fixed `data.csv`,
//! which would collide on every export of a batch. That makes path parsing part of the product, with its edge cases:
//! a Windows path, a dotfile, a name that is only an extension, a name that is only spaces.

use crate::table_formats::TableFormat;
use plottracer_core::model::math_functions::js;

/// Formats that render to text and so carry a dialog filter of their own: JSON or one of the table formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedExportFormat {
    Json,
    Table(TableFormat),
}

/// `EXPORT_FILTER_NAMES`: the save dialog's filter name for each format.
pub fn export_filter_name(format: NamedExportFormat) -> &'static str {
    match format {
        NamedExportFormat::Json => "JSON",
        NamedExportFormat::Table(t) => match t {
            TableFormat::Csv => "CSV",
            TableFormat::Tsv => "TSV",
            TableFormat::Latex => "LaTeX",
            TableFormat::Matlab => "MATLAB",
            TableFormat::Python => "Python",
            TableFormat::R => "R",
        },
    }
}

/// JavaScript regex `.` does not match these.
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// The stem an export defaults to: the source image's own name without its directory and extension. Falls back to
/// `data` when there is no usable name, including when stripping leaves nothing (`.gitignore`, `   .png`). An empty
/// name counts as no name, as in the TypeScript's `||`.
pub fn export_base_name(image_name: Option<&str>, source_name: Option<&str>) -> String {
    let raw = match (image_name, source_name) {
        (Some(s), _) if !s.is_empty() => s,
        (_, Some(s)) if !s.is_empty() => s,
        _ => return "data".into(),
    };
    // `/^.*[\\/]/`: both separators, since a project may have been saved on another platform. `.` stops at a line
    // break, so only a separator on the first line counts.
    let first_line_end = raw.find(is_line_terminator).unwrap_or(raw.len());
    let rest = match raw[..first_line_end].rfind(['/', '\\']) {
        Some(i) => &raw[i + 1..],
        None => raw,
    };
    // `/\.[^.]+$/`: the last dot, when at least one character follows it.
    let stem = match rest.rfind('.') {
        Some(i) if i + 1 < rest.len() => &rest[..i],
        _ => rest,
    };
    let base = js::trim(stem);
    if base.is_empty() { "data".into() } else { base.to_string() }
}
