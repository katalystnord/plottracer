//! Finding the shaded band around a line: a confidence interval, a standard deviation, a range.
//!
//! A band is a tint that lies on both sides of its line, goes along with it from point to point, and ends in an edge above
//! and an edge below. At every point of the line the colors are followed along the value axis both ways, as flat
//! stretches with steps between them. A step is this band's edge when what is lost there is what the band adds to the
//! paper; every other step (another band beginning or ending, a grid line, another line) is walked through.
//!
//! Nothing is mirrored or filled in: an edge that cannot be told is absent.

use super::error_bar_find::{sample, AbsentWhy, ErrorEnd, Point2D, RasterImage, Rgb};

/// One point of the line: where it is, which way its value grows on screen (length 1), and how far the figure goes on
/// that way and back, px.
#[derive(Clone, Copy, Debug)]
pub struct OnLine {
    pub at: Point2D,
    pub along: Point2D,
    pub reach: [f64; 2],
}

/// The edges of a band at every point of its line, `[up, down]`; and those of a wider band around it, where one is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    /// What the band makes of the paper.
    pub tint: Rgb,
    pub paper: Rgb,
    pub edges: Vec<[ErrorEnd; 2]>,
    pub outer: Option<Vec<[ErrorEnd; 2]>>,
}

/// Two colors this near are one, with a compressed picture's noise.
const SAME: f64 = 8.0;
/// A tint differs from its paper at least this much.
const FAINTEST: f64 = 9.0;
/// A flat stretch is at least this long, px; what is shorter is a line crossed.
const FLAT: usize = 4;
/// The line or marker a walk starts in is at most this thick, px, from its middle.
const LINE: f64 = 16.0;
/// How far beside the walk the tint is looked for, px: a stem is narrower.
const BESIDE: f64 = 5.0;

fn minus(a: Rgb, b: Rgb) -> Rgb {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: Rgb, b: Rgb) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length(a: Rgb) -> f64 {
    dot(a, a).sqrt()
}
fn apart(a: Rgb, b: Rgb) -> f64 {
    length(minus(a, b))
}

/// An edge met on a walk, and whether a straight line lies on it: the frame, or a grid line.
#[derive(Clone, Copy, Debug)]
struct Edge {
    end: Option<Point2D>,
    ruled: bool,
}

/// A stretch of one color along a walk, from and to in steps of 1 px.
#[derive(Clone, Copy, Debug)]
struct Flat {
    color: Rgb,
    from: usize,
    to: usize,
}

/// The colors met from a point, one per px, and the flat stretches among them, without the line's own ink or its marker.
struct Walk {
    colors: Vec<Rgb>,
    flats: Vec<Flat>,
}

fn walk(img: &RasterImage, p: &OnLine, side: usize) -> Walk {
    let s = if side == 0 { 1.0 } else { -1.0 };
    let n = p.reach[side].max(0.0).floor() as usize;
    let colors: Vec<Rgb> = (0..=n).map(|t| sample(img, p.at.x + p.along.x * s * t as f64, p.at.y + p.along.y * s * t as f64)).collect();
    let mut flats = Vec::new();
    let mut i = 0;
    while i < colors.len() {
        let mut sum = colors[i];
        let mut j = i + 1;
        while j < colors.len() && apart(colors[j], sum.map(|v| v / (j - i) as f64)) <= SAME {
            for (a, b) in sum.iter_mut().zip(colors[j]) {
                *a += b;
            }
            j += 1;
        }
        if j - i >= FLAT {
            flats.push(Flat { color: sum.map(|v| v / (j - i) as f64), from: i, to: j - 1 });
            i = j;
        } else {
            i += 1;
        }
    }
    // the marker or the thick line the walk starts in
    if flats.len() > 1 && flats[0].from <= 1 && flats[0].to as f64 <= LINE && flats[1].from as f64 <= LINE + 4.0 {
        flats.remove(0);
    }
    Walk { colors, flats }
}

