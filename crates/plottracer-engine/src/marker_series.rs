//! Rust port of `engine/markerSeries.ts`: which markers make each legend entry's series where the entries share
//! one ink; the sibling of `style_series`, for scatters.
//!
//! Each entry's legend marker is measured (`marker_shape`) and every marker in the plot goes to the entry it is
//! most like. Markers drawn over each other are taken apart first (`marker_fit`), each entry's template being its
//! own commonest marker in the plot, as a legend may draw its markers at another size. A marker nearly as like a
//! second entry's legend marker as its own still goes to its own, and the plan counts such doubt: measured on real
//! figures, a marker of a kind no entry names cannot be told from a named one, but doubt can.
//!
//! Unlike today's app, a point is given only where something about the size of a marker is drawn: markers joined by
//! their lines come apart as one shape, and stretches of bare line and dashes were read as markers too.

use plottracer_core::algorithms::blob_detect::{detect_blobs, marker_centres, Blob, BlobDetectOptions, MarkerCentresOptions};
use plottracer_core::algorithms::color_filter::{FilterRegion, Rgb};
use plottracer_core::algorithms::find_lines::geom::js;
use plottracer_core::algorithms::line_style::{ink_test, paper_colour};
use plottracer_core::algorithms::marker_fit::{
    compact_blob, split_blob, template_of, typical_marker, AsBlobPixels, BlobPixels, MarkerTemplate, ONE_MARKER,
};
use plottracer_core::algorithms::marker_shape::{marker_distance, marker_shape, MarkerShape, SAME_MARKER};
use plottracer_core::algorithms::segment_fill::Point2D;
use std::collections::HashSet;

/// A legend sample's box, image px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SampleBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Doubtful {
    pub entry: usize,
    /// How many of the entry's markers are doubtful.
    pub count: usize,
    /// The entry they are most often nearly as like.
    pub like: usize,
    /// The most doubtful one.
    pub at: Point2D,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarkerSeriesPlan {
    /// False when fewer than two entries' legend markers can be told apart: then nothing is given to any entry and
    /// `unmeasured` and `same_marker_as` say why.
    pub told: bool,
    /// Per entry, its points (image px), in order along x.
    pub per_entry: Vec<Vec<Point2D>>,
    pub doubtful: Vec<Doubtful>,
    /// Entries no marker went to (an entry sharing another's marker is not one).
    pub empty: Vec<usize>,
    /// Entries whose legend marker could not be measured.
    pub unmeasured: Vec<usize>,
    /// (entry, as): entries whose legend marker cannot be told from an earlier entry's.
    pub same_marker_as: Vec<(usize, usize)>,
    /// Entries given markers that are like no legend marker: how many, and where the least like one is.
    pub unlike_any: Vec<(usize, usize, Point2D)>,
}

#[derive(Debug, Clone)]
pub struct MarkerSeriesInput<'a> {
    /// The figure as readers see it (masked areas, the legend among them, blanked).
    pub data: &'a [u8],
    /// The figure as it is, where the legend's markers are measured.
    pub legend_data: &'a [u8],
    pub width: usize,
    pub height: usize,
    /// The entries' ink, read as line styles are (`ink_test`), so a thin open marker's anti-aliased sides count.
    pub target: Rgb,
    pub region: Option<FilterRegion>,
    pub min_diameter: f64,
    /// Each entry's legend sample, or None where there is none.
    pub samples: Vec<Option<SampleBox>>,
}

/// A marker whose second nearest legend marker is less than twice as far as its nearest is doubtful.
const DOUBT: f64 = 0.5;
/// With templates from the legend, a blob is taken apart when its markers explain this much of its ink.
const EXPLAINED: f64 = 0.8;
/// A place holds a marker when what is drawn there is this much of the marker: a stretch of line is less.
const MARKER_AREA: f64 = 0.7;
/// Up to this many times the largest template, a blob no template covers is still markers.
const FEW_MARKERS: f64 = 4.0;

