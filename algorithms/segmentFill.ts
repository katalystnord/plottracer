/**
 * Originally ported from the pure functions of
 * ui-patches/engauge-algos.js's Segment Fill section (built 2026-07,
 * clean-room reimplementation of the flood-fill curve-tracing concept -
 * see that file's header for the original provenance note). Ported here
 * per CLAUDE.md's Step 1 scope: these were already proven framework-
 * independent this session; this is a straight TS port, not a rewrite.
 */

export interface Point2D {
  x: number;
  y: number;
}

export interface FloodFillResult {
  /**
   * The segment itself: 1 for each pixel that PASSED the colour test.
   *
   * **This used to be the BFS's `visited` array, and that was a live bug**
   * (found by audit + execution, 2026-07-16). One array was doing two jobs -
   * bookkeeping ("don't examine this pixel twice") and output ("this pixel is
   * part of the curve") - and those are different sets: BFS must mark a pixel
   * examined *whether or not* it matches, or it re-examines it forever. So
   * every rejected pixel was landing in the exported mask, which is the fill
   * **dilated by one pixel** in every direction. A 1px-wide line exported three
   * columns of points, two of them where the curve does not exist.
   *
   * The name was honest and the usage was not. They are now two arrays.
   */
  mask: Uint8Array;
  /** How many pixels are in `mask`. */
  filled: number;
}

const MAX_FILL_PX = 80000;

/**
 * BFS flood fill from (seedX, seedY) collecting pixels whose RGB color is
 * within `threshold` (0-255 Euclidean distance) of the seed pixel.
 * `data` is a flat RGBA Uint8ClampedArray/Uint8Array (4 bytes per pixel),
 * same shape as ImageData.data. Caps at MAX_FILL_PX to prevent runaway
 * fills on large uniform regions.
 */
export function floodFill(
  data: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  seedX: number,
  seedY: number,
  threshold: number,
  /** Pixels the fill may spread to, [x0, x1) × [y0, y1); the whole image when absent. */
  bounds?: { x0: number; y0: number; x1: number; y1: number }
): FloodFillResult {
  const bx0 = Math.max(0, bounds?.x0 ?? 0), by0 = Math.max(0, bounds?.y0 ?? 0);
  const bx1 = Math.min(width, bounds?.x1 ?? width), by1 = Math.min(height, bounds?.y1 ?? height);
  const idx = (seedY * width + seedX) * 4;
  const sr = data[idx]!;
  const sg = data[idx + 1]!;
  const sb = data[idx + 2]!;

  // Two arrays, deliberately: `seen` is BFS bookkeeping (examined already),
  // `mask` is the answer (passed the colour test). Conflating them dilated
  // every trace by 1px -- see FloodFillResult.mask.
  const seen = new Uint8Array(width * height);
  const mask = new Uint8Array(width * height);
  const queue: number[] = [seedX | (seedY << 16)]; // pack x,y into one int (images < 65535px)
  seen[seedY * width + seedX] = 1;
  mask[seedY * width + seedX] = 1; // the seed defines the colour, so it always matches
  let head = 0;
  let filled = 0;

  while (head < queue.length && filled < MAX_FILL_PX) {
    const packed = queue[head++]!;
    const cx = packed & 0xffff;
    const cy = (packed >> 16) & 0xffff;
    filled++;

    const neighbours: [number, number][] = [
      [cx - 1, cy],
      [cx + 1, cy],
      [cx, cy - 1],
      [cx, cy + 1],
    ];
    for (let i = 0; i < neighbours.length; i++) {
      const [nx, ny] = neighbours[i]!;
      if (nx < bx0 || nx >= bx1 || ny < by0 || ny >= by1) continue;
      const vi = ny * width + nx;
      if (seen[vi]) continue;
      seen[vi] = 1; // examined -- regardless of the verdict below
      const ni = vi * 4;
      const dr = data[ni]! - sr;
      const dg = data[ni + 1]! - sg;
      const db = data[ni + 2]! - sb;
      if (Math.sqrt(dr * dr + dg * dg + db * db) <= threshold) {
        mask[vi] = 1; // and only THIS is part of the curve
        queue.push(nx | (ny << 16));
      }
    }
  }

  return { mask, filled };
}

/**
 * A run continues across a hole this many pixels tall.
 *
 * 0 would mean strictly contiguous, which is right in principle -- a
 * flood-filled segment IS connected -- but an anti-aliased curve traced with a
 * tight threshold can drop the odd interior pixel, and splitting a 3px curve
 * into two "branches" over a single hole would invent a second curve. 1 spans
 * that without being able to bridge two real branches, which are separated by
 * the plot's own whitespace.
 */
