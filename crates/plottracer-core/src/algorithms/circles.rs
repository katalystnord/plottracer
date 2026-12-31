//! Finds the bubbles of a bubble chart: circles of any size, filled or drawn in outline, see-through and lying over
//! each other. A bubble is told by its edge alone: every piece of an edge points at the middle of its circle, so the
//! middles are where most pieces point, and a circle is there when enough of the way round it is edge. Its fill does not
//! matter, so neither does what shines through it.

use super::sample_pixel::PixelSource;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    /// Its fill, off the middle: a name is often printed there.
    pub color: [f64; 3],
    /// How much of the way round it an edge was seen, 0 to 1.
    pub seen: f64,
}

/// A change of color this large from one side to the other is an edge.
const EDGE: f64 = 18.0;
/// At least this much of a circle has to be seen.
const SEEN: f64 = 0.55;
/// More of a small one: corners of other things look like one.
fn enough(r: f64) -> f64 {
    SEEN + 0.2 * ((12.0 - r) / 6.0).clamp(0.0, 1.0)
}

/// And this much of it not already part of a circle seen better.
const OWN: f64 = 0.5;
/// The way round is looked at in this many steps.
const STEPS: usize = 72;
/// An edge belongs to a circle no further than this from it.
const NEAR: f64 = 1.6;

/// From this radius on, middles are looked for in a wider square too.
const LARGE: f64 = 40.0;

/// The same for a circle of this radius: a figure scaled a little more one way than the other has large circles that are
/// not quite round.
fn close_to(r: f64) -> f64 {
    NEAR.max(0.015 * r)
}

pub(super) struct EdgePoint {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
}

/// The edges inside the area, thinned to one pixel, each with the direction it faces.
pub(super) fn edges(src: &PixelSource, area: (usize, usize, usize, usize)) -> Vec<EdgePoint> {
    let (x0, y0, w, h) = area;
    let px = |x: usize, y: usize, c: usize| f64::from(src.data[(y * src.width + x) * 4 + c]);
    let mut grad = vec![(0.0f64, 0.0f64, 0.0f64); w * h];
    for y in y0.max(1)..(y0 + h).min(src.height - 1) {
        for x in x0.max(1)..(x0 + w).min(src.width - 1) {
            let mut best = (0.0, 0.0, 0.0);
            for c in 0..3 {
                let p = |i: usize, j: usize| px(x + i - 1, y + j - 1, c);
                let gx = (p(2, 0) + 2.0 * p(2, 1) + p(2, 2) - p(0, 0) - 2.0 * p(0, 1) - p(0, 2)) / 4.0;
                let gy = (p(0, 2) + 2.0 * p(1, 2) + p(2, 2) - p(0, 0) - 2.0 * p(1, 0) - p(2, 0)) / 4.0;
                let m = gx.hypot(gy);
                if m > best.2 {
                    best = (gx, gy, m);
                }
            }
            grad[(y - y0) * w + x - x0] = best;
        }
    }
    let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 { 0.0 } else { grad[y as usize * w + x as usize].2 };
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let (gx, gy, m) = grad[y * w + x];
            if m < EDGE {
                continue;
            }
            let (dx, dy) = (gx / m, gy / m);
            // the steepest of the three across the edge, and where between them it is steepest
            let (sx, sy) = (dx.round() as i64, dy.round() as i64);
            let (a, b) = (at(x as i64 - sx, y as i64 - sy), at(x as i64 + sx, y as i64 + sy));
            if m < a || m <= b {
                continue;
            }
            let bend = a - 2.0 * m + b;
            let off = if bend < 0.0 { (0.5 * (a - b) / bend).clamp(-0.5, 0.5) } else { 0.0 };
            out.push(EdgePoint { x: (x0 + x) as f64 + 0.5 + off * sx as f64, y: (y0 + y) as f64 + 0.5 + off * sy as f64, dx, dy });
        }
    }
    out
}