/// The commonest color of the figure where the line runs, over its whole height: a panel's own gray, where it has one.
fn paper_along(img: &RasterImage, line: &[OnLine]) -> Rgb {
    let mut x = [f64::INFINITY, f64::NEG_INFINITY];
    let mut y = x;
    for p in line {
        for (s, r) in [(1.0, p.reach[0]), (-1.0, p.reach[1])] {
            let (a, b) = (p.at.x + p.along.x * s * r, p.at.y + p.along.y * s * r);
            x = [x[0].min(a), x[1].max(a)];
            y = [y[0].min(b), y[1].max(b)];
        }
    }
    let within = |v: [f64; 2], n: usize| (v[0].floor().clamp(0.0, (n - 1) as f64) as usize, v[1].ceil().clamp(1.0, n as f64) as usize);
    let ((x0, x1), (y0, y1)) = (within(x, img.width), within(y, img.height));
    let mut count = std::collections::BTreeMap::<[u8; 3], (usize, Rgb)>::new();
    for yy in y0..y1 {
        for xx in x0..x1 {
            let i = (yy * img.width + xx) * 4;
            let c = [img.data[i], img.data[i + 1], img.data[i + 2]];
            let e = count.entry(c.map(|v| (v as u16 + 4 >> 3) as u8)).or_insert((0, [0.0; 3]));
            e.0 += 1;
            for (a, b) in e.1.iter_mut().zip(c) {
                *a += b as f64;
            }
        }
    }
    count.values().max_by_key(|v| v.0).map_or([255.0; 3], |v| v.1.map(|s| s / v.0.max(1) as f64))
}

/// Whether a step from `inside` to `outside` is where the tint stops, over whatever lies there: the paper, another
/// band or a grid line. A tint of strength a and ink I makes a*I + (1 - a)*c of a color c, so what it takes from c is
/// known but for a; a band drawn over this one leaves a part of the step.
fn stops(inside: Rgb, outside: Rgb, tint: Rgb, paper: Rgb) -> bool {
    let whole = minus(tint, paper);
    let step = minus(inside, outside);
    let size = length(whole);
    let near = (0.3 * size).max(5.0);
    // beneath another band, or one of two bands in each other: the same direction, and smaller
    let k = dot(step, whole) / (size * size);
    if (0.25..=1.3).contains(&k) && length(minus(step, whole.map(|v| v * k))) <= near * k.min(1.0).max(0.5) {
        return true;
    }
    // over something: step = whole + a * (paper - outside)
    let under = minus(paper, outside);
    let rest = minus(step, whole);
    let a = if dot(under, under) > 1.0 { (dot(rest, under) / dot(under, under)).clamp(0.0, 1.0) } else { 0.0 };
    length(minus(rest, under.map(|v| v * a))) <= near && dot(step, whole) > 0.0
}

/// Where between two stretches the tint ends: where the color is halfway, or in the middle of a line drawn on the edge.
/// A line near the edge but not on it is walked past.
fn between(w: &Walk, a: &Flat, b: &Flat) -> f64 {
    let d = minus(b.color, a.color);
    let size = length(d);
    let share = |t: usize| dot(minus(w.colors[t], a.color), d) / (size * size);
    // on the way from one to the other, not a third color
    let on_way = |t: usize| length(minus(minus(w.colors[t], a.color), d.map(|v| v * share(t)))) <= 0.35 * size && (-0.4..1.35).contains(&share(t));
    let mut drawn: Option<(f64, f64)> = None;
    for t in a.to + 1..=b.from {
        let inside = on_way(t) && share(t) <= 0.5;
        if on_way(t) && share(t) > 0.5 {
            if let Some((sum, of)) = drawn {
                return sum / of;
            }
            let before = if on_way(t - 1) { share(t - 1).min(0.5) } else { 0.0 };
            return t as f64 - 1.0 + (0.5 - before) / (share(t) - before);
        }
        // a line's own soft edge passes through the tint's color: back in the tint is two px of it
        if inside && (drawn.is_none() || (t < b.from && on_way(t + 1) && share(t + 1) <= 0.5)) {
            drawn = None;
        } else {
            let far = apart(w.colors[t], a.color).min(apart(w.colors[t], b.color));
            let (sum, of) = drawn.unwrap_or((0.0, 0.0));
            drawn = Some((sum + far * t as f64, of + far));
        }
    }
    (a.to + b.from) as f64 / 2.0
}

