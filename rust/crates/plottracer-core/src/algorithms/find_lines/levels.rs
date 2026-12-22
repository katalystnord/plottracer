//! Rust port of `algorithms/findLines/levels.ts`: contour levels as a FIELD, not one label at a time.
//!
//! Contour lines never cross, so walking straight out from a line, the lines met come in order. A TRANSECT from
//! line u lists the lines met on each side.
//!
//! - step: from read labels of neighboring lines;
//! - even?: if two read levels are not a whole number of steps apart, the levels are UNEVEN: nothing is
//!   interpolated, and the screen says so;
//! - check: a read that disagrees with every read neighbor, or that the field around it contradicts, is REFUSED
//!   with its reason, never changed;
//! - between: an unlabelled line with labelled lines either side, at depths d1 and d2, gets
//!   la + (lb - la) d1 / (d1 + d2) when enough transects agree and the spacing is one step per line crossed.

use super::geom::{js, Pt};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub struct LevelInput {
    pub points: Vec<Pt>,
    /// The level read from the line's label, or None.
    pub read: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelSource {
    Label,
    Interpolated,
}

impl LevelSource {
    pub fn as_str(self) -> &'static str {
        match self {
            LevelSource::Label => "label",
            LevelSource::Interpolated => "interpolated",
        }
    }
}

/// A read that was refused, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub read: f64,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LevelOutcome {
    pub value: Option<f64>,
    pub source: Option<LevelSource>,
    pub refused: Option<Refusal>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LevelField {
    pub levels: Vec<LevelOutcome>,
    pub step: Option<f64>,
    /// Set when the read levels are uneven, saying which two.
    pub uneven: Option<String>,
}

fn raster(lines: &[LevelInput], w: usize, h: usize) -> Vec<i32> {
    let mut img = vec![0i32; w * h];
    for (k, l) in lines.iter().enumerate() {
        let p = &l.points;
        for i in 1..p.len() {
            let (a, b) = (p[i - 1], p[i]);
            let n = js::max(1.0, js::hypot2(b[0] - a[0], b[1] - a[1]).ceil());
            let mut s = 0.0;
            while s <= n {
                let x = js::round(a[0] + ((b[0] - a[0]) * s) / n);
                let y = js::round(a[1] + ((b[1] - a[1]) * s) / n);
                if x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64 {
                    img[y as usize * w + x as usize] = k as i32 + 1;
                }
                s += 1.0;
            }
        }
    }
    // thicken by one pixel so a ray cannot slip through a diagonal
    let mut out = img.clone();
    for y in 0..h as isize {
        for x in 0..w as isize {
            if img[y as usize * w + x as usize] != 0 {
                continue;
            }
            let mut m = 0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx >= 0 && yy >= 0 && xx < w as isize && yy < h as isize {
                        m = m.max(img[yy as usize * w + xx as usize]);
                    }
                }
            }
            out[y as usize * w + x as usize] = m;
        }
    }
    out
}

/// Per line, per transect, the lines met on the [plus, minus] sides, nearest first.
type Transects = Vec<Vec<[Vec<usize>; 2]>>;

fn transects(lines: &[LevelInput], w: usize, h: usize, every: usize, reach: f64, depth: usize) -> Transects {
    let img = raster(lines, w, h);
    lines
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let p = &l.points;
            let mut out = Vec::new();
            if p.len() < 6 {
                return out;
            }
            let mut i = 3;
            while i < p.len() - 3 {
                let a = p[(i + 3).min(p.len() - 1)];
                let b = p[i.saturating_sub(3)];
                let (tx, ty) = (a[0] - b[0], a[1] - b[1]);
                let n = js::hypot2(tx, ty);
                if n != 0.0 {
                    let (nx, ny) = (-ty / n, tx / n);
                    let mut sides: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
                    for (si, sgn) in [1.0, -1.0].into_iter().enumerate() {
                        let mut seq = Vec::new();
                        let mut last = k as i32 + 1;
                        let mut r = 2.0;
                        while r < reach {
                            let x = js::round(p[i][0] + sgn * r * nx);
                            let y = js::round(p[i][1] + sgn * r * ny);
                            if !(x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64) {
                                break;
                            }
                            let v = img[y as usize * w + x as usize];
                            if v != 0 && v != last {
                                if (v - 1) as usize == k {
                                    break; // back to itself (a loop)
                                }
                                seq.push((v - 1) as usize);
                                last = v;
                                if seq.len() >= depth {
                                    break;
                                }
                            }
                            r += 0.7;
                        }
                        sides[si] = seq;
                    }
                    out.push(sides);
                }
                i += every.max(1);
            }
            out
        })
        .collect()
}

