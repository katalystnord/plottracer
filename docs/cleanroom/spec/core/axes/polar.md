# Spec: core/axes/polar.ts

Interface: `docs/cleanroom/interface/core/axes/polar.d.ts` in plottracer-ts.

## Purpose

`PolarAxes` reads (r, θ) from a polar chart. Three clicks calibrate it: the origin and two points with known radius
(the first also with a known angle). Angles may be degrees or radians and may run clockwise; the radial scale may be
logarithmic. A figure can be declared circular (the default: concentric circles really are circles on screen) or
distorted (tilted, squashed or photographed, so circles appear as ellipses); a distorted figure is read through an
affine map that the two clicks determine exactly, using the second point's angle as well.

## Calibration input

| index | pixel | values used |
|---|---|---|
| 0 | O = (x0, y0), the origin | `dx`: radial value at the center (distorted reading only; blank means 0) |
| 1 | P1 = (x1, y1) | `dx` = r1 (radius), `dy` = θ1 (angle) |
| 2 | P2 = (x2, y2) | `dx` = r2 (radius), `dy` = θ2 (angle; read only for a distorted figure) |

r1, θ1 and r2 are parsed with `InputParser` and must be valid, non-date, plain numbers (not arrays). θ2 and the center
value are parsed differently: the slot is converted to a string and trimmed; an empty string (or a `null`/missing slot)
means "blank"; otherwise JavaScript `Number()` of the trimmed string is used (so `'1e2'` is 100 and `'abc'` is NaN).

## Common definitions

- deg flag: when `is_degrees`, declared angles are converted to radians (×π/180) and readings are reported in
  degrees (×180/π). Otherwise everything is radians.
- Radial coordinate: ρ(r) = log10(r) on a log radial axis, ρ(r) = r otherwise. r1' = ρ(r1), r2' = ρ(r2). A reading's
  coordinate ρ is turned back into a radius by 10^ρ on a log axis.
- Screen angle of a pixel P relative to O: φ(P) = `taninverse(−(Py − y0), Px − x0)` (see
  `spec/core/mathFunctions.md`; the y difference is negated because image y grows downward, so φ is anticlockwise on
  screen). Note that a pixel level with O to its west gives `taninverse(−0, negative)` = π.

## Circular reading (`is_circular` true, the default)

Let d1 = |P1 − O| and d2 = |P2 − O| (pixel distances) and θ1 in radians. Define the angular offset
α = φ(P1) + θ1 when clockwise, α = φ(P1) − θ1 otherwise.

For a pixel P with distance d = |P − O|:

- ρ = (r2' − r1')/(d2 − d1)·(d − d1) + r1'; radius r = ρ (linear) or 10^ρ (log). Linear interpolation and
  extrapolation in pixel distance; no clamping.
- θ = α − φ(P) when clockwise, φ(P) − α otherwise; if that is negative, add 2π once; then convert to degrees if the
  deg flag is set.

The result is NOT folded into one turn beyond that single correction: when α is negative (anticlockwise with
θ1 > φ(P1)) or exceeds 2π (clockwise), readings can be up to two turns, e.g. 440° (see examples and defects).

θ2 is ignored entirely; any text (or nothing) in P2's angle slot is accepted.

## Distorted reading (`is_circular` false)

The screen picture is taken to be an affine image, about O, of a true polar plot.

1. Center value c0 from point 0's `dx`: blank means 0, otherwise `Number()` of it, which must be finite. On a log
   axis c0 must be > 0. ρ0 = ρ(c0).
2. θ2 must be non-blank and finite (converted to radians if the deg flag is set).
3. ρ1 = r1' − ρ0 and ρ2 = r2' − ρ0. Both must be nonzero and have the same sign σ (σ = +1 when the radial value
   increases outward, −1 when it decreases outward, as on a sky chart with 90 at the center). A center value lying
   between r1 and r2 is refused.
4. Let s = −1 when clockwise, +1 otherwise. Canonical points q1 = |ρ1|·(cos(sθ1), sin(sθ1)) and
   q2 = |ρ2|·(cos(sθ2), sin(sθ2)). Refused if their cross product is non-finite or
   `sineBetween(q1, q2)` < `MIN_READABLE_SINE` (0.01): the two declared directions are (nearly) the same ray.
5. The 2x2 matrix M is the unique one with M·q1 = P1 − O and M·q2 = P2 − O. Refused if its determinant is non-finite
   or `sineBetween` of its two columns is below 0.01 (the figure is drawn almost edge-on).
6. Reading a pixel P: (u, v) = M⁻¹·(P − O); ρ = σ·√(u² + v²) + ρ0; r = ρ or 10^ρ; θ = s·atan2(v, u), plus 2π if
   negative, then degrees if the deg flag is set. So θ is in [0, 2π) (or [0, 360)); a reading at O itself has ρ = ρ0
   and an arbitrary angle.
