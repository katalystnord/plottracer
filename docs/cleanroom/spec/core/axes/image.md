# Spec: core/axes/image.ts

Interface: `docs/cleanroom/interface/core/axes/image.d.ts` in plottracer-ts.

## Purpose

`ImageAxes` is the "no calibration" axes: data coordinates are the pixel coordinates themselves. It is always
calibrated and needs no calibration points.

## Members

- `name`: default `'Image'`.
- `calibration`: starts `null`; `calibrate()` does not touch it.
- `isCalibrated()`: always `true`, including on a new instance that was never calibrated.
- `calibrate()`: takes no arguments, changes nothing, returns `true`.
- `pixelToData(pxi, pyi)`: returns `[pxi, pyi]`, the arguments themselves with no conversion (a string argument comes
  back as that same string). Examples: `(123.5, −7)` gives `[123.5, −7]`; `(123, 456)` gives `[123, 456]`;
  `(0, 0)` gives `[0, 0]`.
- `dataToPixel(x, y)`: returns `{ x, y }` unchanged. Examples: `(40, 60)` gives `{ x: 40, y: 60 }`; `(123, 456)` gives
  `{ x: 123, y: 456 }`; `(−3.25, 900.5)` gives `{ x: −3.25, y: 900.5 }`.
- `getMetadata()` / `setMetadata(obj)`: copied both ways, see `spec/core/axes/types.md`.
- `numCalibrationPointsRequired()`: 0.
- `getDimensions()`: 2.
- `getAxesLabels()`: `['X', 'Y']`.

## Serialized data

`core/plotData.ts` writes this axes with `type: 'ImageAxes'` and no extra fields, and (uniquely among axes) writes no
calibration points for it.

## Tests exercising this unit

- `core/__tests__/imageAxes.test.ts`
- `core/axes/__tests__/axes.test.ts` ("ImageAxes" block)
