//! Rust port of `algorithms/findLines/fromDrawing.ts`: Find lines reading the figure's DRAWING instead of its
//! pixels.
//!
//! Given the PDF's painted paths, already placed in the picture's pixels, return what Find lines returns on pixels
//! (lines with a role per point, the gaps bridged), so everything downstream works unchanged. The rules are carried
//! in PDF POINTS so they mean the same at any render scale.

use super::geom::{js, Pt};
use super::ink::{Box, Rgb};
use super::lines::{FindLinesResult, FoundLine, Place, PlaceKind, PointRole};
use std::f64::consts::PI;

/// One painted path of the drawing, already placed in the picture's pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedShape {
    pub subs: Vec<Vec<Pt>>,
    pub stroked: bool,
    pub filled: bool,
    /// 0-255
    pub stroke: Rgb,
    pub fill: Rgb,
    /// Line width, picture px.
    pub line_width: f64,
    pub dash: Option<Vec<f64>>,
    /// The clip in force when it was painted, picture px. What lies outside it is not shown.
    pub clip: Option<Box>,
    /// How sure a detector is of a mark it found in a picture; None for a PDF's own drawing, which is exact.
    pub confidence: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedDrawing {
    pub shapes: Vec<PlacedShape>,
    /// The boxes of the page's text, picture px.
    pub text: Vec<Box>,
    /// Picture pixels per PDF point, so the rules are the same at any render scale.
    pub px_per_pt: f64,
}

/// The research's thresholds, measured at 100 dpi, as PDF points.
const PT: f64 = 72.0 / 100.0;
mod rule {
    use super::PT;
    /// A closed shape smaller than this across is a marker.
    pub const MARKER: f64 = 20.0 * PT;
    /// A segment within this of a box side runs along it (the frame).
    pub const EDGE: f64 = 3.0 * PT;
    /// A 2-point segment shorter than this is a tick or a cap.
    pub const STRAIGHT: f64 = 15.0 * (72.0 / 150.0);
    /// Pieces further apart than this are never joined.
    pub const GAP: f64 = 60.0 * PT;
    /// The most a join may turn, degrees.
    pub const TURN: f64 = 60.0;
    /// A drawn shape smaller than this across can be what sits in a gap.
    pub const OCCLUDER: f64 = 15.0 * PT;
    /// Slack around a text box or shape when asking if it is in the gap.
    pub const SLACK: f64 = 3.0 * PT;
    /// Ends closer than this simply meet.
    pub const MEET: f64 = 2.0 * PT;
    /// Lines closer than this along most of their length lie on top of each other.
    pub const OVERLAP: f64 = 1.5;
}

/// Distance from p to the polyline l.
fn nearest_on(p: Pt, l: &[Pt]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 1..l.len() {
        let (a, b) = (l[i - 1], l[i]);
        let (vx, vy) = (b[0] - a[0], b[1] - a[1]);
        let den = vx * vx + vy * vy;
        let den = if den == 0.0 || den.is_nan() { 1.0 } else { den };
        let t = js::max(0.0, js::min(1.0, ((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / den));
        best = js::min(best, js::hypot2(p[0] - a[0] - t * vx, p[1] - a[1] - t * vy));
    }
    best
}
fn is_closed(p: &[Pt]) -> bool {
    p.len() > 2 && js::hypot2(p[0][0] - p[p.len() - 1][0], p[0][1] - p[p.len() - 1][1]) < 1e-6
}
fn near(a: Rgb, b: Rgb) -> bool {
    js::hypot(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]]) < 40.0
}
fn in_box(p: Pt, b: &Box) -> bool {
    p[0] >= b.x0 && p[0] <= b.x1 && p[1] >= b.y0 && p[1] <= b.y1
}
fn turn(x: f64, y: f64) -> f64 {
    ((((x - y + 3.0 * PI) % (2.0 * PI)) - PI).abs() * 180.0) / PI
}
fn xs_ys(sp: &[Pt]) -> (f64, f64, f64, f64) {
    (js::min_of(sp.iter().map(|p| p[0])), js::max_of(sp.iter().map(|p| p[0])), js::min_of(sp.iter().map(|p| p[1])), js::max_of(sp.iter().map(|p| p[1])))
}

