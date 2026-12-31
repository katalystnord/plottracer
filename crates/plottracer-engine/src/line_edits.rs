//! Rust port of `engine/lineEdits.ts`: correcting a line (Cut, Join, Move) as pure operations on a series' points,
//! plus fitting Find lines' output into series.
//!
//! Find lines is a first version and will sometimes get a line wrong; every mistake it can make is one of four:
//! two lines in one (Cut), one line in pieces (Join, the gap bridged and marked bridged), points on the wrong line
//! (Move), two curves swapped at a crossing (Cut both, Join the right pairs). A closed line ends on its first point,
//! the record's only way of saying "closed", so cutting one OPENS it rather than making two pieces.

use plottracer_core::algorithms::find_lines::geom::{hermite_default, js, Pt};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinePointRole {
    Bridged,
    Shared,
}

impl LinePointRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bridged => "bridged",
            Self::Shared => "shared",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinePoint {
    pub x: f64,
    pub y: f64,
    /// None is a measured point.
    pub role: Option<LinePointRole>,
    /// The point's whole per-pixel metadata, carried through every edit so nothing a point says about itself is
    /// lost (a rewrite from `role` alone once made spline points export as measured).
    pub meta: Option<Map<String, Value>>,
}

/// A role Find lines gives a pixel of a found line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundRole {
    Measured,
    Bridged,
    Shared,
}

/// True when the line ends on its first point (and has at least four points).
pub fn is_closed_line(p: &[LinePoint]) -> bool {
    if p.len() < 4 {
        return false;
    }
    let (a, b) = (&p[0], &p[p.len() - 1]);
    a.x == b.x && a.y == b.y
}

/// Cut a line at point `i`. An open line becomes two, [0..i] and [i..end], both keeping the cut point. A closed
/// line is opened there instead: one line, starting and ending at the cut. An index off the line, or at an open
/// line's end, leaves it whole.
pub fn cut_line(p: &[LinePoint], i: i64) -> Vec<Vec<LinePoint>> {
    if i < 0 || i as usize >= p.len() {
        return vec![p.to_vec()];
    }
    let i = i as usize;
    if is_closed_line(p) {
        let ring = &p[..p.len() - 1];
        let k = i % ring.len();
        let mut out = ring[k..].to_vec();
        out.extend_from_slice(&ring[..k + 1]);
        return vec![out];
    }
    if i == 0 || i == p.len() - 1 {
        return vec![p.to_vec()];
    }
    vec![p[..i + 1].to_vec(), p[i..].to_vec()]
}

/// Unit direction leaving a line through its last point, over up to its last nine points.
fn tangent_out(p: &[LinePoint]) -> Pt {
    let n = p.len();
    let a = &p[n.saturating_sub(9)];
    let b = &p[n - 1];
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = js::hypot2(dx, dy);
    if l > 0.0 { [dx / l, dy / l] } else { [0.0, 0.0] }
}

/// Join two lines into one at their two nearest ends (of the four ways they can meet; the first of equals wins).
/// The gap is filled by the same fair interpolation Find lines uses, a cubic Hermite leaving each end along its own
/// direction, and every filled point is marked bridged. Ends that are the same point (the two halves of a Cut) meet
/// once, not twice.
pub fn join_lines(a: &[LinePoint], b: &[LinePoint]) -> Vec<LinePoint> {
    if a.is_empty() {
        return b.to_vec();
    }
    if b.is_empty() {
        return a.to_vec();
    }
    let rev = |p: &[LinePoint]| -> Vec<LinePoint> { p.iter().rev().cloned().collect() };
    let options: [(Vec<LinePoint>, Vec<LinePoint>); 4] =
        [(a.to_vec(), b.to_vec()), (a.to_vec(), rev(b)), (rev(a), b.to_vec()), (rev(a), rev(b))];
    let mut best = 0;
    let mut bd = f64::INFINITY;
    for (k, o) in options.iter().enumerate() {
        let (e, s) = (&o.0[o.0.len() - 1], &o.1[0]);
        let d = js::hypot2(e.x - s.x, e.y - s.y);
        if d < bd {
            bd = d;
            best = k;
        }
    }
    let [o0, o1, o2, o3] = options;
    let (first, second) = match best {
        0 => o0,
        1 => o1,
        2 => o2,
        _ => o3,
    };
    let (e, s) = (&first[first.len() - 1], &second[0]);
    let t0 = tangent_out(&first);
    let t1raw = tangent_out(&rev(&second));
    let bridge = if bd < 1.5 { Vec::new() } else { hermite_default([e.x, e.y], t0, [s.x, s.y], [-t1raw[0], -t1raw[1]]) };
    let rest: &[LinePoint] = if bd < 1e-9 { &second[1..] } else { &second[..] };
    let mut out = first.clone();
    out.extend(bridge.into_iter().map(|[x, y]| LinePoint { x, y, role: Some(LinePointRole::Bridged), meta: None }));
    out.extend_from_slice(rest);
    out
}

