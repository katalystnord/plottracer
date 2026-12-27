# Model card: PlotTracer's marker model

The file `models/marker-model/markers.onnx`, read by `crates/plottracer-models/src/markers.rs`. PlotTracer 3.3 and later.

- **What it does:** finds every marker on a figure, on its line or without one: its middle, its width, its shape (circle,
  square, triangle up, down, left or right, diamond, plus, cross, star, asterisk) and its fill (full, open, or half and
  gray). Auto-extract uses it for series in one ink, to give each marker to the legend entry with the same marker. It
  runs on the user's machine; no figure leaves it.
- **Architecture and starting weights:** a small convolutional network of our own, 0.87 million weights, trained from
  nothing. It takes the figure at its own size.
- **sha256:** `ed6669bda10b8e4fd451a2a8f759526306f808ac42102f66da8011dbb48d7e21`
- **License of these weights:** GPL-3.0, as part of PlotTracer.

## Training data

14,000 charts drawn by our own generator (`models/tools/markers/gen_markers.py`, with matplotlib), where each marker's
place, shape, fill and size are known from the drawing. No published figure was used. 34 passes, 2026-12-27.

## Measured

On 312 published line charts (CHART-Info ICPR 2022, PMC test split), which were used for measuring only. Auto-extract
reads 15 of them differently with the model. The figures were split in two halves beforehand: one for choosing the
limits, one for judging. The table counts those 15 figures; the other 297 are read as before.

| | true points under their own name, before | with the model | read points on no true line, before | with the model |
|---|---|---|---|---|
| half for choosing | 31 of 476 | 159 | 1597 of 9056 | 81 of 4275 |
| half for judging | 194 of 481 | 257 | 1189 of 10110 | 531 of 6012 |

On 58 published scatter plots, true points under their own name went from 2238 to 2293 of 3075, and read points on no
true marker from 12820 to 12591.

`models/tools/markers` holds the generator, the training, the export and the scoring.