fn r9(x: f64) -> f64 {
    js::round(x * 1e9) / 1e9
}

/// The commonest value (the smallest of equally common ones) and its count; `vals[0]` and 0 for none.
fn mode(vals: &[f64]) -> (f64, usize) {
    let mut cnt: Vec<(f64, usize)> = Vec::new();
    for &v in vals {
        match cnt.iter_mut().find(|e| e.0 == v || (e.0.is_nan() && v.is_nan())) {
            Some(e) => e.1 += 1,
            None => cnt.push((v, 1)),
        }
    }
    js::sort_by(&mut cnt, |a, b| a.0 - b.0);
    let (mut best, mut count) = (vals.first().copied().unwrap_or(f64::NAN), 0);
    for (v, c) in cnt {
        if c > count {
            best = v;
            count = c;
        }
    }
    (best, count)
}

/// JavaScript truthiness of a number: not 0 and not NaN.
fn truthy(x: Option<f64>) -> bool {
    matches!(x, Some(v) if v != 0.0 && !v.is_nan())
}

/// Distinct values in first-seen order, as `[...new Set(v)]`.
fn distinct(v: impl IntoIterator<Item = f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for x in v {
        if !out.iter().any(|&y| y == x || (y.is_nan() && x.is_nan())) {
            out.push(x);
        }
    }
    out
}

fn join(v: &[f64]) -> String {
    v.iter().map(|&x| js::num_to_string(x)).collect::<Vec<_>>().join(", ")
}

/// The first line on `seq` that `ok` accepts, with its depth (1 for the nearest).
fn first_with(seq: &[usize], ok: impl Fn(usize) -> bool) -> Option<(usize, usize)> {
    seq.iter().enumerate().map(|(d, &j)| (d + 1, j)).find(|&(_, j)| ok(j))
}