7. Self-check: after building M, P1 and P2 are read back. Each must give its declared radial coordinate (r1' or r2',
   compared in ρ space, i.e. log space on a log axis) within 1e-6·max(|r1' − r2'|, |declared coordinate|, 1), and
   its declared angle (in radians) within 1e-6 modulo 2π; any non-finite reading also fails. Failure refuses the
   calibration.

Because the clockwise sign is folded into M, a distorted figure reads the same (r, θ) whether calibrated clockwise
or anticlockwise; the flag still round-trips through `isThetaClockwise()`.

## Members

### `calibrate(calib, is_degrees, is_clockwise, is_log_r, is_circular = true): boolean`

`calibration` is set to `calib` in every case. Returns success; `isCalibrated()` then returns the same value.
`isCircularPlot()` takes the value of `is_circular` in every case, even when refused at the first check.

Refused (`false`) when:

- `calib.getCount() < 3`;
- r1, θ1 or r2 is invalid, a date, or not a single number (`'abc'`, `'xyz'`, `''`, `'1,000'`, `'2024/01/01'`);
- r1 equals r2;
- log radial axis and r1 or r2 is not finite and > 0 (zero or negative refused, even both negative);
- distorted reading: any refusal in steps 1 to 7 above.

Not refused: a circular calibration whose P1 and P2 are at the same pixel distance from O (readings become infinite
or NaN; see defects).

State after a call: `isThetaDegrees()` and `isThetaClockwise()` take the new flags once r1, θ1, r2 have parsed and
r1 ≠ r2; `isRadialLog()` becomes `true` once a log calibration passes the positivity check and is never set back to
`false` by a later non-log calibration (see defects). The circular parameters are replaced as soon as the inputs
validate, so after a distorted-reading refusal the readings would be the circular ones; callers must check
`isCalibrated()`.

### `pixelToData(pxi, pyi): number[]`

`[r, θ]` per the reading in force (distorted when the last calibration was distorted and succeeded, circular
otherwise). Pixel arguments go through `parseFloat` of their string form. A new instance returns
`[NaN, 5.497787143782138]` for (1, 1) (0/0 radial scale, radians, origin at (0,0)).

### `dataToPixel(_r, _theta)`

Not implemented: always returns `{ x: 0, y: 0 }`. Callers must not trust it.

### Queries

- `isCalibrated()`: `false` initially.
- `isCircularPlot()`: `true` initially.
- `isThetaDegrees()`, `isThetaClockwise()`, `isRadialLog()`: `false` initially.
- `getMetadata()` / `setMetadata()`: copied both ways (`spec/core/axes/types.md`).
- `numCalibrationPointsRequired()`: 3. `getDimensions()`: 2. `getAxesLabels()`: `['r', 'θ']` (Greek small theta,
  U+03B8).
- `name`: default `'Polar'`.

## Serialized data

`core/plotData.ts` writes `type: 'PolarAxes'`, `isDegrees: isThetaDegrees()`, `isClockwise: isThetaClockwise()`,
`isLog: isRadialLog()`, `isCircular: isCircularPlot()`; on load it calls
`calibrate(calibration, Boolean(isDegrees), Boolean(isClockwise), Boolean(isLog), isCircular === undefined ? true :
Boolean(isCircular))`. The pre-version-4 loader calls `calibrate(calibration, Boolean(isDegrees),
Boolean(isClockwise), false)`. Files written by WebPlotDigitizer leave P2's angle blank and have no `isCircular`,
which must select the circular reading.

## Worked examples (from running the old code)

Calibration B: O (100,100) values `'0','0'`; P1 (200,100) r `'10'` θ `'0'`; P2 (300,100) r `'20'` θ `'0'`.

1. Degrees, anticlockwise: (200,100) → `[10, 0]`; (100,0) → `[10, 90]`; (0,100) → `[10, 180]`; (100,200) →
   `[10, 270]`; (150,50) → `[7.0710678118654755, 45]`; (171,171) → `[10.040916292848975, 315]`; (100,100) →
   `[0, 0]`.
2. Radians: (150,50) → `[7.0710678118654755, 0.7853981633974483]`; (100,0) → θ = π/2.
3. Degrees, clockwise: (150,50) → `[7.0710678118654755, 315]`; (100,0) → `[10, 270]`.
4. θ1 = 30° (P1 still due east): anticlockwise (200,100) → `[10, 29.999999999999996]`, (100,0) →
   `[10, 119.99999999999999]`, (100,200) → `[10, 300.00000000000006]`. Clockwise: (100,0) →
   `[10, 299.99999999999994]`, (100,200) → `[10, 120.00000000000001]`.
