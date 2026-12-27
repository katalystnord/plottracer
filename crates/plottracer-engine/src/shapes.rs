//! The shapes of an Area figure (new in the Rust app; cases in docs/v3.3-area-cases.md). A shape is a series, as a
//! contour's line is one: what its points are (points, a line, an area) is one key in the series' own metadata, and each
//! vertex says which ring of the shape it is on. An area is all its rings at once, inside by even-odd, so a lake and an
//! island are one more ring and nothing else.

use plottracer_core::algorithms::geometry::{point_in_polygon, Point2D};
use plottracer_core::model::dataset::{Dataset, PixelMetadata};
use plottracer_core::model::plot_data_format::Json;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShapeKind {
    #[default]
    Points,
    Line,
    Area,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 3] = [ShapeKind::Points, ShapeKind::Line, ShapeKind::Area];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Points => "points",
            Self::Line => "line",
            Self::Area => "area",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// Fewer vertices than this are not one yet.
    pub fn least(self) -> usize {
        match self {
            Self::Points => 1,
            Self::Line => 2,
            Self::Area => 3,
        }
    }
}

const SHAPE_KEY: &str = "shape";
const RING_KEY: &str = "ring";

/// What the series' points are; anything a file holds that is none of the three is plain points.
pub fn shape_of(d: &Dataset) -> ShapeKind {
    d.get_metadata().get(SHAPE_KEY).and_then(Value::as_str).and_then(ShapeKind::parse).unwrap_or_default()
}

/// Plain points are the absence of the key, so a series that was one of the others and is points again is as it was.
pub fn set_shape(d: &mut Dataset, kind: ShapeKind) {
    let mut meta = d.get_metadata();
    if kind == ShapeKind::Points {
        meta.shift_remove(SHAPE_KEY);
    } else {
        meta.insert(SHAPE_KEY.into(), json!(kind.as_str()));
    }
    d.set_metadata(meta);
}

/// The ring a vertex is on, from 0.
pub fn ring_of(metadata: &PixelMetadata) -> u64 {
    match metadata {
        PixelMetadata::Map(m) => m.get(RING_KEY).and_then(Value::as_u64).unwrap_or(0),
        _ => 0,
    }
}

/// The metadata of a new vertex on `ring`; the first ring needs none.
pub fn on_ring(ring: u64) -> PixelMetadata {
    if ring == 0 {
        return PixelMetadata::default();
    }
    let mut m = serde_json::Map::new();
    m.insert(RING_KEY.into(), json!(ring));
    PixelMetadata::Map(m)
}

/// The vertices' indices ring by ring, in the rings' order.
pub fn ring_indices(d: &Dataset) -> Vec<(u64, Vec<usize>)> {
    let mut rings: Vec<(u64, Vec<usize>)> = Vec::new();
    for (i, p) in d.all_points().iter().enumerate() {
        let ring = ring_of(&p.metadata);
        match rings.binary_search_by_key(&ring, |r| r.0) {
            Ok(k) => rings[k].1.push(i),
            Err(k) => rings.insert(k, (ring, vec![i])),
        }
    }
    rings
}

/// The rings as places in the picture.
pub fn rings(d: &Dataset) -> Vec<Vec<Point2D>> {
    let p = d.all_points();
    ring_indices(d).into_iter().map(|(_, at)| at.into_iter().map(|i| Point2D { x: p[i].x, y: p[i].y }).collect()).collect()
}

/// A piece of the inside between two heights: left and right edge at the top, then at the bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trapezoid {
    pub top: f64,
    pub bottom: f64,
    pub at_top: [f64; 2],
    pub at_bottom: [f64; 2],
}

impl Trapezoid {
    pub fn area(&self) -> f64 {
        (self.bottom - self.top) * ((self.at_top[1] - self.at_top[0]) + (self.at_bottom[1] - self.at_bottom[0])) / 2.0
    }
}

/// Above this many edges the crossings of an outline with itself are not looked for: two by two they would cost more
/// than they tell.
const MOST_CROSSED: usize = 4000;

