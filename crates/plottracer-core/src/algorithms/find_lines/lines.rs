//! Rust port of `algorithms/findLines/lines.ts`: FIND LINES. Every line of one color, each its own line, even
//! where same-color lines meet, cross, run together or are cut by their own labels.
//!
//! The stages, each covering another's blind spot:
//!  1. ink coverage, then the centerline graph (ends, junctions, chains);
//!  2. where lines CROWD (centers a few px apart, side by side), sub-pixel ridge chains replace the centerline;
//!  3. junctions joined by short chains collapse into one MEETING PLACE, and the branch ends there are PAIRED so
//!     each continues the direction it arrived on (contours: only non-crossing pairings). A pairing is used only
//!     when it beats the runner-up by a margin;
//!  4. a SHARED STRETCH (two lines run together and part) belongs to BOTH; which exit continues which entry is
//!     decided across it;
//!  5. a LABEL owns the gap it sits in (matplotlib's clabel in reverse);
//!  6. dash gaps: ends that point at each other, never passing another line;
//!  7. contours cannot cross or spiral: a join that makes them is cut again;
//!  8. closure is MEASURED from the ink.
//!
//! DAVID'S RULE runs through every stage: a gap, a crossing, a label cut is PRESENTATION, bridged with a fair
//! interpolation and recorded as one line, but only with confidence. Where the pairing is unsure, SPLIT: the
//! pieces stay separate lines and the place is reported (`places`). Nothing is guessed silently.

use crate::reading_record::note;
use serde_json::json;
use super::dots::{chain_dots, chain_to_line, find_dots};
use super::geom::{
    centroid, cross, dot, hermite, hermite_default, js, nearest_distances, net_turn, norm, path_length, polyfit, polyval, prefix_within,
    round_half_even, sub, unit, Pt,
};
use super::graph::{skeleton_graph, GraphEdge, NodeKind, Yx};
use super::ink::{ink_coverage, line_mask, paper_of, ridge_chains_default, ridge_points, Box, Coverage, Rgb};
use super::raster::{dilate_cross, distance_transform, label, skeletonize};
use crate::algorithms::line_style::paper_colour;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

/// measured: on the ink. bridged: a fair interpolation across a gap the figure drew none in. shared: on a stretch
/// two lines run along together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointRole {
    Measured,
    Bridged,
    Shared,
}

impl PointRole {
    pub fn as_str(self) -> &'static str {
        match self {
            PointRole::Measured => "measured",
            PointRole::Bridged => "bridged",
            PointRole::Shared => "shared",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FoundLine {
    pub points: Vec<Pt>,
    pub roles: Vec<PointRole>,
    pub closed: bool,
    /// Gaps bridged by pairing two ends: (end before, end after).
    pub gaps: Vec<(Pt, Pt)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceKind {
    /// Lines met and were joined.
    Bridge,
    /// Pieces left apart where unsure.
    Split,
    /// A line stops inside the plot, where it may well carry on.
    End,
    /// Merged ink not recorded as a line.
    Unresolved,
    Overlap,
    Markers,
    Errorbars,
}

impl PlaceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PlaceKind::Bridge => "bridge",
            PlaceKind::Split => "split",
            PlaceKind::End => "end",
            PlaceKind::Unresolved => "unresolved",
            PlaceKind::Overlap => "overlap",
            PlaceKind::Markers => "markers",
            PlaceKind::Errorbars => "errorbars",
        }
    }
}

/// A place the first version was unsure about, for the user to check.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub kind: PlaceKind,
    pub at: Pt,
    /// Indices into `lines` this place touches.
    pub lines: Vec<usize>,
    /// markers: the line's drawn corners and the markers on it.
    pub counts: Option<(usize, usize)>,
    /// errorbars: how many error bars of the color were left unread.
    pub bars: Option<usize>,
}

