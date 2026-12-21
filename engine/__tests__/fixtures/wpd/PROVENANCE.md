# Provenance: WebPlotDigitizer project files, generated from our own data

These four files, and `core/__tests__/fixtures/real-project.json`, are written by
**WebPlotDigitizer's own serializer, run on PlotTracer's own input**. They are
produced by [`tools/make-wpd-fixtures.mjs`](../../../../tools/make-wpd-fixtures.mjs),
which fetches each WebPlotDigitizer release at run time, builds the project through
that release's own API and writes its JSON output unchanged. **No WebPlotDigitizer
file is included in this repository**: not its test files, sample images, sample
data or code.

| File | Written by | Format | What is in it |
|---|---|---|---|
| `wpd3_xy.json` | WebPlotDigitizer v3.12 | `[3, 8]` | XY axes on `samples/xy-multiseries-modulus.png`; its four series (Blend A to D, 9 points each) from `xy-multiseries-modulus.truth.json`; a distance measurement with two connections |
| `wpd3_bar.json` | WebPlotDigitizer v3.12 | `[3, 8]` | Bar axes on `samples/bar-tensile-strength.png`; six bars from `bar-tensile-strength.truth.json`, labeled with its category names (key `Label`) |
| `wpd4.json` | WebPlotDigitizer v4.0 | `[4, 0]` | Six figures, one per axes type: XY on `xy-stress-strain.png` (61 points), Bar on `bar-tensile-strength.png` (6, generated `Bar<n>` labels), Polar on `polar-diffusion-rate.png` (24), Ternary on `ternary-blend-composition.png` (6), Map on `map-collection-sites.png`'s scale bar (dataset left empty on purpose), Image on `scatter-crosslink-modulus.png`'s markers (26); Distance (map) and Angle measurements |
| `wpd4_2_with_masks.json` | WebPlotDigitizer v4.2 | `[4, 2]` | The same six figures, except that two datasets come from WPD's own detectors run on our PNGs with a painted mask: the averaging window along the `xy-stress-strain.png` curve (89 points) and the blob detector on the `scatter-crosslink-modulus.png` markers (26); Distance, Angle and Area measurements |
| `core/__tests__/fixtures/real-project.json` | WebPlotDigitizer v4.7 | `[4, 2]` | XY axes on `xy-stress-strain.png` (8 points, one with a y value override) and Bar axes on `errorbar-tensile-cure.png` with point groups Value / Upper / Lower (two bars and their caps, one bar relabeled) |

All input is PlotTracer's own: the sample figures in `samples/` and their ground
truth (`*.truth.json`), and, where a truth file records no calibration (polar,
ternary, map, errorbar), the figure geometry from `samples/generators/gen_samples.py`,
listed as constants in the script. Masks are painted from our truth along our
curve and over our markers. Calibration values are passed the way WPD's own forms
pass them, so the files keep WPD's real quirks: XY and Bar values typed in arrive
as strings (`"dy": "450"`), a Bar's unused `dx` is the integer `0`, Polar values are
parsed to numbers, and a Ternary's `isNormalOrientation` is missing because WPD
4.x assigns a method rather than calling it.

The script then reads every file back with the current WebPlotDigitizer (v5.5.1),
through its own deserializer and again after a re-save, and stops if any is refused.

## Why they are generated rather than written by hand

Our import filter has to read **someone else's** format faithfully (tenet 6:
interoperability happens at the file level). A fixture we authored to our own
liking would only prove that we agree with ourselves: it would encode our reading
of the format as if it were the format. Running the other tool's own writer keeps
that guarantee, and because the figures and values are ours, so is the content.

## Do not edit them by hand

An edited file silently stops showing what WebPlotDigitizer writes: the tests keep
passing and stop meaning anything. To change one, change the script and rerun it:

```bash
node tools/make-wpd-fixtures.mjs                 # clones the releases into a temp folder
node tools/make-wpd-fixtures.mjs --wpd-dir DIR   # or reuses clones in DIR
```

The tests assert exact counts from these files (points per dataset, mask runs and
pixels), so a regenerated file that differs will show up there.

## What you see if you run the import e2e

The tar-import e2e bundles `wpd4.json` with `samples/xy-stress-strain.png` and
opens the XY figure, which was calibrated and placed on that same figure, so its
61 points sit on the drawn curve.
