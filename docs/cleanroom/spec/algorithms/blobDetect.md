# Spec: `algorithms/blobDetect.ts`

Interface: `docs/cleanroom/interface/algorithms/blobDetect.d.ts` in plottracer-ts.

Provenance note for the rewrite: `detectBlobs` is the WebPlotDigitizer-adapted part. `markerCentres` is
PlotTracer's own (v2.7) but lives in the same file, which is removed whole, so it is specified here too.

## Purpose

Scatter-plot extraction reduces a binary color mask to one point per marker. `detectBlobs` finds the
8-connected groups of selected pixels and reports each group's centroid, pixel count, equivalent-circle
diameter and bounding box, keeping only groups whose diameter is inside a size window. `markerCentres`
takes one such blob and finds the marker shape (or shapes) inside it when thin lines of the same color, such
as error bars or connecting lines, touch the marker and would otherwise pull its centroid.

## Coordinates

A pixel at column x, row y has mask index y·width + x. Pixel (x, y) covers the continuous square
[x, x+1) by [y, y+1), so its center is at (x + 0.5, y + 0.5). All reported positions are in this
continuous space.

## `detectBlobs(mask, width, height, opts = {}): Blob[]`

### Selection and connectivity

A pixel is selected when its mask entry is truthy (any non-zero value, not only 1). Two selected pixels
belong to the same blob when they are connected through a chain of selected pixels in which each step goes
to one of the 8 neighbors (horizontal, vertical or diagonal). Every selected pixel belongs to exactly one
blob. Pixels outside 0..width-1 by 0..height-1 do not exist (no wrap-around between rows).

### Per blob

With the blob's pixels (x_k, y_k), k = 1..n:

- `area` = n.
- `centroid` = (mean of x_k + 0.5, mean of y_k + 0.5), each computed as (sum of the integer coordinates)
  divided by n, then plus 0.5.
- `diameter` = 2·sqrt(n / pi), the diameter of a circle with the same area.
- `bbox` = { minX: min x_k, minY: min y_k, maxX: max x_k + 1, maxY: max y_k + 1 }: the max edges are one
  past the last pixel, so the box spans the blob's full visual extent in the same space as the centroid.
- `members` (only when `opts.trackMembership === true`; the key is absent otherwise): an `Int32Array` of the
  blob's mask indices, each exactly once. The set is the contract. The order produced by the current code
  is a traversal order (examples below show it); see "Ambiguities".

### Size filter

`minDiameter` defaults to 0 and `maxDiameter` to positive infinity when missing or `undefined`. A blob is
returned only when minDiameter <= diameter <= maxDiameter (both inclusive). A NaN bound fails every
comparison, so `minDiameter: NaN` returns no blobs. A rejected blob's pixels are still consumed (they never
appear in another blob).

### Order of the result

Blobs are listed in raster order of their first pixel: by the row of the blob's topmost pixel, then by the
column of the leftmost pixel in that row (the first selected pixel met scanning rows top to bottom, each
row left to right).

### Worked examples

Mask g1, 5 by 5 (`#` selected):

```
##..#
#...#
.....
..#..
...#.
```

Default options returns:

1. centroid (0.8333333333333333, 0.8333333333333333), area 3, diameter 1.9544100476116797,
   bbox {0,0,2,2}
2. centroid (4.5, 1), area 2, diameter 1.5957691216057308, bbox {4,0,5,2}
3. centroid (3, 4), area 2, diameter 1.5957691216057308, bbox {2,3,4,5} (diagonal neighbors join)

With `trackMembership: true` the members are [0, 5, 1], [4, 9] and [17, 23] respectively (current order).
With `minDiameter: 1.2` all three are kept. With `maxDiameter: 2·sqrt(2/pi)` (exactly 1.5957691216057308)
only blobs 2 and 3 are kept (inclusive bound). With `minDiameter = maxDiameter = 2·sqrt(2/pi)` the two
area-2 blobs are kept.

Other cases:

| mask | options | result |
|---|---|---|
| 3 by 3, `2.#` / `...` / `#..` (entry value 2 at index 0) | default | three blobs of area 1: centroids (0.5,0.5), (2.5,0.5), (0.5,2.5); diameter 1.1283791670955126; bboxes {0,0,1,1}, {2,0,3,1}, {0,2,1,3} |
| 3 by 3, `.#.` / `#.#` / `.#.` | trackMembership | one blob, centroid (1.5,1.5), area 4, diameter 2.256758334191025, bbox {0,0,3,3}, members [1,5,7,3] |
| 5 by 5 ring with a center dot not touching it | default | two blobs: ring centroid (2.5,2.5) area 16 bbox {0,0,5,5}; dot centroid (2.5,2.5) area 1 bbox {2,2,3,3} |
| 4 by 2 all selected | default | one blob centroid (2,1), area 8, diameter 3.1915382432114616, bbox {0,0,4,2} |
| 0 by 0, or 2 by 2 all zero | default | [] |
| g1 | `minDiameter: NaN` | [] |

## `markerCentres(blob, width, opts = {}): Point2D[]`

Returns one or more marker centers for a blob. `width` is the mask width the blob's member indices refer
to. Options and defaults: `radius` 2 (pixels), `keep` 0.8, `minDiameter` 0.