impl Place {
    fn new(kind: PlaceKind, at: Pt, lines: Vec<usize>) -> Place {
        Place { kind, at, lines, counts: None, bars: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FindLinesResult {
    pub lines: Vec<FoundLine>,
    /// Small isolated ink: label digits and the like. Shown, never a line.
    pub label_ink: Vec<Vec<Pt>>,
    /// Ink where lines merge beyond what the pixels separate. Shown, not a line.
    pub unresolved: Vec<Vec<Pt>>,
    pub places: Vec<Place>,
    /// The measured line width, px.
    pub line_width: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FindLinesOptions {
    /// Contours never cross; curves may. The chart type the user chose.
    pub contour: bool,
    /// Regions the user marked as not data (a legend). Lines may bridge across them.
    pub masks: Vec<Box>,
    /// Each level is drawn in its own color (the figure has a color key): only this color's lines are wanted.
    pub colours_are_levels: bool,
    /// For measurement only: override the residual tolerance.
    pub residual_tolerance: Option<f64>,
    /// The inks of the figure's OTHER series, when known: a pixel nearer a paper-to-ink mix of one of them than
    /// of this color is that series' ink.
    pub other_inks: Vec<Rgb>,
}

struct Opts;
#[allow(dead_code)]
impl Opts {
    const MARGIN: f64 = 0.25;
    const MAX_TURN: f64 = 0.6;
    const GAP_ANGLE: f64 = 0.8;
    const GAP_MAX: f64 = 6.0;
    const REGION: f64 = 3.0;
    const SPUR: f64 = 2.0;
    const MIN_LEN: f64 = 8.0;
    const COMPLEX_LEN: f64 = 45.0;
    const PREDICT_W: f64 = 0.1;
    const SMOOTH_W: f64 = 0.15;
    const LABEL_EXT: f64 = 22.0;
    const LABEL_BOX: f64 = 30.0;
    const GAP_LABEL: f64 = 90.0;
    const CHAR_GAP: f64 = 5.0;
    const LABEL_COST: f64 = 0.6;
    const DASH_ALIGN: f64 = 20.0;
    const STRAIGHT_BELOW: f64 = 8.0;
    const CROWD_R: f64 = 3.5;
    const CROWD_MIN: i32 = 25;
    const UNRES_LEN: f64 = 40.0;
    const SELF_CLOSE: f64 = 4.0;
    const MAX_BRANCHES: usize = 8;
    const PREDICT_RATIO: f64 = 0.6;
    const SHARED_MARGIN: f64 = 0.15;
    const SMOOTH_RATIO: f64 = 0.6;
    const TOUCH_P: f64 = 1.6;
    const CROSS_P: f64 = 1.3;
    const RUNALONG_P: f64 = 2.7;
    const AHEAD_ANGLE: f64 = 0.6;
}

fn xy_of(pix: &[Yx]) -> Vec<Pt> {
    pix.iter().map(|p| [p[1], p[0]]).collect()
}

fn rev(p: &[Pt]) -> Vec<Pt> {
    p.iter().rev().copied().collect()
}

fn concat(a: &[Pt], b: &[Pt]) -> Vec<Pt> {
    let mut v = a.to_vec();
    v.extend_from_slice(b);
    v
}

fn neg(t: Pt) -> Pt {
    [-t[0], -t[1]]
}

#[derive(Clone, Debug)]
struct Piece {
    pts: Vec<Pt>,
    node: [Option<usize>; 2],
    shared: bool,
    is_loop: bool,
}

impl Piece {
    fn new(pts: Vec<Pt>) -> Piece {
        Piece { pts, node: [None, None], shared: false, is_loop: false }
    }
    fn end(&self, k: u8) -> Pt {
        if k == 0 { self.pts[0] } else { self.pts[self.pts.len() - 1] }
    }
    /// Unit direction the line travels when it LEAVES the piece at end k.
    fn tangent(&self, k: u8, skip: f64, span: f64) -> Pt {
        let p: Vec<Pt> = if k == 1 { self.pts.clone() } else { rev(&self.pts) };
        let n = p.len() as f64;
        let mut a = js::max(0.0, n - 1.0 - skip - span);
        let mut b = js::max(0.0, n - 1.0 - skip);
        if b - a < 2.0 {
            a = 0.0;
            b = n - 1.0;
        }
        unit(sub(p[b as usize], p[a as usize]))
    }
    fn tan(&self, k: u8, skip: f64) -> Pt {
        self.tangent(k, skip, 10.0)
    }
    /// Points starting AT end k and running away from it.
    fn away(&self, k: u8, skip: f64) -> Vec<Pt> {
        let p: Vec<Pt> = if k == 1 { rev(&self.pts) } else { self.pts.clone() };
        let s = (skip.max(0.0) as usize).min(p.len());
        p[s..].to_vec()
    }
    fn length(&self) -> f64 {
        path_length(&self.pts)
    }
}

type End = (usize, u8);

fn pk(a: End, b: End) -> (End, End) {
    if a <= b { (a, b) } else { (b, a) }
}

/// A tracker's question: fit the arriving arm with a quadratic in its own frame, extrapolate it across the meeting
/// place, and measure how far the leaving arm lies from the prediction (rms px). None if undefined.
fn predict_err(arm_in: &[Pt], arm_out: &[Pt], span: f64, ahead: f64) -> Option<f64> {
    let a = prefix_within(arm_in, span);
    let c = prefix_within(arm_out, ahead);
    if a.len() < 8 || c.len() < 4 {
        return None;
    }
    let o = a[0];
    let t = sub(a[0], a[a.len() - 1]);
    let nt = norm(t);
    if nt < 1e-6 {
        return None;
    }
    let tu = [t[0] / nt, t[1] / nt];
    let nr = [-tu[1], tu[0]];
    let xa: Vec<f64> = a.iter().map(|&p| dot(sub(p, o), tu)).collect();
    let ya: Vec<f64> = a.iter().map(|&p| dot(sub(p, o), nr)).collect();
    let xc: Vec<f64> = c.iter().map(|&p| dot(sub(p, o), tu)).collect();
    let yc: Vec<f64> = c.iter().map(|&p| dot(sub(p, o), nr)).collect();
    if xc.iter().fold(0.0, |s, v| s + v) / xc.len() as f64 <= 0.0 {
        return None;
    }
    let co = polyfit(&xa, &ya, 2)?;
    let mut s = 0.0;
    for i in 0..xc.len() {
        s += (polyval(&co, xc[i]) - yc[i]).powi(2);
    }
    Some((s / xc.len() as f64).sqrt())
}

/// How well ONE smooth curve explains an arriving and a leaving branch: rms residual of a cubic through both in
/// their joint chord's frame.
fn smooth_cost(pa: &[Pt], pb: &[Pt]) -> Option<f64> {
    let a = prefix_within(pa, 30.0);
    let b = prefix_within(pb, 30.0);
    if a.len() < 5 || b.len() < 5 {
        return None;
    }
    fit_residual(&concat(&rev(&a), &b), 3)
}

fn fit_residual(q: &[Pt], deg: usize) -> Option<f64> {
    let c = centroid(q);
    let u0 = sub(q[q.len() - 1], q[0]);
    let n = norm(u0);
    if n < 1e-6 {
        return None;
    }
    let u = [u0[0] / n, u0[1] / n];
    let v = [-u[1], u[0]];
    let x: Vec<f64> = q.iter().map(|&p| dot(sub(p, c), u)).collect();
    let y: Vec<f64> = q.iter().map(|&p| dot(sub(p, c), v)).collect();
    if js::max_of(x.iter().copied()) - js::min_of(x.iter().copied()) < 1e-6 {
        return None;
    }
    let co = polyfit(&x, &y, deg)?;
    let mut s = 0.0;
    for i in 0..x.len() {
        s += (polyval(&co, x[i]) - y[i]).powi(2);
    }
    Some((s / x.len() as f64).sqrt())
}

/// Perfect (or one-left-out, for odd counts) matchings of the branch ends, in the research's generation order.
/// Contours: only non-crossing ones in the cyclic order around the place.
fn matchings(seq: &[usize], contour: bool) -> Vec<Vec<(usize, usize)>> {
    let without = |k: usize| -> Vec<usize> { seq.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, &v)| v).collect() };
    let mut out = Vec::new();
    if contour {
        if seq.is_empty() {
            return vec![Vec::new()];
        }
        if seq.len() % 2 == 1 {
            for k in 0..seq.len() {
                out.extend(matchings(&without(k), true));
            }
            return out;
        }
        let a = seq[0];
        let mut k = 1;
        while k < seq.len() {
            for left in matchings(&seq[1..k], true) {
                for right in matchings(&seq[k + 1..], true) {
                    let mut m = vec![(a, seq[k])];
                    m.extend(left.iter().copied());
                    m.extend(right);
                    out.push(m);
                }
            }
            k += 2;
        }
        return out;
    }
    if seq.len() < 2 {
        return vec![Vec::new()];
    }
    if seq.len() % 2 == 1 {
        for k in 0..seq.len() {
            out.extend(matchings(&without(k), false));
        }
        return out;
    }
    let a = seq[0];
    for k in 1..seq.len() {
        let mut rest: Vec<usize> = seq[1..k].to_vec();
        rest.extend_from_slice(&seq[k + 1..]);
        for m in matchings(&rest, false) {
            let mut mm = vec![(a, seq[k])];
            mm.extend(m);
            out.push(mm);
        }
    }
    out
}

fn best_matching(n: usize, cost: &[Vec<f64>], contour: bool, angles: &[f64]) -> (Vec<(usize, usize)>, f64, f64) {
    let mut order: Vec<usize> = (0..n).collect();
    if contour {
        js::sort_by(&mut order, |&i, &j| angles[i] - angles[j]);
    }
    let mut seen: HashSet<Vec<(usize, usize)>> = HashSet::new();
    let mut results: Vec<(f64, Vec<(usize, usize)>)> = Vec::new();
    for (count, m) in matchings(&order, contour).into_iter().enumerate() {
        if count + 1 > 20000 {
            break;
        }
        let mut key: Vec<(usize, usize)> = m.iter().map(|&(a, b)| if a < b { (a, b) } else { (b, a) }).collect();
        key.sort();
        if !seen.insert(key) {
            continue;
        }
        let mut c = n as f64 - 2.0 * m.len() as f64;
        for &(i, j) in &m {
            c += cost[i][j];
        }
        results.push((c, m));
    }
    if results.is_empty() {
        return (Vec::new(), 0.0, 0.0);
    }
    js::sort_by(&mut results, |a, b| a.0 - b.0);
    let best = results[0].0;
    let runner = if results.len() > 1 { results[1].0 } else { best + 99.0 };
    (results.swap_remove(0).1, best, runner)
}

/// Find lines inside `b`. The image is CROPPED to the box (plus a margin for the background estimate and the
/// ridge filters) before any image work: every stage is per-pixel, and ink can only be inside the box anyway.
pub fn find_lines(rgba: &[u8], w: usize, h: usize, colour: Rgb, b: Box, opts: &FindLinesOptions) -> FindLinesResult {
    let m = 16.0;
    let x0 = js::max(0.0, js::min(b.x0, b.x1).floor() - m);
    let y0 = js::max(0.0, js::min(b.y0, b.y1).floor() - m);
    let x1 = js::min(w as f64 - 1.0, js::max(b.x0, b.x1).ceil() + m);
    let y1 = js::min(h as f64 - 1.0, js::max(b.y0, b.y1).ceil() + m);
    if !(x1 > x0) || !(y1 > y0) {
        return FindLinesResult { lines: vec![], label_ink: vec![], unresolved: vec![], places: vec![], line_width: 1.5 };
    }
    let (cw, ch) = ((x1 - x0 + 1.0) as usize, (y1 - y0 + 1.0) as usize);
    let (x0u, y0u, x1u) = (x0 as usize, y0 as usize, x1 as usize);
    note("lines looked for", || json!({ "color": colour, "from": [x0, y0] }));
    let mut crop = vec![0u8; cw * ch * 4];
    for y in 0..ch {
        let src = &rgba[((y0u + y) * w + x0u) * 4..((y0u + y) * w + x1u + 1) * 4];
        crop[y * cw * 4..y * cw * 4 + src.len()].copy_from_slice(src);
    }
    let shift = |q: &Box| Box { x0: q.x0 - x0, y0: q.y0 - y0, x1: q.x1 - x0, y1: q.y1 - y0 };
    let sub_opts = FindLinesOptions { masks: opts.masks.iter().map(shift).collect(), ..opts.clone() };
    let res = find_lines_in_crop(&crop, cw, ch, colour, shift(&b), &sub_opts);
    let back = |p: Pt| -> Pt { [p[0] + x0, p[1] + y0] };
    FindLinesResult {
        lines: res
            .lines
            .into_iter()
            .map(|l| FoundLine { points: l.points.into_iter().map(back).collect(), gaps: l.gaps.into_iter().map(|(a, b)| (back(a), back(b))).collect(), ..l })
            .collect(),
        label_ink: res.label_ink.into_iter().map(|q| q.into_iter().map(back).collect()).collect(),
        unresolved: res.unresolved.into_iter().map(|q| q.into_iter().map(back).collect()).collect(),
        places: res.places.into_iter().map(|p| Place { at: back(p.at), ..p }).collect(),
        line_width: res.line_width,
    }
}

/// The lines without the rims of the markers on them. A dot wider than the paper is looked for in is found hollow: the
/// line goes along one side of its rim, and the other side is left as a short piece. Such a piece is wholly on one
/// solid mark, which a longer line reaches too.
pub fn without_marker_rims(mut res: FindLinesResult, rgba: &[u8], w: usize, h: usize, colour: Rgb) -> FindLinesResult {
    let extent: Vec<f64> = res.lines.iter().map(|l| bbox_ext(&l.points)).collect();
    let solid = |x: usize, y: usize| (0..3).all(|k| (f64::from(rgba[(y * w + x) * 4 + k]) - colour[k]).abs() < 60.0);
    // how far the ink reaches round a pixel, as a square: enough to tell a mark from a line
    let reach = |x: usize, y: usize| {
        (0..20).take_while(|r| x >= *r && y >= *r && x + r < w && y + r < h && (0..=2 * r).all(|t| solid(x - r + t, y - r) && solid(x - r + t, y + r) && solid(x - r, y - r + t) && solid(x + r, y - r + t))).count()
    };
    let rim = |i: usize| {
        let points = &res.lines[i].points;
        if extent[i] > 40.0 || points.is_empty() {
            return false;
        }
        let side = |k: usize, of: usize| {
            let (low, high) = points.iter().fold((f64::INFINITY, 0.0f64), |s, p| (s.0.min(p[k]), s.1.max(p[k])));
            (low - 6.0).max(0.0) as usize..((high + 7.0).max(0.0) as usize).min(of)
        };
        let Some((r, at)) = side(1, h).flat_map(|y| side(0, w).map(move |x| (x, y))).map(|(x, y)| (reach(x, y), [x as f64, y as f64])).max_by_key(|m| m.0) else { return false };
        let on = |p: &Pt| norm(sub(*p, at)) <= 1.5 * r as f64 + 2.0;
        r >= 4 && points.iter().all(on) && (0..res.lines.len()).any(|j| extent[j] > 2.0 * extent[i] && res.lines[j].points.iter().any(on))
    };
    let left: Vec<bool> = (0..res.lines.len()).map(|i| !rim(i)).collect();
    if left.iter().all(|l| *l) {
        return res;
    }
    let now: Vec<usize> = left.iter().scan(0, |n, l| Some(std::mem::replace(n, *n + usize::from(*l)))).collect();
    res.places.retain(|p| p.lines.iter().all(|l| left[*l]));
    for p in &mut res.places {
        p.lines.iter_mut().for_each(|l| *l = now[*l]);
    }
    let mut keep = left.iter();
    res.lines.retain(|_| *keep.next().unwrap_or(&true));
    res
}

/// Does a dot stand on paper? A dot of a dotted line is drawn on the plot's background; a fleck of this ink's
/// color against ANOTHER ink is that ink's anti-aliased edge. The paper is the crop's commonest color (looked up
/// once, and only when a dot is asked about); another ink is a pixel outside this color's mask and far from it.
fn on_paper<'a>(rgba: &'a [u8], w: usize, h: usize, mask: &'a [u8]) -> impl FnMut(&[usize]) -> bool + 'a {
    let mut paper: Option<Rgb> = None;
    move |pix: &[usize]| {
        let mut foreign = 0;
        let mut seen: HashSet<usize> = HashSet::new();
        for &i in pix {
            let (x, y) = ((i % w) as isize, (i / w) as isize);
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let (xx, yy) = (x + dx, y + dy);
                    if xx < 0 || yy < 0 || xx >= w as isize || yy >= h as isize {
                        continue;
                    }
                    let j = yy as usize * w + xx as usize;
                    if mask[j] != 0 || !seen.insert(j) {
                        continue;
                    }
                    let p = *paper.get_or_insert_with(|| paper_colour(rgba, w, h));
                    let d = js::max(js::max((rgba[j * 4] as f64 - p[0]).abs(), (rgba[j * 4 + 1] as f64 - p[1]).abs()), (rgba[j * 4 + 2] as f64 - p[2]).abs());
                    if d > 80.0 {
                        foreign += 1;
                    }
                }
            }
        }
        foreign < 3
    }
}

