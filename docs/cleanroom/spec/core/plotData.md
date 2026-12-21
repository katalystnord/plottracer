# Spec: core/plotData

Interface: `docs/cleanroom/interface/core/plotData.d.ts`.

## Purpose

`PlotData` is the in-memory project model: the collections of axes (coordinate systems), datasets, measurements and
category axes, the relationships between them (which axes and which category axis each dataset is read against,
which axes each measurement is read against), and a few per-figure layers (heatmap record, not-data regions, data
area). It writes the whole model to a plain JSON-ready object (`serialize`) and rebuilds it from one (`deserialize`),
reading PlotTracer's own files, WebPlotDigitizer version 4 files (the same envelope) and WebPlotDigitizer version 3
files (the legacy `{ "wpd": ... }` envelope).

Callers: `engine/projectFile.ts` (save and open of `.plottracer` projects, `plotData` member),
`engine/calibrationSession.ts` (undo snapshots: serialize then deserialize), `engine/wpdImport.ts` (opening
WebPlotDigitizer projects; it also reads `DESERIALIZED_AXES_TYPES`). None of them passes `documentMetadata` to
`serialize`; all of them treat a `false` result from `deserialize` as "could not open".

Relationships are by object identity: two different `Dataset` objects with the same name are different keys.

---

## Exports

### `AnyAxes`, `AnyMeasurement`

Type unions only: the nine axes classes (XY, Bar, Polar, Ternary, Map, Image, CircularChartRecorder, Spider, Pie)
and the three measurement classes.

### `DESERIALIZED_AXES_TYPES`

A read-only set of exactly the nine `type` strings that `deserialize` builds (any other axes `type` in a file is
skipped):

`XYAxes`, `BarAxes`, `PolarAxes`, `TernaryAxes`, `MapAxes`, `SpiderAxes`, `PieAxes`, `ImageAxes`,
`CircularChartRecorderAxes`.

(Iteration order in the current build is the order listed.) `engine/wpdImport.ts` uses it to pair each axes object
that was loaded with its entry in the file, so it must stay identical to the set of types the loader accepts.

### `DocumentMetadata`

Returned by `deserialize` for a version 4 file, and optionally passed to `serialize`. Shape:
`{ file?: Group, page?: Group, misc?: any }` where `Group = { axes?: {[key]: list}, datasets?: {[key]: list},
measurements?: {[key]: list} }`. The two directions use the keys differently; see `deserialize` and `serialize`.

---

## Model accessors (behavior)

Initial state of `new PlotData()`: no axes, datasets, measurements or category axes; no bindings; heatmap layer
`null`; not-data regions `[]`; data area `null`; top colors `null`; grid detection data `null`.

### Axes

- `addAxes(ax)`: appends to the axes list (duplicates are not checked).
- `getAxesColl()`: the live axes list in insertion order (same array object each call).
- `getAxesNames()`: a new array of each axes' `name`, in list order.
- `getAxesCount()`: list length.
- `deleteAxes(ax)`: if `ax` is in the list, removes it (first occurrence) and changes every dataset or measurement
  bound to it to be bound to `null` ("orphaned"; `getAxesForDataset` then returns `null`, not `undefined`). Bindings
  to other axes are untouched. If `ax` is not in the list, nothing changes at all (bindings to it are kept). Calling
  it twice is harmless.

### Datasets

- `addDataset(ds)`: appends (duplicates not checked; adding the same object twice lists it twice).
- `getDatasets()`: the live list in insertion order. `getDatasetNames()`: names in order. `getDatasetCount()`: length.
- `deleteDataset(ds)`: if held, removes its first occurrence and forgets its axes binding, its auto-detection data and
  its category-axis binding (all three then read `undefined`). If not held, nothing changes (a binding set for an
  unheld dataset survives).
- `setAxesForDataset(ds, ax)`: binds (or rebinds) `ds` to `ax`; `null` is a valid "bound to nothing" value. Works
  for datasets not in the list.
- `getAxesForDataset(ds)`: the bound axes; `null` if bound to nothing or orphaned by `deleteAxes`; `undefined` if
  never bound.
- `setAutoDetectionDataForDataset(ds, data)` / `getAutoDetectionDataForDataset(ds)`: an opaque value stored per
  dataset (not shared between datasets). Returns `undefined` when none was stored; no default object is invented.

### Category axes

Mirror of the axes API, for `CategoryAxis` objects (an ordered name list with optional tick geometry, defined in
`core/categoryAxis.ts`, which is not part of this unit).

- `addCategoryAxis(ax)`, `getCategoryAxisColl()` (live list), `getCategoryAxisCount()`.
- `deleteCategoryAxis(ax)`: if held, removes it and sets every dataset bound to it to `null`; other bindings kept;
  not held: no change.
- `setCategoryAxisForDataset(ds, ax | null)` / `getCategoryAxisForDataset(ds)`: independent of the value-axes
  binding (two datasets on different value axes can share one category axis). `undefined` if never set, `null` if
  set to null or orphaned.

### Measurements

