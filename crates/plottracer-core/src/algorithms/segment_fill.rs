//! Rust port of `algorithms/segmentFill.ts`: Segment Fill, the flood-fill curve trace (a clean-room
//! reimplementation of the concept), turning its mask into points and ordering them along the curve.
//!
//! Also home of [`Point2D`], which the TypeScript's sibling modules import from this file, and of the small
//! JavaScript-arithmetic helpers this package's ports share, so a rounding or a NaN behaves exactly as it does
//! in the TypeScript.

/// A position in image pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

/// Pixels the fill may spread to, `[x0, x1) x [y0, y1)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillBounds {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// The result of [`flood_fill`].
#[derive(Debug, Clone, PartialEq)]
pub struct FloodFillResult {
    /// The segment: 1 for each pixel that PASSED the color test.
    ///
    /// Not the search's bookkeeping. The fill must mark a pixel examined whether or not it matches, and when one
    /// array did both jobs every rejected pixel landed in the mask: the fill dilated by one pixel, so a 1px line
    /// exported three columns of points, two of them where the curve does not exist.
    pub mask: Vec<u8>,
    /// How many pixels the search took off its queue (capped at the fill limit; the mask may hold a few more
    /// that were queued when the cap was reached).
    pub filled: usize,
}

/// The fill stops after this many pixels, so a click on a large uniform region cannot run away.
pub const MAX_FILL_PX: usize = 80000;

/// `Math.max(a, b)` for two numbers: NaN if either is NaN.
pub(crate) fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// `Math.min(a, b)` for two numbers: NaN if either is NaN.
pub(crate) fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

/// `Math.round`: the nearest integer, halves toward positive infinity.
pub(crate) fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// `Math.hypot(a, b)` as V8 computes it (scaled by the larger magnitude, compensated sum), so a distance
/// comparison that ties in the TypeScript ties here too.
pub(crate) fn js_hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    if a == f64::INFINITY || b == f64::INFINITY {
        return f64::INFINITY;
    }
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    let max = if a > b { a } else { b };
    if max == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// Breadth-first flood fill from the seed, collecting the pixels whose RGB color lies within `threshold`
/// (Euclidean, 0 to 255 per channel) of the seed pixel's. `data` is RGBA, 4 bytes per pixel. Stops after
/// [`MAX_FILL_PX`] pixels. `bounds` limits where the fill may spread; the whole image when `None`.
///
/// The seed must lie inside the image (the TypeScript would read past the pixels); a seed outside it gives an
/// empty mask and `filled` 0. A NaN bound is not supported: the TypeScript then lets the fill wrap around the
/// image's edge, which no caller wants; here the image's own edge still stops it.
pub fn flood_fill(
    data: &[u8],
    width: usize,
    height: usize,
    seed_x: usize,
    seed_y: usize,
    threshold: f64,
    bounds: Option<FillBounds>,
) -> FloodFillResult {
    flood_fill_up_to(data, width, height, seed_x, seed_y, threshold, bounds, MAX_FILL_PX)
}

/// [`flood_fill`] with a limit of its own: a curve's fill is stopped where it is no longer a curve's, a region on a map
/// may be most of the picture.
#[allow(clippy::too_many_arguments)]
pub fn flood_fill_up_to(data: &[u8], width: usize, height: usize, seed_x: usize, seed_y: usize, threshold: f64, bounds: Option<FillBounds>, most: usize) -> FloodFillResult {
    let mut mask = vec![0u8; width * height];
    if seed_x >= width || seed_y >= height {
        return FloodFillResult { mask, filled: 0 };
    }
    let (w, h) = (width as f64, height as f64);
    let bx0 = js_max(0.0, bounds.map_or(0.0, |b| b.x0));
    let by0 = js_max(0.0, bounds.map_or(0.0, |b| b.y0));
    let bx1 = js_min(w, bounds.map_or(w, |b| b.x1));
    let by1 = js_min(h, bounds.map_or(h, |b| b.y1));
    let idx = (seed_y * width + seed_x) * 4;
    let (sr, sg, sb) = (data[idx] as i32, data[idx + 1] as i32, data[idx + 2] as i32);

    // Two arrays, deliberately: `seen` is the search's bookkeeping, `mask` is the answer.
    let mut seen = vec![0u8; width * height];
    let mut queue: Vec<(usize, usize)> = vec![(seed_x, seed_y)];
    seen[seed_y * width + seed_x] = 1;
    mask[seed_y * width + seed_x] = 1; // the seed defines the color, so it always matches
    let mut head = 0;
    let mut filled = 0;
    while head < queue.len() && filled < most {
        let (cx, cy) = queue[head];
        head += 1;
        filled += 1;
        let (cx, cy) = (cx as i64, cy as i64);
        for (nx, ny) in [(cx - 1, cy), (cx + 1, cy), (cx, cy - 1), (cx, cy + 1)] {
            let (fx, fy) = (nx as f64, ny as f64);
            if fx < bx0 || fx >= bx1 || fy < by0 || fy >= by1 {
                continue;
            }
            if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                continue; // only reachable with a NaN bound; see the doc comment
            }
            let vi = ny as usize * width + nx as usize;
            if seen[vi] != 0 {
                continue;
            }
            seen[vi] = 1; // examined, regardless of the verdict below
            let ni = vi * 4;
            let dr = (data[ni] as i32 - sr) as f64;
            let dg = (data[ni + 1] as i32 - sg) as f64;
            let db = (data[ni + 2] as i32 - sb) as f64;
            if (dr * dr + dg * dg + db * db).sqrt() <= threshold {
                mask[vi] = 1; // and only THIS is part of the curve
                queue.push((nx as usize, ny as usize));
            }
        }
    }
    FloodFillResult { mask, filled }
}

