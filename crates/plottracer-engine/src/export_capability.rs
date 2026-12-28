//! Rust port of `engine/exportCapability.ts`: what a data export cannot carry, said before the user picks a format.
//!
//! The rule this module is written under: every claim is checked against the export code, and nothing is asserted
//! that is not actually lost. Announcing a loss that does not happen is the same defect as hiding one that does.
//! Point roles, category names, measurements, curve fits and geometry are all carried; what no export carries, in
//! any format, is the figure, the calibration and any bundled source document, which is what makes an export not a
//! project. (A spider's per-spoke scale is that calibration, not a spider-specific loss.)

use crate::table_formats::TableFormat;

/// Every format an export can be written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportTarget {
    Json,
    /// Shapes for a map program; the Area type's alone.
    GeoJson,
    Xlsx,
    Ods,
    Table(TableFormat),
}

impl ExportTarget {
    pub fn from_id(id: &str) -> Option<ExportTarget> {
        Some(match id {
            "json" => ExportTarget::Json,
            "geojson" => ExportTarget::GeoJson,
            "xlsx" => ExportTarget::Xlsx,
            "ods" => ExportTarget::Ods,
            other => ExportTarget::Table(TableFormat::from_id(other)?),
        })
    }

    /// The formats that render to one flat stream of text, where several titled blocks are separated by title or
    /// comment lines rather than by structure.
    fn is_flat_text(self) -> bool {
        matches!(self, ExportTarget::Table(_))
    }
}

/// What the project currently holds, as far as the export is concerned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExportContent {
    /// Titled blocks in the document: the record, plus measurements, curve fits and geometry when present. More
    /// than one is what makes flattening matter.
    pub section_count: f64,
    /// Does any cell hold text rather than a number (a role column, a category name, a series name)? This changes
    /// MATLAB's output type.
    pub has_text_cells: bool,
    /// Is a source document (the PDF or TIFF the figure came from) bundled?
    pub has_source_document: bool,
}

/// What no data export carries, in any format (checked against every writer: csv, the table formats, xlsx, ods).
pub fn universal_omissions(content: &ExportContent) -> Vec<String> {
    let mut out = vec!["the figure image".to_string(), "the axis calibration".to_string()];
    if content.has_source_document {
        out.push("the source document it was taken from".into());
    }
    out
}

/// What this format additionally does to the data, given what the project holds. Empty when there is nothing true
/// to say: padding silence with generic caveats would teach the user to ignore the line.
pub fn format_limitations(target: ExportTarget, content: &ExportContent) -> Vec<String> {
    let mut notes = Vec::new();
    // MATLAB switches its literal type when any cell is text: a numeric matrix becomes a cell array.
    if target == ExportTarget::Table(TableFormat::Matlab) && content.has_text_cells {
        notes.push(
            "text columns (series names, categories, point roles) make this a cell array rather than a numeric matrix"
                .to_string(),
        );
    }
    if target == ExportTarget::GeoJson {
        notes.push("the coordinates are the figure's own, as calibrated, not longitude and latitude, and the shapes are those of the graph in hand".to_string());
    }
    // Deliberately no count: the caller can only estimate how many blocks the export will hold, and a wrong number
    // would be its own false claim.
    if target.is_flat_text() && content.section_count > 1.0 {
        notes.push(
            "the data, measurements and any fitted curves are written to one file, separated by title lines rather than kept apart"
                .to_string(),
        );
    }
    notes
}

/// The one line shown wherever the user chooses a format. It ends by naming what does keep everything, so the
/// disclosure has a way out rather than only discouraging.
pub fn export_omission_note(content: &ExportContent) -> String {
    let omitted = universal_omissions(content);
    let list = if omitted.len() > 1 {
        format!("{} and {}", omitted[..omitted.len() - 1].join(", "), omitted[omitted.len() - 1])
    } else {
        omitted[0].clone()
    };
    format!("These formats save the numbers, not the project - they do not carry {list}. Save a project to keep those.")
}

/// The per-format sentence, for a tooltip; empty when the format does nothing to this project worth mentioning.
pub fn format_limitation_note(target: ExportTarget, content: &ExportContent) -> String {
    let notes = format_limitations(target, content);
    if notes.is_empty() {
        return String::new();
    }
    format!("Note: {}.", notes.join("; "))
}
