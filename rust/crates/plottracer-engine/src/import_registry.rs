//! Rust port of `engine/importRegistry.ts`: the one table of project formats PlotTracer opens.
//!
//! Every format is a row: how to recognize it from its bytes, the extensions the open dialog offers, and how to list
//! its figures and open one. Adding a format is adding a row; the dialog, the sniffing order and the "not
//! recognized" message all read this table, so none of them can drift from it. Formats are told apart by their
//! CONTENT, never their extension: a StarryDigitizer project is a `.zip` exactly as ours is.
//!
//! Our own format has no `list` here: it opens through the project loader, which owns the session restore.

use crate::dig_import::{import_engauge_figure, is_engauge_document, read_engauge_project, read_engauge_systems, CoordsType};
use crate::project_container::{is_tar_or_gzipped_tar, is_zip_container};
use crate::starry_import::{import_starry_figure_at, is_starry_project, list_starry_figures, ImportError, StarryProject};
use crate::wpd_import::{list_wpd_project, ListedWpdProject};
use plottracer_core::model::dataset::Dataset;
use plottracer_core::model::date_conversion::Clock;
use plottracer_core::model::plot_data_axes::PlotAxes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormatId {
    PlotTracer,
    Wpd,
    Engauge,
    Starry,
}

impl ImportFormatId {
    pub fn as_str(self) -> &'static str {
        match self {
            ImportFormatId::PlotTracer => "plottracer",
            ImportFormatId::Wpd => "wpd",
            ImportFormatId::Engauge => "engauge",
            ImportFormatId::Starry => "starry",
        }
    }
}

pub struct ImportFormat {
    pub id: ImportFormatId,
    pub display_name: &'static str,
    pub extensions: &'static [&'static str],
    pub sniff: fn(&[u8]) -> bool,
}

/// The first non-whitespace byte in the first 64 is `{`: a plain JSON project (ours from before the archive).
fn looks_like_json_object(bytes: &[u8]) -> bool {
    for &b in bytes.iter().take(64) {
        if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
            continue;
        }
        return b == b'{';
    }
    false
}

fn sniff_plottracer(bytes: &[u8]) -> bool {
    is_zip_container(bytes) || looks_like_json_object(bytes)
}

pub const IMPORT_FORMATS: [ImportFormat; 4] = [
    ImportFormat { id: ImportFormatId::PlotTracer, display_name: "PlotTracer projects", extensions: &["zip", "json"], sniff: sniff_plottracer },
    ImportFormat { id: ImportFormatId::Wpd, display_name: "WebPlotDigitizer projects", extensions: &["tar", "gz", "tgz"], sniff: is_tar_or_gzipped_tar },
    ImportFormat { id: ImportFormatId::Engauge, display_name: "Engauge Digitizer projects", extensions: &["dig"], sniff: is_engauge_document },
    ImportFormat { id: ImportFormatId::Starry, display_name: "StarryDigitizer projects", extensions: &["zip"], sniff: is_starry_project },
];

/// A figure in a foreign project, as the picker lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct ForeignFigure {
    pub index: usize,
    pub name: String,
    pub config_id: Option<String>,
    pub unsupported_reason: Option<String>,
    pub dataset_names: Vec<String>,
}

/// An opened foreign figure, the same shape from every importer.
#[derive(Debug, Clone)]
pub struct ImportedFigure {
    pub config_id: String,
    pub axes: PlotAxes,
    pub datasets: Vec<Dataset>,
    pub image_data_url: Option<String>,
    pub notes: Vec<String>,
}

/// A foreign project read and listed; `open` turns one figure into our model.
#[derive(Debug, Clone)]
pub enum ListedProject {
    Wpd(ListedWpdProject),
    Engauge { bytes: Vec<u8>, figures: Vec<ForeignFigure> },
    Starry(StarryProject),
}

impl ListedProject {
    pub fn figures(&self) -> Vec<ForeignFigure> {
        match self {
            ListedProject::Wpd(p) => p
                .figures
                .iter()
                .map(|f| ForeignFigure {
                    index: f.index,
                    name: f.name.clone(),
                    config_id: f.config_id.clone(),
                    unsupported_reason: f.unsupported_reason.clone(),
                    dataset_names: f.dataset_names.clone(),
                })
                .collect(),
            ListedProject::Engauge { figures, .. } => figures.clone(),
            ListedProject::Starry(p) => p
                .figures
                .iter()
                .map(|f| ForeignFigure {
                    index: f.index,
                    name: f.name.clone(),
                    config_id: f.config_id.clone(),
                    unsupported_reason: f.unsupported_reason.clone(),
                    dataset_names: f.dataset_names.clone(),
                })
                .collect(),
        }
    }