/// A run continues across a hole this many pixels tall: an anti-aliased curve traced with a tight threshold
/// can drop the odd interior pixel, and splitting a 3px curve over one hole would invent a second curve. Two
/// real branches are separated by the plot's own whitespace, which this cannot bridge.
pub const DEFAULT_RUN_GAP: f64 = 1.0;

/// A segment mask as image points: one point per run per column, at the run's center.
///
/// A column can hold more than one run, and collapsing them to one point (the old median per column) silently
/// deleted one branch of any curve that doubles back, while the output looked immaculate. Each contiguous run
/// is its own reading. Output is in column order, which is not curve order for such a curve; see
/// [`order_by_nearest_neighbour`].
pub fn points_from_column_runs(mask: &[u8], width: usize, height: usize, gap: f64) -> Vec<Point2D> {
    let mut points = Vec::new();
    let center = |a: i64, b: i64| js_round((a + b) as f64 / 2.0);
    for x in 0..width {
        let mut run_start: i64 = -1;
        let mut run_end: i64 = -1;
        for y in 0..height {
            if mask[y * width + x] != 0 {
                let yi = y as i64;
                if run_start == -1 {
                    run_start = yi;
                } else if (yi - run_end) as f64 > gap + 1.0 {
                    // Far enough from the last pixel to be a different branch.
                    points.push(Point2D { x: x as f64, y: center(run_start, run_end) });
                    run_start = yi;
                }
                run_end = yi;
            }
        }
        if run_start != -1 {
            points.push(Point2D { x: x as f64, y: center(run_start, run_end) });
        }
    }
    points
}

/// Walk order as original indices: start at point 0, then repeatedly step to the unvisited point with the
/// smallest squared distance. Ties go to the point earliest in the candidate pool, whose order is not plain
/// index order: when a point is taken, the pool's front entry moves into the vacated slot. A NaN or infinite
/// distance never wins; when nothing can win, the walk stops and the remaining pool is appended as it stands.
pub fn nearest_neighbour_order(points: &[Point2D]) -> Vec<usize> {
    let n = points.len();
    if n == 0 {
        return Vec::new();
    }
    let mut pool: Vec<usize> = (1..n).collect();
    let mut front = 0;
    let mut order = vec![0];
    let mut current = points[0];
    while front < n - 1 {
        let mut best_slot: Option<usize> = None;
        let mut best_dist = f64::INFINITY;
        for slot in front..n - 1 {
            let p = points[pool[slot]];
            let dx = p.x - current.x;
            let dy = p.y - current.y;
            let d = dx * dx + dy * dy;
            if d < best_dist {
                best_dist = d;
                best_slot = Some(slot);
            }
        }
        let Some(best) = best_slot else { break };
        let chosen = pool[best];
        pool[best] = pool[front];
        front += 1;
        order.push(chosen);
        current = points[chosen];
    }
    order.extend_from_slice(&pool[front..]);
    order
}

/// The points in [`nearest_neighbour_order`].
pub fn order_by_nearest_neighbour(points: &[Point2D]) -> Vec<Point2D> {
    nearest_neighbour_order(points).into_iter().map(|i| points[i]).collect()
}

/// The index in `existing` at which to splice a new point `q` so it disturbs the ordered polyline least
/// ("cheapest insertion" over the open path). An internal edge (a, b) costs d(a,q) + d(q,b) - d(a,b);
/// prepending costs d(q, first), appending d(last, q). Ties go to APPEND, so an ordinary left-to-right trace
/// keeps appending exactly as before. Only the order is decided; the point is never moved. True distances, not
/// squared: the comparison is a triangle-inequality quantity squared distances do not preserve.
pub fn best_insertion_index(existing: &[Point2D], q: Point2D) -> usize {
    let n = existing.len();
    if n == 0 {
        return 0;
    }
    let d = |a: Point2D, b: Point2D| js_hypot(a.x - b.x, a.y - b.y);
    let mut best_index = n;
    let mut best_cost = d(existing[n - 1], q);
    let prepend = d(q, existing[0]);
    if prepend < best_cost {
        best_cost = prepend;
        best_index = 0;
    }
    for i in 0..n - 1 {
        let (a, b) = (existing[i], existing[i + 1]);
        let cost = d(a, q) + d(q, b) - d(a, b);
        if cost < best_cost {
            best_cost = cost;
            best_index = i + 1;
        }
    }
    best_index
}

/// At most `max_points` of an ordered point list, evenly spaced and KEEPING BOTH ENDPOINTS: the end of a
/// traced curve is rarely the boring end (on a stress-strain curve it is the failure point).
pub fn subsample(points: &[Point2D], max_points: usize) -> Vec<Point2D> {
    if points.len() <= max_points {
        return points.to_vec();
    }
    if max_points <= 1 {
        return points.first().map(|p| vec![*p]).unwrap_or_default();
    }
    let step = (points.len() - 1) as f64 / (max_points - 1) as f64;
    (0..max_points).map(|i| points[js_round(i as f64 * step) as usize]).collect()
}