/// The inside of the rings by even-odd, cut into trapezoids at every vertex and every crossing. The area and the shading
/// are both made of these, so what is shaded is what is measured.
pub fn inside(rings: &[Vec<Point2D>]) -> Vec<Trapezoid> {
    let mut edges: Vec<(Point2D, Point2D)> = Vec::new();
    for r in rings.iter().filter(|r| r.len() >= 3) {
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            if [a.x, a.y, b.x, b.y].iter().all(|v| v.is_finite()) && a.y != b.y {
                edges.push(if a.y < b.y { (a, b) } else { (b, a) });
            }
        }
    }
    let mut heights: Vec<f64> = edges.iter().flat_map(|(a, b)| [a.y, b.y]).collect();
    if edges.len() <= MOST_CROSSED {
        for (i, (a, b)) in edges.iter().enumerate() {
            for (c, d) in &edges[i + 1..] {
                let (ux, uy, vx, vy) = (b.x - a.x, b.y - a.y, d.x - c.x, d.y - c.y);
                let turn = ux * vy - uy * vx;
                if turn == 0.0 {
                    continue;
                }
                let (s, t) = (((c.x - a.x) * vy - (c.y - a.y) * vx) / turn, ((c.x - a.x) * uy - (c.y - a.y) * ux) / turn);
                if s > 0.0 && s < 1.0 && t > 0.0 && t < 1.0 {
                    heights.push(a.y + s * uy);
                }
            }
        }
    }
    heights.sort_by(f64::total_cmp);
    heights.dedup();
    edges.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    let at = |e: &(Point2D, Point2D), y: f64| e.0.x + (e.1.x - e.0.x) * ((y - e.0.y) / (e.1.y - e.0.y));
    let (mut out, mut live, mut next) = (Vec::new(), Vec::<usize>::new(), 0);
    for h in heights.windows(2) {
        let (top, bottom) = (h[0], h[1]);
        let middle = (top + bottom) / 2.0;
        live.retain(|&e| edges[e].1.y > top);
        while next < edges.len() && edges[next].0.y <= top {
            live.push(next);
            next += 1;
        }
        live.sort_by(|&a, &b| at(&edges[a], middle).total_cmp(&at(&edges[b], middle)));
        for pair in live.chunks_exact(2) {
            let (l, r) = (&edges[pair[0]], &edges[pair[1]]);
            out.push(Trapezoid { top, bottom, at_top: [at(l, top), at(r, top)], at_bottom: [at(l, bottom), at(r, bottom)] });
        }
    }
    out
}

/// The length of the rings' edges; `closed` joins each ring's end to its start.
pub fn length(rings: &[Vec<Point2D>], closed: bool) -> f64 {
    let d = |a: Point2D, b: Point2D| (a.x - b.x).hypot(a.y - b.y);
    rings
        .iter()
        .map(|r| {
            let back = if closed && r.len() > 2 { d(r[r.len() - 1], r[0]) } else { 0.0 };
            r.windows(2).map(|w| d(w[0], w[1])).sum::<f64>() + back
        })
        .sum()
}

/// What a shape measures, in the figure's own unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeMeasure {
    pub kind: ShapeKind,
    pub length: f64,
    /// For an area alone.
    pub area: Option<f64>,
}

/// `rings` already in data coordinates. None for points, and where there are too few vertices for the kind.
pub fn measure(kind: ShapeKind, rings: &[Vec<Point2D>]) -> Option<ShapeMeasure> {
    if kind == ShapeKind::Points || !rings.iter().any(|r| r.len() >= kind.least()) {
        return None;
    }
    let area = (kind == ShapeKind::Area).then(|| inside(rings).iter().map(Trapezoid::area).sum());
    Some(ShapeMeasure { kind, length: length(rings, kind == ShapeKind::Area), area })
}

/// The refusal beside a shape with too few vertices to be one.
pub fn too_few(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Area => "An area needs at least three points.",
        ShapeKind::Line => "A line needs at least two points.",
        ShapeKind::Points => "",
    }
}

/// The tips bar while a line or an area is being drawn; None where the ordinary tip is right.
pub fn shape_tip(kind: ShapeKind, mode: crate::tool_mode::ToolMode, vertices: usize) -> Option<&'static str> {
    use crate::tool_mode::ToolMode as T;
    let begun = vertices >= kind.least();
    Some(match (mode, kind) {
        (T::PlacePoint, ShapeKind::Line) if begun => "Click the next point along the line, or on the line to put one in between. Enter begins the next line.",
        (T::PlacePoint, ShapeKind::Line) => "Click along the line, point by point; they are joined in that order.",
        (T::PlacePoint, ShapeKind::Area) if begun => "Click the next corner, or on the outline to put one in between; the last is joined to the first. Enter begins the next area.",
        (T::PlacePoint, ShapeKind::Area) => "Click round the area, corner by corner; the last is joined to the first.",
        (T::SegmentFill, ShapeKind::Area) => "Click inside a region: its outline becomes the area. The next region clicked is an area of its own.",
        _ => return None,
    })
}

/// One shape for GeoJSON, in data coordinates.
pub struct NamedShape {
    pub name: String,
    pub kind: ShapeKind,
    pub rings: Vec<Vec<(f64, f64)>>,
}