/// Edges that run on in one row or column for longer than those of a circle of this radius do, an axis, a frame, a grid
/// line, are of no circle. A grid crosses the whole picture, and every middle would look at all of it.
fn without_lines(edges: Vec<EdgePoint>, area: (usize, usize, usize, usize), most: f64) -> Vec<EdgePoint> {
    let (x0, y0, w, h) = area;
    // a circle keeps to one row for as long as it bends by less than a pixel, and a little is allowed for its blur
    let longest = ((3.0 * (2.0 * most).sqrt()) as usize).max(24);
    let of = |e: &EdgePoint| ((e.x.floor() as usize).saturating_sub(x0).min(w - 1), (e.y.floor() as usize).saturating_sub(y0).min(h - 1));
    // 1: an edge facing up or down, 2: one facing left or right
    let mut kind = vec![0u8; w * h];
    let straight = |e: &EdgePoint| if e.dx.abs() < 0.02 { 1 } else if e.dy.abs() < 0.02 { 2 } else { 0 };
    for e in &edges {
        let (x, y) = of(e);
        kind[y * w + x] |= straight(e);
    }
    let mut line = vec![false; w * h];
    let mut mark = |n: usize, lines: usize, step: usize, next: usize, which: u8| {
        for l in 0..lines {
            // where lines cross, or a bubble's edge does, a line is broken by a few pixels
            let (mut from, mut last) = (0, None::<usize>);
            for i in 0..=n {
                let on = i < n && kind[l * next + i * step] & which != 0;
                if on && last.is_none_or(|p| i - p > 4) || i == n {
                    if let Some(p) = last.filter(|p| p - from > longest) {
                        (from..=p).for_each(|k| line[l * next + k * step] = true);
                    }
                    from = i;
                }
                if on {
                    last = Some(i);
                }
            }
        }
    };
    mark(w, h, 1, w, 1);
    mark(h, w, w, 1, 2);
    edges.into_iter().filter(|e| straight(e) == 0 || { let (x, y) = of(e); !line[y * w + x] }).collect()
}