/// Whether a straight line runs across the walk at this place: a frame or an axis, which cuts a band off.
fn frame_at(img: &RasterImage, p: &OnLine, side: usize, t: f64, inside: Rgb, outside: Rgb) -> bool {
    let s = if side == 0 { 1.0 } else { -1.0 };
    let at = |o: f64, t: f64| sample(img, p.at.x + p.along.x * s * t - p.along.y * o, p.at.y + p.along.y * s * t + p.along.x * o);
    let ink = |c: Rgb| apart(c, inside).min(apart(c, outside));
    let row = (-2..=2).map(|k| t + k as f64).max_by(|&a, &b| ink(at(0.0, a)).total_cmp(&ink(at(0.0, b)))).unwrap_or(t);
    [-1.0, 1.0].into_iter().any(|way| (0..=60).all(|o| ink(at(way * o as f64, row)) > 40.0))
}

/// The band's edges on one side: the nearest, and the next one out where a band lies in another.
fn edges_on(img: &RasterImage, p: &OnLine, side: usize, w: &Walk, tint: Rgb, paper: Rgb) -> [Option<Edge>; 2] {
    let s = if side == 0 { 1.0 } else { -1.0 };
    let size = apart(tint, paper);
    let mut out: [Option<Edge>; 2] = [None, None];
    let mut n = 0;
    let Some(first) = w.flats.iter().position(|f| f.from as f64 <= LINE + 4.0 && apart(f.color, paper) >= 0.5 * size) else { return out };
    let mut here = w.flats[first];
    // what of the tint is still there: a band in another goes in two steps
    let mut left = 1.0f64;
    for next in &w.flats[first + 1..] {
        // a line crossed, thick enough to be flat itself
        if next.to - next.from < 10 && apart(next.color, paper) > 2.0 * size && apart(next.color, here.color) > 1.2 * size {
            continue;
        }
        if apart(next.color, here.color) <= SAME.max(0.2 * size) {
            here = Flat { to: next.to, ..here };
            continue;
        }
        if stops(here.color, next.color, tint, paper) {
            let t = between(w, &here, next);
            let ruled = frame_at(img, p, side, t, here.color, next.color);
            out[n] = Some(Edge { end: Some(Point2D { x: p.at.x + p.along.x * s * t, y: p.at.y + p.along.y * s * t }), ruled });
            n += 1;
            let whole = minus(tint, paper);
            left -= dot(minus(here.color, next.color), whole) / (size * size);
            // a wider band goes on in the same tint, paler
            let rest = minus(next.color, paper);
            let along = dot(rest, whole) / (size * size);
            if n == 2 || left < 0.2 || along < 0.2 || length(minus(rest, whole.map(|v| v * along))) > (0.2 * size).max(5.0) {
                return out;
            }
        }
        here = *next;
    }
    if n == 0 {
        out[0] = Some(Edge { end: None, ruled: false });
    }
    out
}

/// The tint beside the line on one side of a point, where there is one as wide as a band.
fn beside(img: &RasterImage, p: &OnLine, side: usize, w: &Walk, paper: Rgb) -> Option<Rgb> {
    let f = w.flats.iter().find(|f| f.from as f64 <= LINE + 4.0)?;
    if apart(f.color, paper) < FAINTEST {
        return None;
    }
    let s = if side == 0 { 1.0 } else { -1.0 };
    // well out from the line, which may climb beside the walk
    let t = (f.from + f.to.min(f.from + 30)) as f64 / 2.0;
    let at = |o: f64| sample(img, p.at.x + p.along.x * s * t - p.along.y * o, p.at.y + p.along.y * s * t + p.along.x * o);
    let wide = |way: f64| (1..=BESIDE as i32).filter(|&o| apart(at(way * o as f64), f.color) <= 2.0 * SAME).count() as f64 >= BESIDE - 1.0;
    (wide(1.0) || wide(-1.0)).then_some(f.color)
}