/// The legend marker's pixels in a sample's box: the largest 8-connected piece of ink there, walked as the TypeScript walks
/// it (the pixel order feeds the shape's sums).
fn sample_marker(mask: &[u8], w: usize, h: usize, b: &SampleBox) -> Vec<i64> {
    let (wi, hi) = (w as i64, h as i64);
    let x0 = js::max(0.0, b.x0.floor()) as i64;
    let y0 = js::max(0.0, b.y0.floor()) as i64;
    let x1 = js::min((wi - 1) as f64, b.x1.ceil()) as i64;
    let y1 = js::min((hi - 1) as f64, b.y1.ceil()) as i64;
    let mut seen = vec![0u8; w * h];
    let mut best: Vec<i64> = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let s = (y * wi + x) as usize;
            if mask[s] == 0 || seen[s] != 0 {
                continue;
            }
            let mut piece: Vec<i64> = Vec::new();
            let mut stack = vec![s as i64];
            seen[s] = 1;
            while let Some(p) = stack.pop() {
                piece.push(p);
                let (px, py) = (p % wi, p / wi);
                for ny in y0.max(py - 1)..=y1.min(py + 1) {
                    for nx in x0.max(px - 1)..=x1.min(px + 1) {
                        let q = (ny * wi + nx) as usize;
                        if mask[q] != 0 && seen[q] == 0 {
                            seen[q] = 1;
                            stack.push(q as i64);
                        }
                    }
                }
            }
            if piece.len() > best.len() {
                best = piece;
            }
        }
    }
    best
}

/// A marker as it is drawn: its ink, that with the paper it shuts in, and half its width and height.
struct Drawn {
    ink: f64,
    area: f64,
    rx: f64,
    ry: f64,
}

/// The ink within this reach of a place, and that ink with the paper it shuts in: an open marker covers as much as a
/// filled one.
fn enclosed(mask: &[u8], w: i64, h: i64, x: f64, y: f64, rx: f64, ry: f64) -> (f64, f64) {
    let (cx, cy, rx, ry) = (x.round() as i64, y.round() as i64, rx.ceil() as i64, ry.ceil() as i64);
    // a ring wider, for the paper round it to be one
    let (nx, ny) = (2 * rx + 3, 2 * ry + 3);
    let ink = |i: i64| {
        let (px, py) = (cx - rx - 1 + i % nx, cy - ry - 1 + i / nx);
        px >= 0 && py >= 0 && px < w && py < h && mask[(py * w + px) as usize] != 0
    };
    let on_ring = |i: i64| i % nx == 0 || i % nx == nx - 1 || i / nx == 0 || i / nx == ny - 1;
    let mut outside = vec![false; (nx * ny) as usize];
    let mut next: Vec<i64> = (0..nx * ny).filter(|&i| on_ring(i) && !ink(i)).collect();
    next.iter().for_each(|&i| outside[i as usize] = true);
    while let Some(i) = next.pop() {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (a, b) = (i % nx + dx, i / nx + dy);
            let k = b * nx + a;
            if a >= 0 && b >= 0 && a < nx && b < ny && !outside[k as usize] && !ink(k) {
                outside[k as usize] = true;
                next.push(k);
            }
        }
    }
    let within = || (0..nx * ny).filter(|&i| !on_ring(i));
    (within().filter(|&i| ink(i)).count() as f64, within().filter(|&i| !outside[i as usize]).count() as f64)
}

/// A detected blob seen as `marker_fit` reads one.
struct BlobView<'a> {
    index: usize,
    blob: &'a Blob,
}

impl AsBlobPixels for BlobView<'_> {
    fn blob_pixels(&self) -> BlobPixels {
        let b = &self.blob.bbox;
        BlobPixels { area: self.blob.area, min_x: b.min_x, min_y: b.min_y, max_x: b.max_x, max_y: b.max_y }
    }
}

fn members(b: &Blob) -> Vec<i64> {
    b.members.as_ref().map(|m| m.iter().map(|&i| i as i64).collect()).unwrap_or_default()
}

/// `a.x - b.x || a.y - b.y`: zero (and NaN) fall through to y.
fn by_x_then_y(a: &Point2D, b: &Point2D) -> f64 {
    let d = a.x - b.x;
    if d != 0.0 && !d.is_nan() { d } else { a.y - b.y }
}

struct Near {
    e: i64,
    ratio: f64,
    second: i64,
}

