//! Rust port of `engine/importNotes.ts`: the sentences every import filter says about a foreign project, in one
//! place, so the filters cannot drift apart (one vendor's files must not be held to a rule the others are not).
//!
//! A note, not a refusal: a project's readings are measured and its picture is not part of them, so a figure opens
//! without an unreadable image and says so, rather than stranding the calibration and every curve behind it.

/// The image named by the project could not be turned into a picture: absent, empty, or not an image format a
/// canvas can decode.
pub const IMAGE_UNREADABLE_NOTE: &str = "This project's image could not be read, so the figure opens without it.";

/// The project bundles a PDF where an image would be. Named apart from the note above because the file is perfectly
/// readable and simply is not a picture yet; saying which happened tells the user whether there is anything to fix.
pub const IMAGE_IS_A_PDF_NOTE: &str =
    "This project's image is a PDF, which PlotTracer can't open yet, so the figure opens without it.";
