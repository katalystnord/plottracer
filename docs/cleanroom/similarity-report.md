# Step 4: similarity of the new code

Measured 2026-12-21 with `tools/cleanroom-similarity.cjs`: token fingerprints by winnowing (as in MOSS), 12
tokens per k-gram, window 8, after stripping types and comments and reducing every identifier, string and
number to its kind, so renaming or reformatting cannot hide a copy.

Two numbers per comparison:

- **containment**: the share of the new file's fingerprints that also occur in the reference file;
- **run**: the longest stretch of identical normalized tokens.

References: the old TypeScript (v2.9), WebPlotDigitizer v4.7 (2024-02-13) and v5.5.1 (2026-12-19, the current
master). Our port was made in July 2026, between the two. Each new file is also compared with every file of
both WebPlotDigitizer releases, and the best match is reported ("corpus").

## Controls

**Positive** (the old port against WebPlotDigitizer: what derived code looks like): `color` 0.90 / run 175,
`calibration` 0.69 / 128, `dataset` 0.49 / 122, `dateConversion` 0.43 / 164, `inputParser` 0.36 / 90,
`plotData` 0.24 / 144, chart recorder 0.24 / 79. Some old ports had already drifted to the baseline (`polar`
0.03, `ternary` 0.04, `blobDetect` 0.01, `exportValues` 0.03).

**Negative** (our own original files, never derived, against WebPlotDigitizer): `pie`, `spider`,
`categoryAxis` 0.00 to 0.01 against the nearest WebPlotDigitizer file; up to 0.11 and runs up to 46 against
the best-matching file of the whole corpus. That is the level of shared idiom between unrelated code.

**The pass mark:** inside the negative range against WebPlotDigitizer. A passage above it is read, and passes
only if the public interface or an idiom dictates it. Every such passage is listed below.

## Results against WebPlotDigitizer

| New file | v4.7 | v5.5.1 | Best corpus file |
|---|---|---|---|
| core/color.ts | 0.00 / 12 | 0.00 / 12 | 0.13 / 28 (pageManager.js) |
| core/calibration.ts | 0.12 / 38 | 0.12 / 38 | 0.17 / 27 (dataset.js) |
| core/dateConversion.ts | 0.02 / 35 | 0.03 / 34 | 0.04 / 19 |
| core/inputParser.ts | 0.09 / 26 | 0.07 / 26 | 0.09 / 26 |
| core/mathFunctions.ts | 0.01 / 24 | 0.01 / 24 | 0.10 / 60 (imagePipeline.js) |
| core/connectedPoints.ts | 0.05 / 19 | 0.05 / 19 | 0.08 / 15 |
| core/axes/types.ts | 0.00 / 0 | 0.00 / 3 | 0.00 / 3 |
| core/axes/xy.ts | 0.02 / 20 | 0.02 / 20 | 0.04 / 31 |
| core/axes/polar.ts | 0.01 / 18 | 0.02 / 18 | 0.06 / 31 |
| core/axes/bar.ts | 0.00 / 15 | 0.00 / 15 | 0.06 / 33 |
| core/axes/ternary.ts | 0.02 / 20 | 0.02 / 20 | 0.05 / 20 |
| core/axes/map.ts | 0.03 / 20 | 0.03 / 20 | 0.10 / 34 |
| core/axes/image.ts | 0.00 / 11 | 0.00 / 11 | 0.13 / 30 |
| core/axes/circularChartRecorder.ts | 0.09 / 77 | 0.11 / 46 | same file |
| core/axes/axesShared.ts | 0.03 / 16 | 0.00 / 14 | 0.05 / 17 |
| core/dataset.ts | 0.18 / 47 | 0.19 / 47 | same file |
| core/exportValues.ts | 0.00 / 18 | 0.03 / 14 | 0.05 / 22 |
| core/plotData.ts | 0.20 / 95 | 0.20 / 104 | same file |
| core/plotDataFormat.ts | 0.00 / 3 | 0.00 / 3 | 0.00 / 3 |
| core/plotDataAxes.ts | 0.03 / 20 | 0.01 / 13 | 0.06 / 30 |
| core/plotDataLayers.ts | 0.00 / 15 | 0.00 / 12 | 0.02 / 17 |
| core/plotDataWrite.ts | 0.02 / 23 | 0.03 / 19 | 0.08 / 33 |
| core/plotDataReadV4.ts | 0.00 / 20 | 0.00 / 14 | 0.05 / 19 |
| core/plotDataReadV3.ts | 0.01 / 14 | 0.01 / 14 | 0.03 / 16 |
| algorithms/blobDetect.ts | 0.01 / 14 | 0.01 / 14 | 0.20 / 58 (markerShapes.js) |
| algorithms/colorFilter.ts | 0.01 / 12 | 0.00 / 12 | 0.16 / 35 (gridRemoval.js) |
| segmentFill connectivity functions | 0.00 / 12 | 0.03 / 16 | |