/// The band around a line, from its points in the line's order. `ink` is the line's own color: where two tints could be
/// the line's, the one of its hue is.
pub fn find_band(img: &RasterImage, line: &[OnLine], ink: Option<Rgb>) -> Option<Band> {
    if line.len() < 2 || img.width == 0 || img.height == 0 {
        return None;
    }
    let paper = paper_along(img, line);
    let walks: Vec<[Walk; 2]> = line.iter().map(|p| [walk(img, p, 0), walk(img, p, 1)]).collect();
    let near = |p: &OnLine, w: &[Walk; 2]| [beside(img, p, 0, &w[0], paper), beside(img, p, 1, &w[1], paper)];
    let tints: Vec<[Option<Rgb>; 2]> = line.iter().zip(&walks).map(|(p, w)| near(p, w)).collect();

    // the tints met on both sides of the line, with how many points have each
    let mut kinds: Vec<(Rgb, usize)> = Vec::new();
    for t in &tints {
        let [Some(a), Some(b)] = *t else { continue };
        if apart(a, b) > SAME {
            continue;
        }
        let c = [0, 1, 2].map(|i| (a[i] + b[i]) / 2.0);
        match kinds.iter_mut().find(|k| apart(k.0, c) <= SAME) {
            Some(k) => {
                k.0 = [0, 1, 2].map(|i| (k.0[i] * k.1 as f64 + c[i]) / (k.1 + 1) as f64);
                k.1 += 1;
            }
            None => kinds.push((c, 1)),
        }
    }
    let hue = |c: Rgb| ink.map_or(0.0, |ink| {
        let (a, b) = (minus(c, paper), minus(ink, paper));
        dot(a, b) / (length(a) * length(b)).max(1.0)
    });
    let most = kinds.iter().map(|k| k.1).max()?;
    let tint = kinds.iter().filter(|k| k.1 * 3 >= most).max_by(|a, b| (hue(a.0) + 0.1 * a.1 as f64 / most as f64).total_cmp(&(hue(b.0) + 0.1 * b.1 as f64 / most as f64)))?.0;

    let read: Vec<[[Option<Edge>; 2]; 2]> = line.iter().zip(&walks).zip(&tints).map(|((p, w), t)| {
        [0, 1].map(|side| {
            let own = if t[side].is_some() { edges_on(img, p, side, &w[side], tint, paper) } else { [None, None] };
            if is_found(own[0]) { own } else { a_little_aside(img, p, side, tint, paper).unwrap_or(own) }
        })
    }).collect();
    let level = |k: usize| -> Vec<[ErrorEnd; 2]> {
        let on = |side: usize| line.iter().zip(&read).filter_map(move |(p, r)| r[side][k].map(|e| (p, e)));
        let out = |p: &OnLine, side: usize, q: Point2D| (q.x * p.along.x + q.y * p.along.y) * if side == 0 { 1.0 } else { -1.0 };
        // a frame cuts the band off, so no edge lies beyond it; beyond a grid line some do
        let farthest = [0, 1].map(|side| on(side).filter(|(_, e)| !e.ruled).filter_map(|(p, e)| e.end.map(|q| out(p, side, q))).fold(f64::NEG_INFINITY, f64::max));
        line.iter().zip(&read).map(|(p, r)| [0, 1].map(|side| match r[side][k] {
            None => ErrorEnd::Absent { why: AbsentWhy::NoStem },
            Some(Edge { end: Some(end), ruled }) if !ruled || farthest[side] > out(p, side, end) + 3.0 => ErrorEnd::Found { end, capped: false },
            Some(_) => ErrorEnd::Absent { why: AbsentWhy::RunsOn },
        })).collect()
    };
    let both = |e: &[[ErrorEnd; 2]]| e.iter().filter(|e| e.iter().all(|e| matches!(e, ErrorEnd::Found { .. }))).count();
    let edges = level(0);
    if both(&edges) * 2 < line.len() || !goes_along(img, line, paper) || is_panel(line, &edges) {
        return None;
    }
    let outer = level(1);
    let outer = (both(&outer) * 2 >= line.len()).then_some(outer);
    Some(Band { tint, paper, edges, outer })
}

