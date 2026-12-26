# Spec: core/calibration.ts

Interface: `docs/cleanroom/interface/core/calibration.d.ts` in plottracer-ts.

## Purpose

`Calibration` is an ordered list of calibration points. Each point pairs a pixel position (`px`, `py`) with two or
three user-entered values (`dx`, `dy`, optionally `dz`), kept exactly as given (strings, numbers, whatever the caller
passed; nothing is parsed here). It also keeps a set of "selected" point indices for the UI. Every axes class reads its
points from one of these.

## The value-slot count ("dimensions")

- `new Calibration()` or `new Calibration(undefined)` or `new Calibration(null)` has 2 value slots per point.
- `new Calibration(n)` has `n` slots. Only 2 and 3 are used by the app.
- `getDimensions()` returns that count: `new Calibration(2)` gives 2, `new Calibration(3)` gives 3, `new Calibration()`
  gives 2.

With 2 slots a point stores `dx` and `dy`; any third value passed to `addPoint` or `setDataAt` is ignored and never
stored anywhere (in particular it must not leak into a neighboring point). With 3 slots a point also stores `dz`.

## Members

### `getCount(): number`

Number of points added so far. A new instance returns 0. Two `addPoint` calls give 2.

### `addPoint(pxi, pyi, dxi, dyi, dzi?)`

Appends a point at the end of the list. No validation of any argument. The new point's index is the previous
`getCount()`. With 3 slots and `dzi` omitted, the stored third value is absent and reads back as `null`.

### `getPoint(index): CalibrationPoint | null`

- `index < 0` or `index >= getCount()`: returns `null`.
- Otherwise returns a fresh object `{ px, py, dx, dy, dz }` holding that point's stored values.
- `dz` is always `null` for a 2-slot calibration. For a 3-slot calibration it is the stored third value, or `null`
  if none was stored (`undefined` is reported as `null`). Likewise `dx`/`dy` read back as `null` if absent.

Examples (from the tests):

- 2 slots, `addPoint(10, 20, '0', '100')`, `addPoint(30, 40, '1', '200')`:
  `getPoint(0)` is `{ px: 10, py: 20, dx: '0', dy: '100', dz: null }`,
  `getPoint(1)` is `{ px: 30, py: 40, dx: '1', dy: '200', dz: null }`, `getPoint(-1)` and `getPoint(2)` are `null`.
- 3 slots, `addPoint(1, 2, 'a', 'b', 'name')`, `addPoint(3, 4, 'c', 'd', 'other')`:
  `getPoint(0).dz` is `'name'`, `getPoint(1).dz` is `'other'`, `getPoint(1).dx` is `'c'`.
- 2 slots, `addPoint(100, 500, '0', '0')`: `getPoint(0)` is `{ px: 100, py: 500, dx: '0', dy: '0', dz: null }`.

### `changePointPx(index, npx, npy)`

Replaces the pixel position of point `index`; its values are untouched. Out of range (`index < 0` or
`index >= getCount()`): silently does nothing (no point is created).

Example: after the two-point calibration above, `changePointPx(0, 111, 222)` makes `getPoint(0)`
`{ px: 111, py: 222, dx: '0', dy: '100', dz: null }`; point 1 unchanged. `changePointPx(2, 999, 999)` changes nothing
and `getCount()` stays 2.

### `setDataAt(index, dxi, dyi, dzi?)`

Replaces the values of point `index`; its pixel is untouched. The third value is written only for a 3-slot
calibration (for a 2-slot one it is discarded and point `index + 1` is unaffected). Out of range: silently does
nothing.

Examples: two-point calibration, `setDataAt(0, '5', '500')` gives `getPoint(0)` `{ px: 10, py: 20, dx: '5', dy: '500',
dz: null }`. `setDataAt(0, 'A', 'B', 'X')` on 2 slots leaves `dz` `null` and `getPoint(1).dx` `'1'`. On 3 slots,
`setDataAt(0, 'a2', 'b2', 'renamed')` makes `dz` `'renamed'`.

### `findNearestPoint(x, y, threshold?): number`

Returns the index of the point whose Euclidean pixel distance to `(x, y)` is smallest among points whose distance is
at most `threshold` (inclusive). Returns -1 if none qualifies (including an empty calibration).

- `threshold` defaults to 50 when omitted, `undefined` or `null`.
- Ties: the lowest index wins (a later point must be strictly closer to replace an earlier one).
- A point whose distance is NaN never qualifies.

Examples:

- Points (0,0) and (40,30): `findNearestPoint(3, 4)` is 0; `findNearestPoint(38, 28)` is 1.
- One point (0,0): `findNearestPoint(30, 40)` is 0 (distance exactly 50); `findNearestPoint(0, 51)` is -1;
  `findNearestPoint(0, 10, 5)` is -1; `findNearestPoint(0, 10, 20)` is 0.
- Points (500,500) and (1,1): `findNearestPoint(0, 0)` is 1.
- Points (0,0) and (100,100): `findNearestPoint(5, 5, 50)` is 0; `findNearestPoint(500, 500, 50)` is -1.

### Selection set

- `selectPoint(index)`: adds `index` to the selection if not already present. No range check; any number is accepted.
  Insertion order is kept.
- `selectNearestPoint(x, y, threshold?)`: selects the index `findNearestPoint(x, y, threshold)` returns, or does nothing
  if it returns -1.
- `getSelectedPoints()`: the selected indices in insertion order. The old code returns its live internal array (a
  caller mutating it mutates the selection); nothing in the app relies on that, so returning a copy is acceptable.
- `unselectAll()`: empties the selection.
- `isPointSelected(index)`: whether `index` is in the selection.

Examples: two points; `selectPoint(0)` then `isPointSelected(0)` true, `isPointSelected(1)` false,
`getSelectedPoints()` `[0]`. `selectPoint(1)` twice gives `[1]`. After selecting 0 and 1, `unselectAll()` gives `[]`.
Points (10,10) and (400,400): `selectNearestPoint(12, 12)` gives `[0]`; with only (10,10), `selectNearestPoint(900, 900)`
gives `[]`.

The selection is independent of the point list: adding or moving points does not change it.

## Serialized data

`core/plotData.ts` reads points through `getCount`/`getPoint` and writes them to the project file; it rebuilds a
calibration with `addPoint`. The field names `px`, `py`, `dx`, `dy`, `dz` are part of the public `CalibrationPoint`
shape. The ternary and spider axes read a name from `dz`.

## Tests exercising this unit

- `core/__tests__/calibration.test.ts` (complete coverage of every member)
- `core/__tests__/foundation.test.ts` ("Calibration" block)
- Indirectly, every axes test.
