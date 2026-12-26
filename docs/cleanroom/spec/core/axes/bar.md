# Spec: core/axes/bar.ts

Interface: `docs/cleanroom/interface/core/axes/bar.d.ts` in plottracer-ts.

## Purpose

`BarAxes` is a one-dimensional value axis for bar-like charts (bars, box plots, candlesticks and similar). Two clicks
with known values define a line in the image; any pixel is read by projecting it perpendicularly onto that line and
interpolating. The axis may be logarithmic, and may be declared rotated (kept at the clicked angle) or not (snapped to
exactly vertical or horizontal). The class also stores a few per-figure declarations (baseline, stacked, flipped
candles) and derives the bars' baseline from an optional third calibration point.

## Calibration input

| index | pixel | value used |
|---|---|---|
| 0 | P1 = (x1, y1) | `dy` = v1 |
| 1 | P2 = (x2, y2) | `dy` = v2 |
| 2 (optional) | first category tick, on the line the bars stand on | none (only its pixel, see `getBaselineValue`) |

`dx` of every point is ignored. v1 and v2 are parsed with `InputParser` and must be valid, non-date, single numbers.

## The transform

Value coordinate: w(v) = log10(v) on a log axis, w(v) = v otherwise; w1 = w(v1), w2 = w(v2).

**Snapping (not rotated).** When `isRotated` is false, P2 is moved after classification so the line is exactly
axis-aligned: if the orientation (below) of P1→P2 is a Y orientation, P2's x is set to x1 (vertical line); if it is an
X orientation, P2's y is set to y1 (horizontal line). The orientation is then recomputed from the snapped points.
When `isRotated` is true the clicked points are kept as they are. All readings below use the (possibly snapped) P2.

**Reading.** For a pixel P, t = ((P − P1)·(P2 − P1)) / |P2 − P1|² (the scalar projection parameter, 0 at P1 and 1 at
P2), value coordinate w = w1 + t·(w2 − w1), value = w (linear) or 10^w (log). Extrapolates beyond the two points; no
clamping. Movement perpendicular to the line does not change the reading.

**Inverse.** For a value v: w = w(v), t = (w − w1)/(w2 − w1), pixel = P1 + t·(P2 − P1). Only points on the line are
returned.

## Orientation

The angle of P1→P2 in degrees: a = `taninverse(−(y2 − y1), x2 − x1)`·180/π, in [0, 360), measured anticlockwise on
screen (image y down). Classification uses a tolerance of 30° with strict inequalities:

| condition | `axes` | `direction` |
|---|---|---|
| \|a − 90\| < 30 | `'Y'` | `'increasing'` |
| \|a − 270\| < 30 | `'Y'` | `'decreasing'` |
| \|a − 0\| < 30 or \|a − 360\| < 30 | `'X'` | `'increasing'` |
| \|a − 180\| < 30 | `'X'` | `'decreasing'` |
| none of these (the bands at exactly 30°, 60°, 120°, 150°, 210°, 240°, 300°, 330° and between) | `'Y'` | `'increasing'` |

`angle` is always the computed a. So an unrotated diagonal calibration is classified Y increasing and snapped to
vertical.

## Members

### `calibrate(calibration, isLog, isRotated): boolean`

`calibration` is set first, in every case; `isCalibrated()` becomes `false` at the start and `true` only on success.

Refused (`false`) when: fewer than 2 points; v1 or v2 invalid, a date or an array (`'abc'`, `'1,000'`, `'5 kg'`,
`'1.2.3'`, `'2024/01/01'`, `'[1,2]'`); v1 equals v2; log axis and v1 or v2 is not finite and > 0.

On success: `isLog()` = `isLog`, `isRotated()` = `isRotated`, orientation stored as above.

Not refused: P1 and P2 on the same pixel (the orientation becomes X increasing at angle 0 and every reading is NaN).

State after a refusal: `isCalibrated()` false, `dataToPixel` returns NaN. The old code had already overwritten the
stored pixel positions when the refusal came from the values, so `pixelToData` after a refusal mixes new pixels with
the previous calibration's values (e.g. 2487.5 in example 10); callers check `isCalibrated()`.

### `pixelToData(pxi, pyi): number[]`

`[value]`, a one-element array, per the reading above. A new instance returns `[NaN]`.

### `dataToPixel(value, _unused?): { x, y }`

The pixel on the calibration line per the inverse above. Returns `{ x: NaN, y: NaN }` (never `{0,0}`) when not
calibrated, when the axis is log and `value` is not > 0 (0, negative, NaN), or when w2 − w1 is 0. The second argument
is ignored.

### `isLog()`, `isRotated()`