/// The part of segment p -> q inside the box, as [t0, t1] along it, or None (Liang-Barsky).
fn clip_segment(p: Pt, q: Pt, b: &Box) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0, 1.0);
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    for (den, num) in [(-dx, p[0] - b.x0), (dx, b.x1 - p[0]), (-dy, p[1] - b.y0), (dy, b.y1 - p[1])] {
        if den == 0.0 {
            if num < 0.0 {
                return None; // parallel to this side and outside it
            }
            continue;
        }
        let t = num / den;
        if den < 0.0 {
            t0 = js::max(t0, t);
        } else {
            t1 = js::min(t1, t);
        }
        if t0 > t1 {
            return None;
        }
    }
    Some((t0, t1))
}

#[derive(Clone)]
struct Short {
    a: Pt,
    b: Pt,
    style: String,
    width: f64,
}

struct Run {
    points: Vec<Pt>,
    style: String,
    width: f64,
}

/// Short straight pieces chained into dashed lines: each next piece starts close past the last one's end, heading
/// the same way (within 30 degrees), and a run is kept when it has at least four pieces whose dashes and gaps are
/// regular, every gap a real one, and an extent of three tick lengths.
fn dash_runs(shorts: &[Short], k: f64) -> Vec<Run> {
    let mut used = vec![false; shorts.len()];
    let dir = |p: Pt, q: Pt| js::atan2(q[1] - p[1], q[0] - p[0]);
    let mut runs = Vec::new();
    let next_of = |used: &[bool], end: Pt, heading: f64, style: &str| -> Option<(usize, bool)> {
        let mut best: Option<(usize, bool, f64)> = None;
        for (i, s) in shorts.iter().enumerate() {
            if used[i] || s.style != style {
                continue;
            }
            for flip in [false, true] {
                let (a, b) = if flip { (s.b, s.a) } else { (s.a, s.b) };
                let d = js::hypot2(a[0] - end[0], a[1] - end[1]);
                if d > rule::STRAIGHT * k {
                    continue;
                }
                if turn(dir(a, b), heading) > 30.0 {
                    continue;
                }
                if d > 0.05 * k && turn(dir(end, a), heading) > 30.0 {
                    continue;
                }
                if best.is_none_or(|b| d < b.2) {
                    best = Some((i, flip, d));
                }
            }
        }
        best.map(|b| (b.0, b.1))
    };
    for (i0, s0) in shorts.iter().enumerate() {
        if used[i0] {
            continue;
        }
        used[i0] = true;
        let mut segs: Vec<(Pt, Pt)> = vec![(s0.a, s0.b)];
        for back in [false, true] {
            loop {
                let last = if back { segs[0] } else { segs[segs.len() - 1] };
                let end = if back { last.0 } else { last.1 };
                let heading = if back { dir(last.1, last.0) } else { dir(last.0, last.1) };
                let Some((ni, flip)) = next_of(&used, end, heading, &s0.style) else { break };
                used[ni] = true;
                let s = &shorts[ni];
                let (a, b) = if flip { (s.b, s.a) } else { (s.a, s.b) };
                if back {
                    segs.insert(0, (b, a));
                } else {
                    segs.push((a, b));
                }
            }
        }
        if segs.len() < 4 {
            continue; // too few to be a dashed line: ticks, caps
        }
        let dashes: Vec<f64> = segs.iter().map(|(a, b)| js::hypot2(b[0] - a[0], b[1] - a[1])).collect();
        let gaps: Vec<f64> = (1..segs.len()).map(|i| js::hypot2(segs[i].0[0] - segs[i - 1].1[0], segs[i].0[1] - segs[i - 1].1[1])).collect();
        let typical = |v: &[f64]| {
            let mut s = v.to_vec();
            js::sort_numbers(&mut s);
            s[v.len() >> 1]
        };
        let regular = |v: &[f64]| {
            let t = typical(v);
            v.iter().all(|&x| (x - t).abs() <= 0.5 * js::max(t, 0.5 * k))
        };
        if !regular(&dashes) || !regular(&gaps) {
            continue;
        }
        // a dash leaves a real gap, and a dashed line runs a distance: the strokes of a label drawn in pen touch
        // and are a few points across
        if gaps.iter().any(|&g| g < 0.25 * k) {
            continue;
        }
        let (first, last) = (segs[0].0, segs[segs.len() - 1].1);
        if js::hypot2(last[0] - first[0], last[1] - first[1]) < 3.0 * rule::STRAIGHT * k {
            continue;
        }
        runs.push(Run { points: segs.iter().flat_map(|&(a, b)| [a, b]).collect(), style: s0.style.clone(), width: s0.width });
    }
    runs
}

