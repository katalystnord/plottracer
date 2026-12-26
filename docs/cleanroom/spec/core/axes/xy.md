# Spec: core/axes/xy.ts

Interface: `docs/cleanroom/interface/core/axes/xy.d.ts` in plottracer-ts.

## Purpose

`XYAxes` maps between image pixels and data for an ordinary two-axis Cartesian chart (also used for histograms). Four
clicks calibrate it: two points on the X axis with known X values and two on the Y axis with known Y values. Either
axis may be logarithmic (including an all-negative "negative decade" log axis), values may be dates, and the axes
need not be perpendicular or aligned with the image.

## Calibration input

Points are read from the `Calibration` by index:

| index | pixel | value used | role |
|---|---|---|---|
| 0 | (x1, y1) | `dx` | first X reference, value X1 |
| 1 | (x2, y2) | `dx` | second X reference, value X2 |
| 2 | (x3, y3) | `dy` | first Y reference, value Y1 |
| 3 | (x4, y4) | `dy` | second Y reference, value Y2 |

The other value slot of each point is ignored. Points beyond index 3 are ignored.

Values are parsed with `InputParser` (`core/inputParser.ts`), which accepts whole-string numbers (scientific notation
allowed; thousands separators, units and trailing junk refused) and dates (returned as milliseconds since the Unix
epoch, UTC).

## The transform

Let u(v) be the axis coordinate of a value v:

- linear axis: u(v) = v;
- log axis with positive references: u(v) = log10(v);
- log axis with both references negative ("negative decade"): u(v) = log10(−v).

Write X1' = u(X1), X2' = u(X2), Y1' = u(Y1), Y2' = u(Y2) (each axis with its own rule). The forward map is affine
in pixel space:

  (X', Y') = A·(px, py) + c

where A is a 2x2 matrix and c a 2-vector, chosen as follows.

**Default (rotation correction on, `noRotationCorrection` false).** A and c are the unique affine map satisfying all
six conditions:

- X'(p1) = X1', X'(p2) = X2' (the X references read their values);
- Y'(p3) = Y1', Y'(p4) = Y2' (the Y references read their values);
- Y'(p1) = Y'(p2) (the line through the two X references is a line of constant Y);
- X'(p3) = X'(p4) (the line through the two Y references is a line of constant X).

Equivalently A = diag(X1' − X2', Y1' − Y2') · P⁻¹ with P the matrix whose columns are p1 − p2 and p3 − p4, and
c = (X1' − A₀₀·x1 − A₀₁·y1, Y1' − A₁₀·x3 − A₁₁·y3).

This handles rotated and skewed axes: a chart turned 90° (X running up the image) reads correctly.

**`noRotationCorrection` true.** First compute the default A. Then replace it with an axis-aligned one:

- if |A₀₀·A₁₁| > |A₀₁·A₁₀| (X mostly follows image x): A₀₁ = A₁₀ = 0, A₀₀ = (X2' − X1')/(x2 − x1),
  A₁₁ = (Y2' − Y1')/(y4 − y3);
- otherwise (X follows image y, a 90° chart): A₀₀ = A₁₁ = 0, A₀₁ = (X2' − X1')/(y2 − y1),
  A₁₀ = (Y2' − Y1')/(x4 − x3).

c is then computed from the new A with the same formula as above (so p1 reads X1' and p3 reads Y1').

**Reading (`pixelToData`).** (X', Y') = A·(px, py) + c, then each log axis is mapped back: positive log gives
10^X', negative-decade log gives −10^X'. Linear axes are returned as is.

**Inverse (`dataToPixel`).** Apply u to each value (log10(x) for positive log, log10(−x) for negative-decade log),
then pixel = A⁻¹·((X', Y') − c). No guards: a value outside the log domain gives NaN or −Infinity coordinates.

## Members

### `calibrate(calib, isLogX, isLogY, noRotationCorrection): boolean`

Sets `calibration` to `calib` first, in every case (even on refusal). Returns whether calibration succeeded, and
`isCalibrated()` afterwards returns the same value.

Refused (returns `false`) when:

1. `calib.getCount() < 4`.
2. Any of X1, X2, Y1, Y2 fails to parse (InputParser reports invalid: non-numeric, `'1,000'`, `'5 kg'`, `''`, `'1e999'`
   and other non-finite values).
3. X1 and X2 are not both dates or both non-dates; same for Y1 and Y2.
4. X1 equals X2, or Y1 equals Y2 (compared as parsed numbers, before any logarithm).
5. A log axis whose references are unusable for a logarithm: either reference zero or non-finite, or the two of
   mixed sign. Two negative references are accepted (negative decade); two positive are accepted.

Not refused (calibrates `true` but readings are NaN): pixel geometry that is degenerate, e.g. X1 and X2 on the same
pixel, or the two axis lines parallel. See "Possible defects".