/// An insertion-ordered map from a region to the branch ends there, as the TypeScript's Map iterates.
#[derive(Default)]
struct EndsAt {
    keys: Vec<usize>,
    ends: HashMap<usize, Vec<End>>,
}

impl EndsAt {
    fn push(&mut self, r: usize, e: End) {
        self.ends
            .entry(r)
            .or_insert_with(|| {
                self.keys.push(r);
                Vec::new()
            })
            .push(e);
    }
    fn len_of(&self, r: usize) -> usize {
        self.ends.get(&r).map_or(0, |v| v.len())
    }
}

/// The links made between piece ends: partners, the bridge points between them, and the gaps bridged.
#[derive(Default)]
struct Links {
    partner: HashMap<End, End>,
    bridges: HashMap<(End, End), Vec<Pt>>,
    gaps: HashMap<(End, End), (Pt, Pt)>,
}

impl Links {
    fn link(&mut self, a: End, b: End, br: Vec<Pt>, gap: Option<(Pt, Pt)>) {
        self.partner.insert(a, b);
        self.partner.insert(b, a);
        self.bridges.insert(pk(a, b), br);
        if let Some(g) = gap {
            self.gaps.insert(pk(a, b), g);
        }
    }
    fn has(&self, e: End) -> bool {
        self.partner.contains_key(&e)
    }
}

fn bbox_ext(pts: &[Pt]) -> f64 {
    let (mut mnx, mut mny, mut mxx, mut mxy) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        mnx = js::min(mnx, p[0]);
        mny = js::min(mny, p[1]);
        mxx = js::max(mxx, p[0]);
        mxy = js::max(mxy, p[1]);
    }
    js::hypot2(mxx - mnx, mxy - mny)
}

/// How far outside the plot a line along its edge can have its ink.
const BESIDE_EDGE: f64 = 3.0;
/// The share of a side its frame covers in its own ink.
const FRAMED: f64 = 0.7;
/// Ink along a side for longer than this is no tick on it.
const NO_TICK: usize = 8;

/// The frame and its ticks are kept out of a mask by staying clear of the plot's edges. A line can run along an edge
/// too: where no frame is drawn there in the line's own ink, the ink along that side is part of the line.
fn add_along_the_edges(mask: &mut [u8], near: &[u8], w: usize, h: usize, b: &Box) {
    let reach = 3.0 + BESIDE_EDGE;
    for (level, edge, outward) in [(true, b.y0, -1.0), (true, b.y1, 1.0), (false, b.x0, -1.0), (false, b.x1, 1.0)] {
        let (from, to, across) = if level { (b.x0, b.x1, h) } else { (b.y0, b.y1, w) };
        let (from, to) = (js::max(0.0, from.ceil()) as usize, (to.floor() as usize + 1).min(if level { w } else { h }));
        let strip: Vec<usize> = (0..=reach as usize).map(|k| edge.round() + outward * (BESIDE_EDGE - k as f64)).filter(|c| *c >= 0.0 && (*c as usize) < across).map(|c| c as usize).collect();
        let at = |a: usize, c: usize| if level { c * w + a } else { a * w + c };
        if to <= from || strip.iter().any(|&c| (from..to).filter(|&a| near[at(a, c)] != 0).count() as f64 >= FRAMED * (to - from) as f64) {
            continue;
        }
        let mut a = from;
        while a < to {
            let end = (a..to).find(|&q| strip.iter().all(|&c| near[at(q, c)] == 0)).unwrap_or(to);
            if end - a >= NO_TICK {
                (a..end).for_each(|q| strip.iter().for_each(|&c| mask[at(q, c)] |= near[at(q, c)]));
            }
            a = end + 1;
        }
    }
}