fn ring_area(r: &[(f64, f64)]) -> f64 {
    (0..r.len()).map(|i| { let (a, b) = (r[i], r[(i + 1) % r.len()]); a.0 * b.1 - b.0 * a.1 }).sum::<f64>() / 2.0
}

/// The same inside in rings that do not cross, and touch at most where they have a corner: outlines turn left, holes right.
/// None where the rings cross nowhere, and are their own outlines.
fn uncrossed(rings: &[Vec<(f64, f64)>]) -> Option<Vec<Vec<(f64, f64)>>> {
    let closed: Vec<&Vec<(f64, f64)>> = rings.iter().filter(|r| r.len() >= 3).collect();
    let mut places: Vec<(f64, f64)> = Vec::new();
    let mut known: std::collections::HashMap<(u64, u64), usize> = std::collections::HashMap::new();
    let mut place = |p: (f64, f64)| {
        // 0 and -0 are one place
        let p = (p.0 + 0.0, p.1 + 0.0);
        *known.entry((p.0.to_bits(), p.1.to_bits())).or_insert_with(|| {
            places.push(p);
            places.len() - 1
        })
    };
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for r in &closed {
        let at: Vec<usize> = r.iter().map(|&p| place(p)).collect();
        edges.extend((0..at.len()).map(|i| (at[i], at[(i + 1) % at.len()])).filter(|e| e.0 != e.1));
    }
    if edges.len() > MOST_CROSSED || closed.iter().any(|r| r.iter().any(|p| !p.0.is_finite() || !p.1.is_finite())) {
        return None;
    }
    let corners = places.clone();
    let along = |p: (f64, f64), a: (f64, f64), b: (f64, f64)| ((p.0 - a.0) * (b.0 - a.0) + (p.1 - a.1) * (b.1 - a.1)) / ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2));
    let mut cuts: Vec<Vec<(f64, usize)>> = vec![Vec::new(); edges.len()];
    let near = |t: f64| t > 1e-9 && t < 1.0 - 1e-9;
    let mut place = |p: (f64, f64)| {
        places.push(p);
        places.len() - 1
    };
    for i in 0..edges.len() {
        let (a, b) = (corners[edges[i].0], corners[edges[i].1]);
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        for j in i + 1..edges.len() {
            let (c, d) = (corners[edges[j].0], corners[edges[j].1]);
            if a.0.max(b.0) < c.0.min(d.0) || c.0.max(d.0) < a.0.min(b.0) || a.1.max(b.1) < c.1.min(d.1) || c.1.max(d.1) < a.1.min(b.1) {
                continue;
            }
            let mut touch = false;
            // a corner on the other's edge cuts it there
            for (k, of, p, q) in [(i, edges[j].0, a, b), (i, edges[j].1, a, b), (j, edges[i].0, c, d), (j, edges[i].1, c, d)] {
                let v = corners[of];
                let t = along(v, p, q);
                let off = ((q.0 - p.0) * (v.1 - p.1) - (q.1 - p.1) * (v.0 - p.0)).abs() / (q.0 - p.0).hypot(q.1 - p.1);
                if near(t) && off <= 1e-9 * long.max((d.0 - c.0).hypot(d.1 - c.1)) {
                    cuts[k].push((t, of));
                    touch = true;
                }
            }
            let turn = (b.0 - a.0) * (d.1 - c.1) - (b.1 - a.1) * (d.0 - c.0);
            if touch || turn == 0.0 {
                continue;
            }
            let s = ((c.0 - a.0) * (d.1 - c.1) - (c.1 - a.1) * (d.0 - c.0)) / turn;
            let t = ((c.0 - a.0) * (b.1 - a.1) - (c.1 - a.1) * (b.0 - a.0)) / turn;
            if near(s) && near(t) {
                let k = place((a.0 + s * (b.0 - a.0), a.1 + s * (b.1 - a.1)));
                cuts[i].push((s, k));
                cuts[j].push((t, k));
            }
        }
    }
    // every piece of an edge once: one drawn twice has the same on both its sides
    let mut pieces: std::collections::BTreeMap<(usize, usize), bool> = std::collections::BTreeMap::new();
    for (e, cut) in edges.iter().zip(&mut cuts) {
        cut.sort_by(|a, b| a.0.total_cmp(&b.0));
        let stops: Vec<usize> = std::iter::once(e.0).chain(cut.iter().map(|c| c.1)).chain([e.1]).collect();
        for w in stops.windows(2).filter(|w| w[0] != w[1]) {
            let one = pieces.entry((w[0].min(w[1]), w[0].max(w[1]))).or_default();
            *one = !*one;
        }
    }
    if cuts.iter().all(Vec::is_empty) && pieces.values().all(|once| *once) {
        return None;
    }
    let odd = |x: f64, y: f64| {
        let crossed = |a: (f64, f64), b: (f64, f64)| (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0);
        edges.iter().filter(|e| crossed(corners[e.0], corners[e.1])).count() % 2 == 1
    };
    // each piece goes the way that has the inside at its left
    let mut from: Vec<Vec<(usize, bool)>> = vec![Vec::new(); places.len()];
    for ((a, b), _) in pieces.into_iter().filter(|p| p.1) {
        let (p, q) = (places[a], places[b]);
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let left = odd((p.0 + q.0) / 2.0 - 1e-6 * dy, (p.1 + q.1) / 2.0 + 1e-6 * dx);
        let (a, b) = if left { (a, b) } else { (b, a) };
        from[a].push((b, false));
    }
    let way = |a: usize, b: usize| (places[b].1 - places[a].1).atan2(places[b].0 - places[a].0);
    let mut out = Vec::new();
    for start in 0..from.len() {
        for first in 0..from[start].len() {
            if from[start][first].1 {
                continue;
            }
            let (mut at, mut k, mut ring) = (start, first, Vec::new());
            loop {
                from[at][k].1 = true;
                ring.push(places[at]);
                let next = from[at][k].0;
                if next == start {
                    break;
                }
                // where rings touch, the sharpest turn to the left keeps to one of them
                let back = way(next, at);
                let turned = |b: usize| (back - way(next, b)).rem_euclid(std::f64::consts::TAU);
                k = (0..from[next].len()).filter(|&i| !from[next][i].1).min_by(|&i, &j| turned(from[next][i].0).total_cmp(&turned(from[next][j].0)))?;
                at = next;
            }
            if ring.len() >= 3 {
                out.push(ring);
            }
        }
    }
    Some(out)
}