fn is_found(e: Option<Edge>) -> bool {
    e.is_some_and(|e| e.end.is_some())
}

/// The edges a few px to either side, and their middle: at the point itself a grid line runs along the walk, or the band
/// begins or ends. A slope moves the two as far apart as it moves them from the point.
fn a_little_aside(img: &RasterImage, p: &OnLine, side: usize, tint: Rgb, paper: Rgb) -> Option<[Option<Edge>; 2]> {
    let at = |o: f64| {
        let q = OnLine { at: Point2D { x: p.at.x - p.along.y * o, y: p.at.y + p.along.x * o }, ..*p };
        let w = walk(img, &q, side);
        beside(img, &q, side, &w, paper).map_or([None, None], |_| edges_on(img, &q, side, &w, tint, paper))
    };
    let back = |e: Option<Edge>, o: f64| e.map(|e| Edge { end: e.end.map(|q| Point2D { x: q.x + p.along.y * o, y: q.y - p.along.x * o }), ..e });
    let (a, b) = (at(3.0), at(-3.0));
    if is_found(a[0]) && is_found(b[0]) {
        return Some([0, 1].map(|k| match (back(a[k], 3.0), back(b[k], -3.0)) {
            (Some(Edge { end: Some(a), ruled }), Some(Edge { end: Some(b), ruled: other })) => {
                Some(Edge { end: Some(Point2D { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }), ruled: ruled || other })
            }
            _ => None,
        }));
    }
    [2.0, -2.0].into_iter().map(|o| at(o).map(|e| back(e, o))).find(|e| is_found(e[0]))
}

/// Whether the tint is there between the points too: bars behind a line are not.
fn goes_along(img: &RasterImage, line: &[OnLine], paper: Rgb) -> bool {
    let gaps: Vec<bool> = line.windows(2).filter(|p| (p[1].at.x - p[0].at.x).hypot(p[1].at.y - p[0].at.y) >= 6.0).map(|p| {
        (1..=3).all(|k| {
            let f = k as f64 / 4.0;
            let mid = |a: f64, b: f64| a + (b - a) * f;
            let q = OnLine { at: Point2D { x: mid(p[0].at.x, p[1].at.x), y: mid(p[0].at.y, p[1].at.y) }, along: p[0].along, reach: [mid(p[0].reach[0], p[1].reach[0]), mid(p[0].reach[1], p[1].reach[1])] };
            [0, 1].into_iter().any(|side| beside(img, &q, side, &walk(img, &q, side), paper).is_some())
        })
    }).collect();
    gaps.iter().filter(|g| **g).count() * 5 >= gaps.len() * 4
}

/// Whether the "band" is a panel or a zone of the background: both its edges are level while the line is not.
fn is_panel(line: &[OnLine], edges: &[[ErrorEnd; 2]]) -> bool {
    let height = |p: &OnLine, q: Point2D| q.x * p.along.x + q.y * p.along.y;
    let spread = |v: Vec<f64>| v.iter().copied().fold(f64::NEG_INFINITY, f64::max) - v.iter().copied().fold(f64::INFINITY, f64::min);
    let edge = |side: usize| spread(line.iter().zip(edges).filter_map(|(p, e)| match e[side] {
        ErrorEnd::Found { end, .. } => Some(height(p, end)),
        _ => None,
    }).collect());
    edge(0) < 1.5 && edge(1) < 1.5 && spread(line.iter().map(|p| height(p, p.at)).collect()) > 4.0
}