fn find_lines_in_crop(rgba: &[u8], w: usize, h: usize, colour: Rgb, bx: Box, opts: &FindLinesOptions) -> FindLinesResult {
    let contour = opts.contour;
    let masks = &opts.masks;
    let mut paper = paper_of(rgba, w, h);
    let cov = ink_coverage(colour, 9, &mut paper, w, h);
    // WHEN EACH LEVEL HAS ITS OWN COLOR, THE RESIDUAL MUST BE TIGHT: on a viridis contour plot the next level's
    // line sits only ~22 from the picked one, so with 70 one press took four levels' lines. The tolerance is then
    // MEASURED from the figure: how much the picked ink's own solid pixels stray from a pure mix.
    let res_tol = opts.residual_tolerance.unwrap_or_else(|| if opts.colours_are_levels { own_ink_residual(rgba, w, colour, &cov, &bx) } else { 70.0 });
    let mut mask = line_mask(&cov, w, h, &bx, masks, 0.3, res_tol, 3.0);
    if !contour {
        let near = line_mask(&cov, w, h, &bx, masks, 0.3, res_tol, -BESIDE_EDGE);
        add_along_the_edges(&mut mask, &near, w, h, &bx);
    }
    // Another series' anti-aliased edge can sit as close to a mix of this ink as the per-coverage tolerance
    // allows; where the other inks are known, the nearer mix decides whose pixel it is.
    for &other in &opts.other_inks {
        let oc = ink_coverage(other, 9, &mut paper, w, h);
        for i in 0..mask.len() {
            if mask[i] != 0 && oc.alpha[i] > 0.3 && oc.residual[i] < cov.residual[i] {
                mask[i] = 0;
            }
        }
    }
    let skel = skeletonize(&mask, w, h);
    let (nodes, mut edges) = skeleton_graph(&skel, w, h);
    let dt = distance_transform(&mask, w, h);
    let lw = {
        let mut v: Vec<f64> = Vec::new();
        for e in &edges {
            if e.pix.len() > 4 {
                for p in &e.pix[2..e.pix.len() - 2] {
                    v.push(dt[p[0] as usize * w + p[1] as usize]);
                }
            }
        }
        if v.is_empty() {
            1.5
        } else {
            js::sort_numbers(&mut v);
            let n = v.len();
            let med = if n % 2 == 1 { v[(n - 1) / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
            js::max(1.0, 2.0 * med - 1.0)
        }
    };

    // --- 2. where lines CROWD, the ridge chains take over from the centerline
    let mut crowd: Option<Vec<u8>> = None;
    if contour {
        // the same residual as the mask: one rule for what counts as this ink
        let rp = ridge_points(&cov, w, h, &bx, 0.7, 0.03, 3.0, 0.12, res_tol);
        let mut cr = vec![0u8; w * h];
        if rp.count > 0 {
            let cell = Opts::CROWD_R;
            let cell_of = |i: usize| ((rp.px[i] / cell).floor() as i64, (rp.py[i] / cell).floor() as i64);
            let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
            for i in 0..rp.count {
                grid.entry(cell_of(i)).or_default().push(i);
            }
            for i in 0..rp.count {
                let (cx, cy) = cell_of(i);
                let mut list: Vec<usize> = Vec::new();
                for a in -1..=1 {
                    for b in -1..=1 {
                        if let Some(g) = grid.get(&(cx + a, cy + b)) {
                            for &j in g {
                                if js::hypot2(rp.px[j] - rp.px[i], rp.py[j] - rp.py[i]) <= Opts::CROWD_R {
                                    list.push(j);
                                }
                            }
                        }
                    }
                }
                for &j in &list {
                    let (vx, vy) = (rp.px[j] - rp.px[i], rp.py[j] - rp.py[i]);
                    let lat = (vx * rp.dy[i] - vy * rp.dx[i]).abs();
                    if lat > 1.0 && (rp.dx[i] * rp.dx[j] + rp.dy[i] * rp.dy[j]).abs() > 0.8 {
                        let (x, y) = (round_half_even(rp.px[i]), round_half_even(rp.py[i]));
                        if x >= 0.0 && y >= 0.0 && x < w as f64 && y < h as f64 {
                            cr[y as usize * w + x as usize] = 1;
                        }
                        break;
                    }
                }
            }
        }
        // only real crowds, not one stray pair
        let (lab, count) = label(&dilate_cross(&cr, w, h, 2), w, h, false);
        let mut size = vec![0i32; count + 1];
        for i in 0..w * h {
            if cr[i] != 0 {
                size[lab[i] as usize] += 1;
            }
        }
        let mut big = vec![0u8; w * h];
        let mut any = false;
        for i in 0..w * h {
            if lab[i] != 0 && size[lab[i] as usize] >= Opts::CROWD_MIN {
                big[i] = 1;
                any = true;
            }
        }
        if any {
            let cmask = dilate_cross(&big, w, h, 3);
            let in_r = |y: f64, x: f64| -> bool {
                let (yy, xx) = (round_half_even(y), round_half_even(x));
                yy >= 0.0 && xx >= 0.0 && yy < h as f64 && xx < w as f64 && cmask[yy as usize * w + xx as usize] == 1
            };
            let mut next: Vec<GraphEdge> = Vec::new();
            for e in &edges {
                let mut run: Vec<Yx> = Vec::new();
                let mut start_is_orig = true;
                for p in &e.pix {
                    if !in_r(p[0], p[1]) {
                        run.push(*p);
                    } else {
                        if run.len() >= 2 {
                            next.push(GraphEdge { a: if start_is_orig { e.a } else { None }, b: None, pix: run.clone(), is_loop: false });
                        }
                        run.clear();
                        start_is_orig = false;
                    }
                }
                if run.len() >= 2 {
                    next.push(GraphEdge { a: if start_is_orig { e.a } else { None }, b: e.b, pix: run, is_loop: start_is_orig && e.is_loop });
                }
            }
            for c in ridge_chains_default(&rp) {
                let mut run: Vec<Yx> = Vec::new();
                for &i in &c {
                    let (x, y) = (rp.px[i], rp.py[i]);
                    if in_r(y, x) {
                        run.push([y, x]);
                    } else {
                        if run.len() >= 2 {
                            next.push(GraphEdge { a: None, b: None, pix: run.clone(), is_loop: false });
                        }
                        run.clear();
                    }
                }
                if run.len() >= 2 {
                    next.push(GraphEdge { a: None, b: None, pix: run, is_loop: false });
                }
            }
            edges = next;
            crowd = Some(cmask);
        }
    }
    let on_frame = |p: Pt| -> bool { js::min_of([p[0] - bx.x0, bx.x1 - p[0], p[1] - bx.y0, bx.y1 - p[1]]) < 3.0 + 3.0 + lw };

    // --- prune spurs: short end-to-junction whiskers
    let spur = Opts::SPUR * lw + 3.0;
    let mut deg: HashMap<usize, usize> = HashMap::new();
    for e in &edges {
        for k in [e.a, e.b].into_iter().flatten() {
            *deg.entry(k).or_insert(0) += 1;
        }
    }
    edges.retain(|e| {
        let (Some(a), Some(b)) = (e.a, e.b) else { return true };
        if e.pix.len() as f64 >= spur {
            return true;
        }
        let (ka, kb) = (nodes[a].kind, nodes[b].kind);
        !((ka == NodeKind::End && kb == NodeKind::Junc && deg[&b] >= 3) || (kb == NodeKind::End && ka == NodeKind::Junc && deg[&a] >= 3))
    });

    // --- meeting places: junctions joined by short chains are ONE place
    let region_len = if contour { Opts::REGION * lw + 4.0 } else { js::max(Opts::REGION * lw + 4.0, Opts::COMPLEX_LEN) };
    let mut parent: Vec<usize> = (0..nodes.len()).collect();
    fn find(parent: &mut [usize], mut k: usize) -> usize {
        while parent[k] != k {
            parent[k] = parent[parent[k]];
            k = parent[k];
        }
        k
    }
    let is_junc = |k: Option<usize>| -> bool { k.is_some_and(|k| nodes[k].kind == NodeKind::Junc) };
    let mut piece_edges: Vec<&GraphEdge> = Vec::new();
    for e in &edges {
        if is_junc(e.a) && is_junc(e.b) && (e.pix.len() as f64) < region_len {
            let ra = find(&mut parent, e.a.unwrap());
            let rb = find(&mut parent, e.b.unwrap());
            parent[ra] = rb;
        } else {
            piece_edges.push(e);
        }
    }
    let mut pcs: Vec<Piece> = Vec::new();
    for e in piece_edges {
        let pts = xy_of(&e.pix);
        if pts.len() < 2 {
            continue;
        }
        let mut pc = Piece::new(pts);
        pc.node = [e.a, e.b];
        pc.is_loop = e.is_loop;
        pcs.push(pc);
    }
    let mut ends_at = EndsAt::default();
    for (i, pc) in pcs.iter().enumerate() {
        for k in [0u8, 1] {
            let nd = pc.node[k as usize];
            if is_junc(nd) {
                let r = find(&mut parent, nd.unwrap());
                ends_at.push(r, (i, k));
            }
        }
    }
    let mut lk = Links::default();
    let skip = round_half_even(lw) + 1.0;
    let mut places: Vec<(PlaceKind, Pt)> = Vec::new();

    // --- 4. SHARED STRETCH: Y, one stroke, Y
    let mut handled: HashSet<usize> = HashSet::new();
    let n_orig = pcs.len();
    for ei in 0..n_orig {
        let [n0, n1] = pcs[ei].node;
        if !is_junc(n0) || !is_junc(n1) {
            continue;
        }
        let (r1, r2) = (find(&mut parent, n0.unwrap()), find(&mut parent, n1.unwrap()));
        if r1 == r2 || ends_at.len_of(r1) != 3 || ends_at.len_of(r2) != 3 {
            continue;
        }
        if handled.contains(&r1) || handled.contains(&r2) {
            continue;
        }
        let o1: Vec<End> = ends_at.ends[&r1].iter().copied().filter(|&b| b != (ei, 0)).collect();
        let o2: Vec<End> = ends_at.ends[&r2].iter().copied().filter(|&b| b != (ei, 1)).collect();
        if o1.len() != 2 || o2.len() != 2 {
            continue;
        }
        let pc = pcs[ei].clone();
        let te0 = pc.tan(0, skip);
        let te1 = pc.tan(1, skip);
        let t1: Vec<Pt> = o1.iter().map(|&(i, k)| pcs[i].tan(k, skip)).collect();
        let t2: Vec<Pt> = o2.iter().map(|&(i, k)| pcs[i].tan(k, skip)).collect();
        if js::max_of(t1.iter().map(|&t| 1.0 + dot(t, te0))) > Opts::MAX_TURN || js::max_of(t2.iter().map(|&t| 1.0 + dot(t, te1))) > Opts::MAX_TURN {
            continue;
        }
        let turn = |a: usize, c: usize| 1.0 + dot(t1[a], t2[c]);
        let c_keep = turn(0, 0) + turn(1, 1);
        let c_swap = turn(0, 1) + turn(1, 0);
        // Some(true) keep, Some(false) swap
        let mut choice: Option<bool> = None;
        let mut foretold: Option<[f64; 2]> = None;
        if contour {
            let d = unit(sub(pc.pts[pc.pts.len() - 1], pc.pts[0]));
            let side = |b: End| -> f64 {
                let pts = if b.1 == 0 { pcs[b.0].pts.clone() } else { rev(&pcs[b.0].pts) };
                let q = sub(pts[(pts.len() - 1).min(8)], if o1.contains(&b) { pc.end(0) } else { pc.end(1) });
                js::sign(d[0] * q[1] - d[1] * q[0])
            };
            let s1: Vec<f64> = o1.iter().map(|&b| side(b)).collect();
            let s2: Vec<f64> = o2.iter().map(|&b| side(b)).collect();
            if !s1.iter().chain(s2.iter()).any(|&s| s == 0.0) && s1[0] != s1[1] && s2[0] != s2[1] {
                choice = Some(s1[0] == s2[0]);
            }
        } else {
            // predict across the stretch, as a tracker does
            let arm_pts = |b: End| pcs[b.0].away(b.1, skip);
            let pe = |a: usize, c: usize| -> Option<f64> {
                let far = pc.length() + 40.0;
                let v1 = predict_err(&arm_pts(o1[a]), &concat(&pc.pts, &arm_pts(o2[c])), 80.0, far);
                let v2 = predict_err(&arm_pts(o2[c]), &concat(&rev(&pc.pts), &arm_pts(o1[a])), 80.0, far);
                let vv: Vec<f64> = [v1, v2].into_iter().flatten().collect();
                if vv.is_empty() { None } else { Some(vv.iter().fold(0.0, |s, v| s + v) / vv.len() as f64) }
            };
            let (pkp, psp) = ([pe(0, 0), pe(1, 1)], [pe(0, 1), pe(1, 0)]);
            if pkp.iter().chain(psp.iter()).all(|v| v.is_some()) {
                let (kk, ss) = (pkp[0].unwrap() + pkp[1].unwrap(), psp[0].unwrap() + psp[1].unwrap());
                foretold = Some([kk, ss]);
                if js::min(kk, ss) < Opts::PREDICT_RATIO * js::max(kk, ss) {
                    choice = Some(kk < ss);
                }
            }
            if choice.is_none() && (c_keep - c_swap).abs() >= Opts::SHARED_MARGIN {
                choice = Some(c_keep < c_swap);
            } else if choice.is_none() {
                let arm = |b: End, span: f64| -> Option<Vec<Pt>> {
                    let p = pcs[b.0].away(b.1, skip);
                    if p.len() < 2 { None } else { Some(prefix_within(&p, span)) }
                };
                let fit4 = |a: usize, c: usize| -> Option<f64> {
                    let (aa, cc) = (arm(o1[a], 40.0)?, arm(o2[c], 40.0)?);
                    if aa.len() < 5 || cc.len() < 5 {
                        return None;
                    }
                    fit_residual(&concat(&concat(&rev(&aa), &pc.pts), &cc), 4)
                };
                // how the gap GROWS away from the touch: ~s^2 a tangent touch, ~s a crossing
                let growth = |arms: &[End], base: f64| -> Option<f64> {
                    let (a, b) = (arm(arms[0], 90.0)?, arm(arms[1], 90.0)?);
                    if a.len() < 8 || b.len() < 8 {
                        return None;
                    }
                    let d_b = nearest_distances(&a, &b);
                    let mut s_a = vec![base];
                    for i in 1..a.len() {
                        s_a.push(s_a[i - 1] + norm(sub(a[i], a[i - 1])));
                    }
                    let (mut lx, mut ly) = (Vec::new(), Vec::new());
                    for i in 0..a.len() {
                        if d_b[i] > 1.5 && s_a[i] > 2.0 {
                            lx.push(js::ln(s_a[i]));
                            ly.push(js::ln(d_b[i]));
                        }
                    }
                    if lx.len() < 6 {
                        return None;
                    }
                    polyfit(&lx, &ly, 1).map(|c| c[0])
                };
                let ls = pc.length() / 2.0 + skip;
                let (g1, g2) = (growth(&o1, ls), growth(&o2, ls));
                if let (Some(g1), Some(g2)) = (g1, g2) {
                    let d = unit(sub(pc.pts[pc.pts.len() - 1], pc.pts[0]));
                    let rel_side = |arms: &[End]| -> f64 {
                        let (a, b) = (arm(arms[0], 90.0).unwrap(), arm(arms[1], 90.0).unwrap());
                        let k = a.len().min(b.len()) as isize - 1;
                        if k < 4 {
                            return 0.0;
                        }
                        let q = sub(a[k as usize], b[k as usize]);
                        js::sign(d[0] * q[1] - d[1] * q[0])
                    };
                    let (r1s, r2s) = (rel_side(&o1), rel_side(&o2));
                    if r1s != 0.0 && r2s != 0.0 {
                        let same = r1s == r2s;
                        if js::max(g1, g2) > Opts::RUNALONG_P {
                            // a long coincident stretch, not a touch
                        } else if js::min(g1, g2) > Opts::TOUCH_P {
                            choice = Some(same);
                        } else if js::max(g1, g2) < Opts::CROSS_P {
                            choice = Some(!same);
                        }
                    }
                }
                let (k1, k2, s1, s2) = (fit4(0, 0), fit4(1, 1), fit4(0, 1), fit4(1, 0));
                if let (None, Some(k1), Some(k2), Some(s1), Some(s2)) = (choice, k1, k2, s1, s2) {
                    let (kr, sr) = (k1 + k2, s1 + s2);
                    if js::min(kr, sr) < Opts::SMOOTH_RATIO * js::max(kr, sr) {
                        choice = Some(kr < sr);
                    }
                }
            }
        }
        note("shared stretch", || json!({ "at": [pc.end(0), pc.end(1)], "piece": ei, "one side": o1, "other side": o2, "turns": [c_keep, c_swap], "foretold": foretold, "as listed": choice }));
        let Some(keep) = choice else { continue };
        let pairs: [(usize, usize); 2] = if keep { [(0, 0), (1, 1)] } else { [(0, 1), (1, 0)] };
        let mut twin = Piece::new(pc.pts.clone());
        twin.node = pc.node;
        twin.shared = true;
        pcs[ei].shared = true;
        pcs.push(twin);
        let ti = pcs.len() - 1;
        for (idx, &(a, c)) in pairs.iter().enumerate() {
            let e = if idx == 0 { ei } else { ti };
            let (aa, cc) = (o1[a], o2[c]);
            for (x, y) in [(aa, (e, 0u8)), ((e, 1u8), cc)] {
                let br = vec![pcs[x.0].end(x.1), pcs[y.0].end(y.1)];
                lk.link(x, y, br, None);
            }
        }
        handled.insert(r1);
        handled.insert(r2);
        places.push((PlaceKind::Bridge, centroid(&pc.pts)));
    }

    // --- A NARROW PEAK'S TIP: where a curve turns back sharply, its two flanks fuse into one stroke, twice as
    // thick, running on to the tip. The skeleton shows two arms arriving side by side and a thick stub carrying
    // on to a free end. The curve runs down the stub to the tip and back up it: the stub is ink the two flanks
    // share, so it is walked twice, as the shared stretch's twin is.
    let line_dt = (lw + 1.0) / 2.0;
    let thickness = |pc: &Piece| -> f64 {
        if pc.pts.len() < 3 {
            return 0.0;
        }
        let mut ds: Vec<f64> = pc.pts[1..pc.pts.len() - 1]
            .iter()
            .map(|p| {
                let idx = round_half_even(p[1]) * w as f64 + round_half_even(p[0]);
                if idx >= 0.0 && idx < dt.len() as f64 { dt[idx as usize] } else { 0.0 }
            })
            .collect();
        js::sort_numbers(&mut ds);
        ds[ds.len() / 2]
    };
    let read_through_tip = |reg: usize, br: &[End], pcs: &mut Vec<Piece>, lk: &mut Links, handled: &mut HashSet<usize>| -> bool {
        if br.len() < 3 {
            return false;
        }
        // a stub: a piece of this meeting whose far end is free and inside the plot, its ink two strokes fused (half
        // again as thick as a line, and no thicker than three: a filled marker is thicker)
        let is_stub = |&(i, k): &End| -> bool {
            let pc = &pcs[i];
            let far = pc.node[1 - k as usize];
            if is_junc(far) || on_frame(pc.end(1 - k)) {
                return false;
            }
            let th = thickness(pc);
            th >= 1.5 * line_dt && th <= 3.0 * line_dt
        };
        let (mut stubs, mut arms): (Vec<End>, Vec<End>) = (Vec::new(), Vec::new());
        for b in br {
            if is_stub(b) { stubs.push(*b) } else { arms.push(*b) }
        }
        if arms.len() != 2 || stubs.is_empty() {
            return false;
        }
        let t = |b: End, pcs: &Vec<Piece>| pcs[b.0].tan(b.1, skip);
        let (ta, tb) = (t(arms[0], pcs), t(arms[1], pcs));
        let side = dot(ta, tb);
        // the arms arrive side by side (one tip), or from either side of a blob; anything between is not this
        if side > -0.5 && side < 0.5 {
            return false;
        }
        if side >= 0.5 && !stubs.iter().any(|&s| dot(t(s, pcs), ta) < -0.5 && dot(t(s, pcs), tb) < -0.5) {
            return false;
        }
        // every stub is fused ink of this curve, walked out and back, in the order the curve meets them
        let mut tips_here = stubs.clone();
        let from = pcs[arms[0].0].end(arms[0].1);
        js::sort_by(&mut tips_here, |a, b| norm(sub(pcs[a.0].end(a.1), from)) - norm(sub(pcs[b.0].end(b.1), from)));
        let two_point = |x: End, y: End, pcs: &Vec<Piece>| vec![pcs[x.0].end(x.1), pcs[y.0].end(y.1)];
        let mut at: End = arms[0];
        for stub in tips_here {
            // the skeleton stops short of a fused tip by about the stroke's half width: carry on along the stub
            // through the ink, to half a line's width short of where the ink ends
            let tip_k = 1 - stub.1;
            let (dir, from) = {
                let pc = &pcs[stub.0];
                (pc.tangent(tip_k, 0.0, 6.0), pc.end(tip_k))
            };
            let mut last = 0.0;
            let mut s = 0.5;
            while s <= 4.0 * lw + 6.0 {
                let (x, y) = (round_half_even(from[0] + dir[0] * s), round_half_even(from[1] + dir[1] * s));
                if x < 0.0 || y < 0.0 || x >= w as f64 || y >= h as f64 || mask[y as usize * w + x as usize] == 0 {
                    break;
                }
                last = s;
                s += 0.5;
            }
            let reach = last - lw / 2.0;
            if reach >= 1.0 {
                let mut out: Vec<Pt> = Vec::new();
                let mut s = 1.0;
                while s <= reach {
                    out.push([from[0] + dir[0] * s, from[1] + dir[1] * s]);
                    s += 1.0;
                }
                let pc = &mut pcs[stub.0];
                if tip_k == 1 {
                    pc.pts.extend(out);
                } else {
                    out.reverse();
                    out.extend(pc.pts.iter().copied());
                    pc.pts = out;
                }
            }
            let mut twin = Piece::new(pcs[stub.0].pts.clone());
            twin.node = pcs[stub.0].node;
            twin.shared = true;
            pcs[stub.0].shared = true;
            pcs.push(twin);
            let ti = pcs.len() - 1;
            let (si, sk) = stub;
            let tip = 1 - sk;
            let br1 = two_point(at, stub, pcs);
            lk.link(at, stub, br1, None);
            let br2 = two_point((si, tip), (ti, tip), pcs);
            lk.link((si, tip), (ti, tip), br2, None);
            at = (ti, sk);
        }
        let br3 = two_point(at, arms[1], pcs);
        lk.link(at, arms[1], br3, None);
        // no place to check is listed here, unlike a bridge: nothing is filled in, the stub is the figure's own ink
        handled.insert(reg);
        true
    };

    // --- 3. pair the branch ends at each meeting place
    for ki in 0..ends_at.keys.len() {
        let reg = ends_at.keys[ki];
        let br = ends_at.ends[&reg].clone();
        if handled.contains(&reg) || br.len() < 2 {
            continue;
        }
        if !contour && read_through_tip(reg, &br, &mut pcs, &mut lk, &mut handled) {
            continue;
        }
        if br.len() > Opts::MAX_BRANCHES {
            note("meeting", || json!({ "at": centroid(&br.iter().map(|&(i, k)| pcs[i].end(k)).collect::<Vec<_>>()), "ends": br, "said": "too many ends" }));
            places.push((PlaceKind::Split, centroid(&br.iter().map(|&(i, k)| pcs[i].end(k)).collect::<Vec<_>>())));
            continue;
        }
        let t: Vec<Pt> = br.iter().map(|&(i, k)| pcs[i].tan(k, skip)).collect();
        let e: Vec<Pt> = br.iter().map(|&(i, k)| pcs[i].end(k)).collect();
        let c = centroid(&e);
        let ang: Vec<f64> = e.iter().map(|p| js::atan2(p[1] - c[1], p[0] - c[0])).collect();
        let n = br.len();
        let away: Vec<Vec<Pt>> = br.iter().map(|&(i, k)| pcs[i].away(k, skip)).collect();
        let mut cost: Vec<Vec<f64>> = Vec::new();
        for i in 0..n {
            let mut row = Vec::new();
            for j in 0..n {
                let mut v = 1.0 + dot(t[i], t[j]);
                if i != j {
                    if let Some(sc) = smooth_cost(&away[i], &away[j]) {
                        v += (Opts::SMOOTH_W * sc) / js::max(lw, 1.0);
                    }
                    if !contour {
                        let pv: Vec<f64> = [predict_err(&away[i], &away[j], 80.0, 40.0), predict_err(&away[j], &away[i], 80.0, 40.0)].into_iter().flatten().collect();
                        if !pv.is_empty() {
                            v += (Opts::PREDICT_W * (pv.iter().fold(0.0, |s, x| s + x) / pv.len() as f64)) / js::max(lw, 1.0);
                        }
                    }
                }
                row.push(v);
            }
            cost.push(row);
        }
        let (pairs, best, runner) = best_matching(n, &cost, contour, &ang);
        note("meeting", || {
            let joined: Vec<_> = pairs.iter().map(|&(i, j)| json!({ "ends": [br[i], br[j]], "cost": cost[i][j], "too sharp": cost[i][j] > Opts::MAX_TURN })).collect();
            json!({ "at": c, "ends": br, "pairs": joined, "best": best, "next best": runner.is_finite().then_some(runner), "said": if runner - best < Opts::MARGIN { "unsure" } else { "joined" } })
        });
        if runner - best < Opts::MARGIN {
            // unsure: every branch stays its own line, and the place is reported
            places.push((PlaceKind::Split, c));
            continue;
        }
        for (i, j) in pairs {
            if cost[i][j] > Opts::MAX_TURN {
                continue;
            }
            lk.link(br[i], br[j], hermite_default(e[i], t[i], e[j], neg(t[j])), None);
        }
        if n > 2 {
            places.push((PlaceKind::Bridge, c));
        }
    }

    // --- 5/6. gaps: free ends that point at each other
    let is_loop_end = |pc: &Piece| -> bool {
        pc.node[0].is_none()
            && pc.node[1].is_none()
            && !pc.pts.is_empty()
            && (pc.pts[0][0] - pc.pts[pc.pts.len() - 1][0]).abs() < 1e-8
            && (pc.pts[0][1] - pc.pts[pc.pts.len() - 1][1]).abs() < 1e-8
    };
    let mut free: Vec<End> = Vec::new();
    for (i, pc) in pcs.iter().enumerate() {
        for k in [0u8, 1] {
            if lk.has((i, k)) {
                continue;
            }
            if pc.node[k as usize].is_none() && is_loop_end(pc) {
                continue;
            }
            free.push((i, k));
        }
    }
    free.retain(|&(i, k)| !on_frame(pcs[i].end(k)));
    let gmax = Opts::GAP_MAX * lw + 18.0;
    let at_edge = |m: &Box, p: Pt| m.x0 - 4.0 <= p[0] && p[0] <= m.x1 + 4.0 && m.y0 - 4.0 <= p[1] && p[1] <= m.y1 + 4.0;
    #[derive(Clone)]
    struct Cand {
        cost: f64,
        a: End,
        b: End,
        pe: Pt,
        te: Pt,
        pf: Pt,
        tf: Pt,
    }
    let mut cand: Vec<Cand> = Vec::new();
    let lens: Vec<f64> = pcs.iter().map(|p| p.length()).collect();
    for ai in 0..free.len() {
        crate::given_up::check();
        let (i, k) = free[ai];
        let (pe, te) = (pcs[i].end(k), pcs[i].tan(k, 1.0));
        for bi in ai + 1..free.len() {
            let (j, l) = free[bi];
            if j == i && lens[i] < Opts::SELF_CLOSE * norm(sub(pcs[j].end(l), pe)) + 30.0 {
                continue;
            }
            let (pf, tf) = (pcs[j].end(l), pcs[j].tan(l, 1.0));
            let g = sub(pf, pe);
            let ll = norm(g);
            if (ll > Opts::GAP_LABEL && masks.is_empty()) || ll < 1e-6 {
                continue;
            }
            let gh = [g[0] / ll, g[1] / ll];
            let mut across_mask = false;
            for m in masks {
                let mid = [(pe[0] + pf[0]) / 2.0, (pe[1] + pf[1]) / 2.0];
                if at_edge(m, pe) && at_edge(m, pf) && m.x0 <= mid[0] && mid[0] <= m.x1 && m.y0 <= mid[1] && mid[1] <= m.y1 {
                    across_mask = true;
                }
            }
            if ll > gmax && !across_mask {
                continue;
            }
            if contour {
                // the far end must sit ON the near end's line, not beside it
                let lat = js::max(cross(g, te).abs(), cross(g, tf).abs());
                let mx = round_half_even((pe[0] + pf[0]) / 2.0);
                let my = round_half_even((pe[1] + pf[1]) / 2.0);
                let crowded = crowd.as_ref().is_some_and(|c| {
                    let yy = js::min(js::max(my, 0.0), h as f64 - 1.0) as usize;
                    let xx = js::min(js::max(mx, 0.0), w as f64 - 1.0) as usize;
                    c[yy * w + xx] == 1
                });
                let tight = if crowded { [0.6, 0.06] } else { [0.8, 0.12] };
                if lat > tight[0] + tight[1] * ll {
                    continue;
                }
            }
            let (ca, cb, cc) = (1.0 - dot(te, gh), 1.0 - dot(tf, neg(gh)), 1.0 + dot(te, tf));
            if js::max(ca, cb) > Opts::GAP_ANGLE * 0.5 {
                continue;
            }
            // a SMALL piece joins only along the gap's chord: a dash does, a digit stroke does not
            let mut bad = false;
            for q in [i, j] {
                if contour && lens[q] < Opts::LABEL_EXT {
                    let qp = &pcs[q].pts;
                    let d = sub(qp[qp.len() - 1], qp[0]);
                    let nd = norm(d);
                    if nd < 2.0 || dot([d[0] / nd, d[1] / nd], gh).abs() < js::cos((Opts::DASH_ALIGN * PI) / 180.0) {
                        bad = true;
                    }
                }
            }
            if bad {
                continue;
            }
            cand.push(Cand { cost: ca + cb + 0.5 * cc + (0.3 * ll) / gmax, a: free[ai], b: free[bi], pe, te, pf, tf });
        }
    }
    js::sort_by(&mut cand, |x, y| x.cost - y.cost);

    // NO PASSING: on a CONTOUR plot a bridge never crosses another line. Curves may cross, so for them a dash-gap
    // bridge is not held to it.
    let mut owner_img = vec![-1i32; w * h];
    for (ii, pc) in pcs.iter().enumerate() {
        if lens[ii] < Opts::LABEL_EXT {
            continue;
        }
        let ext = bbox_ext(&pc.pts);
        if ext < Opts::LABEL_BOX && !lk.has((ii, 0)) && !lk.has((ii, 1)) && !on_frame(pc.pts[0]) && !on_frame(pc.pts[pc.pts.len() - 1]) {
            continue;
        }
        for p in &pc.pts {
            let (qx, qy) = (round_half_even(p[0]), round_half_even(p[1]));
            if qx >= 0.0 && qy >= 0.0 && qx < w as f64 && qy < h as f64 {
                owner_img[qy as usize * w + qx as usize] = ii as i32;
            }
        }
    }
    let passes = |br: &[Pt], i: usize, j: usize| -> bool {
        let (Some(&b0), Some(&b1)) = (br.first(), br.last()) else { return false };
        for &p in br {
            if norm(sub(p, b0)) <= 2.5 || norm(sub(p, b1)) <= 2.5 {
                continue;
            }
            let (qx, qy) = (round_half_even(p[0]), round_half_even(p[1]));
            if qx < 0.0 || qy < 0.0 || qx >= w as f64 || qy >= h as f64 {
                continue;
            }
            let hit = owner_img[qy as usize * w + qx as usize];
            if hit >= 0 && hit as usize != i && hit as usize != j {
                return true;
            }
        }
        false
    };

    if contour {
        // LABEL-CENTRIC (matplotlib clabel, in reverse): each label owns one gap; its two ends lie either side of it,
        // equally far, both pointing at it
        let small: Vec<usize> = (0..pcs.len()).filter(|&ii| lens[ii] < Opts::LABEL_EXT).collect();
        let groups = group_pieces(&small.iter().map(|&ii| pcs[ii].pts.clone()).collect::<Vec<_>>(), Opts::CHAR_GAP);
        let fe: Vec<End> = free.iter().copied().filter(|&(i, _)| lens[i] >= Opts::LABEL_EXT).collect();
        #[derive(Clone)]
        struct Opt {
            cost: f64,
            ea: End,
            eb: End,
            pa: Pt,
            ta: Pt,
            pb: Pt,
            tb: Pt,
        }
        let mut opts_l: Vec<Opt> = Vec::new();
        for g in &groups {
            let pts: Vec<Pt> = g.iter().flat_map(|&q| pcs[small[q]].pts.iter().copied()).collect();
            let c = centroid(&pts);
            let ext = bbox_ext(&pts);
            struct Near {
                e: End,
                p: Pt,
                t: Pt,
                d: f64,
            }
            let mut near: Vec<Near> = Vec::new();
            for &e in &fe {
                let p = pcs[e.0].end(e.1);
                let v = sub(c, p);
                let dist = norm(v);
                if dist < 1.0 || dist > ext / 2.0 + 4.0 * lw + 25.0 {
                    continue;
                }
                let t = pcs[e.0].tan(e.1, 1.0);
                if dot(t, [v[0] / dist, v[1] / dist]) < js::cos((35.0 * PI) / 180.0) {
                    continue;
                }
                near.push(Near { e, p, t, d: dist });
            }
            for a in 0..near.len() {
                for b in a + 1..near.len() {
                    let (na, nb) = (&near[a], &near[b]);
                    if na.e.0 == nb.e.0 && lens[na.e.0] < 3.0 * ext {
                        continue;
                    }
                    if dot(sub(na.p, c), sub(nb.p, c)) >= 0.0 {
                        continue; // same side of the label
                    }
                    let chv = sub(nb.p, na.p);
                    let ll = norm(chv);
                    if ll < ext * 0.8 {
                        continue;
                    }
                    let chh = [chv[0] / ll, chv[1] / ll];
                    let mut cost = (na.d - nb.d).abs() / (na.d + nb.d) + (1.0 - dot(na.t, chh)) + (1.0 - dot(nb.t, neg(chh)));
                    cost += dot(sub(c, na.p), [-chh[1], chh[0]]).abs() / js::max(ll, 1.0);
                    opts_l.push(Opt { cost, ea: na.e, eb: nb.e, pa: na.p, ta: na.t, pb: nb.p, tb: nb.t });
                }
            }
        }
        js::sort_by(&mut opts_l, |x, y| x.cost - y.cost);
        for o in &opts_l {
            if o.cost > Opts::LABEL_COST || lk.has(o.ea) || lk.has(o.eb) {
                continue;
            }
            let br = hermite_default(o.pa, o.ta, o.pb, neg(o.tb));
            if passes(&br, o.ea.0, o.eb.0) {
                continue;
            }
            lk.link(o.ea, o.eb, br, Some((o.pa, o.pb)));
        }
    }
    for c in &cand {
        note("gap", || json!({ "from": c.pe, "to": c.pf, "ends": [c.a, c.b], "cost": c.cost, "said": if lk.has(c.a) || lk.has(c.b) { "taken by a nearer end" } else { "joined" } }));
        if lk.has(c.a) || lk.has(c.b) {
            continue;
        }
        let straight = js::min(lens[c.a.0], lens[c.b.0]) < Opts::STRAIGHT_BELOW;
        let br = hermite(c.pe, c.te, c.pf, neg(c.tf), straight, 1.0);
        if contour && passes(&br, c.a.0, c.b.0) {
            continue;
        }
        lk.link(c.a, c.b, br, Some((c.pe, c.pf)));
    }

    // --- ORDER-PRESERVING BAND BRIDGE: deliberately NOT in the first version. Where lines merge beyond the
    // pixels, the first version SPLITS and reports the stretch.

    // --- assemble lines by walking partners
    note("pieces", || json!({ "line width": lw, "pieces": pcs.iter().map(|p| json!({ "points": p.pts, "shared": p.shared })).collect::<Vec<_>>() }));
    let mut used: HashSet<usize> = HashSet::new();
    let mut lines: Vec<FoundLine> = Vec::new();
    let mut label_ink: Vec<Vec<Pt>> = Vec::new();
    for start in 0..pcs.len() {
        if used.contains(&start) {
            continue;
        }
        let mut cur: End = (start, 0);
        let mut seen_w: HashSet<usize> = HashSet::from([start]);
        while let Some(&(j, l)) = lk.partner.get(&cur) {
            if !seen_w.insert(j) {
                break;
            }
            cur = (j, 1 - l);
        }
        let first = cur;
        let mut pts: Vec<Pt> = Vec::new();
        let mut roles: Vec<PointRole> = Vec::new();
        let mut line_gaps: Vec<(Pt, Pt)> = Vec::new();
        let mut ids: Vec<usize> = Vec::new();
        let mut closed = false;
        let mut pi;
        loop {
            let (i, k) = cur;
            pi = i;
            used.insert(i);
            ids.push(i);
            let seg: Vec<Pt> = if k == 0 { pcs[i].pts.clone() } else { rev(&pcs[i].pts) };
            let role = if pcs[i].shared { PointRole::Shared } else { PointRole::Measured };
            for p in seg {
                pts.push(p);
                roles.push(role);
            }
            let out: End = (i, 1 - k);
            let Some(&nxt) = lk.partner.get(&out) else { break };
            if let Some(&g) = lk.gaps.get(&pk(out, nxt)) {
                line_gaps.push(g);
            }
            if let Some(br) = lk.bridges.get(&pk(out, nxt)) {
                if !br.is_empty() {
                    let here = pcs[out.0].end(out.1);
                    let br: Vec<Pt> = if norm(sub(br[0], here)) > norm(sub(br[br.len() - 1], here)) { rev(br) } else { br.clone() };
                    // a two-point shared link is just the two ends; nothing to add between them
                    if !(br.len() == 2 && norm(sub(br[0], here)) < 1e-9) {
                        for p in br {
                            pts.push(p);
                            roles.push(PointRole::Bridged);
                        }
                    }
                }
            }
            if used.contains(&nxt.0) {
                closed = nxt == first;
                break;
            }
            cur = nxt;
        }
        if !closed && first.0 == pi && pcs[pi].is_loop {
            closed = true;
        }
        let l = path_length(&pts);
        let ext = bbox_ext(&pts);
        let isolated = ids.len() == 1 && !(on_frame(pts[0]) || on_frame(pts[pts.len() - 1]));
        let small = l < js::max(Opts::MIN_LEN, 4.0 * lw) || (isolated && ext < Opts::LABEL_EXT);
        note("line", || json!({ "pieces": ids, "length": l, "said": if small { "too small" } else { "kept" } }));
        if small {
            label_ink.push(pts); // too small and alone to be a line: shown as label ink, never dropped
            continue;
        }
        if closed && pts.len() > 1 {
            let (a, b) = (pts[0], pts[pts.len() - 1]);
            if a[0] != b[0] || a[1] != b[1] {
                pts.push(a);
                roles.push(roles[0]);
            }
        }
        lines.push(FoundLine { points: pts, roles, closed, gaps: line_gaps });
    }

    // --- DOTTED LINES: rows of dots, each too small to have a direction, chained by their spacing. A curve's
    // only (a contour plot's labels and their dots are read by the label stage). A line or label ink made of
    // nothing but chained dots gives way to the row it is part of.
    if !contour {
        let in_plot = |p: Pt| -> bool {
            p[0] >= bx.x0 && p[0] <= bx.x1 && p[1] >= bx.y0 && p[1] <= bx.y1 && !masks.iter().any(|m| p[0] >= m.x0 && p[0] <= m.x1 && p[1] >= m.y0 && p[1] <= m.y1)
        };
        let mut paper_test = on_paper(rgba, w, h, &mask);
        let dots = find_dots(&mask, w, h, lw, &in_plot, &mut paper_test);
        let chains = if dots.len() >= 6 { chain_dots(&dots, lw) } else { Vec::new() };
        if !chains.is_empty() {
            let mut near = vec![0u8; w * h];
            for ch in &chains {
                for &k in ch {
                    for &i in &dots[k].pix {
                        let (x, y) = ((i % w) as isize, (i / w) as isize);
                        for dy in -1..=1 {
                            for dx in -1..=1 {
                                let (xx, yy) = (x + dx, y + dy);
                                if xx >= 0 && yy >= 0 && xx < w as isize && yy < h as isize {
                                    near[yy as usize * w + xx as usize] = 1;
                                }
                            }
                        }
                    }
                }
            }
            let all_on = |pts: &[Pt], m: &[u8]| -> bool {
                pts.iter().all(|p| {
                    let (qx, qy) = (js::round(p[0]), js::round(p[1]));
                    qx >= 0.0 && qy >= 0.0 && qx < w as f64 && qy < h as f64 && m[qy as usize * w + qx as usize] == 1
                })
            };
            lines.retain(|l| !all_on(&l.points, &near));
            label_ink.retain(|l| !all_on(l, &near));
            let rows: Vec<FoundLine> = chains.iter().map(|ch| chain_to_line(ch, &dots)).collect();
            // dots that touched in pairs are too big for a dot and came back as short lines of their own, lying ON a
            // row: the same ink twice. A line every point of which lies on a row is part of that row.
            let mut on_row = vec![0u8; w * h];
            let r = (lw / 2.0 + 1.5).ceil() as isize;
            for row in &rows {
                for p in &row.points {
                    let (qx, qy) = (js::round(p[0]) as isize, js::round(p[1]) as isize);
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let (xx, yy) = (qx + dx, qy + dy);
                            if xx >= 0 && yy >= 0 && xx < w as isize && yy < h as isize {
                                on_row[yy as usize * w + xx as usize] = 1;
                            }
                        }
                    }
                }
            }
            lines.retain(|l| !all_on(&l.points, &on_row));
            label_ink.retain(|l| !all_on(l, &on_row));
            lines.extend(rows);
        }
    }

    // N1: short fragments wholly inside a crowded band are UNRESOLVED ink
    let mut kept = lines;
    let mut unresolved: Vec<Vec<Pt>> = Vec::new();
    if let (true, Some(cm)) = (contour, crowd.as_ref()) {
        let mut k2 = Vec::new();
        for l in kept {
            let (mut inside, mut cnt) = (0usize, 0usize);
            for p in &l.points {
                let (qx, qy) = (round_half_even(p[0]), round_half_even(p[1]));
                if qx < 0.0 || qy < 0.0 || qx >= w as f64 || qy >= h as f64 {
                    continue;
                }
                cnt += 1;
                if cm[qy as usize * w + qx as usize] != 0 {
                    inside += 1;
                }
            }
            let frac = if cnt > 0 { inside as f64 / cnt as f64 } else { 0.0 };
            if path_length(&l.points) < Opts::UNRES_LEN && frac > 0.8 && !l.closed {
                unresolved.push(l.points);
            } else {
                k2.push(l);
            }
        }
        kept = k2;
    }
    let mut out = kept;
    if contour {
        out = unspiral(out, Opts::GAP_LABEL);
        out = uncross(out, 30);
        close_loops(&mut out, &label_ink, &on_frame);
    }

    // places, mapped onto the final lines by position (lines may have been cut)
    let nearest_lines = |p: Pt, r: f64| -> Vec<usize> {
        out.iter().enumerate().filter(|(_, l)| l.points.iter().any(|&q| norm(sub(q, p)) <= r)).map(|(li, _)| li).collect()
    };
    let mut places_out: Vec<Place> = places.iter().map(|&(kind, at)| Place::new(kind, at, nearest_lines(at, 3.0 * lw + 6.0))).collect();
    for u in &unresolved {
        places_out.push(Place::new(PlaceKind::Unresolved, centroid(u), nearest_lines(centroid(u), 3.0 * lw + 6.0)));
    }
    // A line that STOPS inside the plot is a place to check when it may carry on. A contour cannot end there, so
    // every contour end is one. A curve's end is a place only when more of its color lies ahead of it, where a dash
    // gap or an unbridged crossing would leave the next piece. Ends near each other are one place.
    let tan_ahead = js::tan(Opts::AHEAD_ANGLE);
    let ahead = |li: usize, pp: &[Pt]| -> bool {
        let p = pp[pp.len() - 1];
        let mut k = pp.len() - 1;
        while k > 0 && norm(sub(p, pp[k])) < 4.0 * lw + 6.0 {
            k -= 1;
        }
        let t = unit(sub(p, pp[k]));
        // a piece with no direction to go on (it doubles back to where it began) stays a place, as before
        if t[0] == 0.0 && t[1] == 0.0 {
            return true;
        }
        out.iter().enumerate().any(|(mi, m)| {
            mi != li
                && m.points.iter().any(|&q| {
                    let d = sub(q, p);
                    let along = d[0] * t[0] + d[1] * t[1];
                    let across = (d[0] * t[1] - d[1] * t[0]).abs();
                    along > 0.0 && across <= along * tan_ahead + 2.0 * lw
                })
        })
    };
    let mut ends: Vec<(Pt, usize)> = Vec::new();
    for (li, l) in out.iter().enumerate() {
        if l.closed || l.points.len() < 2 {
            continue;
        }
        for pp in [rev(&l.points), l.points.clone()] {
            let p = pp[pp.len() - 1];
            if !on_frame(p) && (contour || ahead(li, &pp)) {
                ends.push((p, li));
            }
        }
    }
    let mut grouped: HashSet<usize> = HashSet::new();
    for i in 0..ends.len() {
        if grouped.contains(&i) {
            continue;
        }
        let e = ends[i];
        let mut group = vec![i];
        grouped.insert(i);
        for (j, f) in ends.iter().enumerate() {
            if !grouped.contains(&j) && norm(sub(e.0, f.0)) < 25.0 {
                group.push(j);
                grouped.insert(j);
            }
        }
        if places_out.iter().any(|pl| norm(sub(pl.at, e.0)) < 25.0) {
            continue;
        }
        let mut gl: Vec<usize> = Vec::new();
        for &g in &group {
            if !gl.contains(&ends[g].1) {
                gl.push(ends[g].1);
            }
        }
        let at = centroid(&group.iter().map(|&g| ends[g].0).collect::<Vec<_>>());
        places_out.push(Place::new(if gl.len() > 1 { PlaceKind::Split } else { PlaceKind::End }, at, gl));
    }
    FindLinesResult { lines: out, label_ink, unresolved, places: places_out, line_width: lw }
}