/// Each entry's markers; `told` false when fewer than two entries' legend markers can be told apart.
pub fn read_marker_series(input: &MarkerSeriesInput) -> MarkerSeriesPlan {
    let (w, h, target) = (input.width, input.height, input.target);
    let (wi, hi) = (w as i64, h as i64);
    let paper = paper_colour(input.legend_data, w, h);
    let mask_of = |data: &[u8], x0: i64, y0: i64, x1: i64, y1: i64| -> Vec<u8> {
        let ink = ink_test(data, w, h, target, paper);
        let mut m = vec![0u8; w * h];
        for y in y0.max(0)..=y1.min(hi - 1) {
            for x in x0.max(0)..=x1.min(wi - 1) {
                if ink(x as f64, y as f64) {
                    m[(y * wi + x) as usize] = 1;
                }
            }
        }
        m
    };
    let legend_mask = mask_of(input.legend_data, 0, 0, wi - 1, hi - 1);
    let pieces: Vec<Vec<i64>> = input.samples.iter().map(|b| b.as_ref().map(|b| sample_marker(&legend_mask, w, h, b)).unwrap_or_default()).collect();
    let shapes: Vec<Option<MarkerShape>> = pieces.iter().map(|p| marker_shape(p, wi)).collect();
    let unmeasured: Vec<usize> = (0..shapes.len()).filter(|&e| shapes[e].is_none()).collect();
    let mut same_marker_as: Vec<(usize, usize)> = Vec::new();
    let mut distinct: Vec<Option<MarkerShape>> = Vec::with_capacity(shapes.len());
    for (e, sh) in shapes.iter().enumerate() {
        let Some(sh) = sh else {
            distinct.push(None);
            continue;
        };
        let as_ = (0..shapes.len()).position(|k| {
            k < e
                && shapes[k].is_some()
                && !same_marker_as.iter().any(|x| x.0 == k)
                && marker_distance(shapes[k].as_ref().unwrap(), sh) < SAME_MARKER
        });
        match as_ {
            None => distinct.push(Some(sh.clone())),
            Some(a) => {
                same_marker_as.push((e, a));
                distinct.push(None);
            }
        }
    }
    let n_entries = input.samples.len();
    if distinct.iter().filter(|s| s.is_some()).count() < 2 {
        return MarkerSeriesPlan {
            told: false,
            per_entry: vec![Vec::new(); n_entries],
            doubtful: Vec::new(),
            empty: Vec::new(),
            unmeasured,
            same_marker_as,
            unlike_any: Vec::new(),
        };
    }

    let mask = match input.region {
        Some(r) => mask_of(input.data, r.x.ceil() as i64, r.y.ceil() as i64, (r.x + r.width).floor() as i64, (r.y + r.height).floor() as i64),
        None => mask_of(input.data, 0, 0, wi - 1, hi - 1),
    };
    let blobs = detect_blobs(&mask, w, h, BlobDetectOptions { track_membership: true, min_diameter: Some(input.min_diameter), max_diameter: None });
    // each blob's nearest legend marker, and how near the second is
    let nearest = |sh: Option<MarkerShape>| -> Near {
        let Some(sh) = sh else { return Near { e: -1, ratio: 1.0, second: -1 } };
        let d: Vec<f64> = distinct.iter().map(|s| s.as_ref().map(|s| marker_distance(&sh, s)).unwrap_or(f64::INFINITY)).collect();
        let mut order: Vec<usize> = (0..d.len()).collect();
        js::sort_by(&mut order, |&a, &b| d[a] - d[b]);
        let (a, b) = (order[0], order[1]);
        Near { e: a as i64, ratio: if d[b] == f64::INFINITY { 0.0 } else { d[a] / js::max(1e-9, d[b]) }, second: b as i64 }
    };
    let near: Vec<Near> = blobs.iter().map(|b| nearest(marker_shape(&members(b), wi))).collect();
    // each entry's template: its own commonest marker in the plot, of the blobs surely like its legend marker and
    // shaped like one marker (an open one too: the legend's marker keeps text out, so the fill is not asked)
    let mut templates: Vec<Option<MarkerTemplate>> = vec![None; distinct.len()];
    let mut template_area: Vec<f64> = vec![0.0; distinct.len()];
    let mut own_marker: Vec<Option<usize>> = vec![None; distinct.len()];
    for e in 0..distinct.len() {
        let views: Vec<BlobView> = blobs
            .iter()
            .enumerate()
            .filter(|(i, _)| near[*i].e == e as i64 && near[*i].ratio <= DOUBT)
            .map(|(index, blob)| BlobView { index, blob })
            .collect();
        let Some(t) = typical_marker(&views, |b| compact_blob(&b.blob_pixels(), false), 1) else { continue };
        let tb = &blobs[t.index];
        templates[e] = Some(template_of(&members(tb), wi));
        template_area[e] = tb.area;
        own_marker[e] = Some(t.index);
    }
    let used: Vec<usize> = (0..templates.len()).filter(|&e| templates[e].is_some()).collect();
    let max_template_area = template_area.iter().fold(0.0, |m, &a| js::max(m, a));
    let fit_with: Vec<MarkerTemplate> = used.iter().map(|&e| templates[e].clone().unwrap()).collect();
    // the entry whose template, centered at a point, covers the blob's ink best; none where no template lies mostly
    // on ink (the plot's frame, a line: their center is not on a marker)
    let cover_best = |b: &Blob, p: Point2D| -> i64 {
        let in_blob: HashSet<i64> = members(b).into_iter().collect();
        let (mut best, mut bs) = (-1i64, f64::NEG_INFINITY);
        for &e in &used {
            let (mut on, mut off) = (0.0, 0.0);
            let offs = &templates[e].as_ref().unwrap().offsets;
            for &(dx, dy) in offs {
                if in_blob.contains(&((p.y.floor() as i64 + dy) * wi + p.x.floor() as i64 + dx)) {
                    on += 1.0;
                } else {
                    off += 1.0;
                }
            }
            if off > 0.4 * offs.len() as f64 {
                continue;
            }
            if on - 3.0 * off > bs {
                bs = on - 3.0 * off;
                best = e as i64;
            }
        }
        best
    };

    let mc_opts = MarkerCentresOptions { min_diameter: Some(input.min_diameter), ..Default::default() };
    let mut per_entry: Vec<Vec<Point2D>> = vec![Vec::new(); n_entries];
    struct Doubt {
        entry: usize,
        like: i64,
        ratio: f64,
        at: Point2D,
    }
    let mut doubts: Vec<Doubt> = Vec::new();
    // the shapes standing alone, with half their width and height
    let mut alone: Vec<Vec<(Point2D, f64, f64)>> = vec![Vec::new(); n_entries];
    for (i, b) in blobs.iter().enumerate() {
        let n = &near[i];
        if n.e < 0 {
            continue;
        }
        let ne = n.e as usize;
        // markers drawn over each other: each fitted marker is its template's entry. Tried on every blob, since two
        // open markers drawn over each other are often less than 1.6 of one; a lone marker leaves too little for a
        // second to fit.
        let split = if fit_with.is_empty() { None } else { split_blob(&members(b), wi, &fit_with, EXPLAINED) };
        if let Some(split) = split {
            for q in split {
                per_entry[used[q.template]].push(Point2D { x: q.x, y: q.y });
            }
            continue;
        }
        // one marker: the entry it is most like
        if templates[ne].is_none() || b.area <= ONE_MARKER * template_area[ne] {
            for p in marker_centres(b, w, mc_opts) {
                per_entry[ne].push(p);
                alone[ne].push((p, (b.bbox.max_x - b.bbox.min_x) / 2.0, (b.bbox.max_y - b.bbox.min_y) / 2.0));
                if n.ratio > DOUBT {
                    doubts.push(Doubt { entry: ne, like: n.second, ratio: n.ratio, at: p });
                }
            }
            continue;
        }
        // a marker with something attached (an error bar): its body, to the entry whose marker covers it best
        for p in marker_centres(b, w, mc_opts) {
            let e = cover_best(b, p);
            if e >= 0 {
                per_entry[e as usize].push(p);
            } else if b.area <= FEW_MARKERS * max_template_area {
                // no entry's marker covers it, but it is the size of a few markers: the entry it is most like, and
                // doubtful. Larger (the frame, a line) it is no marker.
                per_entry[ne].push(p);
                doubts.push(Doubt { entry: ne, like: n.second, ratio: js::max(n.ratio, DOUBT + 1e-9), at: p });
            }
        }
    }
    // markers joined by lines come apart as one shape, and what is left over of it, a stretch of line, is given to
    // markers too: a marker stands only where one is drawn, open or filled
    let drawn_as: Vec<Vec<Drawn>> = (0..n_entries)
        .map(|e| {
            let measured = |m: &[u8], pix: &[i64]| {
                let span = |of: fn(i64, i64) -> i64| pix.iter().map(|&i| of(i, wi)).fold((i64::MAX, i64::MIN), |(a, b), v| (a.min(v), b.max(v)));
                let ((x0, x1), (y0, y1)) = (span(|i, w| i % w), span(|i, w| i / w));
                let (rx, ry) = ((x1 - x0) as f64 / 2.0, (y1 - y0) as f64 / 2.0);
                let (ink, area) = enclosed(m, wi, hi, (x0 + x1) as f64 / 2.0, (y0 + y1) as f64 / 2.0, rx, ry);
                Drawn { ink, area, rx, ry }
            };
            let legend = shapes[e].as_ref().map(|_| measured(&legend_mask, &pieces[e]));
            // and the plot's own, as a legend may draw its markers at another size
            let own = own_marker[e].map(|k| measured(&mask, &members(&blobs[k])));
            legend.into_iter().chain(own).collect()
        })
        .collect();
    // by its ink, or by what that shuts in: a marker partly under another has the ink and no whole outline
    let as_drawn = |e: usize, p: &Point2D| {
        drawn_as[e].is_empty()
            || drawn_as[e].iter().any(|d| {
                let there = enclosed(&mask, wi, hi, p.x, p.y, d.rx, d.ry);
                there.0 >= MARKER_AREA * d.ink || there.1 >= MARKER_AREA * d.area
            })
    };
    // a shape standing alone may be a marker no entry names: it stands when it is about as wide and tall as any
    // entry's marker, or covers as much; a dash or a dot does neither
    let stands = |e: usize, p: &Point2D| match alone[e].iter().find(|a| a.0 == *p) {
        Some(&(_, ax, ay)) => (0..n_entries).filter(|&k| !drawn_as[k].is_empty()).any(|k| {
            drawn_as[k].iter().any(|d| ax + 0.5 >= MARKER_AREA * (d.rx + 0.5) && ay + 0.5 >= MARKER_AREA * (d.ry + 0.5)) || as_drawn(k, p)
        }),
        None => as_drawn(e, p),
    };
    for (e, pts) in per_entry.iter_mut().enumerate() {
        pts.retain(|p| stands(e, p));
        js::sort_by(pts, by_x_then_y);
    }
    doubts.retain(|d| stands(d.entry, &d.at));

    let mut doubtful: Vec<Doubtful> = Vec::new();
    for e in 0..per_entry.len() {
        let mine: Vec<&Doubt> = doubts.iter().filter(|d| d.entry == e).collect();
        if mine.is_empty() {
            continue;
        }
        // insertion-ordered counts, as the TypeScript's Map
        let mut likes: Vec<(i64, usize)> = Vec::new();
        for d in &mine {
            match likes.iter_mut().find(|(k, _)| *k == d.like) {
                Some(x) => x.1 += 1,
                None => likes.push((d.like, 1)),
            }
        }
        js::sort_by(&mut likes, |a, b| {
            let c = b.1 as f64 - a.1 as f64;
            if c != 0.0 { c } else { (a.0 - b.0) as f64 }
        });
        let like = likes[0].0;
        let most = mine.iter().skip(1).fold(mine[0], |a, d| if d.ratio > a.ratio { d } else { a });
        doubtful.push(Doubtful { entry: e, count: mine.len(), like: like as usize, at: most.at });
    }
    let empty = (0..per_entry.len()).filter(|&e| per_entry[e].is_empty() && !same_marker_as.iter().any(|x| x.0 == e)).collect();
    MarkerSeriesPlan { told: true, per_entry, doubtful, empty, unmeasured, same_marker_as, unlike_any: Vec::new() }
}

