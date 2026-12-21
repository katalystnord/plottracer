# Clean-room rewrite of the WebPlotDigitizer-derived code

Started 2026-12-21 on branch `cleanroom-core`, at David's request: rewrite every part of PlotTracer that came
from WebPlotDigitizer from its behavior and its math, so no WebPlotDigitizer code remains and the project can
choose its own licence. Old versions stay AGPL-3.0; this concerns new code only.

## Inventory (each file's own provenance note, read 2026-12-21)

| Unit | Lines | Provenance as written in the file |
|---|---|---|
| `core/plotData.ts` | 1,389 | "Originally ported from wpd-core's core/plotData.js" |
| `core/axes/polar.ts` | 447 | ported from wpd-core |
| `core/dataset.ts` | 418 | ported from wpd-core |
| `core/axes/bar.ts` | 390 | ported from wpd-core |
| `core/mathFunctions.ts` | 325 | ported from wpd-core |
| `core/axes/circularChartRecorder.ts` | 286 | ported from wpd-core |
| `core/axes/xy.ts` | 274 | ported from wpd-core |
| `core/dateConversion.ts` | 209 | ported from wpd-core |
| `core/inputParser.ts` | 167 | ported from wpd-core |
| `core/axes/ternary.ts` | 167 | ported from wpd-core |
| `core/exportValues.ts` | 151 | ported from wpd-core's `services/dataExport.js` |
| `core/axes/map.ts` | 147 | ported from wpd-core |
| `core/calibration.ts` | 121 | ported from wpd-core |
| `core/connectedPoints.ts` | 92 | "Originally a full port of wpd-core's core/connectedPoints.js" |
| `core/axes/image.ts` | 50 | ported from wpd-core |
| `core/color.ts` | 42 | ported from wpd-core |
| `core/axes/types.ts` | 26 | the shared shape of the ported axes classes |
| `algorithms/blobDetect.ts` | 260 | "Adapted from WPD's BlobDetectorAlgo" |
| `algorithms/colorFilter.ts` | 135 | "adapted rather than clean-roomed" from WPD's auto-extraction |
| `algorithms/segmentFill.ts`: `orderByNearestNeighbour`, `nearestNeighbourOrder` | about 50 | "ported from WPD's own connectivity sort" |

About 5,100 lines. Everything else is PlotTracer's own, including these, checked:

- `engine/calibrationSession.ts` is our state machine; it records WebPlotDigitizer's click sequence as a workflow
  reference (an idea), not code.
- `algorithms/errorBar.ts`, `engine/errorBarGlyph.ts`: ports of our own pre-July-2026 app. WebPlotDigitizer had no
  error-bar capture until #407 (2026-12-16), so there was nothing of theirs to copy.
- The Engauge-derived algorithms were already clean-room (written from descriptions).
- `core/categoryAxis.ts`, `bandedAxis.ts`, `axes/pie.ts`, `axes/spider.ts`, `logScale.ts`, the precision modules:
  original work.
- Test fixtures exported from a running WebPlotDigitizer (`engine/__tests__/fixtures/wpd/`) are data in its file
  format, kept for import compatibility (tenet 6).

## Process

1. **Specification** (`spec/`). A spec writer reads the old file and writes what it does: purpose, every public
   member's observable behavior as "given X, returns Y", the math as formulas, constants, edge cases, file-format
   field names (interoperability facts), and worked examples taken by running the old code. **No code, no
   pseudo-code, no private names, no order of steps copied from the old implementation, no comments copied.**
2. **Implementation from the spec only.** The derived files are removed from the tree first. Implementers get
   `spec/`, `interface/` (the public declarations the rest of the app calls, emitted with comments and private
   members removed) and the existing tests, and may not open the old code by any route: git history, the WPD
   source, compiled copies (`dist-ui/`, `plottracer-benchmarks/work/engine-*`) or the packages. Internal structure
   is theirs to choose.
3. **Black-box comparison.** The old and new modules, compiled side by side, are given the same inputs (the test
   suites plus randomized inputs) and must give the same outputs, except where a spec deliberately differs.
4. **Similarity measurement.** A token-fingerprint comparison (winnowing, identifiers normalized) of the new files
   against the old TypeScript and against WebPlotDigitizer's own source, with a positive control (old port against
   WebPlotDigitizer) and a negative control (unrelated files), kept as `similarity-report.md`.

**One limit, stated plainly:** a classic clean room needs implementers who never saw the original. The spec
writers and implementers here are Claude sessions, and WebPlotDigitizer's source is public, so the model has
probably seen it in training. That is why step 4 exists: a measured absence of similarity is evidence where
"written in a clean room" alone would be a claim.