/// The runs of a polyline inside the box, each cut at the box edge. A segment is clipped by itself, so one that
/// crosses the box with both corners outside keeps its part inside.
fn clip_to_box(pts: &[Pt], b: &Box) -> Vec<Vec<Pt>> {
    let mut runs: Vec<Vec<Pt>> = Vec::new();
    let mut cur: Vec<Pt> = Vec::new();
    fn end(runs: &mut Vec<Vec<Pt>>, cur: &mut Vec<Pt>) {
        if !cur.is_empty() {
            runs.push(std::mem::take(cur));
        }
    }
    for i in 1..pts.len() {
        let (p, q) = (pts[i - 1], pts[i]);
        let Some((c0, c1)) = clip_segment(p, q, b) else {
            end(&mut runs, &mut cur);
            continue;
        };
        let at = |t: f64| -> Pt {
            if t == 0.0 {
                p
            } else if t == 1.0 {
                q
            } else {
                [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]
            }
        };
        if c0 > 0.0 {
            end(&mut runs, &mut cur); // it enters here: a new run
        }
        if cur.is_empty() {
            cur.push(at(c0));
        }
        cur.push(at(c1));
        if c1 < 1.0 {
            end(&mut runs, &mut cur); // it leaves here
        }
    }
    end(&mut runs, &mut cur);
    runs
}

#[derive(Clone)]
struct Piece {
    points: Vec<Pt>,
    roles: Vec<PointRole>,
    gaps: Vec<(Pt, Pt)>,
    style: String,
}

fn bridge_points(pa: Pt, pb: Pt, d: f64, k: f64) -> Vec<Pt> {
    let n = js::max(1.0, js::round(d / (2.0 * k)));
    let mut out = Vec::new();
    let mut s = 1.0;
    while s < n {
        out.push([pa[0] + ((pb[0] - pa[0]) * s) / n, pa[1] + ((pb[1] - pa[1]) * s) / n]);
        s += 1.0;
    }
    out
}

