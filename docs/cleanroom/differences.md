# Where the rewrite deliberately differs from the old code

The spec writers found about thirty behaviors that look wrong (listed under "Possible defects" in each spec).
The rule applied (decided by Claude while carrying out the rewrite; David to review):

- **Fixed in the rewrite:** behavior that is plainly wrong and cannot be intended: a crash, a calibration that
  says yes while every reading is NaN, state that leaks from an earlier calibration into a later one, a wrong
  month name. The black-box comparison (step 3) expects the new behavior for these.
- **Kept exactly, and listed for David:** anything that is a design question, or that would change the numbers a
  saved project already gives. Changing those is a decision, not a rewrite.
- **Left open:** behavior nothing in the app reaches (out-of-range indices). The rewrite may do anything sensible
  there; the comparison skips it.

Implementers: where a spec and this file disagree, this file wins.

## Fixed

| Unit | Old behavior | New behavior |
|---|---|---|
| `core/plotData` | `serialize` throws on any non-image axes with no calibration (reachable: a circular chart recorder whose calibration was refused on load opens and then cannot be saved) | never throws; the axes keeps its calibration points even when refused (see the last row), so saving writes them back unchanged and nothing the user clicked is lost |
| `core/plotData` | version 4: a metadata array longer than `metadataKeys` creates a key named `"undefined"` | values past the last key are ignored |
| `core/connectedPoints` | `getDistance` with a negative or fractional index throws a TypeError | returns `undefined`, as `getConnectionAt` does |
| `core/dateConversion` | `mmmm`/`mmm` print the wrong month east of UTC (January as "February" in Stockholm) | the correct month in every time zone |
| `core/dateConversion` | a `.001` second fraction is dropped for some whole seconds (floating-point comparison) | the fraction is printed whenever the format asks for it |
| `core/axes/xy` | the negative-decade log flag is never cleared, so recalibrating one object from a negative to a positive log axis keeps reading negative | every `calibrate` call starts from nothing; no state survives from an earlier call |
| `core/axes/xy` | two X (or Y) reference points on the same pixel, or parallel axis lines, calibrate as true and every reading is NaN | `calibrate` returns false |
| `core/axes/polar` | the log-radius flag is never cleared (linear after log reads 1e15 where 25 is right) | every `calibrate` call starts from nothing |
| `core/axes/polar` | two points at the same pixel distance from the origin are accepted; every radius is Infinity or NaN | `calibrate` returns false |
| `core/axes/bar` | two clicks on the same pixel are accepted; every reading is NaN | `calibrate` returns false |
| `core/axes/map` | an unknown origin string is accepted and `pixelToData` returns a one-element array | `calibrate` returns false |
| `core/axes/circularChartRecorder` | `timeFormat` is never cleared, so a numeric recalibration still reports the old date format | every `calibrate` call starts from nothing |
| `core/mathFunctions` | `normalizeAngleDeg(-1e-15)` returns exactly 360, outside its [0, 360) range | always within [0, 360) |
| all axes | after `calibrate` returns false, some getters and readings show a mix of the new and old values (bar read 2487.5; `getBaselineValue` reads through it) | after a refused `calibrate`, `isCalibrated()` is false and `calibration` holds the calibration that was passed in (every class, the chart recorder included), so a project with a refused axes saves its points; readings are not specified and the comparison skips them. Every caller calibrates a fresh axes object and checks the result (checked: engine/axesTypeConfigs.ts, digImport.ts, starryImport.ts, core/plotData.ts) |
| `core/plotData` | a dataset `colorRGB` that is not an array of three numbers loads as black (a number or object), character by character (a string), or with the bad entries saved back (`[200, 0, null]`) | the dataset keeps the default color of a new dataset, `[200, 0, 0, 255]` |
| `core/plotData` | a field that must be an array but holds a string or an object is read as one: a string character by character (a WPD 3 bar label `"Bar2"` became `"B"`), an object as an empty list | a field of the wrong type counts as missing: a point's metadata is dropped, and where a missing field fails the load (`metadataKeys`, a measurement's `data`, see below) the wrong type fails it too |
| `core/plotData` | `serialize` crashes on a measurement connection that is not an array (found by step 3; the old code wrote it back) | the connection is written back exactly as read |