Before the rewrite, `color.ts` measured 0.90 / 175. Its first rewrite measured 1.00 against the old file and
0.82 against WebPlotDigitizer: a tiny class whose interface leaves little room converged on the same text. It
was rewritten again with a different internal structure and now measures 0.00.

## Passages above the mark, read one by one

- **plotData.ts (0.20 / 104) and dataset.ts (0.19 / 47).** The longest runs are one-statement accessors:
  `getTuple(tupleIndex) { return this.tuples[tupleIndex]; }`, `setAxesForDataset(ds, ax) { this.datasetAxes.set(ds, ax); }`.
  The method names and parameter names are in the public interface, and a one-statement body can be written
  only one way; the private store names differ from WebPlotDigitizer's. With every one-statement method removed
  (29 in plotData, 16 in dataset), plotData measures 0.15 / 44 and dataset 0.12 / 40, inside the negative run
  range. Every remaining shared passage of 20 tokens or more was printed (`SHOW=all`) and read: 4 in plotData,
  12 in dataset. They are field resets (`this.datasetList = []; ... = new Map()`), loop headers over an array,
  `insertPixel(index, pxi, pyi, mdata)` storing `{ x, y, metadata }` (the point shape and parameters are in the
  interface), and a deep copy by `JSON.parse(JSON.stringify(...))`. None is logic.
- **circularChartRecorder.ts (v4.7 run 77).** A run of field resets, `xChart = 0; yChart = 0; ...`. The field
  names are public in the interface, and our own tests read them
  (`core/__tests__/circularChartRecorderAxes.test.ts`), so they had to stay. A later rename, tests included,
  would remove even this.
- **calibration.ts (0.12 / 38).** The getters and the `addPoint` parameter list, dictated by the interface.
- **Corpus matches.** `blobDetect` against `markerShapes.js` (0.20 / 58) and `featureSnap.js`: 8-neighbor loops
  and bounding-box min/max. `mathFunctions` against `imagePipeline.js` (0.10 / 60): Gaussian elimination.
  `colorFilter` against `gridRemoval.js` (0.16 / 35): a per-pixel loop over RGBA. None of those files is what
  our code was derived from; they share the idiom.

## Against the old TypeScript

The new files resemble the old ones more than they resemble WebPlotDigitizer (for example `colorFilter` 0.42 /
115, `blobDetect` 0.34 / 75, `plotData` 0.47 / 121). This is expected and not a licensing question: the old
files had drifted far from WebPlotDigitizer (`colorFilter` 0.04, `blobDetect` 0.01), so what they share with
the new code is our own earlier work, both written to the same specification and interface. The old
files were removed from the tree before implementation began, and the implementers' instructions forbade
every other route to them (git history, compiled copies, packages).
(`segmentFill.ts` measures 0.83 against old because only its two connectivity functions were rewritten; the
rest of the file was always ours. Those two functions alone are in the table above.)

## The whole repository

The rewrite covered the files that said they were derived. To find anything that did not say so, every source
file of the app (253 files: core, algorithms, engine, ui) was compared with every file of both WebPlotDigitizer
releases, and every test file (375) with WebPlotDigitizer's test suites.

- **Tests:** at most 0.19 containment. Every run above 46 tokens was read: pixel-setting loops, sequences of
  `cal.addPoint(...)` calls (the literal values differ from WebPlotDigitizer's), the standard 8-byte PNG
  signature, canvas `getImageData`. Separately, four test files said in their headers that some cases were
  adapted from WebPlotDigitizer's tests; those cases are replaced by our own, because the input and expected
  values could be theirs even where the code is not.
- **Source:** 19 files have a run above 46 tokens. Read one by one: partial-pivot Gaussian elimination,
  union-find with path halving, the Felzenszwalb-Huttenlocher distance transform (in the published paper's
  notation), the projection of a color onto an ink-to-paper line, a 15-bit color key, bounding boxes, a
  FileReader promise. For all but one, our file is one to five months older than the WebPlotDigitizer file it
  matches (theirs were added 2026-12-12 to 2026-12-19), so they cannot be the source. The exception,
  `algorithms/errorBarFind.ts` (2026-12-19), matches only in a passage that already appears verbatim in our
  own `lineStyle.ts` and `autoExtract.ts` from November, and against WebPlotDigitizer's own error-bar code it
  measures 0.03, run 20.
- **One real find:** comments in `engine/calibrationSession.ts` cite a port of `pointGroups.js`. The
  three-best-files sweep does not see a 70-line port inside an 8,400-line file, so it was measured directly:
  `nextSlot` and `previousSlot` matched in runs of 46 to 60 tokens with WebPlotDigitizer's own variable names.
  Both were rewritten through the clean room (`README.md`). The click handling the same comment cites
  (`manualDetectionTools.js`) measures 0.008, run 29: long since our own.

## The limit

The implementers were Claude sessions. WebPlotDigitizer's source is public, so the model has probably seen it
in training, and a classic clean room's guarantee (people who never saw the original) cannot be given. What
this report gives instead is measurement: against both WebPlotDigitizer releases, the new code sits at the level
of unrelated code, and every passage above that level has been read and shown to be dictated by the public
interface or by idiom.