pub fn infer_levels(lines: &[LevelInput], w: usize, h: usize, min_transects: usize) -> LevelField {
    let tr = transects(lines, w, h, 12, 400.0, 4);
    let mut out: Vec<LevelOutcome> = lines
        .iter()
        .map(|l| LevelOutcome { value: l.read, source: l.read.map(|_| LevelSource::Label), refused: None })
        .collect();
    let refresh = |out: &[LevelOutcome]| -> BTreeMap<usize, f64> { out.iter().enumerate().filter_map(|(k, o)| o.value.map(|v| (k, v))).collect() };
    let mut lev = refresh(&out);
    // --- step: the commonest difference between read FIRST neighbors
    let mut diffs: Vec<f64> = Vec::new();
    for (&k, &v) in &lev {
        for sides in &tr[k] {
            for seq in sides {
                if let Some(&j) = seq.first() {
                    if let Some(&lj) = lev.get(&j) {
                        let d = (lj - v).abs();
                        if d > 1e-9 {
                            diffs.push(r9(d));
                        }
                    }
                }
            }
        }
    }
    let mut step: Option<f64> = if diffs.is_empty() { None } else { Some(mode(&diffs).0) };
    let mut uneven: Option<String> = None;
    // UNEVEN when neighboring read lines do not mostly differ by one step: one misread among many leaves the step's
    // majority intact, but neighbors 3 and 15 steps apart say the levels are values, not a grid
    if truthy(step) && (mode(&diffs).1 as f64) < 0.5 * diffs.len() as f64 {
        let s = step.unwrap();
        let mut other: Vec<f64> = distinct(diffs.iter().copied()).into_iter().filter(|d| (d - s).abs() > 1e-9).collect();
        js::sort_numbers(&mut other);
        uneven = Some(format!("neighbouring levels differ by {} in some places and {} in others", js::num_to_string(s), join(&other)));
        step = None;
    }
    if truthy(step) {
        let s = step.unwrap();
        let mut vals = distinct(lev.values().copied());
        js::sort_numbers(&mut vals);
        'outer: for &a in &vals {
            for &b in &vals {
                let n = (b - a) / s;
                if (n - js::round(n)).abs() > 0.01 {
                    uneven = Some(format!(
                        "the read levels {} and {} are not a whole number of steps of {} apart",
                        js::num_to_string(a),
                        js::num_to_string(b),
                        js::num_to_string(s)
                    ));
                    step = None;
                    break 'outer;
                }
            }
        }
    }
    let refuse = |out: &mut Vec<LevelOutcome>, lev: &BTreeMap<usize, f64>, k: usize, why: String| {
        out[k] = LevelOutcome { value: None, source: None, refused: Some(Refusal { read: lev[&k], why }) };
    };
    // the estimate across a transect from the first labelled line either side, when the spacing is one step per line
    let estimate = |plus: &[usize], minus: &[usize], lev: &BTreeMap<usize, f64>, s: f64, skip: Option<usize>| -> Option<f64> {
        let ok = |j: usize| lev.contains_key(&j) && Some(j) != skip;
        let a = first_with(plus, ok)?;
        let b = first_with(minus, ok)?;
        let (la, lb) = (lev[&a.1], lev[&b.1]);
        if (la - lb).abs() < 1e-12 {
            return None;
        }
        let ns = (lb - la).abs() / s;
        if (ns - js::round(ns)).abs() > 0.01 || js::round(ns) != (a.0 + b.0) as f64 {
            return None;
        }
        Some(r9(la + ((lb - la) * a.0 as f64) / (a.0 + b.0) as f64))
    };
    if truthy(step) {
        let s = step.unwrap();
        let keys: Vec<usize> = lev.keys().copied().collect();
        for &k in &keys {
            let (mut agree, mut disagree) = (0, 0);
            let mut seen: Vec<usize> = Vec::new();
            for sides in &tr[k] {
                for seq in sides {
                    if let Some(&j) = seq.first() {
                        if lev.contains_key(&j) && !seen.contains(&j) {
                            seen.push(j);
                            let d = (lev[&j] - lev[&k]).abs();
                            if d < 1e-6 || (d - s).abs() < 1e-6 * js::max(1.0, s) {
                                agree += 1;
                            } else {
                                disagree += 1;
                            }
                        }
                    }
                }
            }
            if disagree >= 2 && agree == 0 {
                refuse(&mut out, &lev, k, "it disagrees with every read neighbour".into());
            }
        }
        lev = refresh(&out);
        // a READ the field around it contradicts
        let mut field_refusals: Vec<(usize, String)> = Vec::new();
        for &k in &lev.keys().copied().collect::<Vec<_>>() {
            let ests: Vec<f64> = tr[k].iter().filter_map(|[plus, minus]| estimate(plus, minus, &lev, s, Some(k))).collect();
            if ests.len() >= 3 {
                let (best, count) = mode(&ests);
                if count as f64 >= 0.7 * ests.len() as f64 && (best - lev[&k]).abs() > 1e-6 * js::max(1.0, best.abs()) {
                    field_refusals.push((k, format!("the lines around it say {}", js::num_to_string(best))));
                }
            }
        }
        for (k, why) in field_refusals {
            refuse(&mut out, &lev, k, why);
        }
        lev = refresh(&out);
    }
    // --- between labelled lines, and beyond the last one: only with a KNOWN step
    if truthy(step) {
        let s = step.unwrap();
        for k in 0..lines.len() {
            if lev.contains_key(&k) {
                continue;
            }
            let mut ests: Vec<f64> = tr[k].iter().filter_map(|[plus, minus]| estimate(plus, minus, &lev, s, None)).collect();
            if ests.is_empty() {
                // BEYOND means beyond: only where the OTHER side of the line has no labelled line at all (a line
                // between 10 and 1000 whose spacing refused interpolation is not "past" 1 and 10)
                for sides in &tr[k] {
                    for si in 0..2 {
                        let seq = &sides[si];
                        let other = &sides[1 - si];
                        if other.iter().any(|j| lev.contains_key(j)) {
                            continue;
                        }
                        let lab: Vec<(usize, usize)> = seq.iter().enumerate().map(|(d, &j)| (d + 1, j)).filter(|&(_, j)| lev.contains_key(&j)).collect();
                        if lab.len() < 2 {
                            continue;
                        }
                        let ((d1, j1), (d2, j2)) = (lab[0], lab[1]);
                        let (la, lc) = (lev[&j1], lev[&j2]);
                        let per = (lc - la) / (d2 as f64 - d1 as f64);
                        if (per.abs() - s).abs() > 1e-6 * js::max(1.0, s) || per.abs() < 1e-12 {
                            continue;
                        }
                        ests.push(r9(la - per * d1 as f64));
                    }
                }
            }
            if ests.len() >= min_transects {
                let (best, count) = mode(&ests);
                if count as f64 >= 0.7 * ests.len() as f64 {
                    out[k] = LevelOutcome { value: Some(best), source: Some(LevelSource::Interpolated), refused: out[k].refused.clone() };
                }
            }
        }
    }
    LevelField { levels: out, step, uneven }
}