## Kept exactly, listed for David

| Unit | Behavior | Why it is a decision |
|---|---|---|
| `core/axes/polar` | circular readings are not folded into one turn: with theta1 = 350 degrees anticlockwise, due north reads 440 | changes the numbers existing projects export |
| `core/axes/circularChartRecorder` | the week or day period follows local daylight saving (a week across a change is 167 or 169 hours) | is the paper's clock local time? A question about the instrument, not the code |
| `core/axes/bar` | when the third point's value is exactly midway between the references, `getBaselineValue` returns 0 although 0 is not on the axis | what the baseline means is a model question |
| `core/dateConversion` | date-only formats round to the nearest day (14:37 prints as the next day); all-uppercase formats never round | changes exported dates |
| `core/dateConversion` | a typed time such as `12:30` uses today's date, so the same calibration gives a different number tomorrow | a model question (what a bare time means) |
| `core/plotData` | load checks disagree on `null`: heatmap dividers, readings and not-data regions turn it into 0; the axis stamp and data area refuse it | which rule is right is a decision; either changes what some files load as |
| `core/plotData` | some missing fields fail the whole load (`categories`, a dataset's `data`, a measurement's `data`, a version 3 series without `metadataKeys`); most damage is dropped piece by piece | a decision about damaged files |
| `core/plotData` | bar `isRotated` is not turned into true/false (a file value of 1 is written back as 1) | harmless; changing it changes saved files |
| `core/plotData` | `reset()` keeps the top colors | harmless; left for consistency of the comparison |
| `core/plotData` | duplicate tuple and group pairs in a file: the later point takes the slot | a decision about damaged files |
| `core/plotData` | version 3: a point with no metadata array in a series with keys gets `{label: undefined}` | a decision about damaged files |
| `core/plotData` | document metadata is read keyed by file or page and written keyed by object name; it does not round-trip | no caller writes it; a model question |
| `core/plotData` | an angle measurement's axes binding is never written or read; a distance is bound only to Map or Image axes | a model question |
| `core/inputParser` | date lists are not validated (`[a/b]` passes), extra brackets are absorbed, `true` reads as 1 | tightening it could refuse input people type today |
| `core/exportValues` | `valueAtPixel` ignores `ptIndex` | interface question |
| accessors | `getAllPixels`, `getSlotNames`, `getMetadataKeys`, `getAllTuples`, `getHeatmapLayer` return the stored object itself, not a copy | callers may rely on it; kept |

## Left open

- The model's state after `deserialize` returns false. Both callers (`engine/projectFile.ts`,
  `engine/wpdImport.ts`) discard it and report the failure.
- The last bit of a computed reading: values can differ by about 1e-15 relative (the order of floating-point
  operations is the implementer's own).
- A WPD 3 `angleMeasurementData` that is not an array: both versions load something meaningless.
- `Dataset.insertPixel` with a negative index; `swapTupleSlots` or `addEmptyTupleAt` past the end. No caller does
  this.
- Years 275760 and -271821 in date parsing: may return null.
- `fitEllipse` on a circle or an axis-aligned ellipse: either sign of the returned axis vectors.
- The order of `Blob.members` (`algorithms/blobDetect`): ascending pixel index is allowed; the comparison treats
  it as a set, and the engine's marker and bar tests must still pass.

## Kept exactly although odd (parity matters more than taste here)

- `taninverse`: +0 with negative x gives 0, -0 gives pi (a polar test depends on it).
- `nearestNeighbourOrder`: ties are broken exactly as the spec describes, not by lowest index.
