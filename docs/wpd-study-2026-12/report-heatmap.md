# Heatmaps: upstream WebPlotDigitizer vs PlotTracer

Study date 2026-12-19. WPD clone HEAD `4871123d` (2026-12-19). PlotTracer branch `v2.9`, HEAD `ddd1377`.
WPD code was read only, never run. Nothing in the PlotTracer repo was modified.

## 0. Timeline (verified)

| When | Side | What | Source |
|---|---|---|---|
| 2015-03-09 | WPD | Issue #41 asks for heatmap values via a color key fit; Ankit replies he had already written experimental code "that used the color key in a heatmap to get values (and the error associated with each point)" | `gh api .../issues/41` |
| 2018-02-24 to 03-03 | WPD | `research/extract_heatmaps.ipynb`: legend box, **two calibration clicks with values that are not the legend's ends**, legend extent found by intensity jumps beyond them, linear value along the line, nearest-RGB lookup, "calculate error" | commits `738b57e1`, `7f4b9e4b`, `2400d9dc`; removed 2024-02-13 (`af71c17c`) |
| 2021-05-14 | WPD | Issue #257: colormap extraction; discussion of discrete vs continuous bars and bar borders | issue thread |
| 2022-04-10 | WPD | Issue #281 proposes: 2 points on x, 2 on y, **2 points on the color bar**, a color tolerance giving NaN when off the bar, "no color used twice", log axes | issue body |
| 2026-07-21 | PT | Repository public | `gh api repos/katalystnord/plottracer` |
| 2026-08-11 | PT | `colorBar.ts`, `colorScale.ts`, `heatmapRead.ts`, `heatmapGrid.ts`, `gridDetect.ts`, matrix export committed and pushed (GitHub committer dates 15:36Z to 16:30Z) | `git log`, `gh api .../commits?path=` |
| 2026-08-17 | PT | **v2.2.0 released** (heatmaps public in a release) | GitHub release `published_at` |
| 2026-08-20 | PT | Key reading reduced to a one-number axis lookup (`lookupColor`), band/rivals dropped from the record; key measures its own cross-band noise | `7c3417b`; released in v2.3.0 on 2026-08-29 |
| 2026-12-09 onward | WPD | Burst of Claude Code driven development (158 commits on 12-16 alone); `CLAUDE.md` and `.agents/skills/digitize` added | `git log` |
| 2026-12-12 | WPD | Ankit closes #257 and #281 as duplicates of #41 | issue threads |
| 2026-12-16 18:33Z | WPD | PR #410 "Heatmaps" opened and merged 4 minutes later (single commit `c7b8d3ab`, "Co-Authored-By: Claude Opus 5.5") | `gh api .../pulls/410` |
| 2026-12-19 20:26Z | WPD | PR #474 merged: color bar and its labeled ticks found automatically (`6e5eeb8f`) | `gh api .../pulls/474` |

Neither PR has a single review comment or issue comment. Both PR bodies end with "Generated with Claude Code" and a private claude.ai session link, so the agent's sources cannot be inspected.

PlotTracer's heatmap work was public about four months before WPD's PR #410.

## A. Feature comparison

WPD files: `javascript/core/heatmapFinder.js` (HF), `javascript/core/curve_detection/heatmap.js` (HA), `javascript/services/dataExport.js` (DE), `javascript/controllers/autoDetectionHeatmap.js`, `tests/heatmap_tests.js`.
PlotTracer files: `algorithms/colorBar.ts` (CB), `algorithms/colorScale.ts` (CS), `algorithms/heatmapRead.ts` (HR), `core/heatmapGrid.ts` (HG), `algorithms/gridDetect.ts` (GD), `engine/heatmapRun.ts` (RUN), `engine/csvExport.ts` (CSV), `engine/heatmapRefusals.ts`.

