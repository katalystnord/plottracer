//! Rust port of `engine/categoryStageRows.ts`: the Categories stage's Names row, which holds one thing at a time:
//! the names automatic axis detection read and offers, or, with no offer, the button that reads them from a
//! dragged box. Both write the same column, so they share the row.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamesRow {
    Offer { text: String },
    Read { label: &'static str },
}

/// `offered` is how many names were read and offered, if any; `reading_armed` says the drag is armed.
pub fn names_row(offered: Option<f64>, reading_armed: bool) -> NamesRow {
    if let Some(n) = offered.filter(|n| *n > 0.0) {
        return NamesRow::Offer {
            text: format!("{} read from the labels", plottracer_core::algorithms::find_lines::geom::js::num_to_string(n)),
        };
    }
    NamesRow::Read { label: if reading_armed { "Drag a box round the labels..." } else { "Read labels from the figure" } }
}
