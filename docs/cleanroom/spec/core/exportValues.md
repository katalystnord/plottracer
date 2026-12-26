# Spec: `core/exportValues.ts`

Interface: `docs/cleanroom/interface/core/exportValues.d.ts` in plottracer-ts.

## Purpose

Defines what goes into each exported column for one captured point: the column headers for an axes, and
the list of cell values for one pixel position, already rounded to the figure's resolution and with dates
rendered as text. It is pure (no DOM, no engine imports); delimiters, quoting and layout belong to the
exporters that call it (`engine/csvExport.ts`, `engine/odsExport.ts`, `engine/spreadsheetModel.ts`, the
session's export rows, the MCP layer).

## Types

- `ExportValue` is a string, a number, or `null`. `null` means "not measured" and must never be turned into
  0 here.
- `ExportableAxes` is any object with `pixelToData(px, py): number[]` and `getAxesLabels(): string[]`. All
  seven axes classes satisfy it. The type-specific behavior below is selected by checking whether the object
  is an instance of `BarAxes` (`core/axes/bar`), `CircularChartRecorderAxes`
  (`core/axes/circularChartRecorder`) or `XYAxes` (`core/axes/xy`), in that order of precedence; any other
  object (including a plain structural object) gets the generic behavior.

## `exportLabelsFor(axes: ExportableAxes): string[]`

Returns exactly what `axes.getAxesLabels()` returns (the same array object; no copy, no change). These
strings are the column headers of every exported file.

Examples (from the current axes classes):

- calibrated `XYAxes` returns `["X", "Y"]`
- `BarAxes` returns `["Category", "Y"]`
- `CircularChartRecorderAxes` (calibrated or not) returns `["Time", "Magnitude"]`
- `TernaryAxes` returns `["A", "B", "C"]`

## `valueAtPixel(ptIndex, axes, pixel, mode = 'auto'): ExportValue[]`

`ptIndex` is accepted and **ignored** (it has no effect on the result). `pixel` is a `PixelPoint`
(`core/dataset`): `x`, `y`, and an optional `metadata` object.

The result is computed as follows (these are rules, each applying to the outcome of the previous one).

### 1. Raw values

The data values are `axes.pixelToData(pixel.x, pixel.y)`, an array of numbers whose length is the axes' data
dimension.

### 2. Resolution rounding (skipped when `mode` is `'full'`)

Unless `mode === 'full'` (any other value, including the default `'auto'`, rounds), each data value at index `i` that
is a finite number is rounded with `roundToResolution(value, resolution)`, where the resolution is entry `i` of
`halfPixelResolution(axes, pixel.x, pixel.y)`; a missing entry is treated as NaN, which leaves the value
unchanged. Non-finite elements are left as they are. Both helpers
are in `core/exportPrecision.ts`, which is PlotTracer's own module and stays; in brief, the resolution is
half the magnitude of the per-pixel change of that data dimension, and the value is rounded to
`min(12, max(0, ceil(-log10(resolution))))` decimals, unchanged when the resolution is not a positive finite
number. Rounding happens on the numeric values **before** any per-type rearrangement in step 3, so index
`i` always refers to the data dimension.

### 3. Per-type layout

- **`BarAxes`**: the result has two cells: first the bar's label, which is `pixel.metadata.label` when that
  exists and is a string (an empty string stays empty), otherwise the empty string `""` (never an invented
  name such as `Bar3`, a deliberate PlotTracer fix; and the label is read by the key `label`, not by
  position, another deliberate difference from upstream); second, the first value from step 2, or `null` if
  there is none.
- **`CircularChartRecorderAxes`**: the first value is formatted as a date with `axes.getTimeFormat()`
  (see "Date cell" below), unconditionally; the remaining values follow unchanged. If there is no first
  value the first cell is `null`.
- **`XYAxes`**: each value at index `i` is formatted as a date with `axes.getInitialDateFormat(i)` when
  `axes.isDate(i)` is true; other values are unchanged.
- **Anything else**: the values from step 2 unchanged.

**Date cell.** A value is rendered as a date only when it is a number and the format is not `null` or
`undefined`. If the value is not a number (or is missing) the cell is the value itself, or `null` when
missing. If the format is `null` the number passes through unchanged. If the number is not a valid
JavaScript date instant (NaN, plus or minus Infinity, or beyond plus or minus 8.64e15 ms), the cell is
`null`. Otherwise the cell is `formatDateNumber(value, format)` from `core/dateConversion` (which applies
its own rounding granularity; see that spec).

### 4. Final sanitizing

Any cell that is a number but not finite (NaN, Infinity, -Infinity) becomes `null`. Strings and `null` are
untouched. So CSV, JSON and spreadsheet exporters all see the same "not measured" marker.

## Worked examples

Axes used (all calibrated with the current code):

- **xy**: X 0 at pixel x 100 and 10 at pixel x 400 (y 300); Y 0 at pixel y 300 and 10 at pixel y 0;
  linear. Resolution is 1/60 per pixel on each axis, so values keep 2 decimals.
- **small**: as xy but Y runs 0 to 0.01.
- **log**: X 1 to 1000 and Y 1 to 100 on the same pixels, both logarithmic.
- **date**: as xy but X calibrated `2024/01/01` to `2024/01/11` (so `isDate(0)` true with format
  `yyyy/mm/dd`, `isDate(1)` false).
- **datetime**: X calibrated `2024/01/01 00:00` to `2024/01/11 00:00` (format `yyyy/mm/dd hh:ii`).
- **bar**: Y 0 at pixel y 300 and 100 at pixel y 100.
- **ccr**: `CircularChartRecorderAxes` calibrated with points (200,200,'2024/01/01 00:00','1'),
  (400,200), (300,100,'','10'), (200,400), (400,400), start `'2024/01/01 00:00'`, range `'week'`,
  `'clockwise'`; `getTimeFormat()` is `yyyy/mm/dd hh:ii`.

| axes | pixel | mode | result |
|---|---|---|---|
| xy | (250, 150) | auto | [5, 5] |
| xy | (237, 150) | auto | [4.57, 5] |
| xy | (237, 150) | full | [4.566666666666666, 5] |
| xy | (237.3, 151.7) | auto | [4.58, 4.94] |
| xy | (237.3, 151.7) | full | [4.576666666666666, 4.943333333333333] |
| xy | (100, 300) | auto | [0, 0] |
| small | (250, 198) | auto | [5, 0.0034] |
| small | (250, 198) | full | [5, 0.0034000000000000002] |
| log | (200, 250) | auto | [10, 2.15] (unrounded [9.999999999999998, 2.1544346900318834]) |
| date | (250, 150) | auto or full | ["2024/01/06", 5] (unrounded x 1704499200000) |
| date | (260, 150) | auto | ["2024/01/06", 5] (unrounded x 1704528000000, 08:00 on that day) |
| date | (100, 300) | auto | ["2024/01/01", 0] |
| datetime | (260, 150) | auto | ["2024/01/06 08:00", 5] |
| bar | (150, 200), label `"Control"` | auto | ["Control", 50] |
| bar | (150, 200), no metadata | auto | ["", 50] |
| bar | (150, 201.3), label `5` (a number) | auto | ["", 49.3] |
| bar | (150, 201.3), label `"A"` | full | ["A", 49.34999999999999] |
| ccr | (320, 180) | auto | ["2024/01/06 05:17", -5.05] |
| ccr | (320, 180) | full | ["2024/01/06 05:17", -5.0489611524117874] (unrounded [1704518216159.9468, -5.0489611524117874]) |

Structural and degenerate cases:

| axes | pixelToData returns | mode | result |
|---|---|---|---|
| plain object (labels `["a"]`) | [NaN, Infinity, -Infinity, 5, 1.23456789] | full | [null, null, null, 5, 1.23456789] |
| same | same | auto | [null, null, null, 5, 1.23456789] (constant mapping: resolution 0, so no rounding) |
| plain object, `(x, y) => [0.37x, 3y]` | at (10.123, 7) | auto | [3.7, 21] |
| date (pixelToData replaced) | [NaN, 5] | full | [null, 5] |
| date | [1e16, 5] | full | [null, 5] (outside the date range) |
| date | [8.64e15, 5] | full | ["275760/09/13", 5] (the last representable instant) |
| date | [] | full | [] |
| ccr | [] | full | [null] |
| bar | [] | full | ["", null] |
| uncalibrated `CircularChartRecorderAxes` (time format null) | [5, 6] | full | [5, 6] |

## Tests that exercise it

- `core/__tests__/exportValues.test.ts`
- `ui/src/__tests__/panelAgreesWithFile.test.ts`
- `engine/__tests__/wpdImport.test.ts` (indirectly)