5. θ1 = 350°, anticlockwise: (200,100) → `[10, 350.00000000000006]`; (100,0) → `[10, 440]`; (100,200) →
   `[10, 620]` (not folded into one turn). θ1 = −30°: (200,100) → `[10, 329.99999999999994]`, (100,0) →
   `[10, 60.00000000000001]`. θ1 = 300°, clockwise: (200,100) → `[10, 300.00000000000006]`, (100,0) → `[10, 210]`,
   (100,200) → `[10, 30.000000000000014]`.
6. P1 due north: O (100,100), P1 (100,50) r 5 θ 90, P2 (100,0) r 10: (150,100) → `[5, 0]`; (100,50) → `[5, 90]`;
   (100,25) → `[7.5, 90]`.
7. Log radius, P1 r `'10'`, P2 r `'100'` (pixels as B): (250,100) → `[31.622776601683793, 0]`; (100,100) → `[1, 0]`;
   (150,100) → `[3.1622776601683795, 0]`.
8. Decreasing radius, circular: P1 r `'90'`, P2 r `'0'`: (250,100) → `[45, 0]`; (100,100) → `[180, 0]`.
9. Distorted, the test's sheared figure: O (400,400) `'0'`; P1 (550,375) r 50 θ 0; P2 (480,560) r 100 θ 90
   (generated by screen = O + M·(r cos θ, r sin θ) with M rows (3, 0.8) and (−0.5, 1.6)). Pixel
   (615.8018911497638, 442.26897115147233) → `[75.00000000000001, 37]`; (500,300) →
   `[66.64509019678252, 313.83086067209257]`; (400,400) → `[0, 0]`. Calibrated clockwise instead: identical readings.
   The same clicks with `is_circular` true read the first pixel as `[176.47769437033415, 339.45549247338056]`.
10. Distorted, radians: O (300,300) `'0'`; P1 (500,300) r 10 θ `'0.5'`; P2 (300,150) r 20 θ `'2.0'`: (400,250) →
    `[8.611635029943963, 1.3823077336639469]`, the same when clockwise.
11. Distorted, decreasing: O (300,300) `'90'`; P1 (500,300) r `'45'` θ 0; P2 (300,150) r `'0'` θ 90: (500,300) →
    r 45, θ 0; (300,150) → r 0, θ 90; (400,250) → `[52.50000000000001, 53.13010235415598]`; (300,300) → `[90, 180]`.
12. Distorted, log: O `'1'`, P1 (500,300) `'10'` θ 0, P2 (300,150) `'100'` θ 90: (400,300) →
    `[3.1622776601683795, 0]`; (300,225) → `[10, 90]`. With O blank on a log axis: refused (center 0).
13. Distorted, center 20 (a plot with a hole), test case: O reads r 20, P1 reads 50, P2 reads 100.

Refusals: 2 points; r1 `'abc'`; θ1 `''`; r2 a date; r1 = r2 = `'10'`; log with `'0'`/`'100'`, `'10'`/`'0'`,
`'−10'`/`'−100'`, `'−10'`/`'100'`. Distorted refusals: P2 on P1's ray with θ2 `'0'`; θ2 blank; θ2 `'x'`; θ2 0.5°
away from θ1 (sine 0.0087 < 0.01); center `'50'` between r1 `'20'` and r2 `'100'`; center equal to r1; center `'abc'`;
P2 collinear with O and P1 but declared 90° (edge-on, refused by the column test). Accepted: θ2 0.6° away from θ1
(sine 0.0105).

Accepted with θ2 garbage on a circular figure: `('10','0','20','not a number')` calibrates `true`.

## Tests exercising this unit

- `core/__tests__/polarAxes.test.ts`
- `core/__tests__/polarReadsBackItsOwnPoints.test.ts`
- `core/axes/__tests__/axes.test.ts` ("PolarAxes" block)
- `core/__tests__/plotDataAxesRoundTrip.test.ts`, `engine/__tests__/everyAxesTypeRefuses.test.ts`

## Possible defects (behavior preserved, reported here)

- Circular reading angles are not folded into [0, 360): θ1 = 350° anticlockwise reads due north as 440°.
- `isRadialLog()` is never reset: after a log calibration, recalibrating the same instance as linear (r 10 and 20)
  keeps the log flag, and (250,100) then reads 1e15 instead of 25. Reproduced with the old code.
- A circular calibration with P1 and P2 at equal pixel distance from O is accepted, and every radius reads
  ±Infinity or NaN (e.g. P2 at (100,0): (150,100) reads `[−Infinity, 0]`).
