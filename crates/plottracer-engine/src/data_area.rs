//! Rust port of `engine/dataArea.ts`: the data area, the rectangle the automatic tools search, image pixels.
//!
//! A rectangle of its own because the calibration points sit on labelled ticks, often inside the frame, so the box
//! round them does not cover the data. It never stops a point placed by hand and never cuts the record.

use crate::label_calibration::AxesFromLabels;
use plottracer_core::algorithms::find_lines::from_drawing::PlacedDrawing;
use plottracer_core::algorithms::find_lines::geom::js;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DataArea {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Where the automatic tools search, on every graph type: the data area. A spider with none (an older project)
/// searches the box round its web; anything else with none searches the whole figure (None).
pub fn search_area<R: Clone>(data_area: Option<&R>, spider_web: Option<&R>) -> Option<R> {
    data_area.or(spider_web).cloned()
}

/// A real rectangle: an object whose x, y, width and height are finite numbers, with an area. The same rule the file
/// reader applies, so it takes the value as read.
pub fn is_data_area(r: &Value) -> bool {
    let Some(o) = r.as_object() else { return false };
    let v: Vec<Option<f64>> = ["x", "y", "width", "height"].iter().map(|k| o.get(*k).and_then(Value::as_f64)).collect();
    v.iter().all(|n| n.is_some_and(f64::is_finite)) && v[2].unwrap() > 0.0 && v[3].unwrap() > 0.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    Tl,
    Tr,
    Br,
    Bl,
}

impl Corner {
    pub fn parse(s: &str) -> Option<Corner> {
        Some(match s {
            "tl" => Corner::Tl,
            "tr" => Corner::Tr,
            "br" => Corner::Br,
            "bl" => Corner::Bl,
            _ => return None,
        })
    }
}

/// `r` with one corner moved to (x, y), the opposite corner staying; a corner dragged past the opposite one turns the
/// rectangle round. None when no area would be left.
pub fn with_corner_moved(r: &DataArea, corner: Corner, x: f64, y: f64) -> Option<DataArea> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let fixed_x = if matches!(corner, Corner::Tl | Corner::Bl) { r.x + r.width } else { r.x };
    let fixed_y = if matches!(corner, Corner::Tl | Corner::Tr) { r.y + r.height } else { r.y };
    let width = (x - fixed_x).abs();
    let height = (y - fixed_y).abs();
    if width == 0.0 || height == 0.0 {
        return None;
    }
    Some(DataArea { x: js::min(x, fixed_x), y: js::min(y, fixed_y), width, height })
}

/// `r` carried through a map of the picture's pixels (a rotate or flip): the box round its mapped corners.
pub fn mapped_rect(r: &DataArea, map: impl Fn(f64, f64) -> (f64, f64)) -> DataArea {
    let cs = [map(r.x, r.y), map(r.x + r.width, r.y), map(r.x, r.y + r.height), map(r.x + r.width, r.y + r.height)];
    let x0 = js::min_of(cs.iter().map(|c| c.0));
    let y0 = js::min_of(cs.iter().map(|c| c.1));
    DataArea { x: x0, y: y0, width: js::max_of(cs.iter().map(|c| c.0)) - x0, height: js::max_of(cs.iter().map(|c| c.1)) - y0 }
}

/// A drawn figure's frame, for its data area: the smallest rectangle the drawing holds round every labelled tick that
/// was read, either a rectangle drawn as one path or one made by a horizontal and a vertical line meeting at a corner.
/// None when no axis was read (nothing says which rectangle is the plot), or when no drawn rectangle holds the ticks.
pub fn drawn_frame(d: &PlacedDrawing, read: &AxesFromLabels) -> Option<DataArea> {
    let mut ticks: Vec<[f64; 2]> = Vec::new();
    for a in [&read.x, &read.y] {
        if a.ok() {
            ticks.extend(a.pairs.iter().map(|p| p.tick));
        }
    }
    if ticks.is_empty() {
        return None;
    }
    let k = d.px_per_pt;
    let tol = 1.5 * k;
    let smallest = 10.0 * k;
    // (x0, y0, x1, y1)
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    let level = |a: &[f64; 2], b: &[f64; 2]| (a[1] - b[1]).abs() <= 0.5;
    let plumb = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).abs() <= 0.5;
    let mut across: Vec<(f64, f64, f64)> = Vec::new();
    let mut upright: Vec<(f64, f64, f64)> = Vec::new();
    for s in &d.shapes {
        for sub in &s.subs {
            let closed = sub.len() > 1 && sub[0][0] == sub[sub.len() - 1][0] && sub[0][1] == sub[sub.len() - 1][1];
            let pts = if closed { &sub[..sub.len() - 1] } else { &sub[..] };
            if pts.len() == 4 && (0..4).all(|i| level(&pts[i], &pts[(i + 1) % 4]) || plumb(&pts[i], &pts[(i + 1) % 4])) {
                boxes.push([
                    js::min_of(pts.iter().map(|p| p[0])),
                    js::min_of(pts.iter().map(|p| p[1])),
                    js::max_of(pts.iter().map(|p| p[0])),
                    js::max_of(pts.iter().map(|p| p[1])),
                ]);
            } else if pts.len() == 2 && s.stroked {
                let (a, b) = (&pts[0], &pts[1]);
                if level(a, b) && (a[0] - b[0]).abs() >= smallest {
                    across.push((a[1], js::min(a[0], b[0]), js::max(a[0], b[0])));
                } else if plumb(a, b) && (a[1] - b[1]).abs() >= smallest {
                    upright.push((a[0], js::min(a[1], b[1]), js::max(a[1], b[1])));
                }
            }
        }
    }
    // a horizontal and a vertical line meeting at a corner: the rectangle they span
    let near = |p: f64, q: f64| (p - q).abs() <= tol;
    for &(hy, hx0, hx1) in &across {
        for &(vx, vy0, vy1) in &upright {
            if (near(vx, hx0) || near(vx, hx1)) && (near(hy, vy0) || near(hy, vy1)) {
                boxes.push([hx0, vy0, hx1, vy1]);
            }
        }
    }
    let holds = |b: &[f64; 4]| {
        b[2] - b[0] >= smallest
            && b[3] - b[1] >= smallest
            && ticks.iter().all(|&[x, y]| x >= b[0] - tol && x <= b[2] + tol && y >= b[1] - tol && y <= b[3] + tol)
    };
    let area = |b: &[f64; 4]| (b[2] - b[0]) * (b[3] - b[1]);
    let mut best: Option<[f64; 4]> = None;
    for b in boxes.iter().filter(|b| holds(b)) {
        if best.is_none_or(|m| area(b) < area(&m)) {
            best = Some(*b);
        }
    }
    best.map(|b| DataArea { x: b[0], y: b[1], width: b[2] - b[0], height: b[3] - b[1] })
}

/// The box round some points (px, py), or None when they enclose no area.
pub fn box_round_points(pts: &[(f64, f64)]) -> Option<DataArea> {
    if pts.len() < 2 {
        return None;
    }
    let x = js::min_of(pts.iter().map(|p| p.0));
    let y = js::min_of(pts.iter().map(|p| p.1));
    let width = js::max_of(pts.iter().map(|p| p.0)) - x;
    let height = js::max_of(pts.iter().map(|p| p.1)) - y;
    if width > 0.0 && height > 0.0 { Some(DataArea { x, y, width, height }) } else { None }
}