| Dimension | WPD (#410, #474) | PlotTracer (v2.2 to v2.8) | Ahead |
|---|---|---|---|
| Record: edges vs centers | One point per cell **at its center** with metadata `value`, `row`, `col` (HA:177-184). No edges stored anywhere. | Each cell carries `xMin,xMax,yMin,yMax`, centers (pixel midpoint mapped back, correct on log axes) and value (HR:95-147); export writes n+1 edge vectors (CSV:813-860). Reverse-tested: regenerated hardest figure with max difference 0.0. | **PT** |
| Equal vs unequal cells | Grid is forced to an **even lattice** by `wpd.vision.ransac1D` (HF:439-476); or fixed `cell` px. Unequal cells cannot be represented (read from code, not run). | Every divider stored individually, adjustable, add/remove (HG:1-40, 141-190); bundled unequal-cell sample (`samples/heatmap-weld-temperature.png`). | **PT** |
| Grid detection | Per-position median color change across all rows; peaks above median+1.5; parabola sub-pixel; two sides of a gap merged to its middle; RANSAC even spacing (HF:397-476). Region found automatically from where the bar's colors are (HF:300-368). | Per-position color change across the full plot box; double edges of a drawn rule merged to their center; a declared count is a check, never a target; proposes, user adjusts; one axis failing keeps the other (GD:1-30, RUN:1450-1575). Region is the user's three-click frame. | WPD on automation; PT on unequal grids and honesty about misses |
| Color key: how found | Manual: two clicks on labeled ticks (on the bar or beside it), values typed; the bar's middle found across, then **followed past the ticks to its ends** (HF:69-228). #474: bar found by itself (long thin non-paper piece, 2.5:1, alike across, changing along; split diverging pieces joined), ticks found as thin runs beside it, labels located with `wpd.textDetection` (HF:572-919). User still types the two values (heatmap code does not call `wpd.labelReader` at HEAD). | Manual: key dragged **corner to corner** (measures thickness, insets frame) (CB:400-438), then two tick clicks with values; strip and ticks are separate measurements (CS:11-21). No automatic key finding yet (planned for v2.9, `docs/v2.9-groundwork.md`). | **WPD** (automation) |
| Color key: calibration | Linear or log between the two ticks (HF:191-198). | Linear or log through the shared axis log rule (`core/axes/logScale.ts`), the key is "a third axis" (CS:1-30); calibrated extent shown at both ends of the key (v2.2.0 notes). | Tie on math; PT on showing the extent |
| Color space | OKLab x100, distances "read like dE" (HF:30-33). | RGB Euclidean, argued deliberately: matching a pixel against the same rendering, errors live in RGB (CB:50-55). | Open question (see C) |
| Inversion | Nearest point on the piecewise-linear LUT curve, sub-sample (HF:233-295); returns `dist`. | Lookup with a set RGB tolerance informed by the key's measured cross-band noise and the cell's own spread; middle of the matched run (CB:752-800). | Different; both sound |
| Plateaus / flat steps | "A run of samples as near as the best (a flat step): its middle" (HF:258-274), motivated by **discrete** bars. | "A colour occupies a stretch of the key... the reading is its middle" (CB:664; `lookupColor` doc), motivated by 256-entry LUT repeats on **continuous** keys (measured 0.6 to 0.8 degree bias on jet). | Parallel |
| Discrete keys | Supported; reads the **step's middle** as the value (PR #410 table: "0% (step middle)"). | **Refused by name**: a banded key identifies a range, not a value (CB:156-176, `heatmapRefusals.ts:36`). Tenet 9. | Opposite designs, deliberate |
| Repeating / cyclic colormaps | Bar-level check: any two LUT samples more than 15% of span apart within dE 3 gives `ambiguous: [lo, hi]`, a status warning; values are still reported (HF:208-219). | Per-cell: a color found in two separate places on the key is **unread (null)**, never a guess (CB:785-790; earlier v2.2 reported "rivals"). Fixture `key-cyclic.png`. | PT stricter; WPD warns up front |
| Cell value sampling | Median OKLab color of the middle half (a quarter in from each side) (HF:534-555); cells with `dist > 10` dropped. | Inset 0.2 of the cell, capped samples, medoid color, plus **uniformity** (fraction of the cell matching) recorded per cell (HR:65-92, 140-147, 282). | PT (evidence recorded) |
| Gaps, printed numbers, hatching | Gaps merged in grid detection; numbers inside cells survive because the median across rows ignores them; center sample median (PR #410). Hatching not mentioned. | Uniformity exposes numbers, asterisks, hatching; user can type over a cell (v2.2.0 notes). | PT |
| Category vs value axes | XY, Image or Map axes only (HA:202); row/col indices; no category names. | Each of X and Y independently category or value, all four combinations, labels into export (v2.2.0 notes, `heatmapSampleTruth.test.ts`). | **PT** |
| Editability of a cell value | No heatmap-specific edit. WPD's generic value override exists (`manualDetection.js:344`, stored as an override); not checked whether it exposes the `value` metadata. | Typed value stored as a **position on the key** and moves with recalibration (RUN:952-1037). | **PT** |
| Export | Long form (X, Y, Value, Row, Col) plus a "<dataset> matrix" table, corner header `Y \ X`, row/column headers are **mean center** coordinates (DE:68-112). | Long form with bounds, centers, value, uniformity; matrix section with corner `y \ x` and center or label headers; separate n+1 edge vectors section; JSON (CSV:758-860, 1290+). | PT (edges, labels) |
| Persistence | `autoDetectionData.algorithm = {algoType:'HeatmapAlgo', cell, colorBar:{p1,p2,v1,v2,log}}`, the bar re-read from the image on load (HA:108-125); points with metadata arrays. | Key geometry and ticks stored, re-sampled on load; cell readings stored as key positions; grid parametric (CS:45-52, HG:30-36). | Parallel |
| Automation level | High: Find bar + ticks, region, grid, Run; agent CLI (`scripts/digitize`) runs it headless. | Manual frame and key; grid detection is an assist. | **WPD** |
| Accuracy evidence | Synthetic only: 30 charts per colormap (viridis, jet, RdBu, discrete), median 0.07 to 0.09% of range, max 0.80% (PR #410); 4 regression cases with bar found, error 0.003 to 0.007 (PR #474). Ticks exact in tests. | Three bundled figures with committed truth (value x value unequal, category x category with rules and log key, mixed), within 0.4% (v2.2.0 notes); real PNG and q35 JPEG fixtures (`heatmapReadRealPng.test.ts`: all 20 JPEG cells within 1.34% of span); reverse regeneration test. | Both synthetic-heavy; WPD has larger sweeps, PT has JPEG, log key and unequal cells |

## B. Inspiration / copying evidence

### Mechanical check

Script: `/tmp/claude-1000/s/678249132677/scratchpad/wpd-study/heatmap/compare.py`, output `.../heatmap/compare-out.txt`. Compared WPD's six heatmap files against twelve PlotTracer heatmap files after normalizing colour/color and centre/center.

- Shared camelCase identifiers (14): `addPoint alongX colorBar findIndex forEach isFinite onClick parseFloat pixelAt pixelToData plotData toBeLessThan toEqual toPrecision`. All are JS built-ins, WPD's own long-standing API (`pixelToData`, `plotData`, `addPoint` come from WPD itself and were in our port), or generic (`colorBar`, `pixelAt`, `alongX`).
- Shared comment 6-grams: **0**. 5-grams: 1 ("cell boundaries along one axis"). 4-grams: 18, all generic English ("in the middle of", "a third of the", "with fewer than two").
- PlotTracer's distinctive vocabulary is absent from WPD's heatmap code: plateau (ours 28, WPD 0), medoid (9/0), uniformity (16/0), rival (13/0), clipped (4/0), "colour key" (33/0), inset (23/0), noise floor (3/0), shading (1/0), centre (40/0). WPD's own vocabulary (paper 30, lut, follow, outline, ambiguous 13) is rare in ours.
- No shared test data: WPD generates synthetic viridis/RdBu/jet/hsv charts in JS; we use Python generated PNGs (weld, assay, timecourse, key-cyclic). Only the choice of `hsv` as the cyclic test map overlaps, and hsv is the textbook cyclic map.

No grade A evidence.

### Items, graded

| # | Item | PT date / citation | WPD date / citation | Earlier WPD trace or independent origin | Grade |
|---|---|---|---|---|---|
| 1 | Two labeled ticks on the bar give the scale, and the ticks are not the bar's ends (bar followed past them) | 2026-08-11, CS:11-21 | 2026-12-16, HF:61-68, PR #410 | **2018 research notebook** does exactly this (calibration px at y 216 and 80 inside a legend box 32..254, extent found by intensity jumps); issue #281 (2022) "2 points on the color bar" | D |
| 2 | Return an off-curve distance with each reading / tolerance for off-key colors | 2026-08-11 CB:13-20 (since reduced to in/out tolerance) | HF:230-232 `dist`; `dist > 10` dropped | Ankit 2015 ("the error associated with each point"); 2018 notebook "calculate error"; issue #281 tolerance giving NaN | D |
| 3 | Repeating / cyclic colormap detected and flagged | 2026-08-11 CB:24-30 ("rivals"), now null per cell | HF:208-219 bar-level `ambiguous` | Issue #281 "a color bar (with no color used twice)"; cyclic-map ambiguity is common knowledge. Different mechanism (bar-wide warning vs per-cell refusal) | D |
| 4 | Middle of a flat run on the key is the reading | 2026-08-11 CB:664 | HF:258-274 | No earlier WPD trace (2018 used plain argmin). But WPD's motivation is discrete-bar steps, which we refuse; the step middle is the natural reading for a discrete band | D (weak C at most) |
| 5 | Log color key | 2026-08-11 CS:56-58 | HF:72, 191-198 | Log color scales are standard (matplotlib LogNorm); #281 mentions log axes | D |
| 6 | Grid from per-position color change across the figure, double edges of a rule merged to their middle | 2026-08-11 GD:11-21 | HF:397-436 | Projection profiles are textbook table/grid detection; literature (Bajic and Job 2022, cell borders). WPD adds RANSAC even spacing, which we deliberately reject | D |
| 7 | Cell sampled away from its borders (inset) with a robust color statistic | 2026-08-11 HR:65-76 (inset 0.2, medoid) | HF:534-555 (quarter in, median) | Generic | D |
| 8 | Long form plus derived matrix export | 2026-08-11 CSV:740-790 | 2026-12-16 DE:68-112 | Obvious convention for heatmap data (matplotlib/plotly arrays vs tidy) | D |
| 9 | Matrix corner header written as `y \ x` | 2026-08-11 CSV:778 (`'y \\ x'`) | 2026-12-16 DE:108 (`fields[1] + ' \\ ' + fields[0]`) | No earlier use of `' \\ '` anywhere in WPD history. The row\column corner is a known cross-tab convention, and both codebases are written by Claude models (see note), a strong common cause | C (weak) |
| 10 | Store the key's geometry and re-derive colors from the image on load | 2026-08-11 CS:45-52 | HA:108-125 | WPD's `ExtractionAlgo` architecture has always saved parameters, not results | D |

**Common-cause note.** PlotTracer is developed with Claude Code (Opus); WPD's #410 and #474 were generated with Claude Code (Opus 5.5, per commit trailers). Same-family models converge on conventions and phrasings without any copying, which lowers the evidential weight of every C item, especially small formatting choices like item 9.

**What would have pointed at us and is absent.** None of our load-bearing ideas appear: edges instead of centers, unequal cells, the four category/value axis cases, uniformity, edit-through-the-key, refusing discrete keys, corner-to-corner key drag, the measured cross-band noise, the reverse regeneration test, the `shading='flat'` argument. WPD in several places made the opposite choice (centers only, even lattice, discrete bars read as step middles, OKLab instead of RGB, values reported for ambiguous bars with a warning).

### Verdict on B

No evidence that WPD copied PlotTracer heatmap code or took design from it. No verbatim or near-verbatim material, no shared distinctive identifiers or phrasing, no shared test data. Every substantive shared idea has an earlier WPD trace (2015 issue, 2018 research notebook, 2022 issue #281) or is standard technique. The one unexplained token-level parallel (the `y \ x` matrix corner) is weak and has a plausible common cause. The architecture differs in exactly the places where our design is most distinctive. WPD gives no attribution, and on this evidence none is owed.

## C. What we could learn or should check

### Ideas worth evaluating for the v2.9 automatic heatmap (not a design)

1. **Finding the key** (HF:572-919, PR #474): a non-paper connected piece at least 2.5:1, uniform across and changing along; diverging bars whose white middle splits them joined back. Then tick marks as thin runs beside the bar (past an outline or a gap up to 3 px) with sub-pixel middles, and labels located beside ticks, falling back to label middles when there are no tick marks (plotly style). Their regression: 4 cases incl. diverging without outline and labels-only, all cells found.
2. **Following the bar to its ends from interior ticks** with an outline test (a jump much larger than the bar's typical step followed by paper) (HF:137-178). We ask for corners instead; for automation we need an equivalent end finder.
3. **Region from the key's colors** (HF:300-368): pixels whose color is on the key and not paper, rows/columns above a third of the busiest. A cheap proposal for the plot frame when cells fill the frame.
4. **Median-of-rows boundary score** so text inside cells does not create boundaries (HF:401-411). Compare with our full-height scan; without their RANSAC step, since that breaks unequal cells.
5. **OKLab vs RGB**: measure, do not assume. Our RGB argument is reasoned; WPD reports 0.07 to 0.09% median on synthetic charts in OKLab. A side by side on our JPEG fixtures would settle it.
6. **Bar-level ambiguity warning before reading** (HF:208-219): we already refuse per cell; showing the ambiguous value range on the key up front might be a cheap UX addition.
7. **Agent path**: their digitize CLI stops and prints the two ticks with label boxes when values are missing, so an agent knows which labels to read (PR #474). Relevant to our MCP server.
8. **Fixed cell size for rasters without a grid** (spectrograms): their `cell` px option. Our virtual lattice already covers it; worth checking the workflow is as short.

### WPD project files: what our import would need to read faithfully

Verified in `engine/wpdImport.ts` and `core/plotData.ts`:

- A WPD heatmap lives on `XYAxes`, `ImageAxes` or `MapAxes`. We map `XYAxes` and `MapAxes` to `xy`/`map` (`wpdImport.ts:64-71`) and refuse `ImageAxes` (`wpdImport.ts:176-180`). So a WPD heatmap opens today as **a scatter of cell centers**, not as a heatmap.
- The points' metadata arrays are mapped to keys `value`, `row`, `col` by our v4 deserializer (`core/plotData.ts:1009-1013`). Not checked whether our XY figure shows or exports that metadata.
- `dataset.autoDetectionData` is kept as an **opaque blob** (`core/plotData.ts:1069-1071`, header 10-19). For a heatmap it holds `algorithm: {algoType: 'HeatmapAlgo', cell: 'auto' | px, colorBar: {p1:{x,y}, p2:{x,y}, v1, v2, log}}` plus the usual `mask` (RLE), `colorDistance` etc. (HA:108-125, `javascript/core/autoDetection.js:48-70`).
- A faithful import into our heatmap model would need: (a) the key from `p1`, `p2`, `v1`, `v2`, `log`. These are **ticks only**; WPD derives the bar's ends by following the image, so the strip corners must be measured on import (or the end-following idea above adopted), never assumed equal to the ticks; (b) the grid from `row`/`col` and the centers. Edges are not in the file; for WPD's even lattice they are recoverable as midpoints between adjacent centers plus the outer half-step, which is exact only because WPD's grid is always even (an import note should say the edges were reconstructed); (c) values as positions on the key, so they follow our key; (d) the `cell` px mode (no grid) maps to our virtual lattice; (e) `ImageAxes` heatmaps remain unopenable until image axes are supported.
- Import fixtures to add: a WPD `.tar` with a heatmap dataset, one with `log: true`, one with a fixed `cell`, and one from MapAxes.