The flags of the last successful calibration (`isLog()` is set to `false` by a successful linear calibration after a
log one). Both `false` initially.

### `setBaseline(has, value)`, `hasDeclaredBaseline()`

Stores a declaration independent of calibration (survives `calibrate`). `value` is stored only if finite; a
non-finite value (NaN, ±Infinity) stores 0. `hasDeclaredBaseline()` returns `has`; initially `true`. The stored value
is the initial 0 until set.

### `getBaselineValue(): number`

The value the bars are measured from.

- If `calibration` exists and has a point at index 2, read that point's pixel: b = `pixelToData(px, py)[0]`. If b is
  finite, the result is either 0 or b:
  - on a log axis: b;
  - on a linear axis, 0 when zero lies on the drawn axis, b otherwise. Zero lies on the axis when either
    (i) |b|·k ≤ 2 where k = |P2 − P1| / |v2 − v1| is pixels per data unit and 2 is `BASELINE_TOLERANCE_PX`
    (from `core/barInterval.ts`), or (ii) zero is on the same side of b as the calibrated values: take the reference
    value farther from b (v1 if |v1 − b| ≥ |v2 − b|, else v2) and compare sign(0 − b) with sign(that value − b);
    equal signs mean zero is on the axis.
- Otherwise (no point 2, no `calibration`, or b not finite): the value stored by `setBaseline` (0 by default).

This does not check `isCalibrated()`.

### `setStacked(stacked)`, `isStacked()`; `setCandlesFlipped(flipped)`, `candlesFlipped()`

Plain stored booleans, `false` initially, unaffected by `calibrate`, no effect on readings.

### `calculateOrientation(): Orientation`

Computes a new orientation object from the currently stored (possibly snapped) P1 and P2, per the table. On a new
instance (both points at the origin) it returns `{ axes: 'X', direction: 'increasing', angle: 0 }`.

### `getOrientation(): Orientation`

The orientation stored at the last successful calibration. Initially `{ axes: 'Y', direction: 'increasing',
angle: 0 }`.

### Other

- `getMetadata()` / `setMetadata()`: copied both ways (`spec/core/axes/types.md`).
- `numCalibrationPointsRequired()`: 2. `getDimensions()`: 2. `getAxesLabels()`: `['Category', 'Y']`.
- `name`: default `'Bar'`.

## Serialized data and callers

`core/plotData.ts` writes `type: 'BarAxes'`, `isLog: isLog()`, `isRotated: isRotated()`,
`hasBaseline: hasDeclaredBaseline()`, `baselineValue: getBaselineValue()`, `isStacked: isStacked()`,
`candlesFlipped: candlesFlipped()`. On load: `calibrate(calibration, Boolean(isLog), isRotated == null ? false :
isRotated)`, then `setBaseline(hasBaseline == null ? true : Boolean(hasBaseline), finite baselineValue or the default)`,
`setStacked(Boolean(isStacked))`, `setCandlesFlipped(Boolean(candlesFlipped))`. The pre-version-4 loader calls
`calibrate(calibration, Boolean(isLog), false)`. `engine/calibrationSession.ts` calls `calculateOrientation().axes`
to decide whether bars are vertical. Error-cap and typed-value code steps values through `dataToPixel` to learn the
axis direction, so it must be exact on the line.

## Worked examples (from running the old code)

1. Vertical: P1 (100,300) `'0'`, P2 (100,100) `'100'`: (100,200) → `[50]`; (250,200) → `[50]`; (100,400) → `[−50]`;
   (100,0) → `[150]`; `dataToPixel(70)` → `{ x: 100, y: 160 }`; `dataToPixel(−50)` → `{ x: 100, y: 400 }`;
   orientation `{ axes: 'Y', direction: 'increasing', angle: 90 }`. With values `'20'`/`'120'`: (100,200) → `[70]`.
2. Leaning, not rotated: P1 (100,300) `'0'`, P2 (130,100) `'100'`: snapped to vertical; (130,100) → `[100]`,
   (100,100) → `[100]`; `dataToPixel(100)` → `{ x: 100, y: 100 }`; orientation angle 90.
3. Same clicks, rotated: (130,100) → `[100]`; (100,100) → `[97.79951100244499]`; (200,200) → `[56.234718826405874]`;
   `dataToPixel(50)` → `{ x: 115, y: 200 }`; orientation `{ axes: 'Y', direction: 'increasing',
   angle: 81.46923439005188 }`.