### Distance used

The chamfer 3-4 distance between pixels (x1, y1) and (x2, y2): with a = |x1 - x2| and b = |y1 - y2|,
distance = 3·max(a, b) + min(a, b). (This is the shortest 8-connected path where a straight step costs 3
and a diagonal step costs 4.) Lengths in pixels are compared against it by multiplying by 3: "within r
pixels" means chamfer distance <= 3r.

### Definitions

- **Deep pixels**: the blob pixels whose chamfer distance to the nearest pixel **not** in the blob is strictly
  greater than 3·radius. "Not in the blob" means not among `members`; selected pixels of other blobs count
  as outside.
- **Opened set**: the blob pixels whose chamfer distance to the nearest deep pixel is at most 3·radius.
  Deep pixels and opened set together are a morphological opening of the blob by a chamfer disc of the given radius, restricted to
  the blob. A line about 2·radius pixels wide or thinner contains no deep pixel and so does not survive.
- **Parts**: the 8-connected groups of pixels in the opened set. A part of n pixels has center
  x = X0 + (sum over the part of (x_k - X0)) / n + 0.5, and likewise y with Y0, where
  X0 = floor(bbox.minX) - 1 and Y0 = floor(bbox.minY) - 1. Mathematically this is the part's mean pixel
  coordinate plus 0.5; it is written in this offset form because that is the floating-point evaluation the
  current results match bit for bit (the plain global mean differs in the last digit in about 2% of cases).
  A part is **kept** when 2·sqrt(n / pi) >= minDiameter.

### Result

The result is `[blob.centroid]` (that same object) when any of these holds:

- `blob.members` is missing or empty;
- there is no deep pixel (a marker too small to open, or nothing but thin lines);
- the opened set's pixel count is at least `keep` times the number of members (the opening removed little, as for
  a lone marker whose corners it merely rounds);
- no part is kept.

Otherwise the result is the centers of the kept parts, listed in raster order of each part's first pixel
(topmost row first, then leftmost).

The rule above was checked against the current code on 2,367 randomized blobs (discs of radius 1 to 8 with
bars 1 to 4 pixels thick, options default, radius 1, and radius 1.5 / keep 0.9 / minDiameter 3): identical
output in every case, including 55 cases with more than one part.

### Worked examples

A filled disc of radius 4 (49 pixels) centered on pixel (7, 7):

| blob | options | result |
|---|---|---|
| the disc alone | default | [(7.5, 7.5)], the centroid (the opening keeps at least 80%) |
| disc plus a 1-pixel-wide vertical bar from row 7 to row 27 at column 7 (65 pixels, centroid (7.5, 10.576923076923077)) | default | [(7.5, 7.5)]: the bar is removed and the marker center recovered |
| same | radius 1 | [(7.5, 7.5)] |
| disc plus a 3-pixel-wide bar, columns 6 to 8, rows 7 to 27 (99 pixels, centroid (7.5, 13.641414141414142)) | default | [(7.5, 7.979166666666667)] (about half a pixel below the disc center) |
| two radius-4 discs at (7,7) and (32,7) joined by a 1-pixel horizontal line (114 pixels, centroid (20, 7.5)) | default | [(7.5, 7.5), (32.5, 7.5)] |
| same | minDiameter 20 | [(20, 7.5)] (both parts too small, so the blob centroid) |
| same | keep 0.1 | [(20, 7.5)] (the opened set is more than 10% of the blob) |
| a 3 by 3 square | default | [(1.5, 1.5)] (no deep pixel at radius 2) |
| a blob with no `members` field, centroid (1, 2) | default | [(1, 2)] |

## Callers (for context)

`engine/blobDetectRun.ts` (always tracks membership, then calls `markerCentres` with the caller's
`minDiameter`), `engine/markerSeries.ts`, `engine/barDetectRun.ts` (membership when a category axis has at
least two dividers), `algorithms/hatchJoin.ts` and `algorithms/ruleJoin.ts` (concatenate members of joined
blobs), `algorithms/categoryExtent.ts`, `algorithms/markerFit.ts`, `ui/src/Workspace.tsx`.

## Tests that exercise it

- `algorithms/__tests__/blobDetect.test.ts`
- `algorithms/__tests__/markerStudy.measure.test.ts`
- `algorithms/__tests__/hatchJoin.test.ts`, `algorithms/__tests__/oneCategoryExtentTest.test.ts`
- `engine/__tests__/blobDetectRun.test.ts`, `engine/__tests__/markerOnItsErrorBar.test.ts` (exercise
  `markerCentres` through the engine), `engine/__tests__/barCapture.test.ts`

## Ambiguities

- **Order of `members`.** The current order is a depth-first traversal artifact (for the plus shape above,
  [1, 5, 7, 3]). Callers pass members into `algorithms/markerFit.ts` (`templateOf`, `splitBlob`,
  `markerShape`), `engine/barDetectRun.ts` and the join functions; whether any of them is sensitive to
  order was not verified. Recommendation: the rewrite emits ascending index order, the black-box
  comparison treats `members` as a set, and the engine marker and bar tests are run to confirm nothing
  downstream changes.