/// On a figure drawn in a PDF, each point at its marker's center in the drawing, the entry still the one the
/// pixels said: each drawn marker goes to the entry of the nearest point read.
pub fn on_drawn_markers(per_entry: &[Vec<Point2D>], drawn: &[(f64, f64)]) -> Vec<Vec<Point2D>> {
    let read: Vec<(Point2D, usize)> = per_entry.iter().enumerate().flat_map(|(e, pts)| pts.iter().map(move |&p| (p, e))).collect();
    if read.is_empty() || drawn.is_empty() {
        return per_entry.to_vec();
    }
    let mut out: Vec<Vec<Point2D>> = vec![Vec::new(); per_entry.len()];
    for &(x, y) in drawn {
        let (mut best, mut bd) = (read[0], f64::INFINITY);
        for &r in &read {
            let d = js::hypot2(r.0.x - x, r.0.y - y);
            if d < bd {
                bd = d;
                best = r;
            }
        }
        out[best.1].push(Point2D { x, y });
    }
    for pts in out.iter_mut() {
        js::sort_by(pts, by_x_then_y);
    }
    out
}

/// One series as `file_marker_series` sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetInfo {
    pub index: usize,
    pub name: String,
    pub point_count: usize,
}

/// What `file_marker_series` needs of the session.
pub trait MarkerSeriesSession {
    fn get_dataset_infos(&self) -> Vec<DatasetInfo>;
    fn get_active_dataset_index(&self) -> usize;
    fn set_active_dataset(&mut self, index: usize);
    fn clear_points(&mut self);
    fn add_dataset(&mut self) -> usize;
    /// The refusal of the name, or None.
    fn rename_dataset(&mut self, index: usize, name: &str) -> Option<String>;
    fn set_dataset_color(&mut self, index: usize, rgb: Rgb);
    fn add_segment_fill_points(&mut self, points: &[Point2D]) -> usize;
    fn give_back_name(&mut self, index: usize, relations_stay: bool);
}