- `addMeasurement(ms, skipAutoAttach?)`: appends. In addition, when `skipAutoAttach` is falsy, `ms` is a
  `DistanceMeasurement`, and the axes list is non-empty, the measurement is bound to the first axes in list order that
  is a `MapAxes` or an `ImageAxes` (axes of other types are skipped; if none qualifies, no binding is made). Angle and
  area measurements are never auto-bound. With `skipAutoAttach` true, no binding is made.
  - Example: axes list XY, Image "I", Map "M"; adding a distance binds it to "I"; adding a distance with
    `skipAutoAttach` leaves it unbound (`undefined`); adding an area leaves it unbound.
- `getMeasurementColl()`: live list in insertion order.
- `getMeasurementsByType(Class)`: a new array of the measurements that are instances of `Class`, in list order.
- `deleteMeasurement(ms)`: if held, removes it and forgets its binding (`undefined` afterward); otherwise no change.
- `setAxesForMeasurement(ms, ax | null)` / `getAxesForMeasurement(ms)`: same semantics as for datasets
  (`deleteAxes` orphans measurements to `null` too).

### Figure layers

- `setDataArea(area | null)` / `getDataArea()`: the rectangle `{x, y, width, height}` (image pixels) where automatic
  tools search, or `null`. The setter stores a shallow copy and does NOT validate (a negative width is stored as
  given); the getter returns a fresh copy each time, so mutating either side does not affect the model.
- `setNotDataRegions(list)` / `getNotDataRegions()`: rectangles the user marked as not data, each
  `{x, y, width, height, kind?: 'legend'}`. Both directions copy every rectangle; no validation on set.
- `setHeatmapLayer(layer | null)` / `getHeatmapLayer()`: the heatmap's record (see format below), stored and returned
  BY REFERENCE (the same object comes back, and `serialize` writes that same object). `null` means "no record", which
  is distinct from an empty record.
- `setTopColors(v)` / `getTopColors()`: an opaque value, stored and returned as is.
- `getGridDetectionData()`: always `null` in this build (there is no setter and the loader never fills it).

### `reset()`

Empties the axes, datasets, measurements and category axes, forgets every binding (value axes, category axes,
measurements) and all auto-detection data, sets the heatmap layer to `null`, not-data regions to `[]`, data area to
`null`, grid detection data to `null`. It does NOT clear the top colors (a value set before `reset` or `deserialize`
is still returned afterward).

---

## `serialize(documentMetadata?)`

Returns a new plain object (JSON-ready apart from `undefined`-valued keys, which JSON drops). It never fails for a
model built through the normal paths, with one exception: an axes object (other than `ImageAxes`) that holds no
calibration at all makes it throw (see "Edge cases").

### Top level, in key order

| Key | When written | Value |
|---|---|---|
| `version` | always | `[4, 2]` |
| `axesColl` | always (may be `[]`) | one entry per axes, list order |
| `datasetColl` | always (may be `[]`) | one entry per dataset, list order |
| `measurementColl` | always (may be `[]`) | one entry per measurement, list order |
| `heatmapLayer` | only when the layer is not `null` | the stored layer object itself |
| `notDataRegions` | only when there is at least one region | copies of the regions |
| `dataArea` | only when one is set | a copy |
| `categoryAxisColl` | only when there is at least one category axis | one entry per category axis |
| `misc` | only when `documentMetadata` is given and its `misc` is truthy | `documentMetadata.misc` as is |

So an empty model serializes to exactly `{"version":[4,2],"axesColl":[],"datasetColl":[],"measurementColl":[]}`,
and a project that uses none of the later additions has no extra keys (older readers see an unchanged shape).

### `axesColl` entry