pub fn find_lines_from_drawing(d: &PlacedDrawing, colour: Rgb, bx: Box, masks: &[Box]) -> FindLinesResult {
    let k = d.px_per_pt;
    let mut pieces: Vec<Piece> = Vec::new();
    let mut widths: Vec<f64> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    // short straight pieces, kept aside: a dash written as its own piece
    let mut shorts: Vec<Short> = Vec::new();
    let along_side = |p: Pt, q: Pt| {
        let e = 2.0 * rule::EDGE * k;
        (p[0] - bx.x0).abs() + (q[0] - bx.x0).abs() < e
            || (p[0] - bx.x1).abs() + (q[0] - bx.x1).abs() < e
            || (p[1] - bx.y0).abs() + (q[1] - bx.y0).abs() < e
            || (p[1] - bx.y1).abs() + (q[1] - bx.y1).abs() < e
    };
    // error bars are not read, and never pass as data
    let bars = error_bar_subs(d, colour, &bx, masks);
    for (si, s) in d.shapes.iter().enumerate() {
        if !s.stroked || !near(s.stroke, colour) {
            continue;
        }
        let style = format!(
            "{}|{}|{}",
            s.stroke.iter().map(|&v| js::num_to_string(v)).collect::<Vec<_>>().join(","),
            js::to_fixed(s.line_width, 2),
            s.dash.as_ref().map_or("-".to_string(), |v| v.iter().map(|&x| js::num_to_string(x)).collect::<Vec<_>>().join(","))
        );
        for (pi, sp) in s.subs.iter().enumerate() {
            if sp.len() < 2 || bars.contains(&(si, pi)) {
                continue;
            }
            let cx = sp.iter().fold(0.0, |a, p| a + p[0]) / sp.len() as f64;
            let cy = sp.iter().fold(0.0, |a, p| a + p[1]) / sp.len() as f64;
            if !in_box([cx, cy], &bx) {
                continue;
            }
            if masks.iter().any(|m| sp.iter().all(|&p| in_box(p, m))) {
                continue;
            }
            let (x0, x1, y0, y1) = xs_ys(sp);
            let span = js::hypot2(x1 - x0, y1 - y0);
            let (first, last) = (sp[0], sp[sp.len() - 1]);
            let closed = js::hypot2(first[0] - last[0], first[1] - last[1]) < 0.5 * PT * k;
            if closed && span < rule::MARKER * k {
                continue; // a marker
            }
            if (1..sp.len()).all(|i| along_side(sp[i - 1], sp[i])) {
                continue; // the frame
            }
            if sp.len() == 2 && span < rule::STRAIGHT * k {
                // a tick or a cap, unless it is one dash of a line (below)
                if span >= 0.5 * k {
                    shorts.push(Short { a: sp[0], b: sp[1], style: style.clone(), width: s.line_width });
                }
                continue;
            }
            // the same path painted twice is one line (a fill and an outline, a redraw)
            let key = format!("{}|{}", style, sp.iter().map(|p| format!("{},{}", js::to_fixed(p[0], 1), js::to_fixed(p[1], 1))).collect::<Vec<_>>().join(" "));
            if !seen.insert(key) {
                continue;
            }
            for run in clip_to_box(sp, &bx) {
                if run.len() < 2 {
                    continue;
                }
                pieces.push(Piece { roles: vec![PointRole::Measured; run.len()], points: run, gaps: vec![], style: style.clone() });
                widths.push(s.line_width);
            }
        }
    }

    // a dashed line written as separate short pieces with no dash array: pieces of one style laid END TO END along
    // their own direction, with a regular dash and gap, are one dashed line; tick marks stand side by side and
    // never chain
    for run in dash_runs(&shorts, k) {
        for clipped in clip_to_box(&run.points, &bx) {
            if clipped.len() < 2 {
                continue;
            }
            pieces.push(Piece { roles: vec![PointRole::Measured; clipped.len()], points: clipped, gaps: vec![], style: run.style.clone() });
            widths.push(run.width);
        }
    }

    // what may sit in a gap: the page's text, and any small drawn shape
    let mut occluders: Vec<Box> = d.text.clone();
    for s in &d.shapes {
        for sp in &s.subs {
            if sp.is_empty() {
                continue;
            }
            let (x0, x1, y0, y1) = xs_ys(sp);
            let b = Box { x0, y0, x1, y1 };
            if js::hypot2(b.x1 - b.x0, b.y1 - b.y0) < rule::OCCLUDER * k && b.x0 >= bx.x0 && b.x1 <= bx.x1 && b.y0 >= bx.y0 && b.y1 <= bx.y1 {
                occluders.push(b);
            }
        }
    }
    let occupied = |a: Pt, b: Pt| {
        let (mx, my, sl) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, rule::SLACK * k);
        occluders.iter().any(|o| mx >= o.x0 - sl && mx <= o.x1 + sl && my >= o.y0 - sl && my <= o.y1 + sl)
    };
    let heading = |p: &[Pt], end: bool| {
        let n = p.len();
        let (a, b) = if end { (p[n - 1], p[n.saturating_sub(4)]) } else { (p[0], p[(n - 1).min(3)]) };
        js::atan2(a[1] - b[1], a[0] - b[0])
    };

    // join pieces of one style across a gap something is drawn in, nearest first
    loop {
        let mut best: Option<(usize, usize, bool, bool, f64)> = None;
        for i in 0..pieces.len() {
            for j in 0..pieces.len() {
                if pieces[i].style != pieces[j].style {
                    continue;
                }
                let (a, b) = (&pieces[i].points, &pieces[j].points);
                // i == j: a line's own two ends, facing each other across a label; joining them closes it
                if i == j && (a.len() < 4 || is_closed(a)) {
                    continue;
                }
                let ends: &[(bool, bool)] = if i == j { &[(true, false)] } else { &[(true, false), (true, true), (false, false), (false, true)] };
                for &(ea, eb) in ends {
                    let pa = if ea { a[a.len() - 1] } else { a[0] };
                    let pb = if eb { b[b.len() - 1] } else { b[0] };
                    let dist = js::hypot2(pa[0] - pb[0], pa[1] - pb[1]);
                    if dist > rule::GAP * k {
                        continue;
                    }
                    let out = heading(a, ea);
                    let in_b = heading(b, eb) + PI;
                    if dist <= rule::MEET * k {
                        if turn(out, in_b) > rule::TURN {
                            continue;
                        }
                    } else {
                        let to_b = js::atan2(pb[1] - pa[1], pb[0] - pa[0]);
                        if turn(out, to_b) > rule::TURN || turn(to_b, in_b) > rule::TURN {
                            continue;
                        }
                        if !occupied(pa, pb) {
                            continue;
                        }
                    }
                    if best.is_none_or(|b| dist < b.4) {
                        best = Some((i, j, ea, eb, dist));
                    }
                }
            }
        }
        let Some((bi, bj, bea, beb, bd)) = best else { break };
        if bi == bj {
            let a = &mut pieces[bi];
            let (pa, pb) = (a.points[a.points.len() - 1], a.points[0]);
            let bridge = bridge_points(pa, pb, bd, k);
            let nb = bridge.len();
            a.points.extend(bridge);
            a.points.push(pb);
            a.roles.extend(std::iter::repeat_n(PointRole::Bridged, nb + 1));
            if bd > rule::MEET * k {
                a.gaps.push((pa, pb));
            }
            continue;
        }
        let (a, b) = (pieces[bi].clone(), pieces[bj].clone());
        let (ap, ar) = if bea { (a.points.clone(), a.roles.clone()) } else { (a.points.iter().rev().copied().collect(), a.roles.iter().rev().copied().collect()) };
        let (bp, br): (Vec<Pt>, Vec<PointRole>) = if beb { (b.points.iter().rev().copied().collect(), b.roles.iter().rev().copied().collect()) } else { (b.points.clone(), b.roles.clone()) };
        let (pa, pb) = (ap[ap.len() - 1], bp[0]);
        let mut bridge: Vec<Pt> = Vec::new();
        let mut gaps = a.gaps.clone();
        gaps.extend(b.gaps.iter().copied());
        if bd > rule::MEET * k {
            // a fair interpolation across the gap, marked bridged, as Find lines does on pixels
            bridge = bridge_points(pa, pb, bd, k);
            gaps.push((pa, pb));
        }
        let mut points = ap;
        let mut roles = ar;
        roles.extend(std::iter::repeat_n(PointRole::Bridged, bridge.len()));
        points.extend(bridge);
        points.extend(bp);
        roles.extend(br);
        pieces[bi] = Piece { points, roles, gaps, style: a.style };
        pieces.remove(bj);
    }

    let lines: Vec<FoundLine> = pieces
        .into_iter()
        .map(|p| {
            let (f, l) = (p.points[0], p.points[p.points.len() - 1]);
            let closed = p.points.len() > 2 && js::hypot2(f[0] - l[0], f[1] - l[1]) < 0.5 * PT * k;
            FoundLine { points: p.points, roles: p.roles, closed, gaps: p.gaps }
        })
        .collect();
    // two drawn lines lying on top of each other both come back, as drawn, and the place says so: the drawing
    // cannot say which one the figure means
    let mut places: Vec<Place> = Vec::new();
    let within = rule::OVERLAP * k;
    let lies = |a: &[Pt], b: &[Pt]| a.iter().filter(|&&p| nearest_on(p, b) <= within).count() as f64 / a.len() as f64;
    for i in 0..lines.len() {
        crate::given_up::check();
        for j in i + 1..lines.len() {
            let (a, b) = (&lines[i].points, &lines[j].points);
            let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
            if lies(short, long) >= 0.8 {
                places.push(Place { kind: PlaceKind::Overlap, at: short[short.len() >> 1], lines: vec![i, j], counts: None, bars: None });
            }
        }
    }
    // a line with markers of its color on it, fewer than its corners: which are the data the drawing cannot say, so
    // the place says so; the line stays as read. Each marker belongs to the ONE line it sits closest to.
    let markers = markers_from_drawing(d, colour, &bx, masks);
    let owner: Vec<Option<usize>> = markers
        .iter()
        .map(|&m| {
            let (mut best, mut bd) = (None, k);
            for (i, l) in lines.iter().enumerate() {
                let dd = nearest_on(m, &l.points);
                if dd <= bd {
                    bd = dd;
                    best = Some(i);
                }
            }
            best
        })
        .collect();
    for (i, l) in lines.iter().enumerate() {
        let on: Vec<Pt> = markers.iter().enumerate().filter(|(j, _)| owner[*j] == Some(i)).map(|(_, &m)| m).collect();
        if on.len() >= 2 && on.len() < l.points.len() {
            places.push(Place { kind: PlaceKind::Markers, at: on[0], lines: vec![i], counts: Some((l.points.len(), on.len())), bars: None });
        }
    }
    // the error bars left unread are said, at the first one, beside the lines they belong to
    if !bars.is_empty() {
        let sub = |&(si, pi): &(usize, usize)| &d.shapes[si].subs[pi];
        let first = sub(&bars[0]);
        let owners: Vec<usize> = (0..lines.len())
            .filter(|&i| bars.iter().any(|b| sub(b).iter().any(|&p| nearest_on(p, &lines[i].points) <= 0.5 * PT * k + rule::MARKER * k)))
            .collect();
        places.push(Place {
            kind: PlaceKind::Errorbars,
            at: [(first[0][0] + first[1][0]) / 2.0, (first[0][1] + first[1][1]) / 2.0],
            lines: owners,
            counts: None,
            bars: Some(bars.len()),
        });
    }
    js::sort_numbers(&mut widths);
    let line_width = if widths.is_empty() { 1.0 } else { widths[widths.len() >> 1] };
    FindLinesResult { lines, label_ink: vec![], unresolved: vec![], places, line_width }
}