State observable after a refusal: `isCalibrated()` is `false` and `calibration` is `calib`. The old code also left
some other getters partially updated (for example `isDate(0)` reflects X1 once X1 parsed, and `isLogX()`, `isLogY()`
and `noRotation()` already hold the new flags when the refusal is for a log-domain reason, case 5). Readings after a
refusal are not meaningful and no caller uses them; callers check `isCalibrated()`.

### `pixelToData(pxi, pyi): number[]`

Returns `[X, Y]` per the transform above. Arguments are first converted with JavaScript `parseFloat` of their string
form, so `'300px'` reads as 300. A new, never-calibrated instance has an all-zero transform and returns `[0, 0]`.

### `dataToPixel(x, y): { x, y }`

Inverse per the transform above. A new, never-calibrated instance has an all-zero inverse and returns
`{ x: 0, y: 0 }` for any input (example 9).

### `getBounds(): { x1, x2, y3, y4 }`

The four calibration VALUES as numbers (not pixels): `x1` = X1, `x2` = X2, `y3` = Y1, `y4` = Y2, recovered from the
stored axis coordinates (so a log axis returns 10^u, a negative-decade axis −10^u, which may differ from the typed
value by rounding, e.g. 999.999999999999 for 1000). New instance: all 0.

### Flags and queries

- `isCalibrated()`: `false` on a new instance; afterwards the result of the last `calibrate`.
- `isLogX()`, `isLogY()`: the flags passed to the last `calibrate` that got past the parse and equality checks.
  `false` initially.
- `isLogXNegative()`, `isLogYNegative()`: `true` once a calibration used a negative-decade log axis on that axis.
  `false` initially. Note: the old code never clears this flag on a later calibration (see "Possible defects").
- `noRotation()`: the `noRotationCorrection` flag as stored (same timing as `isLogX`). `false` initially.
- `isDate(varIndex)`: for `varIndex === 0`, whether the X values were dates; for any other index, whether the Y values
  were dates. `false` initially.
