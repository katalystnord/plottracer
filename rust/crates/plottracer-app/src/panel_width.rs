//! The data panel's width, remembered between sessions (`ui/src/panelWidth.ts`). A width the user dragged always
//! wins; until then the panel opens at a width that fits the graph type's table.

use plottracer_engine::axes_type_configs::OutputPanel;
use std::path::Path;

const FILE: &str = "panel-width";

pub const MIN: f32 = 260.0;
pub const MAX: f32 = 760.0;
const DEFAULT: f32 = 420.0;

pub fn clamp(width: f32) -> f32 {
    if width.is_finite() { width.round().clamp(MIN, MAX) } else { DEFAULT }
}

/// Where a type opens when the user has never chosen: a heatmap's matrix, and the tables that grow a column for each
/// series, are wider.
pub fn default_for(panel: Option<OutputPanel>) -> f32 {
    match panel {
        Some(OutputPanel::Heatmap) => 530.0,
        Some(OutputPanel::Bar | OutputPanel::Spider) => 480.0,
        _ => DEFAULT,
    }
}

/// The width the user chose, or None if they never have. Damage reads as never chosen.
pub fn read(dir: &Path) -> Option<f32> {
    parse(&std::fs::read_to_string(dir.join(FILE)).ok()?)
}

fn parse(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|w| w.is_finite()).map(clamp)
}

/// Remember a width. Where nothing can be written, this session's choice is just not kept.
pub fn write(dir: &Path, width: f32) {
    let _ = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(FILE), clamp(width).to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_width_is_held_inside_what_the_drag_allows() {
        assert_eq!((clamp(10.0), clamp(9999.0), clamp(431.4), clamp(f32::NAN)), (MIN, MAX, 431.0, DEFAULT));
    }

    #[test]
    fn a_damaged_width_is_no_choice_at_all() {
        assert_eq!((parse("wide"), parse(""), parse("NaN"), parse(" 500\n"), parse("5000")), (None, None, None, Some(500.0), Some(MAX)));
    }

    #[test]
    fn a_table_with_a_column_per_series_opens_wider() {
        assert_eq!((default_for(None), default_for(Some(OutputPanel::Bar)), default_for(Some(OutputPanel::Heatmap))), (420.0, 480.0, 530.0));
    }
}