/// The rings as polygons, each an outline and its holes: GeoJSON names holes, the record does not. A ring inside an odd
/// number of others is a hole of the smallest of them.
fn polygons(rings: &[Vec<(f64, f64)>]) -> Vec<Vec<Vec<(f64, f64)>>> {
    // an outline may cross itself or another; a polygon of the format may not, and what is inside has to stay the same
    let own = uncrossed(rings);
    let rings: Vec<&Vec<(f64, f64)>> = own.as_deref().unwrap_or(rings).iter().filter(|r| r.len() >= 3).collect();
    let corners: Vec<Vec<Point2D>> = rings.iter().map(|r| r.iter().map(|p| Point2D { x: p.0, y: p.1 }).collect()).collect();
    // by most of its vertices: one of them may stand on the other's edge
    let within = |i: usize, k: usize| i != k && corners[i].iter().filter(|&&p| point_in_polygon(p, &corners[k])).count() * 2 > corners[i].len();
    let around: Vec<Vec<usize>> = (0..rings.len()).map(|i| (0..rings.len()).filter(|&k| within(i, k)).collect()).collect();
    let turned = |i: usize, left: bool| {
        let mut r = rings[i].clone();
        if (ring_area(&r) > 0.0) != left {
            r.reverse();
        }
        r.push(r[0]);
        r
    };
    let mut out: Vec<(usize, Vec<Vec<(f64, f64)>>)> = (0..rings.len()).filter(|&i| around[i].len() % 2 == 0).map(|i| (i, vec![turned(i, true)])).collect();
    for i in (0..rings.len()).filter(|&i| around[i].len() % 2 == 1) {
        let of = around[i].iter().copied().filter(|&k| around[k].len() % 2 == 0).min_by(|&a, &b| ring_area(rings[a]).abs().total_cmp(&ring_area(rings[b]).abs()));
        if let Some(p) = of.and_then(|of| out.iter_mut().find(|p| p.0 == of)) {
            p.1.push(turned(i, false));
        }
    }
    out.into_iter().map(|p| p.1).collect()
}