/// Where most edges point: the middles to try, the best first. `reach`: how far from it they may point past it. The edge of
/// a large circle points less truly at a middle that is far away.
fn middles(edges: &[EdgePoint], area: (usize, usize, usize, usize), r: (f64, f64), reach: usize) -> Vec<(f64, f64)> {
    let (x0, y0, w, h) = area;
    let mut votes = vec![0.0f32; w * h];
    // no further from one vote to the next than the square they are summed over
    let step = reach as f64;
    for e in edges {
        for way in [-1.0, 1.0] {
            let mut d = r.0;
            while d <= r.1 {
                let (x, y) = (e.x + way * d * e.dx - x0 as f64, e.y + way * d * e.dy - y0 as f64);
                if x < 0.0 || y < 0.0 || x >= w as f64 || y >= h as f64 {
                    break;
                }
                // a small circle has fewer edges than a large one, and is as much of a circle
                votes[y as usize * w + x as usize] += (step / d) as f32;
                d += step;
            }
        }
    }
    // the sum over the square round each place: along the rows, then down the columns
    let along = |v: &[f32], n: usize, step: usize, lines: usize, next: usize| {
        let mut out = vec![0.0f32; v.len()];
        for l in 0..lines {
            let mut sum = 0.0f64;
            for i in 0..n + reach {
                if i < n {
                    sum += f64::from(v[l * next + i * step]);
                }
                if i > 2 * reach {
                    sum -= f64::from(v[l * next + (i - 2 * reach - 1) * step]);
                }
                if i >= reach {
                    out[l * next + (i - reach) * step] = sum as f32;
                }
            }
        }
        out
    };
    let smooth = along(&along(&votes, w, 1, h, w), h, w, w, 1);
    let need = (0.3 * std::f64::consts::TAU) as f32;
    let mut found: Vec<(f32, usize)> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let v = smooth[y * w + x];
            if v < need {
                continue;
            }
            let peak = (y.saturating_sub(2 * reach)..=(y + 2 * reach).min(h - 1)).all(|j| (x.saturating_sub(2 * reach)..=(x + 2 * reach).min(w - 1)).all(|i| smooth[j * w + i] <= v));
            if peak {
                found.push((v, y * w + x));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(1500);
    found.into_iter().map(|(_, i)| ((x0 + i % w) as f64 + 0.5, (y0 + i / w) as f64 + 0.5)).collect()
}

/// The edges of one circle, by step of the way round.
fn around(edges: &[EdgePoint], near: &[usize], x: f64, y: f64, r: f64, within: f64) -> Vec<(usize, usize)> {
    // the edge of a large circle faces its middle more truly than that of a small one, drawn in few pixels
    let faces = if r > LARGE { 0.97 } else { 0.9 };
    let mut out = Vec::new();
    for &i in near {
        let e = &edges[i];
        let (dx, dy) = (e.x - x, e.y - y);
        // most edges near a middle face elsewhere: that is told without a root
        let (far, along) = (dx * dx + dy * dy, dx * e.dx + dy * e.dy);
        if along * along < faces * faces * far {
            continue;
        }
        let d = far.sqrt();
        if (d - r).abs() > within {
            continue;
        }
        let turn = dy.atan2(dx) / std::f64::consts::TAU + 0.5;
        out.push((i, ((turn * STEPS as f64) as usize).min(STEPS - 1)));
    }
    out
}

/// How many edges make a step of a circle of this radius part of it: half as many as the step is pixels long. The line of a
/// circle runs all along a step, where print only has an edge here and there.
fn run(r: f64) -> u32 {
    (0.5 * std::f64::consts::TAU * r / STEPS as f64).round().max(1.0) as u32
}

/// Which steps of the way round a circle of this radius are there: a small one has fewer pixels than steps.
fn covered(steps: impl Iterator<Item = usize>, r: f64) -> Vec<bool> {
    let n = ((4.0 * r) as usize).clamp(12, STEPS);
    let mut has = vec![0; n];
    steps.for_each(|s| has[s * n / STEPS] += 1);
    has.into_iter().map(|k| k >= run(r)).collect()
}

/// How much of the way round they cover.
fn share(steps: impl Iterator<Item = usize>, r: f64) -> f64 {
    let has = covered(steps, r);
    has.iter().filter(|h| **h).count() as f64 / has.len() as f64
}

/// Whether what is seen is in many short pieces, as where a circle is laid through print. One with another bubble over it
/// is seen in a few long ones.
fn in_pieces(has: &[bool]) -> bool {
    // rings crossing each other cut a small one in as many
    if has.len() < STEPS {
        return false;
    }
    let turns = (0..has.len()).filter(|&i| has[i] != has[(i + 1) % has.len()]).count();
    turns as f64 > 0.17 * has.len() as f64
}

/// The circle that lies nearest its edges (Kasa's fit).
fn fitted(edges: &[EdgePoint], of: &[(usize, usize)]) -> Option<(f64, f64, f64)> {
    let n = of.len() as f64;
    if of.len() < 6 {
        return None;
    }
    let (mx, my) = of.iter().fold((0.0, 0.0), |a, &(i, _)| (a.0 + edges[i].x / n, a.1 + edges[i].y / n));
    let (mut uu, mut uv, mut vv, mut ru, mut rv, mut rr) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &(i, _) in of {
        let (u, v) = (edges[i].x - mx, edges[i].y - my);
        let z = u * u + v * v;
        uu += u * u;
        uv += u * v;
        vv += v * v;
        ru += u * z;
        rv += v * z;
        rr += z / n;
    }
    let det = uu * vv - uv * uv;
    if det.abs() < 1e-9 {
        return None;
    }
    let (a, b) = ((ru * vv - rv * uv) / det / 2.0, (rv * uu - ru * uv) / det / 2.0);
    Some((mx + a, my + b, (rr + a * a + b * b).sqrt()))
}

/// Every circle whose middle is inside the area, its radius between the two given.
pub fn find_circles(src: &PixelSource, area: (f64, f64, f64, f64), radii: (f64, f64)) -> Vec<Circle> {
    let x0 = area.0.max(0.0) as usize;
    let y0 = area.1.max(0.0) as usize;
    let x1 = ((area.0 + area.2).max(0.0).ceil() as usize).min(src.width);
    let y1 = ((area.1 + area.3).max(0.0).ceil() as usize).min(src.height);
    if x1 < x0 + 4 || y1 < y0 + 4 || src.width < 3 || src.height < 3 {
        return Vec::new();
    }
    let area = (x0, y0, x1 - x0, y1 - y0);
    let edges = without_lines(edges(src, area), area, radii.1);
    // the edges by the square of the picture they are in, so that a circle asks only those near it
    const CELL: usize = 16;
    let (gw, gh) = (area.2 / CELL + 1, area.3 / CELL + 1);
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); gw * gh];
    let cell = |v: f64, from: usize, n: usize| (((v - from as f64).max(0.0) as usize) / CELL).min(n - 1);
    for (i, e) in edges.iter().enumerate() {
        grid[cell(e.y, y0, gh) * gw + cell(e.x, x0, gw)].push(i);
    }
    let near = |x: f64, y: f64, r: f64| -> Vec<usize> {
        let mut out = Vec::new();
        for j in cell(y - r, y0, gh)..=cell(y + r, y0, gh) {
            for i in cell(x - r, x0, gw)..=cell(x + r, x0, gw) {
                out.extend_from_slice(&grid[j * gw + i]);
            }
        }
        out
    };
    let mut seen: Vec<(f64, f64, f64, f64)> = Vec::new();
    // a place in a wide peak is as far off as the peak is wide
    let wide = if radii.1 > LARGE { middles(&edges, area, (LARGE, radii.1), 3).into_iter().take(200).collect() } else { Vec::new() };
    // the larger ones are looked for in the wider squares alone, and not from every middle there is
    let small = (radii.0, radii.1.min(2.0 * LARGE));
    let tried = middles(&edges, area, small, 1).into_iter().map(|m| (m, 1.0, small.1)).chain(wide.into_iter().map(|m| (m, 4.0, radii.1)));
    for ((x, y), off, largest) in tried {
        let close = near(x, y, largest + close_to(largest));
        // how much of the way round is edge, at each distance
        let most = largest.ceil() as usize + 3;
        let mut rings = vec![[0u32; STEPS]; most];
        for (i, step) in around(&edges, &close, x, y, 0.0, largest + NEAR) {
            let d = (edges[i].x - x).hypot(edges[i].y - y);
            for ring in (d - off).round().max(0.0) as usize..=((d + off).round() as usize).min(most - 1) {
                rings[ring][step] += 1;
            }
        }
        let count: Vec<f64> = rings.iter().enumerate().map(|(r, has)| share((0..STEPS).flat_map(|s| std::iter::repeat_n(s, has[s].min(run(r as f64)) as usize)), r as f64)).collect();
        // a name inside or a bubble beside it can have an edge at any distance: each distance that is a circle is tried
        let least = if off > 1.0 { LARGE } else { radii.0 };
        for r in (least.round() as usize..=largest as usize).filter(|&r| count[r] >= enough(r as f64) && (1..=2).all(|k| count[r] >= count[r - k.min(r)] && count[r] >= count.get(r + k).copied().unwrap_or(0.0))) {
            let mut c = (x, y, r as f64);
            for within in [2.5 * off, 1.5 * off, 0.0, 0.0].map(|w: f64| w.max(close_to(c.2))) {
                let of = around(&edges, &close, c.0, c.1, c.2, within);
                match fitted(&edges, &of) {
                    Some(f) if (f.0 - x).hypot(f.1 - y) < 4.0 * off.sqrt() && f.2 >= radii.0 && f.2 <= largest => c = f,
                    _ => break,
                }
            }
            let has = covered(around(&edges, &close, c.0, c.1, c.2, close_to(c.2)).into_iter().map(|e| e.1), c.2);
            let s = has.iter().filter(|h| **h).count() as f64 / has.len() as f64;
            if s >= enough(c.2) && !in_pieces(&has) {
                seen.push((c.0, c.1, c.2, s));
            }
        }
    }
    seen.sort_by(|a, b| b.3.total_cmp(&a.3).then(b.2.total_cmp(&a.2)));
    let mut taken = vec![false; edges.len()];
    let mut out: Vec<Circle> = Vec::new();
    for (x, y, r, s) in seen {
        // an outline has two edges, and its circle runs between them
        if let Some(c) = out.iter_mut().find(|c| (c.x - x).hypot(c.y - y) < 2.0 && (c.r - r).abs() < 4.0) {
            if (c.r - r).abs() > 1.0 && s > 0.8 * c.seen {
                c.r = (c.r + r) / 2.0;
            }
            continue;
        }
        let of = around(&edges, &near(x, y, r + close_to(r)), x, y, r, close_to(r));
        if share(of.iter().filter(|e| !taken[e.0]).map(|e| e.1), r) < OWN {
            continue;
        }
        of.iter().for_each(|e| taken[e.0] = true);
        out.push(Circle { x, y, r, color: fill(src, x, y, r), seen: s });
    }
    out
}