/// The drawing's MARKERS of a color: one point at each marker's center. A marker is a small CLOSED shape, filled
/// in the color or outlined in it; its center is the middle of its box. Two markers at one spot are two points
/// (integer data ties), UNLESS the drawing painted one marker twice: a fill pass and an outline pass, or the whole
/// series drawn again, every marker of that kind repeated the same number of times.
pub fn markers_from_drawing(d: &PlacedDrawing, colour: Rgb, region: &Box, masks: &[Box]) -> Vec<Pt> {
    let k = d.px_per_pt;
    // a marker painted twice lands on the SAME center, to a hundredth of a pixel, while two different markers can
    // be a pixel apart where two lines cross, so "the same" is kept tight
    let same = 0.05 * k;
    let closed_within = 0.5 * PT * k;
    let mut found: Vec<(Pt, String)> = Vec::new();
    for s in &d.shapes {
        let ink_matches = (s.filled && near(s.fill, colour)) || (s.stroked && near(s.stroke, colour));
        if !ink_matches {
            continue;
        }
        for sp in &s.subs {
            if sp.len() < 3 {
                continue;
            }
            let (first, last) = (sp[0], sp[sp.len() - 1]);
            if js::hypot2(first[0] - last[0], first[1] - last[1]) > closed_within {
                continue; // not closed
            }
            let (x0, x1, y0, y1) = xs_ys(sp);
            if js::hypot2(x1 - x0, y1 - y0) >= rule::MARKER * k {
                continue; // too big to be a marker
            }
            let c: Pt = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
            if !in_box(c, region) || masks.iter().any(|m| in_box(c, m)) {
                continue;
            }
            // one the figure clips away is not shown, so it is not data
            if s.clip.is_some_and(|cl| !in_box(c, &cl)) {
                continue;
            }
            let how = format!(
                "{}{}|{}x{}",
                if s.filled { "F" } else { "" },
                if s.stroked { "S" } else { "" },
                js::to_fixed((x1 - x0) / k, 1),
                js::to_fixed((y1 - y0) / k, 1)
            );
            found.push((c, how));
        }
    }
    let mut spots: Vec<(Pt, Vec<String>)> = Vec::new();
    for (c, how) in &found {
        if let Some(at) = spots.iter_mut().find(|q| js::hypot2(q.0[0] - c[0], q.0[1] - c[1]) < same) {
            at.1.push(how.clone());
        } else {
            spots.push((*c, vec![how.clone()]));
        }
    }
    // how many times each kind is painted at every one of its spots, when that is the same everywhere, else 1
    let mut kinds: Vec<&String> = Vec::new();
    for (_, h) in &found {
        if !kinds.contains(&h) {
            kinds.push(h);
        }
    }
    let times: std::collections::HashMap<&String, usize> = kinds
        .iter()
        .map(|&how| {
            let n: Vec<usize> = spots.iter().filter(|q| q.1.contains(how)).map(|q| q.1.iter().filter(|h| *h == how).count()).collect();
            (how, if n.iter().all(|&m| m == n[0]) { n[0] } else { 1 })
        })
        .collect();
    let mut out = Vec::new();
    for (c, hows) in &spots {
        // per kind, the repeats beyond its series-wide count are data points; kinds painted over one another at one
        // spot are one marker
        let mut uniq: Vec<&String> = Vec::new();
        for h in hows {
            if !uniq.contains(&h) {
                uniq.push(h);
            }
        }
        let count = uniq
            .iter()
            .map(|&h| js::max(1.0, js::round(hows.iter().filter(|x| *x == h).count() as f64 / times[h] as f64)))
            .fold(f64::NEG_INFINITY, js::max);
        for _ in 0..count as usize {
            out.push(*c);
        }
    }
    out
}