const DEFAULT_RUN_GAP = 1;

/**
 * Convert a segment mask to {x, y} image coordinates: **one point per run per
 * column**, at the run's centre.
 *
 * **This replaces `orderByColumnMedian`, which silently deleted half a curve**
 * (found by audit, 2026-07-16; mechanism nailed down by execution after a first
 * explanation proved wrong -- see below, it is worth not re-learning).
 *
 * That function took one point per column at the median y. On a curve that
 * doubles back -- hysteresis, an unloading branch, stress-strain past the peak
 * -- a column holds pixels from BOTH branches, and one point cannot describe
 * two. Executed on a C-shape with a correct mask: `upperKept=0`, `lowerKept=6`.
 * **The entire upper branch vanished, and the output looked immaculate** -- a
 * clean 7-point curve, every point genuinely on the figure, nothing to see. A
 * plausible answer to a question nobody asked. That is the "poisoning a
 * downstream dataset" failure in its quietest form, in the feature whose whole job is
 * to spare you tracing by hand.
 *
 * **What it did NOT do, despite this comment once saying so: fabricate.**
 * `ys[mid]` is a member of the column's own pixel list, so a median can never
 * return a y outside the mask. The points-in-empty-space that the audit
 * observed were real, but they came from the *dilation* bug (see
 * FloodFillResult.mask) corrupting the very list the median then sampled --
 * near a vertical feature the dilation smeared it across neighbouring columns.
 * **Two entangled bugs, and the first diagnosis credited the wrong one.** Both
 * are fixed; the distinction is kept because "loses data" and "invents data"
 * need different defences.
 *
 * Its own header named the assumption ("works perfectly for monotonic curves -
 * the primary at-scale use case") rather than deciding it. The shape of the
 * mistake is this repo's recurring one: a **capture convenience** ("scan the
 * columns, take the middle") promoted to a **data model**.
 *
 * ⚑⚑ A COLUMN CAN HOLD MORE THAN ONE RUN, and collapsing them to one point is
 * what loses a doubling-back curve. Each contiguous run of filled pixels in a
 * column is its own reading, and runs merge only by proximity in BOTH x and y,
 * so two branches of a curve passing through the same column never collapse into
 * each other.
 *
 * ⚑ A flood-filled segment is connected by construction, so contiguity IS the
 * run boundary and no averaging-window height is needed to find one.
 *
 * ⚑ Engauge's `src/Segment/SegmentFactory.cpp` keeps multiple runs per column
 * too. Read for the CONCEPT ONLY and never ported: it is GPL-2.0, and this
 * project keeps reading and implementing strictly separated.
 *
 * Output is in column order, which is NOT curve order for a doubling-back
 * curve -- see orderByNearestNeighbour, which is the other half of the fix.
 */
export function pointsFromColumnRuns(
  mask: Uint8Array,
  width: number,
  height: number,
  gap: number = DEFAULT_RUN_GAP
): Point2D[] {
  const points: Point2D[] = [];
  for (let x = 0; x < width; x++) {
    let runStart = -1;
    let runEnd = -1;
    for (let y = 0; y < height; y++) {
      if (mask[y * width + x]) {
        if (runStart === -1) {
          runStart = y;
        } else if (y - runEnd > gap + 1) {
          // Far enough from the last pixel to be a different branch.
          points.push({ x, y: Math.round((runStart + runEnd) / 2) });
          runStart = y;
        }
        runEnd = y;
      }
    }
    if (runStart !== -1) points.push({ x, y: Math.round((runStart + runEnd) / 2) });
  }
  return points;
}

// Curve ordering by a greedy nearest-neighbor walk, so a traced curve that
// doubles back (a C shape) comes out in curve order rather than column order.
// Written from docs/cleanroom/spec/algorithms/segmentFill.connectivity.md
// (clean-room rewrite, 2026-12-21).

/**
 * Walk order as original indices: start at point 0, then repeatedly step to
 * the unvisited point with the smallest squared pixel distance. Ties go to the
 * point earliest in the candidate pool, whose order is not plain index order:
 * when a point is taken, the pool's front entry moves into the vacated slot.
 * A NaN or infinite distance never wins; when nothing can win, the walk stops
 * and the remaining pool is appended as it stands.
 */
