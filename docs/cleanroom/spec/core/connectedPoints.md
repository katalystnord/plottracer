# Spec: core/connectedPoints

Interface: `docs/cleanroom/interface/core/connectedPoints.d.ts` in plottracer-ts.

## Purpose

Measurement containers. A measurement is an ordered list of "connections"; each connection is a flat list of pixel
coordinates (x1, y1, x2, y2, ...) describing one drawn measurement. In PlotTracer these classes are used only as the
in-memory form of a project's saved measurements: `PlotData` fills them when reading a file and reads them back when
writing one. Interactive measuring and the derived values (lengths, angles, areas in data units) live elsewhere
(`core/measurementValues.ts`, the UI overlay) and are not part of this unit.

## Public members

### `ConnectedPoints`

- `new ConnectedPoints(connectivity)`: creates an empty container. `connectivity` is the number of points one
  connection is expected to hold: 2 for a distance, 3 for an angle, -1 for "varies" (an area polygon). Subclasses can
  read the connection list and the connectivity (both are protected in the interface); nothing public exposes the
  connectivity. No validation is done on the number.
- `addConnection(plist)`: appends `plist` to the end of the list. The array is stored as given, not copied: a later
  `getConnectionAt` for that index returns the very same array object, so mutating the caller's array is visible.
  No validation of length, parity, or finiteness. Given an empty container, `addConnection([0,0,3,4])` makes
  `connectionCount()` 1.
- `getConnectionAt(index)`: returns the stored array at `index` when `index` is less than the count; otherwise
  `undefined`. Given connections `[[0,0,3,4]]`: index 0 gives `[0,0,3,4]`; index 5 gives `undefined`; index -1 also
  gives `undefined` (no element exists at a negative position).
- `connectionCount()`: number of connections added so far. A fresh container reports 0.

There is no removal, editing or selection API; PlotTracer never needs one from this unit.

### `DistanceMeasurement`

- `new DistanceMeasurement()`: connectivity 2. A connection is `[x1, y1, x2, y2]`.
- `getDistance(index)`: the Euclidean pixel distance between the connection's first point (elements 0, 1) and second
  point (elements 2, 3), i.e. sqrt((x1 - x2)^2 + (y1 - y2)^2). Returns `undefined` when `index` is not less than the
  count. Extra trailing numbers are ignored.
  - `[0,0,3,4]` gives 5.
  - `[0,0,3,4,9,9]` gives 5.
  - `[1,1]` (too short) gives `NaN`.
  - an index equal to or above the count gives `undefined`.
  - a negative or fractional index throws a TypeError in the current code (see "Edge cases").

### `AngleMeasurement`

- `new AngleMeasurement()`: connectivity 3. A connection is `[x1, y1, x2, y2, x3, y3]`, ordered arm point, vertex,
  arm point (the order the canvas draws them; consumers in `core/measurementValues.ts` rely on the middle point being
  the vertex). No angle computation is provided here.

### `AreaMeasurement`

- `new AreaMeasurement()`: connectivity -1 (variable). A connection is a polygon's vertices flattened,
  `[x1, y1, x2, y2, ..., xn, yn]`. No area computation is provided here.

## Serialized form

These classes do not serialize themselves. `PlotData` writes each measurement as
`{ "type": "Distance" | "Angle" | "Area", "name": <same as type>, "data": [<connection>, ...], "axesName"?: ... }`,
where `data` is exactly the list of connections in order. See `spec/core/plotData.md`, "measurementColl".

## Edge cases and constants

- Connectivity constants: Distance 2, Angle 3, Area -1.
- `getDistance` only answers when the instance's connectivity is 2 (always true for a `DistanceMeasurement`).
- Current behavior for a negative or non-integer index passed to `getDistance`: the bound test passes (the index is
  less than the count) but no connection exists there, and the call throws a TypeError. `getConnectionAt` with the
  same index returns `undefined` instead. A rewrite may return `undefined` for both; nothing in the app passes such an
  index.

## Worked examples (from running the current code)

| Call | Result |
|---|---|
| Distance with `[0,0,3,4]`, `[1,1]`, `[0,0,3,4,9,9]`: `connectionCount()` | 3 |
| `getConnectionAt(0)` / `(5)` / `(-1)` | `[0,0,3,4]` / `undefined` / `undefined` |
| `getDistance(0)` / `(1)` / `(2)` / `(3)` | 5 / NaN / 5 / `undefined` |
| `getDistance(-1)`, `getDistance(1.5)` | throws TypeError |
| Angle: add `c = [1,2,3,4,5,6]`, then `getConnectionAt(0) === c` | true (same array object) |
| `new ConnectedPoints(5)` then one `addConnection([1])`: count | 1 |
| `new AreaMeasurement().connectionCount()` | 0 |

## Tests that exercise this unit

- `core/__tests__/plotDataAccessors.test.ts` (binding measurements to axes, auto-attach, type filtering)
- `core/__tests__/plotDataRelations.test.ts` (measurements through serialize and back, deletion)
- `core/__tests__/plotDataSerialize.test.ts` ("serialize - measurements", document metadata keyed by index)
- `core/__tests__/plotDataFixtures.test.ts` (all three kinds survive WebPlotDigitizer fixtures and a re-save)
- `core/__tests__/measurementValues.test.ts` (consumer of the connection layout)
