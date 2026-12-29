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

/// A place on a walk where the band may end.
#[derive(Clone, Copy, Debug)]
struct Edge {
    end: Point2D,
    /// How far out from the line, px.
    out: f64,
    /// How ill the step fits what the band adds to a color: 0 is exactly.
    misfit: f64,
    /// A straight line lies on it: the frame, or a grid line.
    ruled: bool,
    /// The same tint goes on beyond it, paler: a wider band.
    more: bool,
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

/// The colors of the figure where the line runs, over its whole height, the commonest first, with how many px have each.
fn colors_along(img: &RasterImage, line: &[OnLine]) -> Vec<(usize, Rgb)> {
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
    let mut kinds: Vec<(usize, Rgb)> = count.values().map(|v| (v.0, v.1.map(|s| s / v.0.max(1) as f64))).collect();
    kinds.sort_by_key(|k| std::cmp::Reverse(k.0));
    kinds
}

/// The commonest of them: a panel's own gray, where it has one. And the next, where it covers a good part of it: a wide band
/// can cover more than the paper does.
fn papers_of(kinds: &[(usize, Rgb)]) -> Vec<Rgb> {
    let Some(&first) = kinds.first() else { return Vec::new() };
    let all: usize = kinds.iter().map(|k| k.0).sum();
    let next = kinds.iter().find(|k| apart(k.1, first.1) >= FAINTEST).filter(|k| k.0 * 5 >= all);
    std::iter::once(first.1).chain(next.map(|k| k.1)).collect()
}

/// What a band makes of the paper; and how strong it is, 0 to 1, where it is the line's own color laid on thinly.
#[derive(Clone, Copy, Debug)]
struct Tint {
    color: Rgb,
    strength: Option<f64>,
}

impl Tint {
    fn of(color: Rgb, ink: Option<Rgb>, paper: Rgb) -> Tint {
        let whole = minus(color, paper);
        let strength = ink.map(|i| minus(i, paper)).filter(|d| length(*d) > 40.0).and_then(|d| {
            let a = dot(whole, d) / dot(d, d);
            (a > 0.03 && a < 0.95 && length(minus(whole, d.map(|v| v * a))) <= (0.12 * length(whole)).max(4.0)).then_some(a)
        });
        Tint { color, strength }
    }
}

/// How ill a step from `inside` to `outside` fits the end of the tint, over whatever lies there: the paper, another band
/// or a grid line. A tint of strength a and ink I makes a*I + (1 - a)*c of a color c, so what it takes from c is known
/// but for a; a band drawn over this one leaves a part of the step. 0 is an exact fit, None no fit at all.
fn misfit(inside: Rgb, outside: Rgb, tint: &Tint, paper: Rgb) -> Option<f64> {
    let whole = minus(tint.color, paper);
    let step = minus(inside, outside);
    let size = length(whole);
    let room = (0.3 * size).max(5.0);
    // beneath another band, or one of two bands in each other: the same direction, and smaller
    let k = dot(step, whole) / (size * size);
    let part = (0.25..=1.3).contains(&k).then(|| length(minus(step, whole.map(|v| v * k))) / (room * k.clamp(0.5, 1.0)) + (0.5 - k).max(0.0));
    // over something: step = whole + a * (paper - outside)
    let under = minus(paper, outside);
    let rest = minus(step, whole);
    let a = tint.strength.unwrap_or_else(|| if dot(under, under) > 1.0 { (dot(rest, under) / dot(under, under)).clamp(0.0, 1.0) } else { 0.0 });
    let over = (k > 0.0).then(|| length(minus(rest, under.map(|v| v * a))) / room);
    [part, over].into_iter().flatten().filter(|m| *m <= 1.0).min_by(f64::total_cmp)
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

/// The same where another line is drawn near the edge: the px on either side of it say by their color whether they are in the
/// band. None where nothing is drawn there, or where it hides more than a few px.
fn past_what_is_drawn(w: &Walk, a: &Flat, b: &Flat, over: &Overlaid) -> Option<f64> {
    if b.from - a.to <= FLAT {
        return None;
    }
    let last = (a.to..b.from).rev().find(|&t| over.within(w.colors[t]) == Some(true))?;
    let first = (last + 1..=b.from).find(|&t| over.within(w.colors[t]) == Some(false))?;
    (first - last <= FLAT).then_some((last + first) as f64 / 2.0)
}

/// How far aside a grid line is looked at where it is clear of the edge, px.
const ASIDE: usize = 120;

/// Where between two stretches the tint ends when a grid line lies there: the line runs on beside the walk, where it is
/// wholly outside the tint or wholly in it, so each px here is known with the tint and without, and says how much of it is
/// tinted. None where nothing runs across: a line drawn on the edge follows the edge, and is not beside it.
fn over_grid(img: &RasterImage, p: &OnLine, side: usize, w: &Walk, a: &Flat, b: &Flat, tint: &Tint) -> Option<f64> {
    let s = if side == 0 { 1.0 } else { -1.0 };
    let at = |o: f64, t: usize| sample(img, p.at.x + p.along.x * s * t as f64 - p.along.y * o, p.at.y + p.along.y * s * t as f64 + p.along.x * o);
    let (step, size) = (minus(a.color, b.color), apart(a.color, b.color));
    let near = SAME.min(0.3 * size);
    let strength = tint.strength.unwrap_or(0.0);
    // a grid line's own soft edge can pass for the tint or the paper: a little further both ways
    let (from, to) = (a.to.saturating_sub(2).max(a.from), (b.from + 2).min(b.to));
    let gap = from + 1..to;
    // a grid line keeps to its px; another band's edge does not
    let level = |o: f64| gap.clone().all(|t| [8.0, 16.0, 24.0].into_iter().all(|k| apart(at(o + o.signum(), t), at(o + o.signum() * k, t)) <= near));
    // the px of the gap a little aside, where all around them is of one color
    let clear = |color: Rgb| -> Option<Vec<Rgb>> {
        let all = |o: f64| [from, to].into_iter().all(|t| apart(at(o, t), color) <= near);
        (3..=ASIDE).flat_map(|o| [o as f64, -(o as f64)]).find(|&o| (0..3).all(|k| all(o + o.signum() * k as f64)) && level(o)).map(|o| gap.clone().map(|t| at(o + o.signum(), t)).collect())
    };
    let bare = clear(b.color).or_else(|| Some(clear(a.color)?.into_iter().map(|c| [0, 1, 2].map(|i| (c[i] - step[i] - strength * b.color[i]) / (1.0 - strength))).collect()))?;
    if bare.iter().all(|&c| apart(c, b.color) <= near) {
        return None;
    }
    let mut tinted = 0.0;
    for (t, bare) in gap.zip(bare) {
        let adds = [0, 1, 2].map(|i| step[i] + strength * (b.color[i] - bare[i]));
        let has = minus(w.colors[t], bare);
        let share = dot(has, adds) / dot(adds, adds).max(1.0);
        // something else is drawn here too
        if !(-0.35..=1.35).contains(&share) || length(minus(has, adds.map(|v| v * share))) > 0.35 * size {
            return None;
        }
        tinted += share.clamp(0.0, 1.0);
    }
    Some(from as f64 + 0.5 + tinted)
}

/// Whether a straight line runs across the walk at this place: a frame or an axis, which cuts a band off.
fn frame_at(img: &RasterImage, p: &OnLine, side: usize, t: f64, inside: Rgb, outside: Rgb) -> bool {
    let s = if side == 0 { 1.0 } else { -1.0 };
    let at = |o: f64, t: f64| sample(img, p.at.x + p.along.x * s * t - p.along.y * o, p.at.y + p.along.y * s * t + p.along.x * o);
    let ink = |c: Rgb| apart(c, inside).min(apart(c, outside));
    let row = (-2..=2).map(|k| t + k as f64).max_by(|&a, &b| ink(at(0.0, a)).total_cmp(&ink(at(0.0, b)))).unwrap_or(t);
    [-1.0, 1.0].into_iter().any(|way| (0..=60).all(|o| ink(at(way * o as f64, row)) > 40.0))
}

/// The places on one side where the band may end, from the line outward.
fn edges_on(img: &RasterImage, p: &OnLine, side: usize, w: &Walk, tint: &Tint, paper: Rgb, over: Option<&Overlaid>) -> Vec<Edge> {
    let s = if side == 0 { 1.0 } else { -1.0 };
    let size = apart(tint.color, paper);
    let whole = minus(tint.color, paper);
    let mut out = Vec::new();
    let Some(first) = w.flats.iter().position(|f| f.from as f64 <= LINE + 4.0 && apart(f.color, paper) >= 0.5 * size) else { return out };
    let mut here = w.flats[first];
    for next in &w.flats[first + 1..] {
        // a line crossed, thick enough to be flat itself
        if next.to - next.from < 10 && apart(next.color, paper) > 2.0 * size && apart(next.color, here.color) > 1.2 * size {
            continue;
        }
        if apart(next.color, here.color) <= SAME.max(0.2 * size) {
            here = Flat { to: next.to, ..here };
            continue;
        }
        let told = over.and_then(|o| Some((o.within(here.color)?, o.within(next.color)?)));
        let fits = match told {
            Some((true, false)) => Some(0.0),
            Some(_) => None,
            None => misfit(here.color, next.color, tint, paper),
        };
        if let Some(misfit) = fits {
            let t = over_grid(img, p, side, w, &here, next, tint)
                .or_else(|| past_what_is_drawn(w, &here, next, over.filter(|_| told.is_some())?))
                .unwrap_or_else(|| between(w, &here, next));
            let rest = minus(next.color, paper);
            let k = dot(rest, whole) / (size * size);
            out.push(Edge {
                end: Point2D { x: p.at.x + p.along.x * s * t, y: p.at.y + p.along.y * s * t },
                out: t,
                misfit,
                ruled: frame_at(img, p, side, t, here.color, next.color),
                more: k >= 0.2 && length(minus(rest, whole.map(|v| v * k))) <= (0.2 * size).max(5.0),
            });
        }
        // out on the paper: what comes after is not this band
        if apart(next.color, paper) <= SAME.min(0.3 * size) {
            break;
        }
        here = *next;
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

/// The colors that bands over each other make of the paper: each set of them its own color, as each lays its ink on what is
/// under it.
struct Overlaid {
    /// Each color, and whether the band asked for is in it.
    colors: Vec<(Rgb, bool)>,
}

/// How far a color may be from the one that bands over each other make, with a compressed picture's noise.
const MADE: f64 = 9.0;
/// The most bands taken apart.
const BANDS: usize = 5;

impl Overlaid {
    /// The strength of the band of each ink, and the order they were drawn in, that explain most of the figure's colors. The
    /// first ink is the one asked for. With its tint.
    fn of(kinds: &[(usize, Rgb)], inks: &[Rgb], paper: Rgb) -> Option<(Overlaid, Tint)> {
        let all: usize = kinds.iter().map(|k| k.0).sum();
        let common: Vec<(f64, Rgb)> = kinds.iter().filter(|k| k.0 * 1000 >= all && apart(k.1, paper) >= FAINTEST).take(60).map(|k| (k.0 as f64 / all as f64, k.1)).collect();
        // the shades of an ink that are on the figure
        let shades = |ink: Rgb| -> Vec<f64> { common.iter().filter_map(|k| Tint::of(k.1, Some(ink), paper).strength).take(4).collect() };
        let mut present: Vec<(Rgb, Vec<f64>)> = Vec::new();
        for (i, &ink) in inks.iter().enumerate() {
            let s = shades(ink);
            if i == 0 && s.is_empty() {
                return None;
            }
            if !s.is_empty() && present.len() < BANDS && present.iter().all(|p| apart(p.0, ink) > 2.0 * SAME) {
                present.push((ink, s));
            }
        }
        if present.len() < 2 {
            return None;
        }
        let mut best: Option<(f64, Vec<(usize, f64)>)> = None;
        // each band laid on next, or none more
        fn next(done: &mut Vec<(usize, f64)>, present: &[(Rgb, Vec<f64>)], common: &[(f64, Rgb)], paper: Rgb, best: &mut Option<(f64, Vec<(usize, f64)>)>) {
            if done.iter().any(|d| d.0 == 0) {
                let made = made_by(done, present, paper);
                let explained: f64 = common.iter().map(|(n, c)| n * made.iter().map(|m| (1.0 - apart(m.0, *c) / MADE).max(0.0)).fold(0.0, f64::max)).sum();
                let worth = explained - 0.002 * done.len() as f64;
                if best.as_ref().is_none_or(|b| worth > b.0) {
                    *best = Some((worth, done.clone()));
                }
            }
            for i in 0..present.len() {
                if done.iter().all(|d| d.0 != i) {
                    for &a in &present[i].1 {
                        done.push((i, a));
                        next(done, present, common, paper, best);
                        done.pop();
                    }
                }
            }
        }
        next(&mut Vec::new(), &present, &common, paper, &mut best);
        let (_, order) = best?;
        let a = order.iter().find(|o| o.0 == 0)?.1;
        let tint = Tint { color: laid_on(present[0].0, a, paper), strength: Some(a) };
        Some((Overlaid { colors: made_by(&order, &present, paper) }, tint))
    }

    /// Whether a stretch of this color is in the band; None where that cannot be told.
    fn within(&self, c: Rgb) -> Option<bool> {
        let nearest = |own: bool| self.colors.iter().filter(|m| m.1 == own).map(|m| apart(m.0, c)).fold(f64::INFINITY, f64::min);
        let (y, n) = (nearest(true), nearest(false));
        (y.min(n) <= MADE && y.max(n) >= 1.5 * y.min(n) + 2.0).then_some(y < n)
    }
}

fn laid_on(ink: Rgb, a: f64, under: Rgb) -> Rgb {
    [0, 1, 2].map(|i| a * ink[i] + (1.0 - a) * under[i])
}

/// The color of each set of these bands, laid on in this order; and whether the first ink's is in it.
fn made_by(order: &[(usize, f64)], present: &[(Rgb, Vec<f64>)], paper: Rgb) -> Vec<(Rgb, bool)> {
    let mut made = vec![(paper, false)];
    for &(i, a) in order {
        let more: Vec<(Rgb, bool)> = made.iter().map(|m| (laid_on(present[i].0, a, m.0), m.1 || i == 0)).collect();
        made.extend(more);
    }
    made
}

/// The band around a line, from its points in the line's order. `ink` is the line's own color: where two tints could be
/// the line's, the one of its hue is.
pub fn find_band(img: &RasterImage, line: &[OnLine], ink: Option<Rgb>) -> Option<Band> {
    find_band_among(img, line, ink, &[])
}

/// The same, where other lines are on the figure, in `others`' colors, that may have bands of their own over this one.
pub fn find_band_among(img: &RasterImage, line: &[OnLine], ink: Option<Rgb>, others: &[Rgb]) -> Option<Band> {
    if line.len() < 2 || img.width == 0 || img.height == 0 {
        return None;
    }
    let walks: Vec<[Walk; 2]> = line.iter().map(|p| [walk(img, p, 0), walk(img, p, 1)]).collect();
    let kinds = colors_along(img, line);
    papers_of(&kinds).into_iter().find_map(|paper| {
        let over = ink.filter(|_| !others.is_empty()).and_then(|own| {
            let inks: Vec<Rgb> = std::iter::once(own).chain(others.iter().copied()).collect();
            Overlaid::of(&kinds, &inks, paper)
        });
        band_on(img, line, &walks, ink, paper, over)
    })
}

fn band_on(img: &RasterImage, line: &[OnLine], walks: &[[Walk; 2]], ink: Option<Rgb>, paper: Rgb, over: Option<(Overlaid, Tint)>) -> Option<Band> {
    let near = |p: &OnLine, w: &[Walk; 2]| [beside(img, p, 0, &w[0], paper), beside(img, p, 1, &w[1], paper)];
    let tints: Vec<[Option<Rgb>; 2]> = line.iter().zip(walks).map(|(p, w)| near(p, w)).collect();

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
    // the line's own color laid on thinly, where one of them is that; else, as a gray band's, the commonest
    let own = kinds.iter().filter(|k| k.1 >= 2 && k.1 * 12 >= line.len() && Tint::of(k.0, ink, paper).strength.is_some()).max_by_key(|k| k.1);
    let (over, tint) = match over {
        Some((over, tint)) => (Some(over), tint),
        None => (None, Tint::of(own.or_else(|| kinds.iter().max_by_key(|k| k.1))?.0, ink, paper)),
    };
    let (over, tint) = (over.as_ref(), &tint);

    let read: Vec<[Vec<Edge>; 2]> = line.iter().zip(walks).zip(&tints).map(|((p, w), t)| {
        [0, 1].map(|side| {
            let mut own = if t[side].is_some() { edges_on(img, p, side, &w[side], tint, paper, over) } else { Vec::new() };
            if own.iter().all(|e| e.misfit > 0.3) {
                own.extend(a_little_aside(img, p, side, tint, paper, over));
            }
            own
        })
    }).collect();
    let course = [0, 1].map(|side| smoothest(line, &read.iter().map(|r| r[side].as_slice()).collect::<Vec<_>>()));
    let picked = |i: usize, side: usize, wider: bool| -> Option<Edge> {
        let e = course[side][i]?;
        if !wider {
            return Some(e);
        }
        read[i][side].iter().find(|o| e.more && o.out > e.out + 2.0).copied()
    };
    let level = |wider: bool| -> Vec<[ErrorEnd; 2]> {
        let height = |p: &OnLine, side: usize, q: Point2D| (q.x * p.along.x + q.y * p.along.y) * if side == 0 { 1.0 } else { -1.0 };
        // a frame cuts the band off, so no edge lies beyond it; beyond a grid line some do
        let farthest = [0, 1].map(|side| {
            line.iter().enumerate().filter_map(|(i, p)| picked(i, side, wider).filter(|e| !e.ruled).map(|e| height(p, side, e.end))).fold(f64::NEG_INFINITY, f64::max)
        });
        line.iter().enumerate().map(|(i, p)| [0, 1].map(|side| match picked(i, side, wider) {
            Some(e) if !e.ruled || farthest[side] > height(p, side, e.end) + 3.0 => ErrorEnd::Found { end: e.end, capped: false },
            Some(_) => ErrorEnd::Absent { why: AbsentWhy::RunsOn },
            None => ErrorEnd::Absent { why: if tints[i][side].is_some() { AbsentWhy::RunsOn } else { AbsentWhy::NoStem } },
        })).collect()
    };
    let both = |e: &[[ErrorEnd; 2]]| e.iter().filter(|e| e.iter().all(|e| matches!(e, ErrorEnd::Found { .. }))).count();
    let edges = level(false);
    if both(&edges) * 2 < line.len() || !goes_along(img, line, paper) || is_panel(line, &edges) {
        return None;
    }
    let outer = level(true);
    let outer = (both(&outer) * 2 >= line.len()).then_some(outer);
    Some(Band { tint: tint.color, paper, edges, outer })
}

/// What it costs to say that a point has no edge, against an edge that fits ill or jumps.
const NO_EDGE: f64 = 0.7;

/// The longest stretch of points without an edge that a course is carried over.
const LOOK_BACK: usize = 120;

/// Of the places where the band may end at each point, the course that fits best and runs most evenly along the line. A
/// point none of whose places is on it has none.
fn smoothest(line: &[OnLine], places: &[&[Edge]]) -> Vec<Option<Edge>> {
    // the last place taken, and where: a point without one is passed over
    struct Way {
        cost: f64,
        from: Option<(usize, usize)>,
    }
    let across = |i: usize| line[i].at.y * line[0].along.x - line[i].at.x * line[0].along.y;
    let mut best: Vec<Vec<Way>> = Vec::with_capacity(places.len());
    for (i, here) in places.iter().enumerate() {
        let ways = here.iter().enumerate().map(|(n, e)| {
            // the nearest of several that fit alike: the inner of two bands
            let own = e.misfit + 0.12 * n.min(3) as f64;
            let mut way = Way { cost: own + NO_EDGE * i as f64, from: None };
            for j in (i.saturating_sub(LOOK_BACK)..i).rev() {
                for (m, before) in places[j].iter().enumerate() {
                    let step = (e.out - before.out).abs() / (5.0 + 0.25 * (across(i) - across(j)).abs());
                    let cost = best[j][m].cost + own + NO_EDGE * (i - j - 1) as f64 + 0.6 * (step - 0.5).clamp(0.0, 3.0);
                    if cost < way.cost {
                        way = Way { cost, from: Some((j, m)) };
                    }
                }
            }
            way
        }).collect();
        best.push(ways);
    }
    let mut out = vec![None; places.len()];
    let last = places.len();
    let mut at = best.iter().enumerate().flat_map(|(i, w)| w.iter().enumerate().map(move |(m, w)| ((i, m), w.cost + NO_EDGE * (last - 1 - i) as f64))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| b.0);
    while let Some((i, m)) = at {
        out[i] = Some(places[i][m]);
        at = best[i][m].from;
    }
    out
}

/// The nearest edge a few px to either side, and the middle of the two: at the point itself a grid line runs along the
/// walk, or the band begins or ends. A slope moves the two as far apart as it moves them from the point.
fn a_little_aside(img: &RasterImage, p: &OnLine, side: usize, tint: &Tint, paper: Rgb, over: Option<&Overlaid>) -> Vec<Edge> {
    let at = |o: f64| -> Vec<Edge> {
        let q = OnLine { at: Point2D { x: p.at.x - p.along.y * o, y: p.at.y + p.along.x * o }, ..*p };
        let w = walk(img, &q, side);
        let found = beside(img, &q, side, &w, paper).map_or_else(Vec::new, |_| edges_on(img, &q, side, &w, tint, paper, over));
        found.into_iter().map(|e| Edge { end: Point2D { x: e.end.x + p.along.y * o, y: e.end.y - p.along.x * o }, ..e }).collect()
    };
    let (a, b) = (at(3.0), at(-3.0));
    if !a.is_empty() && !b.is_empty() {
        return a.iter().filter_map(|a| {
            let b = b.iter().min_by(|x, y| (x.out - a.out).abs().total_cmp(&(y.out - a.out).abs()))?;
            let mid = |u: f64, v: f64| (u + v) / 2.0;
            Some(Edge { end: Point2D { x: mid(a.end.x, b.end.x), y: mid(a.end.y, b.end.y) }, out: mid(a.out, b.out), misfit: a.misfit.max(b.misfit), ruled: a.ruled || b.ruled, more: a.more && b.more })
        }).collect();
    }
    [2.0, -2.0].into_iter().map(at).find(|e| !e.is_empty()).unwrap_or_default()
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