/// The drawing's ERROR BARS of a color, which are not read but never passed as data: a straight vertical or
/// horizontal stroke of the color through one of that color's own drawn points (a marker's center, or a corner of
/// a line). Returned as (shape, sub) indices in drawing order.
fn error_bar_subs(d: &PlacedDrawing, colour: Rgb, region: &Box, masks: &[Box]) -> Vec<(usize, usize)> {
    let k = d.px_per_pt;
    let mut anchors: Vec<Pt> = markers_from_drawing(d, colour, region, masks);
    for s in &d.shapes {
        if !s.stroked || !near(s.stroke, colour) {
            continue;
        }
        for sp in &s.subs {
            // a line's corners; not a marker's own outline, whose center is already an anchor
            if sp.len() <= 2 {
                continue;
            }
            let (x0, x1, y0, y1) = xs_ys(sp);
            let closed = js::hypot2(sp[0][0] - sp[sp.len() - 1][0], sp[0][1] - sp[sp.len() - 1][1]) < 0.5 * PT * k;
            if closed && js::hypot2(x1 - x0, y1 - y0) < rule::MARKER * k {
                continue;
            }
            anchors.extend(sp.iter().copied());
        }
    }
    let mut bars = Vec::new();
    let tol = 0.5 * PT * k;
    for (si, s) in d.shapes.iter().enumerate() {
        if !s.stroked || !near(s.stroke, colour) {
            continue;
        }
        for (pi, sp) in s.subs.iter().enumerate() {
            if sp.len() != 2 {
                continue;
            }
            let (a, b) = (sp[0], sp[1]);
            let len = js::hypot2(b[0] - a[0], b[1] - a[1]);
            if len < 0.5 * k {
                continue;
            }
            let upright = (b[0] - a[0]).abs() <= 0.02 * len;
            let level = (b[1] - a[1]).abs() <= 0.02 * len;
            if !upright && !level {
                continue;
            }
            let mid: Pt = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if !in_box(mid, region) || masks.iter().any(|m| in_box(mid, m)) {
                continue;
            }
            let on = anchors.iter().any(|&p| {
                let (along, across, lo, hi) = if upright {
                    (p[1], p[0] - a[0], js::min(a[1], b[1]), js::max(a[1], b[1]))
                } else {
                    (p[0], p[1] - a[1], js::min(a[0], b[0]), js::max(a[0], b[0]))
                };
                across.abs() <= tol && along >= lo - tol && along <= hi + tol
            });
            if on {
                bars.push((si, pi));
            }
        }
    }
    bars
}

/// How many error bars of the color the drawing holds in the region, for Scattered points to say (none of them is
/// read).
pub fn error_bars_in_drawing(d: &PlacedDrawing, colour: Rgb, region: &Box, masks: &[Box]) -> usize {
    error_bar_subs(d, colour, region, masks).len()
}