Common keys, in order: `name`, `type`, then `file` and `page` (only when supplied through `documentMetadata`, see
below), then the type-specific flags, then `metadata` (only when the axes' `getMetadata()` has at least one key),
then `calibrationPoints` (every type except `ImageAxes`): one `{px, py, dx, dy, dz}` per calibration point, in
calibration order, with the values exactly as the calibration holds them (data values are usually strings, as typed;
`dz` is often `null`).

Type-specific flags written (each read from the axes object's public getter):

| `type` | Flags |
|---|---|
| `XYAxes` | `isLogX` (`isLogX()`), `isLogY` (`isLogY()`), `noRotation` (`noRotation()`) |
| `BarAxes` | `isLog`, `isRotated`, `hasBaseline` (`hasDeclaredBaseline()`), `baselineValue` (`getBaselineValue()`), `isStacked`, `candlesFlipped` |
| `PolarAxes` | `isDegrees` (`isThetaDegrees()`), `isClockwise` (`isThetaClockwise()`), `isLog` (`isRadialLog()`), `isCircular` (`isCircularPlot()`) |
| `TernaryAxes` | `isRange100` (no orientation flag is written; the corner names travel in the calibration points' `dz`) |
| `MapAxes` | `scaleLength` (`getScaleLength()`), `unitString` (`getUnits()`), `originLocation` (`getOriginLocation()`), `imageHeight` (`getImageHeight()`) |
| `ImageAxes` | none, and no `calibrationPoints` key |
| `CircularChartRecorderAxes` | `startTime` (`getStartTime()`, the string as entered), `rotationTime`, `rotationDirection` |
| `PieAxes` | none. The pie's total, sweep and tilt are expected in the axes metadata under `pieTotal`, `pieSweep`, `pieTilted` (put there by `engine/calibrationSession.ts`, not by this unit). A pie built through `core/` alone carries none, and reopens at the reader's defaults (pinned by `plotDataAxesRoundTrip.test.ts`). |
| `SpiderAxes` | `isLog`. Everything else lives in the calibration points, one per spoke: `dx` the known value, `dy` that spoke's center value, `dz` the spoke's name. |

### `datasetColl` entry

Keys, in order:

1. `name`
2. `axesName`: the bound axes' name, or `''` when the dataset is unbound or bound to `null`.
3. `colorRGB`: `[r, g, b, a]` from the dataset's color.
4. `metadataKeys`: the dataset's metadata key list.
5. `data`: one entry per point, in point order (below).
6. `categoryAxisName`: only when bound to a (non-null) category axis.
7. `file`, `page`: only when supplied through `documentMetadata`.
8. `groupNames`: only when the dataset has slots; the slot-name list.
9. `metadata`: only when the series metadata has at least one key.
10. `autoDetectionData`: always present; the stored opaque value, or `null` when none.

Point entry, in key order: `x`, `y`, `metadata` (the point's metadata as stored; the key is present even when the
value is `undefined`, so it disappears in JSON), then `tuple` and `group` (only when the dataset has slots AND the
point is found in some tuple: `tuple` is the index of the first tuple containing it, `group` its slot position in that
tuple), then `value` (only when the dataset is bound to a non-null axes: that axes' `pixelToData(x, y)` result, an
array whose length depends on the type). `value` is informative for other tools; this reader ignores it.

### `measurementColl` entry

Keys, in order: `type` (`'Distance'`, `'Angle'` or `'Area'`), `name` (the same word as `type`), `data` (the list of
connections, each a flat number list, in order; see `spec/core/connectedPoints.md`), then `axesName` for Distance
and Area only (bound axes' name, or `''`), then `file`/`page` when supplied.

### `categoryAxisColl` entry

`name`, `categories` (a copy of the ordered names), then `geometry` only when the category axis has edges
(`getAxisEdges()` not null). Geometry keys in order:

- `edges`: two `{x, y}` points, copied.
- `convention`: `getConvention()` (`'centred'` or `'edge'`).
- `clicked`: the string `'ticks'`, only when `getClicked()` is `'ticks'`; absent otherwise.
- `ticks`: a copy of `getTickParams()` (parameters along the axis, 0 at the first edge, 1 at the second).
- `adjusted`: `true`, only when `hasAdjustments()`.
- `countDeclared`: `true`, only when `hasDeclaredCount()`.
- `marked`: `true`, only when `categoriesMarked()`.

### Using `documentMetadata` when serializing

When given, for each axes the entry gets `file = documentMetadata.file.axes[<axes name>]` and
`page = documentMetadata.page.axes[<axes name>]`; for each dataset the same under `datasets[<dataset name>]`; for
each measurement under `measurements[<its index in the measurement list>]`. A key is written only when the looked-up
value is not `undefined`, so a name the metadata does not mention gets no `file`/`page` key at all. Missing groups or
sub-groups are tolerated (`{page: {...}}` alone, or `{file: {}, page: {}}`, never throws). Without `documentMetadata`
no `file`, `page` or `misc` key is written anywhere.

---

## `deserialize(data)`

Always starts with `reset()` (so a second load never inherits the first one's content; top colors excepted, see
`reset`). Then routes by envelope:

1. If `data.wpd` is present and not null: if `data.wpd.version[0] === 3`, read it as a WebPlotDigitizer version 3
   file and return `true` (or `false` from that reader); any other value returns `false`. A top-level `version` is
   then ignored even if present.
2. Else if `data.version` is present: if `data.version[0] === 4` (number 4; the string `'4'` does not match), read it
   as a version 4 file and return a `DocumentMetadata` object (always an object, possibly `{}`, so truthy); any other
   major returns `false` (for example `[5, 0]`).
3. Else (no format marker at all, for example `{}`) return `false`.

Any exception thrown while reading is caught; the method then returns `false`. Content read before the failure stays
in the model (for example a file whose second dataset lacks `data` returns `false` with the axes and the first
dataset loaded). Callers discard the model on `false`.

Callers must compare against `false` exactly; a successful version 3 load returns `true`, a successful version 4 load
returns an object.

### Version 4 (PlotTracer's own format, and WebPlotDigitizer 4.x)

All top-level collections are optional (`{"version":[4]}` alone loads an empty model). Read in this order of
dependency: axes first, then the figure layers and category axes, then datasets (which refer to axes and category
axes by name), then measurements.

#### `axesColl`

Each entry builds one axes object, or is skipped when `type` is not in `DESERIALIZED_AXES_TYPES` (for example
WebPlotDigitizer's `RadarAxes`). Skipping is silent; later name lookups simply do not find it.

- A calibration is built from `calibrationPoints` (missing means none) for every type except `ImageAxes`, with three
  dimensions for `TernaryAxes` and `SpiderAxes` (their third value, `dz`, carries a corner or spoke name) and two for
  the rest. Each point is added with `px, py, dx, dy, dz` exactly as in the file.
- The axes is calibrated with the flags below. The result of calibrating is not checked: an axes whose calibration is
  refused (for example an XY entry with no points) is still added, uncalibrated.
- `name` is copied; `metadata` (when the key is present) is applied with the axes' `setMetadata`.
- The axes is appended to the axes list in file order.

| `type` | Flags read, and defaults when absent |
|---|---|
| `XYAxes` | `isLogX`, `isLogY`, `noRotation`: each truthiness, default false |
| `BarAxes` | `isLog` truthiness; `isRotated`: false when absent or null, otherwise the file's value as is (not coerced); `hasBaseline`: true when absent or null, otherwise truthiness; `baselineValue`: used only when it is a finite number, else 0; `isStacked`, `candlesFlipped`: truthiness, default false |
| `PolarAxes` | `isDegrees`, `isClockwise`, `isLog` (radial log): truthiness; `isCircular`: true when the key is absent (every older file and every WebPlotDigitizer file), otherwise truthiness |
| `TernaryAxes` | `isRange100` truthiness. A legacy `isNormalOrientation` key may be present and is ignored. |
| `MapAxes` | `scaleLength` as is; `unitString` as is; `originLocation` default `'top-left'` when absent or null; `imageHeight`: parsed as a base-10 integer when present (`'480.9'` gives 480), else 0 |
| `SpiderAxes` | `isLog` truthiness; spoke count, values, center values and names all come from the calibration points |
| `PieAxes` | from `metadata`: `pieTotal` parsed as a decimal number (default 100), `pieSweep` parsed likewise (default 360, degrees), `pieTilted` tilted only when its string form is exactly `'true'` (default not tilted). The outline uses however many calibration points the file has (three or more), not a fixed three. |
| `ImageAxes` | no calibration, no flags |
| `CircularChartRecorderAxes` | `startTime` as is; `rotationTime` default `'week'`; `rotationDirection` default `'anticlockwise'` |

Keys `file` and `page` on an axes entry are collected into the returned `DocumentMetadata` (see below).

#### `heatmapLayer`

Validated; anything malformed is dropped rather than half-read. The stored layer is built from whichever of the
three parts below are valid, and the whole layer is `null` when none is (also when the key is absent or not an
object).

- `grid`: `{ x: number[], y: number[], axisAt?: stamp }`. `x` and `y` are divider parameters per axis (0 at the
  axis' first calibration point, 1 at its second). Each element is converted with numeric conversion and must come
  out finite; each list must have at least two elements (two dividers bound one band). If either list fails, `grid`
  is dropped entirely. Note that numeric conversion turns a string `'0.5'` into 0.5 and `null` into 0 (see "Edge
  cases").
- `grid.axisAt` (the stamp of where the axes sat when the grid was recorded; used only to detect "the axis has moved
  since"): kept only when entirely valid, otherwise omitted while the grid itself is kept. Valid means: `x` and `y`
  are each an array of exactly two `{px, py}` objects whose `px` and `py` are real finite numbers (no conversion:
  strings and null fail); and `key`, if present at all, is an object with `at` a non-empty array of such points,
  `values` an array of strings only, and `log` a boolean. A present but invalid `key` drops the whole stamp.
- `labels`: `{ x: string[], y: string[] }`, one name per band per axis; kept when both are arrays, with every element
  converted to a string (`1` becomes `'1'`). If either is missing or not an array, `labels` is dropped.
- `readings`: an object mapping `"col,row"` to a position on the color key (0 at one end of the key strip, 1 at the
  other). An entry is kept only when its key matches the pattern digits, comma, digits (`"0,1"`, not `"a,b"`) and its
  value, after numeric conversion, is finite and within 0..1 inclusive. Out-of-range entries are dropped, never
  clamped. `readings` is omitted when no entry survives.

#### `notDataRegions`

Not an array: none. Otherwise each element that is a non-null object is kept when its `x`, `y`, `width`, `height`,
after numeric conversion, are all finite and `width > 0` and `height > 0`. Kept rectangles hold the converted numbers;
`kind` is kept only when it is exactly `'legend'` (any other `kind` is dropped while the rectangle is kept). Other
keys are dropped.

#### `dataArea`

Kept only when it is an object whose `x`, `y`, `width`, `height` are all real finite numbers (no conversion: a string
or `null` refuses it) with `width > 0` and `height > 0`; otherwise `null`. Extra keys are dropped.

#### `categoryAxisColl`

Each entry builds a `CategoryAxis` with the entry's `name` and its `categories` added in order (duplicates allowed;
`categories` is required, a missing list makes the load fail). If `geometry` is present, it is applied only when the
category axis accepts the two `edges` (`setAxisEdges`; a degenerate, denormally short, non-finite, missing or
malformed pair is refused). When refused, nothing else from `geometry` is applied (the convention stays the default
`'centred'`, names survive). When accepted:

- clicked mode: `'ticks'` when `geometry.clicked === 'ticks'`, otherwise `'edges'` (so a file from before that field
  reads as edges). Without accepted geometry the category axis keeps its own default (which is `'ticks'` in the
  current `CategoryAxis`).
- convention: `setConvention(geometry.convention)`; an unknown value is refused and the default `'centred'` stays.
- ticks: `restoreTickParams(geometry.ticks or [], geometry.adjusted === true)`. A list that is the wrong length, out of
  order, outside (0, 1), duplicated or non-finite is replaced by regenerated ticks (and reads as not adjusted). For
  three categories, centred convention, the regenerated list is `[1/6, 0.5, 5/6]`; edge convention gives
  `[1/3, 2/3]`.
- `countDeclared === true` marks the count as declared; anything else (including absent) leaves it undeclared. It is
  never inferred from the number of categories.
- `marked === true` marks the categories as marked; absent means not marked.

Category axes are appended in file order.

#### `datasetColl`

Each entry builds a `Dataset`:

- `name` copied. `colorRGB`: when present, red, green, blue taken from its first three elements; alpha always becomes
  255 (the file's fourth value is ignored). Absent (WebPlotDigitizer 4.0 files): the dataset's default color.
- `metadata` (when present) set as series metadata. `groupNames` (when present) set as the slot names.
  `metadataKeys` (when not null) set as the key list.
- `data` is required (a missing list makes the load fail). Each point:
  - Dropped entirely unless `x` and `y` are both finite numbers (no conversion: `null`, `"3"`, `"abc"`, `NaN`,
    `Infinity` are all dropped). `null` matters because NaN becomes `null` when written to JSON; without this rule the
    point would read back at the image origin. Later points keep their own order; indexes are counted over kept points
    only.
  - Metadata: when it is an array, it becomes an object whose keys are `metadataKeys` by position (`['v1','v2']` with
    keys `['k1']` gives `{k1:'v1', undefined:'v2'}`; `[]` gives `{}`). Any other value (object, `null`, absent, even a
    string) is stored as is.
  - `value` in the file is ignored.
- Tuple membership is rebuilt only when the dataset has slots. A point contributes a membership only when it was kept
  AND its `tuple` is a non-negative integer AND its `group` is an integer with `0 <= group < number of slot names`.
  Strings, negatives, fractions and out-of-range groups contribute nothing, but the point itself is still kept (as a
  point outside any tuple).
  - The file's `tuple` numbers are positions, not sizes: the distinct numbers used by contributing points are sorted
    ascending and renumbered 0, 1, 2, ... in that order. A dense file (0, 1, 2, ...) maps to itself; a file with a gap
    (`0, 5`) becomes `0, 1`; a huge number (`1000000`) yields one tuple, not a million. Every resulting tuple position
    receives at least one point, so the tuple list never has holes.
  - Each new tuple is all `null`, slot-count long; the point's own (dataset) index is placed at its `group`. If two
    points claim the same tuple and group, the later one occupies the slot and the earlier one is left outside any
    tuple.
- Binding: the dataset is bound to the FIRST loaded axes whose name equals `axesName`; no match (including `''`, or a
  skipped axes type) leaves it unbound (`getAxesForDataset` gives `undefined`). When `categoryAxisName` is present,
  the dataset is bound to the first category axis with that name; no match leaves it unbound.
- `autoDetectionData`: when present and not null, stored as the dataset's opaque auto-detection value (WebPlotDigitizer
  4.2 stores its masks and color settings here; they are kept verbatim and written back on save).
- `file` / `page` collected into the returned `DocumentMetadata`.

Datasets are appended in file order.

#### `measurementColl`

Each entry with `type` `'Distance'`, `'Angle'` or `'Area'` builds the matching measurement (other types are skipped)
and adds each element of `data` as a connection, in order (`data` required for a recognized type). Distance and Area
are bound to the first axes whose name equals `axesName` (no match: unbound); Angle is never bound, even when the file
names an axes. No automatic binding happens on this path. `file` / `page` collected.

#### The returned `DocumentMetadata`

Starts as `{}`. For every axes, dataset and measurement entry that has a `file` (or `page`) key, the built object is
appended to `result.file.<axes|datasets|measurements>[<the file value used as a property key>]` (the same for
`page`), creating groups and lists as needed. Property-key conversion means a page number `3` is stored under `"3"`,
and an array `['f']` under `"f"`. Then `misc` is copied when it is neither `null` nor `undefined` (`0` is copied).

Note: this is the inverse indexing of what `serialize` expects (see the report).

### Version 3 (WebPlotDigitizer legacy, `{ "wpd": { ... } }`)

Fields of `data.wpd`: `version` (`[3, minor]`), `axesType`, `axesParameters`, `calibration` (list of
`{px, py, dx, dy, dz}`), `dataSeries` (list of `{name, metadataKeys, data: [{x, y, metadata?, value?}]}`),
`distanceMeasurementData` and `angleMeasurementData` (each a list of connections, or null).

- No `axesType`: returns `true` with an empty model; nothing else in the file is read (not even `dataSeries`).
- `axesType` other than `ImageAxes` with `calibration` or `axesParameters` missing (null or absent): returns `false`.
- One axes at most, named with the axes class's default name (`XY`, `Bar`, `Polar`, `Ternary`, `Map`, `Image`).
  Calibration has three dimensions for `TernaryAxes`, two otherwise; no calibration for `ImageAxes`.

| `axesType` | Read as |
|---|---|
| `XYAxes` | `axesParameters.isLogX`, `isLogY` (truthiness); rotation correction off (writes back `noRotation: false`) |
| `BarAxes` | `isLog`; not rotated; baseline, stacked and candle settings left at the class defaults (re-saves as `hasBaseline: true, baselineValue: 0, isStacked: false, candlesFlipped: false`) |
| `PolarAxes` | `isDegrees`, `isClockwise`; radial axis linear; circular shape |
| `TernaryAxes` | `isRange100` |
| `MapAxes` | `scaleLength`, `unitString`; origin `'top-left'`; image height 0 |
| `ImageAxes` | no calibration |
| anything else | no axes is created; datasets are still read and bound to `null` |

- Each data series becomes a dataset with the series `name`, default color, no slots. When `metadataKeys` is
  non-empty, the key list is stored lowercased (`['Label']` becomes `['label']`), and each kept point gets metadata
  `{ <first key lowercased>: <the point's metadata[0]> }` (only the first key and first value are used; a point with
  no metadata array still gets the object, with an `undefined` value, so it counts as having metadata). With an empty
  key list points get no metadata. A series without `metadataKeys` at all makes the load fail.
- Points whose `x` or `y` is not a finite number are dropped, as in version 4.
- Every dataset is bound to the single axes (or `null`).
- `distanceMeasurementData` (when not null): one `DistanceMeasurement` holding every connection, added with automatic
  binding (so it binds to the axes when that axes is Map or Image), and bound to the axes explicitly when it is a Map.
- `angleMeasurementData` (when not null): one `AngleMeasurement` holding every connection, never bound.
- Returns `true`.

---

## Constants

- Written format version: `[4, 2]`. Accepted: major 4 (top level) and major 3 (inside `wpd`).
- Calibration dimensions: 3 for Ternary and Spider (version 4), 3 for Ternary only (version 3), 2 otherwise.
- Defaults on read: Polar shape circular; Bar baseline declared at 0; Bar rotation false; Map origin `'top-left'`,
  image height 0; Circular chart recorder `'week'`, `'anticlockwise'`; Pie total 100, sweep 360, not tilted.
- Heatmap: at least 2 dividers per axis; reading positions within 0..1; reading keys `digits,digits`.
- Rectangles (not-data regions, data area): width and height strictly positive.

## Edge cases (current behavior; several are flagged in the report)

- `serialize` throws a TypeError when a non-image axes object has no calibration object at all: for example a
  freshly constructed `XYAxes` that was never calibrated, or a `CircularChartRecorderAxes` loaded from a file whose
  calibration it refused (that class leaves no calibration on failure, unlike the others, which keep the points even
  when they refuse them).
- Heatmap `grid` dividers and `readings` values, and not-data region coordinates, use numeric conversion, so `null`
  is accepted as 0 and numeric strings are accepted; the axis stamp and `dataArea` accept only real numbers.
- `isRotated` on a Bar entry is passed through uncoerced (a file value `1` is written back as `1`).
- The model's top colors survive `reset()` and `deserialize`.
- A missing `categories`, dataset `data` or measurement `data` (for a recognized type), or a version 3 series without
  `metadataKeys`, makes the whole load return `false`, whereas most other malformed parts are dropped individually.
- Duplicate axes names: datasets and measurements bind to the first loaded axes of that name.
- A distance measurement round-tripped through a project with no Map or Image axes is written with `axesName: ''` and
  reloads unbound.

## Worked examples (from running the current code)

### Fixture summaries (as deserialized)

`engine/__tests__/fixtures/wpd/wpd3_bar.json` (WebPlotDigitizer 3.8): returns `true`. One `BarAxes` named `Bar`, two
calibration points. One dataset `Default Dataset`, 5 points, keys `['label']`, first point `(177.5, 361.5)` with
metadata `{label: 'Bar0'}`, value `[-9.536862003780712]` (matches the value stored in the file). No measurements.
Re-serialized axes entry: `{"name":"Bar","type":"BarAxes","isLog":false,"isRotated":false,"hasBaseline":true,
"baselineValue":0,"isStacked":false,"candlesFlipped":false,"calibrationPoints":[...2]}`.

`wpd3_xy.json` (3.8): returns `true`. One `XYAxes` named `XY`, four calibration points. Datasets `blue` 144,
`yellow` 147, `red` 56, `green` 56 points, all unkeyed, default color `[200,0,0,255]`, bound to `XY`. First `blue`
point `(116.5, 299.3181818181818)` reads `[0.15939960629921224, 0.009533395487073104]` (equal to the file's value).
One distance measurement with 2 connections, unbound (no Map or Image axes). Re-saves with `noRotation: false`.

`wpd4.json` (4.0): returns `{}`. Six axes in order `xy axes` (XY, 4 points), `Bar` (2), `Polar` (3), `Ternary` (3),
`Map` (2), `Image`. Datasets, each bound to its own axes by name: `xy data` 144, `bar data` 3 (keys `['Label']`,
case kept, first metadata `{Label:'Bar0'}`), `polar data` 3, `ternary data` 3, `map data` 0, `image data` 57 (image
axes values equal the pixel coordinates). Measurements: Distance (1 connection) bound to `Map`, Angle (1) unbound.
No `colorRGB` in the file, so every dataset has the default color. Re-serialized: Bar gains `isRotated: false` and
the baseline flags, Polar gains `isCircular: true`, Map gains `originLocation: 'top-left', imageHeight: 0`.

`wpd4_2_with_masks.json` (4.2): returns `{}`. Same six axes; `xy data` has 143 points. `xy data` and `image data`
carry `autoDetectionData` (kept as stored, written back verbatim). Measurements: Distance bound to `Map`, Angle
unbound, Area (one 4-vertex polygon) bound to `Map`.

`core/__tests__/fixtures/real-project.json` (PlotTracer, `[4,2]`): returns `{}`. Axes `XY Axes` (XY, noRotation true)
and `Bar Axes`. Dataset `Stress-Strain`: 8 points on `XY Axes`, keys `['overrides']`, first point metadata
`{overrides: {y: 8.6}}`, value `[0, 8.5]`. Dataset `Samples`: 3 points on `Bar Axes`, slots
`['Value','Upper','Lower']`, tuples `[[0,1,2]]`, first point metadata `{label: 'Sample A'}`, value `[5]`.

Every fixture survives `deserialize(JSON.parse(JSON.stringify(serialize())))` with the same axes, datasets, point
counts, bindings and measurements; each re-save writes `version: [4, 2]` and `autoDetectionData: null` for datasets
that had none.

### A full model, serialized

Model: XY axes `XY` calibrated from (100,500)=(0,0), (500,500)=(10,·), (100,500)=(·,0), (100,100)=(·,10), rotation
correction off; dataset `S` bound to it with points (300,300) and (140,460, `{label:'q'}`); dataset `T` unbound,
`adoptSlots(['Value','Upper'])`, points (1,1),(2,2),(3,3) where the first two form tuple 0, series metadata
`{graphType:'box'}`, bound to category axis `Cats` (`['a','b']`, no geometry); a second category axis `Marked`
(`['a','b']`, edges (0,0) to (100,0), clicked ticks, edge convention, regenerated ticks, count declared, marked);
a distance `[0,0,3,4]` (not auto-bound, no Map/Image), an angle bound to `XY`, an empty area; heatmap layer
`{grid:{x:[0,1],y:[0,1]}}`; one legend region; data area (0,0,10,10). `serialize({misc:{a:1}, file:{axes:{XY:['f']}}})`
gives:

```json
{"version":[4,2],
 "axesColl":[{"name":"XY","type":"XYAxes","file":["f"],"isLogX":false,"isLogY":false,"noRotation":true,
   "calibrationPoints":[{"px":100,"py":500,"dx":"0","dy":"0","dz":null},{"px":500,"py":500,"dx":"10","dy":"0","dz":null},
                        {"px":100,"py":500,"dx":"0","dy":"0","dz":null},{"px":100,"py":100,"dx":"0","dy":"10","dz":null}]}],
 "datasetColl":[
   {"name":"S","axesName":"XY","colorRGB":[200,0,0,255],"metadataKeys":[],
    "data":[{"x":300,"y":300,"value":[5,5]},{"x":140,"y":460,"metadata":{"label":"q"},"value":[1,1]}],
    "autoDetectionData":null},
   {"name":"T","axesName":"","colorRGB":[200,0,0,255],"metadataKeys":[],
    "data":[{"x":1,"y":1,"tuple":0,"group":0},{"x":2,"y":2,"tuple":0,"group":1},{"x":3,"y":3}],
    "categoryAxisName":"Cats","groupNames":["Value","Upper"],"metadata":{"graphType":"box"},"autoDetectionData":null}],
 "measurementColl":[{"type":"Distance","name":"Distance","data":[[0,0,3,4]],"axesName":""},
                    {"type":"Angle","name":"Angle","data":[[0,0,1,0,0,1]]},
                    {"type":"Area","name":"Area","data":[],"axesName":""}],
 "heatmapLayer":{"grid":{"x":[0,1],"y":[0,1]}},
 "notDataRegions":[{"x":1,"y":1,"width":2,"height":2,"kind":"legend"}],
 "dataArea":{"x":0,"y":0,"width":10,"height":10},
 "categoryAxisColl":[{"name":"Cats","categories":["a","b"]},
   {"name":"Marked","categories":["a","b"],"geometry":{"edges":[{"x":0,"y":0},{"x":100,"y":0}],"convention":"edge",
    "clicked":"ticks","ticks":[0.5],"countDeclared":true,"marked":true}}],
 "misc":{"a":1}}
```

(shown after JSON, so `metadata: undefined` keys are gone). Read back: `T` is bound to `Cats` with tuples `[[0,1]]`
and metadata `{graphType:'box'}`; `Marked` has geometry, convention `edge`, clicked `ticks`, ticks `[0.5]`, count
declared, marked; `Cats` has no geometry; all three measurements are unbound (the angle's binding is not written);
layer, region and data area come back equal. The returned `DocumentMetadata` is `{file: {axes: {"f": [<the XY axes
object>]}}, misc: {a: 1}}`.

### Load-door cases

| Input | Result |
|---|---|
| `{version:[5,0]}`, `{wpd:{version:[4,0]}}`, `{wpd:{}}`, `{}`, `{version:['4',0]}` | `false` |
| `{version:[4]}` | `{}`, empty model |
| `{wpd:{version:[3,1]}, version:[4,2], axesColl:[...]}` | `true`, empty model (wpd wins) |
| v3 `ImageAxes`, keys `['Label','B']`, points (1,2) no metadata, (3,4) `['m','n']`, (null,4); distance `[[0,0,3,4]]`; angle `[[0,0,1,1,2,0]]` | `true`; axes `Image`; keys `['label','b']`; points `(1,2,{label:undefined})`, `(3,4,{label:'m'})`; distance bound to `Image`; angle unbound |
| v3 `MapAxes`, points (0,0)=0 and (100,0)=0, `scaleLength:10, unitString:'mm'`, distance `[[0,0,50,0]]` | axes `Map`, 10, `'mm'`, `'top-left'`, 0; distance bound to Map; `pixelToData(50,0)` = `[5,0]` |
| v3 `PieAxes` with calibration and parameters | `true`, no axes, dataset bound to `null` |
| v4 axes `RadarAxes` "R" and `ImageAxes` "I"; datasets on "R", on `''`, on "I" | only "I" loaded; first two datasets unbound (`undefined`), third bound |
| v4 points `{x:'3',y:3}`, `{x:4,y:Infinity}` | dropped |
| `groupNames ['a','b']`, points tuple/group (0,0), (5,0), (5,1), none | 4 points, tuples `[[0,null],[1,2]]` |
| same names, (0,2) and (1,0) | 2 points, tuples `[[1,null]]` |
| no `groupNames`, (0,0) | 1 point, no tuples |
| (0,0) twice | 2 points, tuples `[[1,null]]` |
| first point `x:null` (0,0), second (1,1) | 1 point, tuples `[[null,0]]` |
| tuple `'0'`, `1.5`, `-1` | 3 points, no tuples |
| heatmap `{grid:{x:[0,0.5,1], y:['0',1], axisAt:<valid x,y>}, labels:{x:['a',1], y:[]}, readings:{'0,1':0.5, '1,1':'0.25', 'a,b':0.5, '2,2':1.5, '3,3':null, '4,4':-0.1}}` | grid `x [0,0.5,1]`, `y [0,1]`, stamp kept; labels `x ['a','1']`, `y []`; readings `{'0,1':0.5, '1,1':0.25, '3,3':0}` |
| heatmap grid `x:[0]` plus `labels:{x:['a']}` | `null` (grid too short, labels lack `y`) |
| heatmap grid with stamp `x` of one point | grid kept, stamp omitted |
| heatmap grid with stamp `key:{at:[], values:[], log:false}` | grid kept, stamp omitted |
| `notDataRegions [{1,2,3,4}, {x:'1',y:null,w3,h4,kind:'legend'}, {width:0...}, {kind:'other'...}, null, {x:'a'...}]` | `[{1,2,3,4}, {1,0,3,4,'legend'}, {1,2,3,4}]` |
| `dataArea {x:'1',...}` / `{width:-3,...}` / `null` / with an extra key | `null` / `null` / `null` / the four numbers only |
| category axes `c:['a']`, `c:['b']`; dataset names `c`; another names `zz` | first bound to the `['a']` axis; second unbound |

## Tests that exercise this unit

- `core/__tests__/plotData.test.ts`
- `core/__tests__/plotData.fixture.test.ts` (against `core/__tests__/fixtures/real-project.json`)
- `core/__tests__/plotDataFixtures.test.ts` (the four WebPlotDigitizer fixtures, as read and after a re-save)
- `core/__tests__/plotDataAccessors.test.ts`
- `core/__tests__/plotDataAxesRoundTrip.test.ts`
- `core/__tests__/plotDataRelations.test.ts`
- `core/__tests__/plotDataSerialize.test.ts`
- `core/__tests__/loadDoorTupleBounds.test.ts`
- `core/__tests__/spiderPlotData.test.ts`
- engine: `engine/__tests__/projectFile.test.ts`, `wpdImport.test.ts`, `loadGuards.test.ts`, `dataArea.test.ts`,
  `calibrationSession.test.ts`, and the other engine tests that save or reopen projects.
