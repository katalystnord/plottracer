# Spec: `core/color.ts`

Interface: `docs/cleanroom/interface/core/color.d.ts` in plottracer-ts.

## Purpose

A tiny value holder for a dataset's display color: three color channels and an alpha channel. It renders
itself as CSS color text and converts to and from the four-number array stored in project files
(`colorRGB` in a dataset's JSON). It does no validation, clamping or rounding of any kind.

## State and defaults

A `Color` holds four numbers, red, green, blue and alpha, in that order. The constructor takes them as
optional positional arguments. Each omitted argument (or one passed as `undefined`) takes its default:
red 0, green 0, blue 0, alpha 255. A `null` or `NaN` argument is not replaced by the default; it is kept as
given (only `undefined` triggers a default).

Values are stored exactly as passed: no clamping to 0..255, no rounding, no type check.

## Public members

### `constructor(r?, g?, b?, a?)`

- `new Color()` holds (0, 0, 0, 255).
- `new Color(10, 20, 30)` holds (10, 20, 30, 255).
- `new Color(1, 2, 3, 0.5)` holds (1, 2, 3, 0.5).
- `new Color(10.5, -3, 300)` holds (10.5, -3, 300, 255), unchanged.

### `toRGBString(): string`

Returns exactly `rgb(R, G, B)`: the literal `rgb(`, then the three channel values converted to text by the
language's default number-to-string conversion, separated by a comma and one space, then `)`. Alpha is not
included.

- (0, 0, 0, 255) returns `rgb(0, 0, 0)`.
- (10, 20, 30, 255) returns `rgb(10, 20, 30)`.
- (10.5, -3, 300, 255) returns `rgb(10.5, -3, 300)`.

### `toRGBAString(): string`

Returns exactly `rgba(R, G, B, A)`, same conversion and separators, with alpha as the fourth value.

- (0, 0, 0, 255) returns `rgba(0, 0, 0, 255)`.
- (1, 2, 3, 0.5) returns `rgba(1, 2, 3, 0.5)`.
- (0, null, NaN, 255) (built as `new Color(undefined, null, NaN)`) returns `rgba(0, null, NaN, 255)`.

### `serialize(): [r, g, b, a]`

Returns a new four-element array `[r, g, b, a]`. It is a fresh array each call: changing it does not change
the `Color`.

- `new Color(10, 20, 30, 255).serialize()` returns `[10, 20, 30, 255]`.
- `new Color().serialize()` returns `[0, 0, 0, 255]`.

### `getRGB(): [r, g, b]`

Returns a new three-element array `[r, g, b]` (alpha dropped), fresh each call.

- `new Color(1, 2, 3, 0.5).getRGB()` returns `[1, 2, 3]`.

### `deserialize(data): void`

Replaces all four stored values with `data[0]`, `data[1]`, `data[2]`, `data[3]`. The values are copied, so a
later change to `data` does not affect the `Color`. No defaults apply here: a missing element is stored as
`undefined`.

- `c.deserialize([7, 8, 9, 10])` then `c.serialize()` returns `[7, 8, 9, 10]` and `c.toRGBAString()` returns
  `rgba(7, 8, 9, 10)`.
- `c.deserialize([1, 2, 3])` (three elements) then `c.serialize()` returns `[1, 2, 3, undefined]` and
  `c.toRGBAString()` returns `rgba(1, 2, 3, undefined)`.
- Round trip: `new Color(10, 20, 30, 255).serialize()` fed to `new Color().deserialize(...)` gives a color
  whose `toRGBString()` is `rgb(10, 20, 30)`.

## Callers (for context)

- `core/dataset.ts`: a new dataset's default color is `new Color(200, 0, 0)`.
- `core/plotData.ts`: writes `colorRGB: ds.colorRGB.serialize()` into the project JSON; on load builds
  `new Color(r, g, b)` from the first three stored numbers (so a loaded alpha is not carried).
- `engine/calibrationSession.ts`: builds colors from palette triples and reads them back with `getRGB()`.

## Tests that exercise it

- `core/__tests__/foundation.test.ts` (serialize/deserialize round trip, `toRGBString`).
- `core/__tests__/datasetMutations.test.ts` (default dataset color equals `new Color(200, 0, 0)`).