/// The color a circle's line is drawn in: the commonest along its edge that its fill is not.
pub fn line_color(src: &PixelSource, c: &Circle) -> [f64; 3] {
    commonest(src, c, &[c.r - 1.0, c.r - 0.5, c.r, c.r + 0.5], |p| (0..3).map(|k| (p[k] - c.color[k]).powi(2)).sum::<f64>() > 1600.0).unwrap_or(c.color)
}

/// The commonest color part of the way out from the middle.
pub fn fill(src: &PixelSource, x: f64, y: f64, r: f64) -> [f64; 3] {
    let c = Circle { x, y, r, color: [0.0; 3], seen: 0.0 };
    commonest(src, &c, &[0.55 * r, 0.7 * r, 0.82 * r], |_| true).unwrap_or([0.0; 3])
}

/// The commonest color of those wanted, on rings of these radii.
fn commonest(src: &PixelSource, c: &Circle, radii: &[f64], wanted: impl Fn(&[f64; 3]) -> bool) -> Option<[f64; 3]> {
    let mut seen: Vec<([f64; 3], usize)> = Vec::new();
    for r in radii {
        for k in 0..48 {
            let turn = std::f64::consts::TAU * f64::from(k) / 48.0;
            let (px, py) = ((c.x + r * turn.cos()).floor(), (c.y + r * turn.sin()).floor());
            if px < 0.0 || py < 0.0 || px >= src.width as f64 || py >= src.height as f64 {
                continue;
            }
            let i = (py as usize * src.width + px as usize) * 4;
            let p = [0, 1, 2].map(|k| f64::from(src.data[i + k]));
            if !wanted(&p) {
                continue;
            }
            match seen.iter_mut().find(|s| (0..3).map(|k| (s.0[k] - p[k]).powi(2)).sum::<f64>() < 150.0) {
                Some(s) => s.1 += 1,
                None => seen.push((p, 1)),
            }
        }
    }
    seen.into_iter().max_by_key(|s| s.1).map(|s| s.0)
}