4. Horizontal leaning: P1 (100,200) `'0'`, P2 (300,230) `'100'`, not rotated: (200,999) → `[50]`; `dataToPixel(25)` →
   `{ x: 150, y: 200 }`; orientation X increasing, angle 0. P1 (300,200), P2 (100,200): X decreasing, angle 180;
   (250,0) → `[25]`. P1 (100,100), P2 (100,300): Y decreasing, angle 270.
5. Diagonal P1 (100,300), P2 (300,100): not rotated: orientation Y increasing angle 90 (snapped), (100,200) → `[50]`,
   `dataToPixel(50)` → `{ x: 100, y: 200 }`. Rotated: angle 45 (unclassified, so Y increasing), (200,200) → `[50]`,
   (300,300) → `[50]`. P1 (100,100), P2 (300,300) not rotated: Y decreasing, angle 270; rotated: Y increasing (default),
   angle 315.
6. Orientation bands (rotated, P1 at (0,0), P2 at 100 pixels in the given direction; the angle in parentheses is
   what was computed): 29.9° X increasing; 30° (29.999999999999993) X increasing; 59.9° Y increasing by default;
   60° (59.99999999999999) Y increasing by default; 60.1° Y increasing; 120° (119.99999999999999) Y increasing;
   150° (150.00000000000003) X decreasing; 210° default; 240° (239.99999999999994) default; 300°
   (300.00000000000006) default; 330° (329.99999999999994) default; 330.1° X increasing. "default" means no row
   matched, giving Y increasing.
7. Log: P1 (100,300) `'1'`, P2 (100,100) `'100'`: (100,200) → `[10]`; `dataToPixel(10)` → `{ x: 100, y: 200 }`;
   `dataToPixel(0)` and `dataToPixel(−1)` → `{ x: NaN, y: NaN }`. Log `'10'`/`'10000'` at y 500 and 100:
   (100,300) → `[316.227766…]`, (100, 500 − 400/3) → `[100]`.
8. Baseline (P1 (100,400) v1, P2 (100,0) v2, point 2 at (150, cy)):
   | v1 | v2 | cy | log | `getBaselineValue()` | reading at point 2 |
   |---|---|---|---|---|---|
   | −2 | 8 | 400 | no | 0 | −2 |
   | −10 | −2 | 400 | no | 0 | −10 |
   | 0 | 10 | 399 | no | 0 | 0.025 |
   | 0 | 10 | 401 | no | 0 | −0.025 |
   | 0 | 10 | 410 | no | 0 | −0.25 |
   | 50 | 100 | 400 | no | 50 | 50 |
   | 10 | 1000 | 400 | yes | 10 | 10 |
   | 0 | 100 | 300 | no | 25 | 25 |
   | −50 | 50 | 300 | no | 0 | −25 |
   | −50 | 50 | 100 | no | 0 | 25 |
   | 20 | 120 | 400 | no | 20 | 20 |
   | 10 | 20 | 500 | no | 7.5 | 7.5 |
   | 10 | 20 | 200 | no | 0 | 15 |
9. Two-point calibration: `getBaselineValue()` returns the declared value; `setBaseline(false, 33)` gives
   `hasDeclaredBaseline()` false and `getBaselineValue()` 33; `setBaseline(true, NaN)` gives 0. A new instance:
   `hasDeclaredBaseline()` true, `getBaselineValue()` 0.
10. Calibrated as example 1, then `calibrate` with P1 (1,1) `'5'`, P2 (1,9) `'5'`: returns false;
    `pixelToData(100, 200)` → `[2487.5]`; `dataToPixel(50)` → NaN.
11. New instance: `isCalibrated()` false, `isLog()` false, `isRotated()` false, `isStacked()` false,
    `candlesFlipped()` false, `pixelToData(1, 2)` → `[NaN]`, `dataToPixel(50)` → NaN.

## Tests exercising this unit

- `core/__tests__/barAxes.test.ts`, `core/__tests__/barAxesTransform.test.ts`,
  `core/__tests__/barCalibrateGuards.test.ts`
- `core/axes/__tests__/axes.test.ts` ("BarAxes" block)
- `core/__tests__/barInterval.test.ts`, `core/__tests__/plotDataAxesRoundTrip.test.ts`, many engine tests
  (bar, box plot, candlestick, error caps).

## Possible defects (behavior preserved, reported here)

- P1 and P2 on the same pixel calibrate successfully and every reading is NaN.
- After a refused recalibration, `pixelToData` mixes the new clicks with the old values (example 10), and
  `getBaselineValue` reads through that mixed state since it does not check `isCalibrated()`.
- `getBaselineValue` with the value read at point 2 exactly midway between v1 and v2 (example 8, last row) reports 0 although
  0 is not on the drawn axis: the tie picks v1, which lies on the same side of b as 0.
