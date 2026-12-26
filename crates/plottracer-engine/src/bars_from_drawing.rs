//! Rust port of `engine/barsFromDrawing.ts`: bars read from a drawn figure's own RECTANGLES.
//!
//! In the drawing a bar is the rectangle its library drew, so its edges are the author's own numbers. Returns
//! what the pixel detector returns (`bar_detect_run`), so the caller files it the same way.
//!
//! - a rectangle is a closed subpath of four axis-aligned sides, filled or outlined in the color;
//! - its box is the rectangle's own edge (the stroke's width is not part of a bar's height);
//! - one painted twice (a fill and an outline, a redraw) is one bar;
//! - a rectangle covering most of the region (the plot's background or frame) is not a bar, and nor is one
//!   wholly inside a masked area.

use crate::bar_detect_run::{swatch_suspects_in, BarDetectBaseline, BarDetectSuccess, DetectedBarBox};
use plottracer_core::algorithms::category_extent::CategoryAxis;
use plottracer_core::algorithms::detected_bars::BarBox;
use plottracer_core::algorithms::find_lines::from_drawing::PlacedDrawing;
use plottracer_core::algorithms::find_lines::geom::{js, Pt};
use plottracer_core::algorithms::find_lines::ink::Box as IBox;
use plottracer_core::algorithms::segment_fill::Point2D;

fn near(a: &[f64; 3], b: &[f64; 3]) -> bool {
    js::hypot(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]]) < 40.0
}

/// The axis-aligned box of a subpath that is a rectangle, or None. The outline is tidied first, as generators
/// write it more than one way: a repeated corner, the closing point, points lying on a straight side.
fn rectangle_of(sp: &[Pt], tol: f64) -> Option<IBox> {
    let same = |a: &Pt, b: &Pt| (a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol;
    let mut pts: Vec<Pt> = Vec::new();
    for p in sp {
        if pts.last().is_none_or(|l| !same(l, p)) {
            pts.push(*p);
        }
    }
    while pts.len() > 1 && same(&pts[0], &pts[pts.len() - 1]) {
        pts.pop();
    }
    // drop a point that lies on the straight side through its neighbors
    let mut changed = true;
    while changed && pts.len() > 4 {
        changed = false;
        let n = pts.len();
        for i in 0..n {
            let (a, p, b) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            if ((a[0] - p[0]).abs() <= tol && (p[0] - b[0]).abs() <= tol) || ((a[1] - p[1]).abs() <= tol && (p[1] - b[1]).abs() <= tol) {
                pts.remove(i);
                changed = true;
                break;
            }
        }
    }
    if pts.len() != 4 {
        return None;
    }
    for i in 0..4 {
        let (a, b) = (pts[i], pts[(i + 1) % 4]);
        if (a[0] - b[0]).abs() > tol && (a[1] - b[1]).abs() > tol {
            return None; // a side that is neither upright nor level
        }
    }
    let b = IBox {
        x0: js::min_of(pts.iter().map(|p| p[0])),
        y0: js::min_of(pts.iter().map(|p| p[1])),
        x1: js::max_of(pts.iter().map(|p| p[0])),
        y1: js::max_of(pts.iter().map(|p| p[1])),
    };
    if b.x1 - b.x0 > tol && b.y1 - b.y0 > tol { Some(b) } else { None }
}

/// The bars of `colour` in the drawing, inside `region` (the data area). A rectangle is in the region when its
/// CENTER is, as a line is in Find lines: the region is dragged by hand, and a bar standing on the baseline
/// touches the frame. `masks` are the masked areas; `baseline` enables the swatch report.
pub fn bars_from_drawing(
    d: &PlacedDrawing,
    colour: [f64; 3],
    region: IBox,
    category_axis: CategoryAxis,
    baseline: Option<BarDetectBaseline>,
    masks: &[IBox],
) -> BarDetectSuccess {
    let tol = 0.05 * d.px_per_pt;
    let area = |b: &IBox| (b.x1 - b.x0) * (b.y1 - b.y0);
    let centre_in = |b: &IBox, r: &IBox| {
        let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        cx >= r.x0 && cx <= r.x1 && cy >= r.y0 && cy <= r.y1
    };
    let inside = |b: &IBox, r: &IBox| b.x0 >= r.x0 - tol && b.y0 >= r.y0 - tol && b.x1 <= r.x1 + tol && b.y1 <= r.y1 + tol;
    let mut boxes: Vec<DetectedBarBox> = Vec::new();
    for s in &d.shapes {
        let ink = (s.filled && near(&s.fill, &colour)) || (s.stroked && near(&s.stroke, &colour));
        if !ink {
            continue;
        }
        for sp in &s.subs {
            let Some(b) = rectangle_of(sp, tol) else { continue };
            if !centre_in(&b, &region) {
                continue;
            }
            if area(&b) >= 0.5 * area(&region) {
                continue; // a background or a frame
            }
            if masks.iter().any(|m| inside(&b, m)) {
                continue;
            }
            let twice = boxes.iter().any(|q| {
                (q.start.x - b.x0).abs() <= tol && (q.start.y - b.y0).abs() <= tol && (q.end.x - b.x1).abs() <= tol && (q.end.y - b.y1).abs() <= tol
            });
            if twice {
                continue;
            }
            boxes.push(BarBox { start: Point2D { x: b.x0, y: b.y0 }, end: Point2D { x: b.x1, y: b.y1 } });
        }
    }
    let swatch_suspects = baseline.map(|bl| swatch_suspects_in(&boxes, category_axis, bl));
    let n = boxes.len();
    BarDetectSuccess {
        boxes,
        matched: 0,
        blobs: n,
        expectation: None,
        swatch_suspects,
        joined_across_baseline: None,
        joined_across_hatch: None,
    }
}
