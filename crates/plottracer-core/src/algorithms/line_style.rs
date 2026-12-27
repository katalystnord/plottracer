//! Rust port of `algorithms/lineStyle.ts`: a line's style, measured.
//!
//! Where a figure's series share one ink, the line style is what tells them apart, and the legend says which style
//! is which series. The generators define a style as an on/off sequence along the line scaled by its width, so that
//! is what is measured, the same way on a legend sample and on a found line: walk the path a pixel at a time and
//! note where the ink is. (A found line's own record would not do: its centerline stops about half a width short of
//! each dash's end, so its dashes would measure shorter than the legend's.)
//!
//! What is compared is what survives drawing: solid or broken; one kind of mark or two (a dash-dot); the PERIOD
//! (one mark and one gap, or a whole cycle with two kinds), which anti-aliasing and the rendered thickness do not
//! change; and the DUTY, the share of the period that is ink (ggplot2's "22" and "13" differ only there).

use super::find_lines::geom::js;

pub type Rgb = [f64; 3];
type Pt = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineStyle {
    /// Ink all along: no gap inside the path.
    pub solid: bool,
    /// The marks come in two lengths (a dash and a dot). None when too few were seen to say.
    pub two_kinds: Option<bool>,
    /// One mark and one gap, or a whole cycle when there are two kinds, px. None when solid or too few were seen.
    pub period: Option<f64>,
    /// The share of the period that is ink, 0-1. None when solid or too few were seen.
    pub duty: Option<f64>,
    /// How many whole marks the measurement rests on.
    pub marks: usize,
}

/// Ink of `ink` against `paper` at a pixel: at least 0.35 of the way from the paper to the ink, not much past it
/// (black lies on a gray's line, twice as far, and must not count as the gray), and near that mix. Exact to the
/// pixel along a path: a tolerance along it would close a dashed line's gaps, so the tolerance is across it, in
/// [`runs_along`].
pub fn ink_test<'a>(rgba: &'a [u8], w: usize, h: usize, ink: Rgb, paper: Rgb) -> impl Fn(f64, f64) -> bool + 'a {
    move |x: f64, y: f64| {
        let (x, y) = (js::round(x), js::round(y));
        if !(x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64) {
            return false;
        }
        let i = (y as usize * w + x as usize) * 4;
        is_ink([rgba[i] as f64, rgba[i + 1] as f64, rgba[i + 2] as f64], ink, paper)
    }
}

