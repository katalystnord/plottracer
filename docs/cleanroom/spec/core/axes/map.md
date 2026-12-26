# Spec: core/axes/map.ts

Interface: `docs/cleanroom/interface/core/axes/map.d.ts` in plottracer-ts.

## Purpose

`MapAxes` gives a uniform scale to an image such as a map or micrograph: the user clicks the two ends of a scale bar
and types its real length. Pixels then convert to real-world coordinates, distances and areas, with the origin at the
image's top-left or bottom-left corner. There is no rotation and no separate x/y scale.

## Calibration input

Points 0 and 1: the two ends of the reference bar (pixels only; their values are ignored). Let L_px be the
Euclidean pixel distance between them.

`scale_length` is converted to a string and parsed with `InputParser`; it must be a valid, non-date, single number
(`'1e3'` and `'2.5'` accepted; `'1,000'`, `'5 km'`, `'5%'`, `''`, `'abc'`, `'2024/01/01'`, `'1e999'` refused). Call
the result L.

`image_height` is read with JavaScript `parseFloat` of its string form (`'480.7px'` gives 480.7, `'768'` gives 768) and
must be finite. Call it H.

## The transform

Scale k = L / L_px (data units per pixel).

- top-left origin: (X, Y) = (px·k, py·k).
- bottom-left origin: (X, Y) = (px·k, (H − py − 1)·k). The "− 1" treats the bottom pixel row as Y = 0.
- distance: d_px·k.
- area: a_px·k².

## Members

### `calibrate(calib, scale_length, scale_units, origin_location, image_height): boolean`

`calibration` is set to `calib` in every case; returns success and `isCalibrated()` agrees.

Refused (`false`) when: fewer than 2 points; L_px is not > 0 (coincident ends, NaN); L invalid as above, not finite,
or ≤ 0; H not finite.

Stored on success: scale length L, units `scale_units` as given (may be `undefined`), origin
`origin_location` or `'top-left'` when it is `null`/`undefined` (any other string is stored as given; see below),
height H.

Partial state: a refusal for H (only) happens after L, the units and the origin have already been stored, so
`getScaleLength()`, `getUnits()` and `getOriginLocation()` then report the new values while `getImageHeight()` keeps
the old one. Refusals for the other reasons store nothing.

### `pixelToData(pxi, pyi): number[]`

`[X, Y]` per the transform. If the stored origin is neither `'top-left'` nor `'bottom-left'` (only reachable by
passing another string), the result has a single element `[X]`. A new instance returns `[NaN, NaN]` (0/0).

### `pixelToDataDistance(distancePx)`, `pixelToDataArea(areaPx)`

As in the transform, independent of the origin. New instance: NaN.

### `dataToPixel(_a, _b, _c?)`

Not implemented: always `{ x: 0, y: 0 }`.

### Getters

- `getScaleLength()`: L, a number (0 initially).
- `getUnits()`: the units string as passed (`undefined` initially).
- `getOriginLocation()`: `'top-left'` initially.
- `getImageHeight()`: H (0 initially).
- `isCalibrated()`: `false` initially.
- `getMetadata()` / `setMetadata()`: copied both ways (`spec/core/axes/types.md`).
- `numCalibrationPointsRequired()`: 2. `getDimensions()`: 2. `getAxesLabels()`: `['X', 'Y']`.
- `name`: default `'Map'`.

## Serialized data

`core/plotData.ts` writes `type: 'MapAxes'`, `scaleLength: getScaleLength()`, `unitString: getUnits()`,
`originLocation: getOriginLocation()`, `imageHeight: getImageHeight()`. On load it calls
`calibrate(calibration, scaleLength, unitString, originLocation ?? 'top-left', imageHeight != null ?
parseInt(String(imageHeight), 10) : 0)`. The pre-version-4 loader calls `calibrate(calibration, scaleLength,
unitString, 'top-left', 0)`. Measurement tools use `pixelToDataDistance` and `pixelToDataArea`.

## Worked examples (from running the old code)

1. Ends (10,10) and (10,20) (L_px 10), L `'100'`, units `'m'`, top-left, H 500: (0,10) → `[0, 100]`; (3,4) →
   `[30, 40]`; distance 20 → 200; area 20 → 2000; getters 100, `'m'`, `'top-left'`, 500.
2. Same with bottom-left: (0,10) → `[0, 4890]`; (3,499) → `[30, 0]`; distance and area unchanged.
3. Ends (0,0) and (30,40) (L_px 50), L number 2.5, units `undefined`, origin `null`, H `'480.7px'`: (50,0) →
   `[2.5, 0]`; origin `'top-left'`; height 480.7; area 100 → 0.25.
4. Ends (0,0) and (100,0), L `'1e3'`, `'km'`, origin `undefined`, H `'768'`: (10,20) → `[100, 200]`;
   `getScaleLength()` 1000 (a number).
5. Ends (100,100) and (300,100), L 10: (400,0) → X 20; L `'2.5'` gives X 5.
6. Ends (0,0) and (100,0), L `'50'`, origin `'bogus'`, H 100: returns `true`; (10,20) → `[5]`.
7. Ends (0,0) and (100,0), units `'km'`, L 50, H 1000: distance 100 → 50, 200 → 100.

Refusals (each on a new instance; getters afterwards 0, `undefined`, `'top-left'`, 0): L 0 or `'0'`; `'−5'` or −5;
`'abc'`; `''`; `'1,000'`; `'5 km'`; `'2024/01/01'`; `'1e999'`; coincident ends (5,5)/(5,5); fewer than 2 points.
Height refusals: L `'10'`, `'m'`, bottom-left, H `'abc'` → `false`, then getters 10, `'m'`, `'bottom-left'`, 0;
H Infinity → `false`, getters 10, `'m'`, `'top-left'`, 0.

## Tests exercising this unit

- `core/__tests__/mapAxes.test.ts`
- `core/axes/__tests__/axes.test.ts` ("MapAxes" block)
- `core/__tests__/plotDataAxesRoundTrip.test.ts`,
  `engine/__tests__/everyAxesTypeRefuses.test.ts`

## Possible defects (behavior preserved, reported here)

- A refused height leaves the new scale, units and origin stored (partial update).
- An unrecognized origin string is accepted and makes `pixelToData` return one element.