/// Pieces whose points come within `gap` px of each other, grouped (groups in order of their root's first piece).
pub fn group_pieces(pts: &[Vec<Pt>], gap: f64) -> Vec<Vec<usize>> {
    let n = pts.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let bx: Vec<[f64; 4]> = pts
        .iter()
        .map(|p| {
            let (mut a, mut b, mut c, mut d) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for q in p {
                a = js::min(a, q[0]);
                b = js::min(b, q[1]);
                c = js::max(c, q[0]);
                d = js::max(d, q[1]);
            }
            [a, b, c, d]
        })
        .collect();
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (bx[i], bx[j]);
            if a[0] - gap > b[2] || b[0] - gap > a[2] || a[1] - gap > b[3] || b[1] - gap > a[3] {
                continue;
            }
            let close = pts[j].iter().any(|p| pts[i].iter().any(|q| (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) <= gap * gap));
            if close {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut keys: Vec<usize> = Vec::new();
    let mut g: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        g.entry(r)
            .or_insert_with(|| {
                keys.push(r);
                Vec::new()
            })
            .push(i);
    }
    keys.into_iter().map(|k| g.remove(&k).unwrap()).collect()
}

/// Bridged runs of a line as [last measured index before, first index after].
fn bridge_spans(l: &FoundLine) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0;
    let n = l.roles.len();
    while i < n {
        if l.roles[i] != PointRole::Bridged {
            i += 1;
            continue;
        }
        let s = i;
        while i < n && l.roles[i] == PointRole::Bridged {
            i += 1;
        }
        spans.push((s.saturating_sub(1), (n - 1).min(i)));
    }
    spans
}

