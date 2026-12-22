//! Rust port of `engine/projectSaveInputs.ts`: what a save writes, the choices separated from the writing. Two of
//! these rules exist because an audit found them wrong once already, so they live where a test can ask.

/// A figure's stashed record: what was true when it was last switched away.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureState<S, M, Sc, P> {
    pub session: S,
    pub image_data_url: String,
    pub image_file_name: Option<String>,
    pub measurements: M,
    pub measure_scale: Sc,
    pub provenance: P,
}

/// The live refs. The image fields are optional here and required on the record: the canvas can be mid-swap and
/// answer nothing, while the figure always has its last known image.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveFigureState<S, M, Sc, P> {
    pub session: S,
    pub image_data_url: Option<String>,
    pub image_file_name: Option<String>,
    pub measurements: M,
    pub measure_scale: Sc,
    pub provenance: P,
}

/// Which copy of a figure gets written, with its name.
///
/// The ACTIVE figure's record can hold a different page's session (a PDF page flip swaps the live session without
/// re-stashing), so the active figure writes its live refs; a missing live image falls back to the record rather
/// than to nothing. Inactive figures were stashed on switch and are correct by construction.
pub fn figure_save_input<S, M, Sc, P>(
    name: &str,
    active: bool,
    record: FigureState<S, M, Sc, P>,
    live: LiveFigureState<S, M, Sc, P>,
) -> (String, FigureState<S, M, Sc, P>) {
    if !active {
        return (name.to_string(), record);
    }
    (
        name.to_string(),
        FigureState {
            session: live.session,
            image_data_url: live.image_data_url.unwrap_or(record.image_data_url),
            image_file_name: live.image_file_name.or(record.image_file_name),
            measurements: live.measurements,
            measure_scale: live.measure_scale,
            provenance: live.provenance,
        },
    )
}

/// The source document a multi-figure project carries. It belongs to the PROJECT, threaded through whichever
/// figure opened it, so any figure's counts; reading only the active one lost the PDF on re-save.
pub fn shared_project_source<T: Clone>(figures: &[Option<T>], live_source: Option<T>) -> Option<T> {
    live_source.or_else(|| figures.iter().find_map(|f| f.clone()))
}

/// A source document: its file name, if known, and its bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDocument {
    pub name: Option<String>,
    pub bytes: Vec<u8>,
}

/// How the source document is described in the file.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceDescriptor {
    pub name: Option<String>,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The descriptor, or None with no source. The FORMAT is sniffed by the caller's detector (`format_of`, which
/// answers None for bytes it does not recognize, and that reaches the same branch as "not a tiff").
pub fn source_descriptor(source: Option<&SourceDocument>, format_of: impl Fn(&[u8]) -> Option<String>) -> Option<SourceDescriptor> {
    let s = source?;
    Some(SourceDescriptor {
        name: s.name.clone(),
        mime: if format_of(&s.bytes).as_deref() == Some("tiff") { "image/tiff" } else { "application/pdf" },
        bytes: s.bytes.clone(),
    })
}

/// What an opened multi-figure container installs.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenedFigures<T> {
    pub figures: Vec<T>,
    pub active: usize,
    pub restore: Option<T>,
}

/// A container holding ONE figure is a single-figure session (no figure list, so no jumper with nothing to jump
/// to). An active index the file names but does not have restores the first figure rather than a blank workspace.
pub fn figures_for_opened_project<T: Clone>(records: &[T], active_figure: i64) -> OpenedFigures<T> {
    let in_range = active_figure >= 0 && (active_figure as usize) < records.len();
    if records.len() == 1 {
        return OpenedFigures { figures: Vec::new(), active: 0, restore: Some(records[0].clone()) };
    }
    let active = if in_range { active_figure as usize } else { 0 };
    OpenedFigures { figures: records.to_vec(), active, restore: records.get(active).cloned() }
}