    pub fn open(&self, index: i64, clock: &Clock) -> Result<ImportedFigure, ImportError> {
        match self {
            ListedProject::Wpd(p) => p.open(index as f64).map_err(ImportError::Refused).map(|f| ImportedFigure {
                config_id: f.config_id,
                axes: f.axes,
                datasets: f.datasets,
                image_data_url: f.image_data_url,
                notes: f.notes,
            }),
            ListedProject::Engauge { bytes, .. } => {
                let parsed = read_engauge_project(bytes, index)?;
                let f = import_engauge_figure(&parsed, clock)?;
                Ok(ImportedFigure { config_id: f.config_id, axes: PlotAxes::new(f.axes), datasets: f.datasets, image_data_url: f.image_data_url, notes: f.notes })
            }
            ListedProject::Starry(p) => {
                let f = import_starry_figure_at(p, index, clock)?;
                Ok(ImportedFigure { config_id: f.config_id, axes: PlotAxes::new(f.axes), datasets: f.datasets, image_data_url: f.image_data_url, notes: f.notes })
            }
        }
    }
}

/// Lists a foreign project's figures; `None` for our own format, which the project loader opens.
pub fn list_project(id: ImportFormatId, bytes: &[u8], clock: &Clock) -> Option<Result<ListedProject, ImportError>> {
    Some(match id {
        ImportFormatId::PlotTracer => return None,
        ImportFormatId::Wpd => list_wpd_project(bytes, clock).map(ListedProject::Wpd).map_err(ImportError::Refused),
        ImportFormatId::Engauge => list_engauge(bytes),
        ImportFormatId::Starry => list_starry_figures(bytes).map(ListedProject::Starry),
    })
}

/// Every coordinate system of a `.dig` is a figure; one that cannot be read is listed with the reason.
fn list_engauge(bytes: &[u8]) -> Result<ListedProject, ImportError> {
    let systems = read_engauge_systems(bytes)?;
    let count = systems.len();
    let mut figures = Vec::new();
    for (index, parsed) in systems.into_iter().enumerate() {
        let name = if count == 1 { "The figure".to_string() } else { format!("Coordinate system {}", index + 1) };
        figures.push(match parsed {
            Ok(p) => ForeignFigure {
                index,
                name,
                config_id: Some(if p.coords_type == CoordsType::Polar { "polar" } else { "xy" }.into()),
                unsupported_reason: None,
                dataset_names: p.curves.iter().map(|c| c.name.clone()).collect(),
            },
            Err(ImportError::Refused(e)) => ForeignFigure { index, name, config_id: None, unsupported_reason: Some(e), dataset_names: Vec::new() },
            Err(e) => return Err(e),
        });
    }
    Ok(ListedProject::Engauge { bytes: bytes.to_vec(), figures })
}

/// Which format these bytes are. A zip is ours unless a foreign zip format claims it (a StarryDigitizer project is
/// a zip with a `project.json` too); anything else goes to the first format that recognizes it.
pub fn identify_project(bytes: &[u8]) -> Option<&'static ImportFormat> {
    if is_zip_container(bytes) {
        return IMPORT_FORMATS
            .iter()
            .find(|f| f.id != ImportFormatId::PlotTracer && (f.sniff)(bytes))
            .or_else(|| IMPORT_FORMATS.iter().find(|f| f.id == ImportFormatId::PlotTracer));
    }
    IMPORT_FORMATS.iter().find(|f| (f.sniff)(bytes))
}

pub fn unsupported_file_message() -> String {
    let names: Vec<&str> = IMPORT_FORMATS.iter().map(|f| f.display_name).collect();
    format!("PlotTracer doesn't recognise this file. It can open: {}.", names.join(", "))
}

/// Every extension the open dialog offers, each once, in table order.
pub fn import_dialog_extensions() -> Vec<&'static str> {
    let mut seen = Vec::new();
    for f in &IMPORT_FORMATS {
        for e in f.extensions {
            if !seen.contains(e) {
                seen.push(*e);
            }
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole file was read again for each: these took minutes.
    #[test]
    fn a_file_of_very_many_coordinate_systems_is_read_once() {
        let doc = format!("<?xml version=\"1.0\"?><!DOCTYPE engauge><Document VersionNumber=\"11.0\">{}</Document>", "<CoordSystem><Coords/></CoordSystem>".repeat(20_000));
        let Ok(ListedProject::Engauge { figures, .. }) = list_engauge(doc.as_bytes()) else { panic!("not listed") };
        assert_eq!(figures.len(), 20_000);
    }
}
