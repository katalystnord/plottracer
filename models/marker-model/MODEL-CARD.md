# Model card: PlotTracer's marker model

The file `models/marker-model/markers.onnx`, read by `crates/plottracer-models/src/markers.rs`. PlotTracer 3.3 and later.

- **What it does:** finds every marker on a figure, on its line or without one: its middle, its width, its shape (circle,
  square, triangle up, down, left or right, diamond, plus, cross, star) and its fill (full, open, or half and
  gray). Auto-extract uses it for series in one ink, to give each marker to the legend entry with the same marker. It
  runs on the user's machine; no figure leaves it.
- **Architecture and starting weights:** a small convolutional network of our own, 0.87 million weights, trained from
  nothing. It takes the figure at its own size, or shrunk to 1600 pixels where its longer side is more.
- **sha256:** `ed6669bda10b8e4fd451a2a8f759526306f808ac42102f66da8011dbb48d7e21`
- **License of these weights:** GPL-3.0, as part of PlotTracer.

## Training data

14,000 charts drawn by our own generator (`models/tools/markers/gen_markers.py`, with matplotlib), where each marker's
place, shape, fill and size are known from the drawing. No published figure was used. 34 passes, 2026-12-27.

## Measured

On 312 published line charts (CHART-Info ICPR 2022, PMC test split), which were used for measuring only. Auto-extract
reads 16 of them differently with the model; the other 296 are read as before. The figures were split in two halves
beforehand: one for choosing the limits, one for judging. The rules that use the markers were corrected afterwards on
figures of both halves (2026-12-27, late), so the second half is no longer unseen. The table counts the 16 figures.

| | true points under their own name, before | with the model | read points on no true line, before | with the model |
|---|---|---|---|---|
| half for choosing | 32 of 504 | 180 | 1696 of 9743 | 168 of 4483 |
| half for judging | 210 of 477 | 301 | 1189 of 9128 | 530 of 5950 |

On 103 published scatter plots 18 are read differently: true points under their own name went from 732 to 810 of 923, and
read points on no true point from 1741 of 2961 to 1501 of 2543. A point counts as read within 6 pixels.

`models/tools/markers` holds the generator, the training, the export and the scoring.
