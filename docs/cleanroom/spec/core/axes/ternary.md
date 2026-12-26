# Spec: core/axes/ternary.ts

Interface: `docs/cleanroom/interface/core/axes/ternary.d.ts` in plottracer-ts.

## Purpose

`TernaryAxes` reads a three-component composition (a, b, c) with a + b + c constant from a ternary diagram. The
three corners are clicked; a pixel's reading is its barycentric coordinate in that triangle, whatever its shape
(equilateral, right-angled, skewed, pointing down). Results are fractions summing to 1, or percentages summing to 100.
Corner names typed with the clicks become the column labels.

## Calibration input

| index | pixel | used |
|---|---|---|
| 0 | corner A | `dz`: name of the first component |
| 1 | corner B | `dz`: name of the second component |
| 2 | corner C | `dz`: name of the third component |

`dx`/`dy` are ignored. The calibration is normally built with 3 value slots so `dz` exists; with 2 slots `dz` is
`null` and every name is blank. A name is the slot's value converted to a string and trimmed, with `null`/missing
giving the empty string (so a numeric 5 becomes `'5'`, `' Sand '` becomes `'Sand'`).

## The transform

For pixel P, find (b, c) with P − A = b·(B − A) + c·(C − A) (Cramer's rule with the determinant
D = (B − A) × (C − A) = (Bx − Ax)(Cy − Ay) − (By − Ay)(Cx − Ax)), and set a = 1 − b − c. So
b = ((P − A) × (C − A))/D and c = ((B − A) × (P − A))/D, where u × v = u_x·v_y − u_y·v_x.

The reading is `[a, b, c]`, each multiplied by 100 when the range is 0 to 100. Corner A reads (1, 0, 0), B reads
(0, 1, 0), C reads (0, 0, 1). Points outside the triangle give negative components; the sum is still 1 (or 100) up to
rounding, for every pixel. The click order (clockwise or anticlockwise around the triangle) does not matter.

## Members

### `calibrate(calib, range100): boolean`

`calibration` is set to `calib` in every case. Returns success; `isCalibrated()` returns the same afterwards.

Refused (`false`) when fewer than 3 points, or D is 0 or non-finite (coincident corners, three collinear corners, a
NaN coordinate). On success `isRange100()` becomes `range100` and the corner names are taken from the points. On
refusal the previous range flag and names are kept.

### `pixelToData(pxi, pyi): number[]`

`[a, b, c]` as above. Arguments pass through `parseFloat` of their string form (`'180abc'` reads as 180). A new
instance (all corners at the origin, D = 0) returns `[NaN, NaN, NaN]`.

### `dataToPixel(_a, _b, _c?)`

Not implemented: always `{ x: 0, y: 0 }`. The third argument is optional.

### `isRange100()`

`false` initially; the `range100` of the last successful calibration.

### `getCornerNames(): string[]`

Three strings: each corner's name, or `'A'`, `'B'`, `'C'` respectively where the name is empty. A new instance
returns `['A', 'B', 'C']`.

### `getAxesLabels(): string[]`

Same as `getCornerNames()`.

### Other

- `isCalibrated()`: `false` initially.
- `getMetadata()` / `setMetadata()`: copied both ways (`spec/core/axes/types.md`).
- `numCalibrationPointsRequired()`: 3. `getDimensions()`: 3.
- `name`: default `'Ternary'`.

## Serialized data

`core/plotData.ts` writes `type: 'TernaryAxes'` and `isRange100: isRange100()`, and builds the loaded calibration with
3 slots for this type so `dz` (the names) survives; it calls `calibrate(calibration, Boolean(isRange100))`. There is no
orientation flag; the names identify the components, so clicking the corners in a different order with the names
following gives the same named readings.

## Worked examples (from running the old code)

1. Equilateral, range 100: A (100,400), B (400,400), C (250, 400 − 300·sin 60°): (250,300) →
   `[30.754991027012473, 30.75499102701248, 38.49001794597505]`; (180,380) →
   `[69.48433153873583, 22.81766487206916, 7.69800358919501]`; (600,500) →
   `[−47.421657693679116, 185.91167563965416, −38.49001794597505]`; names `['A', 'B', 'C']`.
2. Right-angled, range 1, names `' Sand '`, `'Silt'`, `''`: A (100,300), B (100,100), C (300,300): (300,300) →
   `[0, 0, 1]`; (200,200) → `[0, 0.5, 0.5]`; (150,250) → `[0.5, 0.25, 0.25]`; `getCornerNames()` →
   `['Sand', 'Silt', 'C']`.
3. Skewed, range 100: A (0,0), B (900,40), C (120,500): the centroid (340,180) →
   `[33.33333333333334, 33.33333333333333, 33.33333333333333]`; `pixelToData('340', '180abc')` gives the same.
4. Downward triangle, range 100: A (100,100), B (400,100), C (250,360): (250,360) → (0, 0, 100); (250,200) →
   `[30.769230769230766, 30.76923076923077, 38.46153846153847]` (all positive; the same with a 2-slot
   calibration, whose names are then `['A', 'B', 'C']`).
5. Clicked clockwise: A (100,400), B (250,140), C (400,400), range 1: (250,300) →
   `[0.3076923076923077, 0.38461538461538464, 0.3076923076923077]`.
6. Names as test: corners (100,300) Sand, (500,300) Silt, (300,54) Clay give labels `['Sand', 'Silt', 'Clay']`;
   reclicked in the order Clay, Sand, Silt, the value read for each name at (230,235) is the same.
7. `dz` values `5`, `null`, missing: names `['5', 'B', 'C']`.

Refusals: one point; zero points; two points; A and B both (100,400) with C (250,150); collinear (100,400),
(400,400), (250,400); a corner with x NaN. Accepted: (100,400), (400,400), (250,150).

## Tests exercising this unit

- `core/__tests__/ternaryAxes.test.ts` (includes property tests that the sum is 1 or 100 for any pixel)
- `core/__tests__/ternaryCornersAreNamed.test.ts`
- `core/axes/__tests__/axes.test.ts` ("TernaryAxes" block)
- `core/__tests__/plotDataAxesRoundTrip.test.ts`, `engine/__tests__/everyAxesTypeRefuses.test.ts`

## Possible defects

None found.