fn slice_line(l: &FoundLine, a: usize, b: usize) -> FoundLine {
    let at = |t: Pt| -> Option<usize> { l.points.iter().position(|x| x[0] == t[0] && x[1] == t[1]) };
    let within = |i: Option<usize>| i.is_some_and(|i| i >= a && i <= b);
    let end = (b + 1).min(l.points.len());
    FoundLine {
        points: l.points[a.min(end)..end].to_vec(),
        roles: l.roles[a.min(end)..end].to_vec(),
        closed: false,
        gaps: l.gaps.iter().copied().filter(|(p, q)| within(at(*p)) && within(at(*q))).collect(),
    }
}

/// A closed line opened at the bridge [b0, b1]: from b1 round to b0.
fn open_ring_at(l: &FoundLine, b0: usize, b1: usize) -> FoundLine {
    let n = l.points.len() - 1; // the last point repeats the first
    let mut order: Vec<usize> = (b1..n).collect();
    order.extend(0..=b0);
    let pts: Vec<Pt> = order.iter().map(|&i| l.points[i]).collect();
    let has = |q: Pt| pts.iter().any(|p| p[0] == q[0] && p[1] == q[1]);
    FoundLine {
        roles: order.iter().map(|&i| l.roles[i]).collect(),
        closed: false,
        gaps: l.gaps.iter().copied().filter(|(p, q)| has(*p) && has(*q)).collect(),
        points: pts,
    }
}

