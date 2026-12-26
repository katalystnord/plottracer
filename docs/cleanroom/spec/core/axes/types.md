# Spec: core/axes/types.ts

Interface: `docs/cleanroom/interface/core/axes/types.d.ts` in plottracer-ts.

## Purpose

Type declarations only, no runtime code. They describe the minimum shape every axes class shares so that generic
code (the data model, the session, the importers) can hold any of them.

## Exports

- `AxesMetadata`: a plain record from string keys to arbitrary values (`Record<string, unknown>`).
- `Axes`: an instance has a `calibration` field (a `Calibration` or `null`), a writable `name` string, and the methods
  `isCalibrated(): boolean`, `pixelToData(px, py): number[]`, `getMetadata(): AxesMetadata`,
  `setMetadata(obj): void`.
- `AxesStatic`: `numCalibrationPointsRequired(): number`, `getDimensions(): number`, `getAxesLabels(): string[]`.
  Despite the name, every axes class implements these as ordinary instance methods.

`calibrate` and `dataToPixel` are deliberately not part of the shared shape: their parameters differ per axes type.

## Shared conventions every axes class in this rewrite follows

These are stated once here and referenced from each axes spec.

- **Metadata is copied both ways.** `setMetadata(obj)` stores a deep copy with JSON round-trip semantics
  (`undefined` and function values dropped, `NaN`/`Infinity` become `null`, `Date` objects become ISO strings);
  `getMetadata()` returns a fresh deep copy of what is stored. Mutating the argument after the call, or the returned
  object, never changes what is stored. A new instance has `{}`. Metadata has no effect on any reading.
  `core/plotData.ts` writes `metadata` into the project file only when `getMetadata()` has at least one key.
- **`calibration` field.** Starts `null`. Each axes spec says when `calibrate` assigns it.
- **`name` field.** Each class has a fixed default (listed in its spec); `core/plotData.ts` reads it to key the axes
  in the file and may overwrite it after loading.

## Tests exercising this unit

Types only. The shape is exercised by every axes test and by `npm run typecheck`.
