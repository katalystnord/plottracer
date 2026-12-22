//! Rust port of `engine/regionHandles.ts`: the corner grips of the legend and the masked areas, and of the data
//! area.
//!
//! Every rectangle keeps corners that can be moved while its card is open (the Legend card for the legend and the
//! masks, the calibration card for the data area), as the calibration handles can only while the calibration card
//! is. Square `aid` grips, the category ticks' kind: something set by eye, not a precise reference.

use plottracer_core::model::math_functions::js;
use plottracer_core::model::plot_data_format::{NotDataRegion, Rect};

use crate::canvas_overlays::{CanvasMarker, MarkerKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionCorner {
    Tl,
    Tr,
    Br,
    Bl,
}

impl RegionCorner {
    pub fn as_str(self) -> &'static str {
        match self {
            RegionCorner::Tl => "tl",
            RegionCorner::Tr => "tr",
            RegionCorner::Br => "br",
            RegionCorner::Bl => "bl",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "tl" => RegionCorner::Tl,
            "tr" => RegionCorner::Tr,
            "br" => RegionCorner::Br,
            "bl" => RegionCorner::Bl,
            _ => return None,
        })
    }
}

const CORNERS: [RegionCorner; 4] = [RegionCorner::Tl, RegionCorner::Tr, RegionCorner::Br, RegionCorner::Bl];

fn grips(r: &Rect, id_of: impl Fn(RegionCorner) -> String, color: &str) -> Vec<CanvasMarker> {
    CORNERS
        .iter()
        .map(|&corner| {
            let x = if matches!(corner, RegionCorner::Tl | RegionCorner::Bl) { r.x } else { r.x + r.width };
            let y = if matches!(corner, RegionCorner::Tl | RegionCorner::Tr) { r.y } else { r.y + r.height };
            CanvasMarker {
                draggable: Some(true),
                kind: Some(MarkerKind::Aid),
                radius: Some(4.0),
                ..CanvasMarker::new(id_of(corner), x, y, String::new(), color.to_string())
            }
        })
        .collect()
}

/// The colors of the two kinds of not-data rectangle.
pub struct RegionColors<'a> {
    pub mask: &'a str,
    pub legend: &'a str,
}

/// Four grips per rectangle, `region:<index>:<corner>`, in the legend's color or the masks'.
pub fn region_corner_markers(regions: &[NotDataRegion], colors: &RegionColors) -> Vec<CanvasMarker> {
    regions
        .iter()
        .enumerate()
        .flat_map(|(index, r)| {
            let rect = Rect { x: r.x, y: r.y, width: r.width, height: r.height };
            grips(&rect, |c| format!("region:{index}:{}", c.as_str()), if r.legend { colors.legend } else { colors.mask })
        })
        .collect()
}

/// Which rectangle and corner a grip's marker id names, or None when the id is not a grip's. The index is the
/// number the digits spell (JavaScript's `Number`), so an absurdly long one names no rectangle rather than wrapping.
pub fn region_corner_from_id(id: &str) -> Option<(f64, RegionCorner)> {
    let rest = id.strip_prefix("region:")?;
    let (digits, corner) = rest.split_once(':')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((js::string_to_number(digits), RegionCorner::parse(corner)?))
}

/// The data area's four grips: the same square grips as the legend's, in a color of its own. `click_through` while
/// the walk places points: a click on a grip is a click on the figure there (see `CanvasMarker::click_through`).
pub fn data_area_corner_markers(area: &Rect, color: &str, click_through: bool) -> Vec<CanvasMarker> {
    grips(area, |c| format!("data-area:{}", c.as_str()), color)
        .into_iter()
        .map(|g| if click_through { CanvasMarker { click_through: Some(true), ..g } } else { g })
        .collect()
}

/// Which corner of the data area a grip's marker id names, or None when the id is not one of its grips.
pub fn data_area_corner_from_id(id: &str) -> Option<RegionCorner> {
    RegionCorner::parse(id.strip_prefix("data-area:")?)
}