/// What `file_marker_series` filed for one entry.
#[derive(Debug, Clone, PartialEq)]
pub struct FiledEntry {
    pub points: usize,
    pub refused: Option<String>,
    /// The series it went into, or -1 for none.
    pub at: i64,
}

/// Each entry's markers into its series: the first entry's into `into` (its step's own, already emptied and named),
/// each other's into the series of its name, emptied, or a new one. Read again, an entry's series is replaced as a
/// whole: one given nothing keeps no old points and gives its name back. `per_entry` None: the markers could not be
/// told apart, so the others' series are emptied and the first entry's is left to read by color.
pub fn file_marker_series<S: MarkerSeriesSession + ?Sized>(
    s: &mut S,
    into: usize,
    names: &[String],
    colour: Rgb,
    per_entry: Option<&[Vec<Point2D>]>,
) -> Vec<FiledEntry> {
    let by_name = |s: &S, name: &str| -> Option<usize> {
        s.get_dataset_infos().into_iter().find(|d| d.index != into && plottracer_core::model::math_functions::js::trim(&d.name) == name).map(|d| d.index)
    };
    let own: Vec<Option<usize>> = names.iter().enumerate().map(|(gi, name)| if gi == 0 { Some(into) } else { by_name(s, name) }).collect();
    for &i in own.iter().skip(1).flatten() {
        s.set_active_dataset(i);
        if s.get_dataset_infos().get(i).map(|d| d.point_count).unwrap_or(0) > 0 {
            s.clear_points();
        }
    }
    let mut out: Vec<FiledEntry> = names.iter().map(|_| FiledEntry { points: 0, refused: None, at: -1 }).collect();
    for (gi, name) in names.iter().enumerate() {
        let pts: &[Point2D] = per_entry.and_then(|p| p.get(gi)).map(|v| v.as_slice()).unwrap_or(&[]);
        let mut at = own[gi];
        if pts.is_empty() {
            // the first entry's series is read by color when nothing could be told apart
            if let Some(a) = at {
                if gi > 0 || per_entry.is_some() {
                    s.give_back_name(a, true);
                }
            }
            continue;
        }
        let a = match at {
            Some(a) => a,
            None => {
                let a = s.add_dataset();
                at = Some(a);
                a
            }
        };
        let _ = at;
        s.set_active_dataset(a);
        let refused = if gi > 0 { s.rename_dataset(a, name) } else { None };
        s.set_dataset_color(a, colour);
        s.add_segment_fill_points(pts);
        out[gi] = FiledEntry { points: pts.len(), refused, at: a as i64 };
    }
    s.set_active_dataset(into);
    out
}