/// L2: interpolation in the LEVEL AXIS'S OWN SCALE. On a log level axis equal steps are equal in log10, so one
/// unlabelled line between 1 and 100 is 10, not 50.5. Levels of 0 or below cannot sit on a log axis and are
/// refused (the Err) before anything is inferred.
pub fn infer_levels_in_scale(lines: &[LevelInput], w: usize, h: usize, log: bool, min_transects: usize) -> Result<LevelField, String> {
    if !log {
        return Ok(infer_levels(lines, w, h, min_transects));
    }
    if let Some(bad) = lines.iter().filter_map(|l| l.read).find(|&v| v <= 0.0) {
        return Err(format!("a log level axis cannot hold {} - only levels above 0", js::num_to_string(bad)));
    }
    let logged: Vec<LevelInput> = lines.iter().map(|l| LevelInput { points: l.points.clone(), read: l.read.map(js::log10) }).collect();
    let f = infer_levels(&logged, w, h, min_transects);
    // back to the axis's own values, rounded so 10^2 reads 100 and not 99.99999999999997
    let back = |v: f64| js::round_to_precision(js::pow(10.0, v), 12);
    let uneven = f.uneven.as_ref().map(|_| {
        let mut reads = distinct(lines.iter().filter_map(|l| l.read));
        js::sort_numbers(&mut reads);
        // the message is about the levels the user sees, not their log10
        format!("the levels {} are not equal steps on a log scale", join(&reads))
    });
    Ok(LevelField {
        step: f.step,
        uneven,
        levels: f
            .levels
            .iter()
            .enumerate()
            .map(|(k, o)| LevelOutcome {
                value: o.value.map(|v| if o.source == Some(LevelSource::Label) { lines[k].read.unwrap_or(f64::NAN) } else { back(v) }),
                source: o.source,
                refused: o.refused.as_ref().map(|r| Refusal { read: lines[k].read.unwrap_or_else(|| back(r.read)), why: r.why.clone() }),
            })
            .collect(),
    })
}
