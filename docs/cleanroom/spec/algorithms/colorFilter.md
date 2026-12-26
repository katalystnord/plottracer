# Spec: `algorithms/colorFilter.ts`

Interface: `docs/cleanroom/interface/algorithms/colorFilter.d.ts` in plottracer-ts.

## Purpose

The first stage of automatic extraction: decide, pixel by pixel, which pixels of an RGBA image match a
chosen color (or, inverted, differ from a background color), producing a one-byte-per-pixel binary mask and
a count of selected pixels. A companion function paints such a mask as a translucent RGBA overlay for an
on-canvas preview. Both are pure and canvas-free.

## Types

- `RGB`: three numbers (red, green, blue).
- `ColorFilterMode`: `'foreground'` or `'background'`.
- `FilterRegion`: `{ x, y, width, height }` in pixels.
- `ColorFilterResult`: `{ mask: Uint8Array, count: number }`.

## `colorFilter(src, width, height, target, tolerance, mode = 'foreground', region?)`

### Inputs

`src` is a flat RGBA byte array in row-major order, 4 bytes per pixel (the layout of `ImageData.data`):
pixel (x, y) has red at byte 4(y·width + x), then green, blue, alpha.

### Output

- `mask`: a new `Uint8Array` of length width·height, row-major, index y·width + x. Each entry is 1 when the
  pixel is selected and 0 otherwise. Only values 0 and 1 occur.
- `count`: the number of entries equal to 1.

### Selection rule

A pixel (x, y) is selected when all of these hold:

1. It lies inside the effective region (below).
2. Its alpha byte is not exactly 0. (Alpha 1 to 255 all count; color is used as stored, not
   premultiplied.)
3. With d² = (R - target[0])² + (G - target[1])² + (B - target[2])², call the pixel **close** when
   d² <= tolerance². Then:
   - mode `'foreground'`: selected when close;
   - any other mode value (normally `'background'`): selected when **not** close.

`tolerance` is a Euclidean distance in RGB units (0 to about 441.67). Because it is squared, its sign does
not matter (-5 behaves like 5). A NaN tolerance makes no pixel close (so foreground selects nothing and
background selects every non-transparent pixel in the region). Target components may be fractional.

### Effective region

With no `region`, the whole image. With a region, the rectangle of integer pixel columns
max(0, floor(x)) <= column < min(width, floor(x + width_r)) and rows
max(0, floor(y)) <= row < min(height, floor(y + height_r)), where width_r and height_r are the region's
width and height. Note both ends use floor: a region from x 0.6 of width 1 covers only column 0. An empty or
inverted range (negative width, region entirely outside) selects nothing. Pixels outside the effective
region are always 0 in the mask, regardless of mode.

### Worked examples

Image 3 by 2, pixels in row-major order:
p0 (255,0,0,255), p1 (250,10,5,255), p2 (0,0,255,255), p3 (255,0,0,0) (transparent), p4 (128,128,128,255),
p5 (255,255,255,255). The squared distance of p1 from pure red is 25 + 100 + 25 = 150.

| target | tolerance | mode | region | mask | count |
|---|---|---|---|---|---|
| (255,0,0) | 0 | foreground | none | [1,0,0,0,0,0] | 1 |
| (255,0,0) | sqrt(150) - 0.01 | foreground | none | [1,0,0,0,0,0] | 1 |
| (255,0,0) | sqrt(150) | foreground | none | [1,1,0,0,0,0] | 2 (boundary is inclusive) |
| (255,255,255) | 10 | background | none | [1,1,1,0,1,0] | 4 |
| (255,0,0) | 0 | background | none | [0,1,1,0,1,1] | 4 |
| (255,0,0) | -5 | foreground | none | [1,0,0,0,0,0] | 1 |
| (255,0,0) | NaN | foreground | none | [0,0,0,0,0,0] | 0 |
| (255,0,0) | NaN | background | none | [1,1,1,0,1,1] | 5 |
| (0,0,0) | 1000 | foreground | none | [1,1,1,0,1,1] | 5 (transparent p3 never selected) |
| (0,0,0) | 1000 | foreground | {1,0,2,1} | [0,1,1,0,0,0] | 2 |
| (0,0,0) | 1000 | foreground | {-5,-5,6.9,6.5} | [1,0,0,0,0,0] | 1 |
| (0,0,0) | 1000 | foreground | {0.6,0.6,1,1} | [1,0,0,0,0,0] | 1 |
| (0,0,0) | 1000 | foreground | {1.5,0,1.4,2} | [0,1,0,0,1,0] | 2 |
| (0,0,0) | 1000 | foreground | {2,0,-1,2} | all 0 | 0 |
| (0,0,0) | 1000 | foreground | {10,0,5,2} | all 0 | 0 |
| (255,0,0) | 0 | `'other'` | none | [0,1,1,0,1,1] | 4 (acts as background) |
| (254.5,0,0) | 0.5 | foreground | none | [1,0,0,0,0,0] | 1 |

## `maskToRGBA(mask, width, height, rgba): Uint8ClampedArray`

Returns a new `Uint8ClampedArray` of length width·height·4, all bytes 0 (fully transparent) except that for
every mask index p with a truthy (non-zero) entry, bytes 4p..4p+3 are set to rgba[0..3]. Values are stored
with `Uint8ClampedArray` semantics: clamped to 0..255 and rounded to the nearest integer with exact halves
going to the even integer (1.5 becomes 2, 2.5 becomes 2, 255.7 becomes 255, -3 becomes 0). Mask entries at
indices at or beyond width·height have no effect; a mask shorter than width·height leaves the rest
transparent.

Examples:

- mask [1,0,2,0], 2 by 2, rgba (10,20,30,40) returns [10,20,30,40, 0,0,0,0, 10,20,30,40, 0,0,0,0] (any
  non-zero entry counts).
- mask [1], 2 by 1, rgba (10,20,30,300) returns [10,20,30,255, 0,0,0,0].
- mask [1,1,1], 1 by 1, rgba (1,2,3,4) returns [1,2,3,4] (length 4; extra entries ignored).
- mask [1], 1 by 1, rgba (1.5,-3,2.5,255.7) returns [2,0,2,255].

## Callers (for context)

`engine/colorTraceRun.ts`, `engine/blobDetectRun.ts`, `engine/barDetectRun.ts`, `engine/markerSeries.ts`,
`engine/spiderTraceRun.ts`, `engine/candleDirection.ts`, `engine/colourMeasure.ts`,
`algorithms/gridDetect.ts`, `algorithms/heatmapRead.ts`, `algorithms/colorBar.ts`,
`algorithms/colorScale.ts`, `algorithms/spiderTrace.ts`, `algorithms/samplePixel.ts` and
`ui/src/Workspace.tsx` (the preview). Several import only the `RGB` type.

## Tests that exercise it

- `algorithms/__tests__/colorFilter.test.ts`
- `algorithms/__tests__/markerStudy.measure.test.ts`
- Indirectly: `engine/__tests__/colourLookup.test.ts`, `engine/__tests__/candleDirection.test.ts`,
  `engine/__tests__/colorBarRealPng.test.ts`, `algorithms/__tests__/gridDetect.test.ts`,
  `algorithms/__tests__/heatmapRead.test.ts`, `algorithms/__tests__/colorBar.test.ts`,
  `algorithms/__tests__/colorScale.test.ts`.

## Notes

- If `src` is shorter than width·height·4, missing bytes behave as "not transparent and not close" (so they
  are selected in background mode and not in foreground mode). Callers always pass a full image.