/// Two pieces of one line that is read along x: the left one, then the right one, each from its left end, and a
/// straight step across the gap, marked bridged. `join_lines` meets the nearest ends in a curve, which is right for a
/// person who sees what it does; unseen, it can turn a piece round or swing out where nothing is drawn. New in the
/// Rust app.
pub fn join_along_x(a: &[LinePoint], b: &[LinePoint]) -> Vec<LinePoint> {
    let (mut out, next) = in_order_along_x(a, b);
    if let Some((e, s)) = out.last().cloned().zip(next.first()) {
        let steps = (js::hypot2(s.x - e.x, s.y - e.y) / THIN_STEP).floor();
        for k in 1..steps as usize {
            let t = k as f64 / steps;
            out.push(LinePoint { x: e.x + (s.x - e.x) * t, y: e.y + (s.y - e.y) * t, role: Some(LinePointRole::Bridged), meta: None });
        }
    }
    out.extend(next);
    out
}

/// Two pieces of one line as in [`join_along_x`], with the way between them that was followed in the ink: measured points.
pub fn join_by_way(a: &[LinePoint], b: &[LinePoint], way: &[Pt]) -> Vec<LinePoint> {
    let (mut out, next) = in_order_along_x(a, b);
    let mut last = out.last().map_or([f64::INFINITY; 2], |p| [p.x, p.y]);
    for &[x, y] in way {
        if js::hypot2(x - last[0], y - last[1]) >= THIN_STEP {
            out.push(LinePoint { x, y, role: None, meta: None });
            last = [x, y];
        }
    }
    out.extend(next);
    out
}

/// The left one of two pieces and the right one, each from its left end.
pub fn in_order_along_x(a: &[LinePoint], b: &[LinePoint]) -> (Vec<LinePoint>, Vec<LinePoint>) {
    let rightward = |p: &[LinePoint]| -> Vec<LinePoint> {
        let turned = p.first().zip(p.last()).is_some_and(|(s, e)| s.x > e.x);
        if turned { p.iter().rev().cloned().collect() } else { p.to_vec() }
    };
    let (one, other) = (rightward(a), rightward(b));
    if one.first().zip(other.first()).is_some_and(|(p, q)| p.x > q.x) { (other, one) } else { (one, other) }
}

/// Where to put a moved point in a line: between the two consecutive points it sits closest to, so the line stays
/// in drawn order; past either end it extends the line instead of threading the point inside.
pub fn insertion_index(p: &[LinePoint], qx: f64, qy: f64) -> usize {
    if p.len() < 2 {
        return p.len();
    }
    let mut best = p.len();
    let mut bd = f64::INFINITY;
    for i in 0..p.len() - 1 {
        let (a, b) = (&p[i], &p[i + 1]);
        let (vx, vy) = (b.x - a.x, b.y - a.y);
        let l2 = vx * vx + vy * vy;
        let t = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((qx - a.x) * vx + (qy - a.y) * vy) / l2)) } else { 0.0 };
        let d = js::hypot2(a.x + t * vx - qx, a.y + t * vy - qy);
        if d < bd {
            bd = d;
            best = i + 1;
        }
    }
    let d0 = js::hypot2(p[0].x - qx, p[0].y - qy);
    let d1 = js::hypot2(p[p.len() - 1].x - qx, p[p.len() - 1].y - qy);
    if d0 < bd - 1e-9 {
        return 0;
    }
    if d1 < bd - 1e-9 {
        return p.len();
    }
    best
}

/// The default spacing of [`thin_found_line`], px.
pub const THIN_STEP: f64 = 2.5;

/// A found line as series points: thinned to about one point every `step` px, keeping every point where the role
/// changes (so a bridged stretch keeps both its ends) and the closing point. `roles` runs beside `points`.
pub fn thin_found_line(points: &[Pt], roles: &[FoundRole], step: f64) -> Vec<LinePoint> {
    let to_role = |r: FoundRole| match r {
        FoundRole::Measured => None,
        FoundRole::Bridged => Some(LinePointRole::Bridged),
        FoundRole::Shared => Some(LinePointRole::Shared),
    };
    let mut out = Vec::new();
    let mut acc = 0.0;
    for i in 0..points.len() {
        let p = points[i];
        let last = i == points.len() - 1;
        let change = i > 0 && roles[i] != roles[i - 1];
        let next_change = !last && roles[i + 1] != roles[i];
        if i > 0 {
            acc += js::hypot2(p[0] - points[i - 1][0], p[1] - points[i - 1][1]);
        }
        if i == 0 || last || change || next_change || acc >= step {
            out.push(LinePoint { x: p[0], y: p[1], role: to_role(roles[i]), meta: None });
            acc = 0.0;
        }
    }
    out
}