- `getInitialDateFormat(varIndex)`: index 0 gives the format string `InputParser` reported for X2 (point 1's `dx`);
  any other index gives the format reported for Y2 (point 3's `dy`). `null` initially and for non-dates. Example
  formats: `'yyyy/mm/dd'`, `'yyyy/mm/dd hh:ii'`.
- `getOrientation()`: always `{ axes: 'Y', direction: 'increasing', angle: 90 }` (a new object each call).
- `getMetadata()` / `setMetadata()`: copied both ways (see `spec/core/axes/types.md`).
- `numCalibrationPointsRequired()`: 4. `getDimensions()`: 2. `getAxesLabels()`: `['X', 'Y']`.
- `name`: default `'XY'`.

## Serialized data

`core/plotData.ts` writes `type: 'XYAxes'`, `isLogX: isLogX()`, `isLogY: isLogY()`, `noRotation: noRotation()`, plus
the calibration points; on load it calls `calibrate(calibration, Boolean(isLogX), Boolean(isLogY),
Boolean(noRotation))`. The legacy (pre-version-4) project loader in the same file calls
`calibrate(calibration, Boolean(isLogX), Boolean(isLogY), false)` from the file's `axesParameters`.
`getBounds()` is used by the calibration check overlay (`engine/`), which takes logarithms of the bounds, so bounds of a
negative-decade axis must come back negative.

## Worked examples (from running the old code)

Calibration "ORD": points (100,500) X=0; (500,500) X=10; (100,500) Y=0; (100,100) Y=10.

1. Linear, default: `pixelToData(300, 300)` = `[5, 5]`; `pixelToData(100, 500)` = `[0, 0]`;
   `pixelToData(700, 50)` = `[15, 11.25]`; `dataToPixel(5, 5)` = `{ x: 299.99999999999994, y: 299.99999999999994 }`;
   `dataToPixel(−2, 20)` = `{ x: 19.999999999999996, y: −299.99999999999994 }`;
   `getBounds()` = `{ x1: 0, x2: 10, y3: 0, y4: 10 }`. With `noRotationCorrection` true (as in `axes.test.ts`),
   `pixelToData(100, 500)` is exactly `[0, 0]`.
2. Chart rotated 10° anticlockwise about (200,400): X refs (200,400)=0 and (495.4423259036624, 347.9055466999209)=30;
   Y refs (200,400)=0 and (165.27036446661393, 203.0384493975584)=2. Default: `pixelToData(330.35634518513814,
   275.47199804873964)` = `[14.999999999999998, 1]`; `dataToPixel(15, 1)` = `{ x: 330.35634518513814,
   y: 275.4719980487396 }`. Same calibration with `noRotationCorrection` true: the same pixel reads
   `[13.23673019291535, 1.264490471062698]`.
3. Skewed (test "CHANGES the reading"): X refs (0,99)=0, (99,99)=10; Y refs (0,99)=0, (30,0)=100.
   Default: `pixelToData(50, 50)` = `[3.5506580961126426, 49.494949494949495]`, `dataToPixel(5, 50)` =
   `{ x: 64.5, y: 49.5 }`. With `noRotationCorrection`: `[5.05050505050505, 49.494949494949495]` and
   `{ x: 49.5, y: 49.49999999999999 }`.
4. 90° chart with `noRotationCorrection`: X refs (0,99)=0, (0,0)=10; Y refs (0,99)=0, (99,99)=100:
   `pixelToData(50, 50)` = `[4.94949494949495, 50.505050505050505]`; `dataToPixel(5, 50)` =
   `{ x: 49.49999999999999, y: 49.5 }`.
5. Log both: X refs (0,99)=1, (99,99)=1000; Y refs (0,99)=0.01, (0,0)=100. `pixelToData(33, 66)` =
   `[9.999999999999998, 0.21544346900318845]`; `pixelToData(49.5, 49.5)` = `[31.62277660168378, 1.0000000000000004]`;
   `dataToPixel(10, 1)` = `{ x: 33, y: 49.50000000000001 }`; `dataToPixel(0, 1)` = `{ x: −Infinity, y: NaN }`;
   `dataToPixel(−10, 1)` = `{ x: NaN, y: NaN }`; `getBounds()` = `{ x1: 1, x2: 999.999999999999,
   y3: 0.01000000000000001, y4: 100 }`; `isLogXNegative()` `false`.
6. Negative decade: X refs (0,99)=−100, (99,99)=−1, log X; Y linear (0,99)=1, (0,0)=10. `pixelToData(49.5, 99)` =
   `[−10, 1]`; `dataToPixel(−10, 0)` = `{ x: 49.49999999999999, y: 110 }`; `dataToPixel(10, 0)` =
   `{ x: NaN, y: NaN }`; `getBounds()` = `{ x1: −100, x2: −1, y3: 1, y4: 10 }`; `isLogXNegative()` `true`.
7. WPD extreme range (test): X refs 1e-5 and 1e12 at x=0 and 99, Y refs 1e-20 and 1 at y=99 and 0, both log:
   `dataToPixel(1e6, 1e-3)` = `{ x: 99·11/17, y: 99·(1 − 17/20) }`. The same with every value negated reads the same
   pixels for `(−1e6, −1e-3)`.
8. Dates: X refs (0,100)=`'2024/01/01'`, (100,100)=`'2024/01/11'`; Y refs (0,100)=0, (0,0)=1.
   `pixelToData(50, 50)` = `[1704499200000, 0.5]` (2024-01-06 00:00 UTC); `isDate(0)` true, `isDate(1)` false,
   `getInitialDateFormat(0)` `'yyyy/mm/dd'`, `getInitialDateFormat(1)` `null`. With X refs `'2024/01/01 06:00'` and
   `'2024/01/01 18:00'`: `pixelToData(50, 50)[0]` = 1704110400000 and the format is `'yyyy/mm/dd hh:ii'`.
9. New, uncalibrated instance: `pixelToData(1, 2)` = `[0, 0]`, `dataToPixel(1, 2)` = `{ x: 0, y: 0 }`,
   `getBounds()` = `{ x1: 0, x2: 0, y3: 0, y4: 0 }`, `isCalibrated()` false.

Refusals (all return `false` and leave `isCalibrated()` false): 3 points; X refs both `'5'`; Y refs both `'3'`;
X1 `'abc'`; X1 a date with X2 a number; X2 `'1,000'`; X1 `'1e999'`; log X with X1 `'0'`; log X with `'−1'`/`'100'` or
`'1'`/`'−100'`. Accepted: log X with `'−100'`/`'−1'` (reads −10 at the middle pixel), log X `'1'`/`'100'` (reads 10),
linear Y through zero `'−50'`/`'50'`.

Accepted but degenerate (readings `[NaN, NaN]`): X refs on the same pixel; Y ref 2 on the X axis line so the axes are
parallel.

## Tests exercising this unit

- `core/__tests__/xyAxes.test.ts`
- `core/axes/__tests__/axes.test.ts` ("XYAxes" block)
- `core/__tests__/plotDataAxesRoundTrip.test.ts`, `core/__tests__/plotData*.test.ts`
- `engine/__tests__/everyAxesTypeRefuses.test.ts` and other engine tests that build XY axes.

## Possible defects (behavior preserved, reported here)

- `isLogXNegative()` / `isLogYNegative()` are never reset. Calibrating an instance with a negative-decade X axis
  and then recalibrating the SAME instance with a positive log X axis (1 to 100) keeps the flag `true`, and the middle
  pixel then reads −10 instead of 10. Reproduced with the old code.
- Degenerate pixel geometry (coincident references, parallel axis lines) is accepted and reads NaN everywhere.
- Partially updated state after a refusal (see `calibrate`).