export function nearestNeighbourOrder(points: readonly Point2D[]): number[] {
  const n = points.length;
  if (n === 0) return [];
  const pool: number[] = [];
  for (let i = 1; i < n; i++) pool.push(i);
  let front = 0; // pool[front..] are the unvisited points, in pool order
  const order = [0];
  let current = points[0]!;
  while (front < n - 1) {
    let bestSlot = -1;
    let bestDist = Infinity;
    for (let slot = front; slot < n - 1; slot++) {
      const p = points[pool[slot]!]!;
      const dx = p.x - current.x;
      const dy = p.y - current.y;
      const d = dx * dx + dy * dy;
      if (d < bestDist) {
        bestDist = d;
        bestSlot = slot;
      }
    }
    if (bestSlot === -1) break;
    const chosen = pool[bestSlot]!;
    pool[bestSlot] = pool[front]!;
    front++;
    order.push(chosen);
    current = points[chosen]!;
  }
  for (let slot = front; slot < n - 1; slot++) order.push(pool[slot]!);
  return order;
}

/** The points in `nearestNeighbourOrder`, as fresh `{ x, y }` objects. */
export function orderByNearestNeighbour(points: readonly Point2D[]): Point2D[] {
  return nearestNeighbourOrder(points).map((i) => ({ x: points[i]!.x, y: points[i]!.y }));
}

/**
 * The index in `existing` at which to splice a newly placed point `q` so it
 * disturbs the ordered polyline as little as possible -- v1.1 #1's insert-in-
 * place ordering. Returns a value in [0, existing.length].
 *
 * "Cheapest insertion" over the OPEN path: an internal edge (a, b) costs
 * dist(a,q) + dist(q,b) - dist(a,b) -- the extra path length q adds between two
 * neighbours -- while prepending before the first point costs dist(q, p0) and
 * appending after the last costs dist(pn-1, q). The smallest wins. Ties resolve
 * toward APPEND (append is the initial best and only a STRICTLY smaller cost
 * displaces it), so a normal left-to-right trace -- each new point nearest the
 * last -- keeps landing at the end exactly as a plain append would. The new
 * behaviour only bites when a point is dropped back into the middle of a curve
 * it belongs in, moving just that one point (every other index is preserved by
 * splicing at the chosen edge).
 *
 * Only the ORDER is decided here; the point's coordinates are never touched
 * (tenet 9). Empty -> 0, a single existing point -> 1 (append). True distances
 * (not squared) are required: the a->q->b minus a->b comparison is a triangle-
 * inequality quantity that squared distances don't preserve.
 */
export function bestInsertionIndex(existing: readonly Point2D[], q: Point2D): number {
  const n = existing.length;
  if (n === 0) return 0;
  const d = (a: Point2D, b: Point2D) => Math.hypot(a.x - b.x, a.y - b.y);
  // Append is the default and the tie-winner (strict `<` below never unseats it
  // on an equal cost).
  let bestIndex = n;
  let bestCost = d(existing[n - 1]!, q);
  const prepend = d(q, existing[0]!);
  if (prepend < bestCost) {
    bestCost = prepend;
    bestIndex = 0;
  }
  for (let i = 0; i < n - 1; i++) {
    const a = existing[i]!;
    const b = existing[i + 1]!;
    const cost = d(a, q) + d(q, b) - d(a, b);
    if (cost < bestCost) {
      bestCost = cost;
      bestIndex = i + 1;
    }
  }
  return bestIndex;
}

/**
 * Subsample an ordered point array to at most `maxPoints`, evenly spaced
 * rather than clustered, **keeping both endpoints**.
 *
 * The old step was `length / maxPoints` over `i < maxPoints`, so the last index
 * taken was `round((maxPoints-1) * length/maxPoints)` -- for 100 points capped
 * at 10, index 90, and points 91-99 were silently discarded. **The end of a
 * traced curve is rarely the boring end**: on a stress-strain curve it is the
 * failure point, which is usually the reason the figure was digitized at all.
 * Spanning `length - 1` over `maxPoints - 1` intervals lands exactly on both
 * ends.
 */
export function subsample(points: Point2D[], maxPoints: number): Point2D[] {
  if (points.length <= maxPoints) return points;
  if (maxPoints <= 1) return points.length > 0 ? [points[0]!] : [];
  const step = (points.length - 1) / (maxPoints - 1);
  const result: Point2D[] = [];
  for (let i = 0; i < maxPoints; i++) {
    result.push(points[Math.round(i * step)]!);
  }
  return result;
}