/// Close a line across the gap between its ends with the fair interpolation: bridged points, the gap recorded
/// (so a label sitting in it gets its slot), ending on its first point.
fn close_across_gap(l: &mut FoundLine) {
    let p = &l.points;
    let (a, b) = (p[p.len() - 1], p[0]);
    let gap = js::hypot2(b[0] - a[0], b[1] - a[1]);
    if gap > 1.5 {
        let t0 = unit(sub(a, p[p.len().saturating_sub(8)]));
        let t1 = if p.len() > 1 { unit(sub(p[(p.len() - 1).min(1)], b)) } else { t0 };
        for q in hermite_default(a, t0, b, t1) {
            l.points.push(q);
            l.roles.push(PointRole::Bridged);
        }
        l.gaps.push((a, b));
    }
    l.points.push(b);
    l.roles.push(l.roles[0]);
    l.closed = true;
}

/// Contours never cross: where two output lines do, cut the BRIDGE nearest the crossing. Crossings with no bridge
/// near are measured ink and left alone.
pub fn uncross(lines: Vec<FoundLine>, iters: usize) -> Vec<FoundLine> {
    let mut cur = lines;
    for _ in 0..iters {
        let cr = crossings(&cur, 6.0);
        if cr.is_empty() {
            break;
        }
        let mut best: Option<(usize, usize, usize, usize)> = None;
        for &(i, si, j, sj) in &cr {
            for (li, sk) in [(i, si), (j, sj)] {
                for (b0, b1) in bridge_spans(&cur[li]) {
                    let d = if b0 <= sk && sk <= b1 { 0 } else { sk.abs_diff(b0).min(sk.abs_diff(b1)) };
                    if d <= 6 && best.is_none_or(|b| d < b.0) {
                        best = Some((d, li, b0, b1));
                    }
                }
            }
        }
        let Some((_, li, b0, b1)) = best else { break };
        let l = &cur[li];
        // A CLOSED line cut at one bridge is ONE open line: it runs from the far side of the bridge round through its
        // old start to the near side (cutting it at both ends of the bridge made two lines of one contour)
        let parts: Vec<FoundLine> = if l.closed {
            vec![open_ring_at(l, b0, b1)]
        } else {
            vec![slice_line(l, 0, b0), slice_line(l, b1, l.points.len() - 1)]
        }
        .into_iter()
        .filter(|x| x.points.len() >= 2)
        .collect();
        let mut next: Vec<FoundLine> = cur[..li].to_vec();
        next.extend(parts);
        next.extend_from_slice(&cur[li + 1..]);
        cur = next;
    }
    cur
}