/// The same for a color.
#[inline]
pub fn is_ink(color: Rgb, ink: Rgb, paper: Rgb) -> bool {
    let d = [ink[0] - paper[0], ink[1] - paper[1], ink[2] - paper[2]];
    let dd0 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let dd = if dd0 == 0.0 || dd0.is_nan() { 1.0 } else { dd0 };
    let v = [color[0] - paper[0], color[1] - paper[1], color[2] - paper[2]];
    let a = (v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / dd;
    if a < 0.35 || a > 1.5 {
        return false;
    }
    let r = js::hypot(&[v[0] - a * d[0], v[1] - a * d[1], v[2] - a * d[2]]);
    r < 60.0
}

/// The paper a figure is drawn on: its commonest color (in steps of 8), every third pixel sampled. A tie goes to
/// the color met first.
pub fn paper_colour(rgba: &[u8], w: usize, h: usize) -> Rgb {
    let mut count = vec![0u32; 1 << 15];
    let mut order: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < w * h {
        let k = ((rgba[i * 4] as usize >> 3) << 10) | ((rgba[i * 4 + 1] as usize >> 3) << 5) | (rgba[i * 4 + 2] as usize >> 3);
        if count[k] == 0 {
            order.push(k);
        }
        count[k] += 1;
        i += 3;
    }
    let (mut top, mut best) = (0usize, -1i64);
    for k in order {
        if count[k] as i64 > best {
            best = count[k] as i64;
            top = k;
        }
    }
    [(((top >> 10) & 31) * 8 + 4) as f64, (((top >> 5) & 31) * 8 + 4) as f64, ((top & 31) * 8 + 4) as f64]
}

/// The ink and gap runs along a path, px of arc length.
#[derive(Clone, Debug, PartialEq)]
pub struct Runs {
    /// Ink runs, the first and last runs of the path left out (they are cut by its ends).
    pub on: Vec<f64>,
    /// Gap runs, likewise.
    pub off: Vec<f64>,
    pub starts_on: bool,
    /// Every ink run, the cut ones at the ends too: what "mostly unbroken" is judged on.
    pub all_on: Vec<f64>,
    /// The whole length sampled.
    pub length: f64,
}

/// The runs along `path`, sampled a pixel at a time, a pixel either side of it too (a path is a centerline, and
/// ink one pixel off it is still the line).
pub fn runs_along(path: &[Pt], ink: &dyn Fn(f64, f64) -> bool) -> Runs {
    let mut samples: Vec<bool> = Vec::new();
    for i in 1..path.len() {
        let (a, b) = (path[i - 1], path[i]);
        let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
        let n = js::max(1.0, js::round(l));
        let (nx, ny) = if l > 0.0 { (-(b[1] - a[1]) / l, (b[0] - a[0]) / l) } else { (0.0, 1.0) };
        let mut s = 0.0;
        while s < n {
            let x = a[0] + ((b[0] - a[0]) * s) / n;
            let y = a[1] + ((b[1] - a[1]) * s) / n;
            samples.push(ink(x, y) || ink(x + nx, y + ny) || ink(x - nx, y - ny));
            s += 1.0;
        }
    }
    let mut runs: Vec<(bool, f64)> = Vec::new();
    for v in &samples {
        match runs.last_mut() {
            Some(last) if last.0 == *v => last.1 += 1.0,
            _ => runs.push((*v, 1.0)),
        }
    }
    let inner: &[(bool, f64)] = if runs.len() >= 2 { &runs[1..runs.len() - 1] } else { &[] };
    Runs {
        on: inner.iter().filter(|r| r.0).map(|r| r.1).collect(),
        off: inner.iter().filter(|r| !r.0).map(|r| r.1).collect(),
        starts_on: inner.first().map(|r| r.0).unwrap_or(true),
        all_on: runs.iter().filter(|r| r.0).map(|r| r.1).collect(),
        length: samples.len() as f64,
    }
}

/// The median; NaN for none, as the TypeScript's.
fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    js::sort_numbers(&mut s);
    let n = s.len();
    if n == 0 {
        return f64::NAN;
    }
    if n % 2 == 1 { s[(n - 1) / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

fn sum(v: &[f64]) -> f64 {
    v.iter().fold(0.0, |s, x| s + x)
}

/// The runs a style is read from; `all_on` and `length` may be absent (a legend sample's runs need neither).
#[derive(Clone, Debug, Default)]
pub struct RunsInput<'a> {
    pub on: &'a [f64],
    pub off: &'a [f64],
    pub all_on: Option<&'a [f64]>,
    pub length: Option<f64>,
}

impl<'a> From<&'a Runs> for RunsInput<'a> {
    fn from(r: &'a Runs) -> Self {
        RunsInput { on: &r.on, off: &r.off, all_on: Some(&r.all_on), length: Some(r.length) }
    }
}

/// The style of a path's runs. A gap of one pixel is anti-aliasing, not a gap.
pub fn style_of_runs(runs: RunsInput) -> LineStyle {
    let off: Vec<f64> = runs.off.iter().copied().filter(|&g| g > 1.0).collect();
    let total = sum(runs.on) + sum(runs.off);
    let solid = |marks: usize| LineStyle { solid: true, two_kinds: Some(false), period: None, duty: None, marks };
    if off.is_empty() || sum(&off) < 0.03 * total {
        return solid(runs.on.len());
    }
    let on = runs.on;
    // MOSTLY UNBROKEN IS SOLID: a solid line that took a wrong turn at a crossing and followed a dotted one for a
    // stretch has a dozen dots and one long run; runs far longer than its typical mark covering most of it make it
    // solid
    let all = runs.all_on.unwrap_or(on);
    let typical = median(if on.is_empty() { all } else { on });
    let long = all.iter().copied().filter(|&r| r > js::max(40.0, 6.0 * typical)).fold(0.0, |s, r| s + r);
    if long >= 0.6 * runs.length.unwrap_or(total) {
        return solid(on.len());
    }
    if on.len() < 2 {
        return LineStyle { solid: false, two_kinds: None, period: None, duty: None, marks: on.len() };
    }
    let mut sorted = on.to_vec();
    js::sort_numbers(&mut sorted);
    let mut two_kinds = false;
    let mut short_m = median(on);
    let mut long_m = short_m;
    // two marks are enough to SEE two kinds (a legend sample often shows one dash and one dot), not to rule them out
    if on.len() == 2 {
        let (a, b) = (sorted[0], sorted[1]);
        if b / js::max(1.0, a) > 2.0 && b - a >= 3.0 {
            let g = median(&off);
            return LineStyle { solid: false, two_kinds: Some(true), period: Some(a + b + 2.0 * g), duty: Some((a + b) / (a + b + 2.0 * g)), marks: 2 };
        }
    }
    if on.len() >= 3 {
        // two kinds: a short and a long group, each at least a quarter of the marks, the long over twice the short and
        // longer by 3 px at least (a dot drawn 1 px long beside one 3 px long is one kind, rasterized twice)
        let mut best_gap = 0.0;
        let quarter = on.len() as f64 / 4.0;
        for k in 1..sorted.len() {
            let (lo, hi) = (&sorted[..k], &sorted[k..]);
            if (lo.len() as f64) < quarter || (hi.len() as f64) < quarter {
                continue;
            }
            let r = median(hi) / js::max(1.0, median(lo));
            if r > 2.0 && median(hi) - median(lo) >= 3.0 && r > best_gap {
                best_gap = r;
                short_m = median(lo);
                long_m = median(hi);
            }
        }
        two_kinds = best_gap > 0.0;
    }
    let g = median(&off);
    let period = if two_kinds { short_m + long_m + 2.0 * g } else { median(on) + g };
    let duty = if two_kinds { (short_m + long_m) / period } else { median(on) / period };
    LineStyle { solid: false, two_kinds: if on.len() >= 3 { Some(two_kinds) } else { None }, period: Some(period), duty: Some(duty), marks: on.len() }
}

/// A path's style, from the ink along it.
pub fn style_along(path: &[Pt], ink: &dyn Fn(f64, f64) -> bool) -> LineStyle {
    let r = runs_along(path, ink);
    style_of_runs((&r).into())
}

/// A rectangle, image px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// A legend sample's style: along the row of the sample box that carries the most ink, the full width of the box.
/// None when the box holds no ink at all.
pub fn style_of_sample(b: SampleBox, ink: &dyn Fn(f64, f64) -> bool) -> Option<LineStyle> {
    let (mut best_y, mut best) = (-1.0f64, 0usize);
    let mut y = b.y0.floor();
    while y <= b.y1.ceil() {
        let mut n = 0;
        let mut x = b.x0.floor();
        while x <= b.x1.ceil() {
            if ink(x, y) {
                n += 1;
            }
            x += 1.0;
        }
        if n > best {
            best = n;
            best_y = y;
        }
        y += 1.0;
    }
    if best_y < 0.0 {
        return None;
    }
    // the sample's own ends are not cut by anything, so the path runs a pixel past them on paper either side
    Some(style_along(&[[b.x0.floor() - 2.0, best_y], [b.x1.ceil() + 2.0, best_y]], ink))
}

/// How unlike two styles are: 0 the same, larger the more unlike. A feature either side could not measure does not
/// count; a solid line against a broken one is as unlike as styles get.
pub fn style_distance(a: &LineStyle, b: &LineStyle) -> f64 {
    if a.solid != b.solid {
        return 10.0;
    }
    if a.solid {
        return 0.0;
    }
    let mut d = 0.0;
    if let (Some(x), Some(y)) = (a.two_kinds, b.two_kinds) {
        if x != y {
            d += 3.0;
        }
    }
    if let (Some(x), Some(y)) = (a.period, b.period) {
        d += js::ln(x / y).abs() / js::ln(1.25);
    }
    if let (Some(x), Some(y)) = (a.duty, b.duty) {
        d += (x - y).abs() / 0.12;
    }
    d
}

/// How many marks a line needs before its own style is trusted as a reference for others.
const WELL_MEASURED: usize = 8;
/// Lines this alike are one style. Kept tight: 1.5 merged ggplot2's dashed and dot-dash at 0.8 pt.
const SAME_STYLE: f64 = 1.0;
/// The furthest a legend sample may be from the style it is given: samples are short, so this is loose.
const ENTRY_REACH: f64 = 4.0;
/// A short line goes to a style only if it is this near it and nearer than to any other by `SAME_STYLE`.
const SHORT_REACH: f64 = 2.5;

/// Indices 0..n ordered by `d` ascending, as `[...d.keys()].sort((a, b) => d[a] - d[b])`.
fn order_by(d: &[f64]) -> Vec<usize> {
    let mut o: Vec<usize> = (0..d.len()).collect();
    js::sort_by(&mut o, |&a, &b| d[a] - d[b]);
    o
}

/// Which legend entry each line is, or None where that cannot be said with confidence.
///
/// The lines are compared with the lines first: a legend sample is a cycle or two of pattern while a found line
/// carries dozens of marks, so the well-measured lines are grouped by style, the GROUPS are paired with the entries
/// by the least total difference (a sample between two styles is settled by the others), and a short piece goes to
/// the group whose style it shares, never to a sample. A group no entry is near, and a piece near no group, stay
/// unassigned: a place to check.
pub fn assign_styles(lines: &[LineStyle], entries: &[Option<LineStyle>]) -> Vec<Option<usize>> {
    let mut out: Vec<Option<usize>> = vec![None; lines.len()];
    // 1. group the well-measured lines (solid lines are well-measured by being long and unbroken)
    let mut firm: Vec<(LineStyle, usize)> = lines.iter().enumerate().filter(|(_, s)| s.solid || s.marks >= WELL_MEASURED).map(|(i, s)| (*s, i)).collect();
    js::sort_by(&mut firm, |a, b| b.0.marks as f64 - a.0.marks as f64);
    struct Group {
        rep: LineStyle,
        members: Vec<usize>,
    }
    let mut groups: Vec<Group> = Vec::new();
    for (s, i) in firm {
        match groups.iter_mut().find(|q| style_distance(&q.rep, &s) < SAME_STYLE) {
            Some(g) => g.members.push(i),
            None => groups.push(Group { rep: s, members: vec![i] }),
        }
    }
    // 2. pair groups with entries: the least total difference, a group left over costing ENTRY_REACH; an entry
    // whose sample could not be measured takes no group
    let (ne, ng) = (entries.len(), groups.len());
    let cost = |g: usize, e: usize| -> f64 {
        match &entries[e] {
            Some(ent) => style_distance(&groups[g].rep, ent),
            None => f64::INFINITY,
        }
    };
    let mut best_pick: Vec<Option<usize>>;
    if ng <= 9 && ne <= 9 {
        struct Search<'c> {
            ng: usize,
            ne: usize,
            cost: &'c dyn Fn(usize, usize) -> f64,
            best_total: f64,
            best_pick: Vec<Option<usize>>,
            pick: Vec<Option<usize>>,
            used: Vec<bool>,
        }
        fn search(s: &mut Search, g: usize, total: f64) {
            if total >= s.best_total {
                return;
            }
            if g == s.ng {
                // an entry left with no line is no cost: the figure may not draw it inside the plot
                s.best_total = total;
                s.best_pick = s.pick.clone();
                return;
            }
            for e in 0..s.ne {
                if s.used[e] {
                    continue;
                }
                let c = (s.cost)(g, e);
                if c > ENTRY_REACH {
                    continue;
                }
                s.used[e] = true;
                s.pick[g] = Some(e);
                search(s, g + 1, total + c);
                s.used[e] = false;
                s.pick[g] = None;
            }
            s.pick[g] = None;
            search(s, g + 1, total + ENTRY_REACH);
        }
        let mut s = Search { ng, ne, cost: &cost, best_total: f64::INFINITY, best_pick: Vec::new(), pick: vec![None; ng], used: vec![false; ne] };
        search(&mut s, 0, 0.0);
        best_pick = s.best_pick;
    } else {
        // too many to try every pairing: the nearest pairs first, each group and entry once
        let mut pairs: Vec<(usize, usize, f64)> = Vec::new();
        for g in 0..ng {
            for e in 0..ne {
                let c = cost(g, e);
                if c <= ENTRY_REACH {
                    pairs.push((g, e, c));
                }
            }
        }
        js::sort_by(&mut pairs, |a, b| a.2 - b.2);
        let mut taken = vec![false; ne];
        best_pick = vec![None; ng];
        for (g, e, _) in pairs {
            if best_pick[g].is_some() || taken[e] {
                continue;
            }
            best_pick[g] = Some(e);
            taken[e] = true;
        }
    }
    // a group the pairing left over is a style measured twice when it is clearly nearest one entry: it is that
    // entry's too (a dotted curve came back as a long line at period 8 and a piece at period 7)
    let pick_of: Vec<Option<usize>> = (0..ng)
        .map(|gi| {
            if let Some(Some(e)) = best_pick.get(gi) {
                return Some(*e);
            }
            let d: Vec<f64> = entries.iter().map(|ent| ent.as_ref().map_or(f64::INFINITY, |e| style_distance(&groups[gi].rep, e))).collect();
            let order = order_by(&d);
            let first = *order.first()?;
            if d[first] > ENTRY_REACH {
                return None;
            }
            if order.len() > 1 && d[order[1]] - d[first] < SAME_STYLE {
                return None;
            }
            Some(first)
        })
        .collect();
    for (gi, g) in groups.iter().enumerate() {
        if let Some(e) = pick_of[gi] {
            for &i in &g.members {
                out[i] = Some(e);
            }
        }
    }
    // 3. the short pieces, to the group whose style they share
    for (i, s) in lines.iter().enumerate() {
        if s.solid || s.marks >= WELL_MEASURED {
            continue;
        }
        let d: Vec<f64> = groups.iter().map(|g| style_distance(s, &g.rep)).collect();
        let order = order_by(&d);
        let Some(&first) = order.first() else { continue };
        if d[first] > SHORT_REACH {
            continue;
        }
        if order.len() > 1 && d[order[1]] - d[first] < SAME_STYLE {
            continue;
        }
        if let Some(e) = pick_of[first] {
            out[i] = Some(e);
        }
    }
    out
}

/// Can the entries be told apart by style at all? Pairs closer than `margin` cannot.
pub fn styles_distinct(entries: &[LineStyle], margin: f64) -> bool {
    for i in 0..entries.len() {
        for j in i + 1..entries.len() {
            if style_distance(&entries[i], &entries[j]) < margin {
                return false;
            }
        }
    }
    true
}

/// [`styles_distinct`] with the TypeScript's default margin.
pub fn styles_distinct_default(entries: &[LineStyle]) -> bool {
    styles_distinct(entries, SAME_STYLE)
}
