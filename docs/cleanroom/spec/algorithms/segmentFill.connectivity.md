# Spec: `algorithms/segmentFill.ts`, connectivity ordering only

Interface: `docs/cleanroom/interface/algorithms/segmentFill.connectivity.d.ts` in plottracer-ts.

Scope: only `orderByNearestNeighbour` and `nearestNeighbourOrder`. Everything else in
`algorithms/segmentFill.ts` (including the `Point2D` type, `floodFill`, `pointsFromColumnRuns`,
`bestInsertionIndex`, `subsample`) is PlotTracer's own and stays.

## Purpose

Points recovered column by column from a traced curve arrive in column order, which is wrong for a curve
that doubles back (a C shape alternates between its upper and lower branch). These two functions put the
points into curve order with a greedy nearest-neighbor walk: start at the first point and repeatedly step to
the closest point not yet visited. Distances are measured in pixel space, where both axes share a unit.

## `nearestNeighbourOrder(points): number[]`

Returns a permutation of 0..n-1 (n = number of points): entry k is the original index of the k-th point in
walk order. The input is not modified.

### The walk

- The walk always starts at original index 0.
- From the current point, the next point is the not-yet-visited point with the smallest squared Euclidean
  distance (dx² + dy², in the points' own units). Only a distance strictly smaller than every other
  candidate's, and strictly smaller than positive infinity, can win; see ties and non-finite values below.
- The walk continues until every point is visited, or until no candidate can win (see below).

### Ties: the candidate pool order (observable, needed for exact parity)

When several unvisited points share the smallest distance, the one that comes first in the **pool order**
wins. The pool order is not simply the original index order. It is defined as follows:

- Initially the pool lists the unvisited points (indices 1..n-1) in original index order.
- When a point is chosen, it leaves the pool, and the point that was at the **front** of the pool moves into
  the chosen point's former place in the pool (if the chosen point was itself at the front, nothing moves).
  All other pool positions are unchanged.

Example where this differs from "lowest original index wins": points 0 (0,0), 1 (1,9), 2 (10,0), 3 (1,0).
From 0 the nearest is 3 (distance 1); 3 was in the last pool place, so point 1, at the front, moves to that
place, leaving the pool as [2, 1]. From 3 (1,0), points 2 and 1 are both at squared distance 81; 2 is first
in the pool, so 2 wins. Result [0, 3, 2, 1] (a lowest-index rule would give [0, 3, 1, 2]).

### Non-finite values and early stop

A candidate whose squared distance is NaN or positive infinity can never win (it is never strictly below
infinity). If at some step no candidate can win (for example, the current point has a NaN coordinate, or
every remaining point does), the walk stops and the remaining unvisited points are appended in their current
pool order. A point with a NaN coordinate in the middle of the input is therefore visited only if it is the
starting point, and otherwise ends up after the walk stops. Squared distances of very large finite
coordinates (around 1e154 and beyond) overflow to infinity and behave the same way.

### Small inputs

- n = 0 returns `[]`.
- n = 1 returns `[0]`.
- n = 2 returns `[0, 1]` regardless of the coordinates.

### Complexity

Quadratic in n; callers keep n moderate (fills are capped and traces subsampled to 500 points).

## `orderByNearestNeighbour(points): Point2D[]`

Returns the points rearranged by `nearestNeighbourOrder(points)`: element k is a **new** object
`{ x, y }` copied from `points[order[k]]`. Only `x` and `y` are copied; any other properties on the input
objects are dropped, and the input array and objects are not modified. Its order is always identical to
`nearestNeighbourOrder` on the same input (callers rely on this to permute per-point payload such as
metadata by the index form).

## Worked examples (outputs from the current code)

| points (original order) | `nearestNeighbourOrder` | `orderByNearestNeighbour` |
|---|---|---|
| (none) | [] | [] |
| (3,4) | [0] | [(3,4)] |
| (3,4), (0,0) | [0, 1] | [(3,4), (0,0)] |
| C shape: (0,0), (0,10), (1,0), (1,10), (2,1), (2,9), (3,3), (3,7), (3,5) | [0, 2, 4, 6, 8, 7, 5, 3, 1] | [(0,0), (1,0), (2,1), (3,3), (3,5), (3,7), (2,9), (1,10), (0,10)] |
| (0,0), (5,0), (1,0), (-1,0) (tie at distance 1 between 2 and 3) | [0, 2, 3, 1] | [(0,0), (1,0), (-1,0), (5,0)] |
| (0,0), (1,9), (10,0), (1,0) (pool-order tie, see above) | [0, 3, 2, 1] | [(0,0), (1,0), (10,0), (1,9)] |
| (0,0), (2,0), (0,0), (1,0) (duplicate of the start, distance 0) | [0, 2, 3, 1] | [(0,0), (0,0), (1,0), (2,0)] |
| (0,0), (NaN,1), (3,0), (1,0) | [0, 3, 2, 1] | [(0,0), (1,0), (3,0), (NaN,1)] |
| (NaN,0), (1,0), (2,0) (start is NaN: walk stops at once) | [0, 1, 2] | [(NaN,0), (1,0), (2,0)] |
| (0,0), (1,0), (-1.5,0), (3,0) (greedy, not shortest overall) | [0, 1, 3, 2] | [(0,0), (1,0), (3,0), (-1.5,0)] |
| (0.5,0.5), (2.25,1), (0.75,3) | [0, 1, 2] | [(0.5,0.5), (2.25,1), (0.75,3)] |
| `[{x:1, y:2, extra:5}]` | [0] | [{x:1, y:2}] (a new object, `extra` dropped) |

## Callers (for context)

`engine/segmentFillRun.ts` and `engine/colorTraceRun.ts` (order traced points), and
`engine/calibrationSession.ts` (reorders a dataset's points with the index form so per-point metadata moves
with them).

## Tests that exercise it

- `algorithms/__tests__/segmentFillAndGridRemoval.test.ts` ("walks a doubling-back curve into curve order",
  "leaves a monotonic curve in its natural left-to-right order").

## Note

The pool-order tie rule is an inherited detail rather than a design choice. A rewrite could choose "lowest
original index wins" instead, but that changes results whenever ties occur after the first step (common on
integer pixel grids), so this spec keeps the current rule; any change should be recorded as a deliberate
difference.