fn crossings(lines: &[FoundLine], cell: f64) -> Vec<(usize, usize, usize, usize)> {
    let mut segs: Vec<(usize, usize, Pt, Pt)> = Vec::new();
    let mut keys: Vec<(i64, i64)> = Vec::new();
    let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (li, l) in lines.iter().enumerate() {
        for k in 0..l.points.len().saturating_sub(1) {
            let (a, b) = (l.points[k], l.points[k + 1]);
            segs.push((li, k, a, b));
            let x0 = (js::min(a[0], b[0]) / cell).floor() as i64;
            let y0 = (js::min(a[1], b[1]) / cell).floor() as i64;
            let x1 = (js::max(a[0], b[0]) / cell).floor() as i64;
            let y1 = (js::max(a[1], b[1]) / cell).floor() as i64;
            for gx in x0..=x1 {
                for gy in y0..=y1 {
                    buckets
                        .entry((gx, gy))
                        .or_insert_with(|| {
                            keys.push((gx, gy));
                            Vec::new()
                        })
                        .push(segs.len() - 1);
                }
            }
        }
    }
    let orient = |a: Pt, b: Pt, c: Pt| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut out = Vec::new();
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    for key in keys {
        let ids = &buckets[&key];
        for x in 0..ids.len() {
            for y in x + 1..ids.len() {
                let (s1, s2) = (segs[ids[x]], segs[ids[y]]);
                if s1.0 == s2.0 {
                    continue;
                }
                let k = if ids[x] < ids[y] { (ids[x], ids[y]) } else { (ids[y], ids[x]) };
                if !seen.insert(k) {
                    continue;
                }
                let (a, b, c, d) = (s1.2, s1.3, s2.2, s2.3);
                if orient(a, b, c) * orient(a, b, d) < 0.0 && orient(c, d, a) * orient(c, d, b) < 0.0 {
                    out.push((s1.0, s1.1, s2.0, s2.1));
                }
            }
        }
    }
    out
}

/// A contour cannot spiral: net turning past a full turn without closing is a wrong join. Cut at the bridge that
/// leaves a piece closing on itself.
pub fn unspiral(lines: Vec<FoundLine>, close_gap: f64) -> Vec<FoundLine> {
    let mut out: Vec<FoundLine> = Vec::new();
    let mut todo: Vec<FoundLine> = lines;
    let mut guard = 0;
    let closes_on_itself = |q: &[Pt]| q.len() >= 10 && norm(sub(q[q.len() - 1], q[0])) < close_gap && (net_turn(q).abs() - 2.0 * PI).abs() < 0.6;
    while !todo.is_empty() && {
        guard += 1;
        guard - 1 < 500
    } {
        let l = todo.pop().unwrap();
        let spans = bridge_spans(&l);
        if l.closed || net_turn(&l.points).abs() < 2.0 * PI * 1.15 || spans.is_empty() {
            out.push(l);
            continue;
        }
        let mut best: Option<(f64, usize, usize)> = None;
        for &(b0, b1) in &spans {
            for part in [&l.points[..b0 + 1], &l.points[b1..]] {
                if part.len() < 10 {
                    continue;
                }
                let gap = norm(sub(part[part.len() - 1], part[0]));
                if gap < close_gap && (net_turn(part).abs() - 2.0 * PI).abs() < 0.6 && best.is_none_or(|b| gap < b.0) {
                    best = Some((gap, b0, b1));
                }
            }
        }
        let Some((_, b0, b1)) = best else {
            out.push(l);
            continue;
        };
        for mut x in [slice_line(&l, 0, b0), slice_line(&l, b1, l.points.len() - 1)] {
            // closed by a BRIDGE, never a straight step recorded as measured
            if closes_on_itself(&x.points) {
                close_across_gap(&mut x);
            }
            if x.points.len() >= 2 {
                todo.push(x);
            }
        }
    }
    out.extend(todo);
    out
}

/// CLOSURE MEASURED FROM THE INK: a line whose ends meet, or face each other across a gap holding label ink, with
/// a full turn of turning, is a loop.
fn close_loops(lines: &mut [FoundLine], label_ink: &[Vec<Pt>], on_frame: &dyn Fn(Pt) -> bool) {
    let ink_c: Vec<Pt> = label_ink.iter().filter(|l| !l.is_empty()).map(|l| centroid(l)).collect();
    let c35 = js::cos((35.0 * PI) / 180.0);
    for l in lines.iter_mut() {
        if l.closed {
            continue;
        }
        let p = &l.points;
        if p.len() < 10 || on_frame(p[0]) || on_frame(p[p.len() - 1]) {
            continue;
        }
        let g = sub(p[p.len() - 1], p[0]);
        let gap = norm(g);
        if (net_turn(p).abs() - 2.0 * PI).abs() > 0.6 {
            continue;
        }
        let mut ok = gap <= 1.5;
        if !ok && gap <= Opts::GAP_LABEL && !ink_c.is_empty() {
            let gh = [g[0] / gap, g[1] / gap];
            let t0 = unit(sub(p[p.len() - 1], p[p.len().saturating_sub(8)]));
            let t1 = unit(sub(p[0], p[(p.len() - 1).min(7)]));
            if dot(t0, neg(gh)) > c35 && dot(t1, gh) > c35 {
                ok = ink_c.iter().any(|&c| {
                    let rel = sub(c, p[p.len() - 1]);
                    let al = dot(rel, neg(gh));
                    let ac = dot(rel, [gh[1], -gh[0]]);
                    al > 1.0 && al < gap - 1.0 && ac.abs() < js::max(8.0, 0.3 * gap)
                });
            }
        }
        if !ok {
            continue;
        }
        close_across_gap(l);
    }
}

/// How far the picked ink's OWN pixels stray from a pure paper-to-ink mix: the figure's noise for that color,
/// measured on pixels that are plainly the ink (within 12 of its color, coverage near 1; the next level's ink is
/// ~22 away). The tolerance is a margin over that, never below 5 nor above 70; 15 with too few pixels to say.
fn own_ink_residual(rgba: &[u8], w: usize, colour: Rgb, cov: &Coverage, b: &Box) -> f64 {
    let mut vals: Vec<f64> = Vec::new();
    // clamped to the image: a box past an edge wrapped rows or read past the end
    let h = (rgba.len() / 4 / w) as f64;
    let mut y = js::max(0.0, b.y0.ceil());
    while y <= js::min(h - 1.0, b.y1.floor()) {
        let mut x = js::max(0.0, b.x0.ceil());
        while x <= js::min(w as f64 - 1.0, b.x1.floor()) {
            let i = y as usize * w + x as usize;
            let o = i * 4;
            let d = js::hypot(&[rgba[o] as f64 - colour[0], rgba[o + 1] as f64 - colour[1], rgba[o + 2] as f64 - colour[2]]);
            if d < 12.0 && cov.alpha[i] > 0.85 && cov.alpha[i] < 1.15 {
                vals.push(cov.residual[i]);
            }
            x += 1.0;
        }
        y += 1.0;
    }
    if vals.len() < 20 {
        return 15.0;
    }
    js::sort_numbers(&mut vals);
    let p95 = vals[(vals.len() as f64 * 0.95).floor() as usize];
    js::max(5.0, js::min(70.0, 2.0 * p95 + 3.0))
}