/// The figure's shapes as a GeoJSON feature collection. The coordinates are the figure's, from its scale bar; `units`
/// says what they count.
pub fn geojson(shapes: &[NamedShape], units: Option<&str>) -> Json {
    let place = |p: &(f64, f64)| Json::nums(&[p.0, p.1]);
    let line = |r: &Vec<(f64, f64)>| Json::Arr(r.iter().map(place).collect());
    let polygon = |p: &Vec<Vec<(f64, f64)>>| Json::Arr(p.iter().map(line).collect());
    let one_or_many = |one: &str, many: &str, mut parts: Vec<Json>| {
        if parts.len() == 1 { (one.to_string(), parts.remove(0)) } else { (many.to_string(), Json::Arr(parts)) }
    };
    let mut features = Vec::new();
    for s in shapes {
        let long: Vec<&Vec<(f64, f64)>> = s.rings.iter().filter(|r| r.len() >= s.kind.least()).collect();
        if long.is_empty() {
            continue;
        }
        let (kind, coordinates) = match s.kind {
            ShapeKind::Points => one_or_many("Point", "MultiPoint", long.iter().flat_map(|r| r.iter().map(place)).collect()),
            ShapeKind::Line => one_or_many("LineString", "MultiLineString", long.iter().map(|r| line(r)).collect()),
            ShapeKind::Area => one_or_many("Polygon", "MultiPolygon", polygons(&s.rings).iter().map(polygon).collect()),
        };
        let mut g = Json::obj();
        g.set("type", Json::Str(kind));
        g.set("coordinates", coordinates);
        let mut about = Json::obj();
        about.set("name", Json::Str(s.name.clone()));
        if let Some(u) = units.filter(|u| !u.is_empty()) {
            about.set("units", Json::Str(u.to_string()));
        }
        let mut f = Json::obj();
        f.set("type", Json::Str("Feature".into()));
        f.set("properties", about);
        f.set("geometry", g);
        features.push(f);
    }
    let mut out = Json::obj();
    out.set("type", Json::Str("FeatureCollection".into()));
    out.set("features", Json::Arr(features));
    out
}

/// The outline of the filled pixels that hold `seed`, going round their outside: what is printed inside the region (a
/// name, a dot) leaves no hole. Each step is the middle of a pixel's side, so a slanted edge comes out straight; vertices
/// within `slack` pixels of the line between their neighbors are left out.
pub fn outline_of(mask: &[u8], width: usize, height: usize, slack: f64) -> Vec<Point2D> {
    let on = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height && mask[y as usize * width + x as usize] != 0;
    let Some(first) = mask.iter().position(|&m| m != 0) else { return Vec::new() };
    // along the sides of the pixels with the region on the right hand: from the top side of its topmost, leftmost pixel
    let start = ((first % width) as i64, (first / width) as i64, 0usize);
    const AHEAD: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    let (mut x, mut y, mut side) = start;
    let mut path = Vec::new();
    loop {
        let (dx, dy) = [(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)][side];
        path.push(Point2D { x: x as f64 + dx, y: y as f64 + dy });
        let (ax, ay) = AHEAD[side];
        let (ox, oy) = AHEAD[(side + 3) % 4];
        // a pixel touched only at its corner is not of the region: the fill goes from side to side
        if on(x + ax, y + ay) && on(x + ax + ox, y + ay + oy) {
            (x, y, side) = (x + ax + ox, y + ay + oy, (side + 3) % 4);
        } else if on(x + ax, y + ay) {
            (x, y) = (x + ax, y + ay);
        } else {
            side = (side + 1) % 4;
        }
        if (x, y, side) == start {
            break;
        }
    }
    thinned(&path, slack)
}

/// A closed path with fewer vertices, none of those left out farther than `slack` from what is left.
fn thinned(path: &[Point2D], slack: f64) -> Vec<Point2D> {
    if path.len() < 4 {
        return path.to_vec();
    }
    let far = |a: Point2D, b: Point2D, p: Point2D| {
        let (ux, uy) = (b.x - a.x, b.y - a.y);
        let l = ux * ux + uy * uy;
        let t = if l == 0.0 { 0.0 } else { (((p.x - a.x) * ux + (p.y - a.y) * uy) / l).clamp(0.0, 1.0) };
        (p.x - a.x - t * ux).hypot(p.y - a.y - t * uy)
    };
    // open it at the first vertex and the one farthest from it
    let half = (0..path.len()).max_by(|&a, &b| (path[a].x - path[0].x).hypot(path[a].y - path[0].y).total_cmp(&(path[b].x - path[0].x).hypot(path[b].y - path[0].y))).unwrap_or(0);
    let ring: Vec<Point2D> = path.iter().copied().chain([path[0]]).collect();
    let mut keep = vec![false; ring.len()];
    for i in [0, half, path.len()] {
        keep[i] = true;
    }
    let mut todo = vec![(0, half), (half, path.len())];
    while let Some((a, b)) = todo.pop() {
        let worst = (a + 1..b).map(|i| (i, far(ring[a], ring[b], ring[i]))).max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((i, _)) = worst.filter(|w| w.1 > slack) {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    (0..path.len()).filter(|&i| keep[i]).map(|i| path[i]).collect()
}
