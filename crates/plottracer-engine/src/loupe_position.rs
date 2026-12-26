//! Rust port of `engine/loupePosition.ts`: where the floating cursor-following zoom loupe sits. Offset from the
//! cursor so it does not cover the point about to be clicked, clamped to the viewport, and hopping clear of the
//! open tool card ("overlay + dodge": the cards float over the figure and the loupe never hides behind them).

use plottracer_core::algorithms::find_lines::geom::js;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoupePosition {
    pub left: f64,
    pub top: f64,
}

/// A rectangle (container-local) the loupe should not overlap: the open tool card or rail.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AvoidRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

fn overlaps(left: f64, top: f64, w: f64, h: f64, r: &AvoidRect) -> bool {
    left < r.left + r.width && left + w > r.left && top < r.top + r.height && top + h > r.top
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoupeOffset {
    /// From the cursor to the loupe's left edge.
    pub dx: f64,
    /// From the cursor to the loupe's BOTTOM edge (negative is above the cursor).
    pub dy: f64,
}

pub const DEFAULT_LOUPE_OFFSET: LoupeOffset = LoupeOffset { dx: 24.0, dy: -24.0 };

/// The top-left of a loupe offset from the cursor (by default up and to the right), never spilling outside the
/// container. With a card to avoid it tries right of, below, above and left of the card, keeping the other axis
/// near the cursor, and falls back to right of the card when no candidate is clear.
#[allow(clippy::too_many_arguments)]
pub fn position_loupe(
    cursor_x: f64,
    cursor_y: f64,
    loupe_width: f64,
    loupe_height: f64,
    container_width: f64,
    container_height: f64,
    offset: LoupeOffset,
    avoid: Option<&AvoidRect>,
) -> LoupePosition {
    let raw_left = cursor_x + offset.dx;
    let raw_top = cursor_y + offset.dy - loupe_height;
    let max_left = js::max(0.0, container_width - loupe_width);
    let max_top = js::max(0.0, container_height - loupe_height);
    let clamp_left = |l: f64| js::min(js::max(l, 0.0), max_left);
    let clamp_top = |t: f64| js::min(js::max(t, 0.0), max_top);
    let left = clamp_left(raw_left);
    let top = clamp_top(raw_top);

    let Some(avoid) = avoid.filter(|a| overlaps(left, top, loupe_width, loupe_height, a)) else {
        return LoupePosition { left, top };
    };
    let gap = 12.0;
    let right_of_card = LoupePosition { left: clamp_left(avoid.left + avoid.width + gap), top };
    let candidates = [
        right_of_card,
        LoupePosition { left, top: clamp_top(avoid.top + avoid.height + gap) },
        LoupePosition { left, top: clamp_top(avoid.top - loupe_height - gap) },
        LoupePosition { left: clamp_left(avoid.left - loupe_width - gap), top },
    ];
    candidates.into_iter().find(|c| !overlaps(c.left, c.top, loupe_width, loupe_height, avoid)).unwrap_or(right_of_card)
}
