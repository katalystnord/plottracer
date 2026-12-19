# WebPlotDigitizer since 2026-07-01: everything outside heatmaps, radar/pie, error bars/box plots and agents, plus a whole-repo similarity scan

Scope: upstream WPD (automeris-io/WebPlotDigitizer, clone at
`/tmp/claude-1000/s/678249132677/scratchpad/wpd-study/WebPlotDigitizer`, HEAD 4871123d, 2026-12-19) against
PlotTracer (`/home/david/store/code/katalystnord/plottracer`, branch v2.9, public at github.com/katalystnord/plottracer
since 2026-07-21T15:39Z). WPD code was read, never run. All scripts and raw outputs are in
`/tmp/claude-1000/s/678249132677/scratchpad/wpd-study/scan/` (`scan.py`, `pairs.py`, `docscan.py`, `out_new/report.json`,
`merged.json` and `pr_bodies.txt` with all 126 merged PR bodies).

Note on the working tree: while this study ran, two PlotTracer commits landed today that address findings below
(819cd7c, the circular chart recorder pen side; 7d05119, opening `.tar.gz` WPD projects), and staged, uncommitted work
in `engine/wpdImport.ts`, `core/plotData.ts` and `engine/__tests__/wpdNewAxesTypes.test.ts` handles RadarAxes and axis
breaks. I did not touch any of it.

---

## 0. The shape of WPD's year (verified from git and the GitHub API)

- 2026-01 and 2026-02: one commit each. 2026-06-14 to 06-18: 15 commits (tests, refactor) on PR #347's branch.
- 2026-07-26/27: 7 commits on the same public PR branch (scroll-to-zoom, translations, MATLAB/Excel/Python export,
  gzip `.tar.gz` projects). Not on master until 2026-12-09.
- **2026-07-28 to 2026-12-08: zero commits on any branch.** David's "almost dead for months" is accurate.
- 2026-12-09: v5.4 merged. 2026-12-11: "remove AI Assist and login redirect" (the hosted AI feature is gone).
- **2026-12-12 to 2026-12-19: about 120 PRs merged**, nearly all by the maintainer, each merged minutes after it was
  opened, and the bodies end "Generated with Claude Code" with claude.ai session links (e.g. #351, #428, #465). #372
  says the digitize skill "has only been tested with Claude Opus 5.5".
- The PRs cite item codes from documents that are **not in the repo**: "the approved proposals" / "research proposals"
  (A0 to A12b, CT1 to CT14, U1 to U22, T1 to T11, E1 to E5, I5, X3, X5, N3a to e), "the maintainability review" (B1 to
  B7, D1 to D7, U1 to U11, A1 to A10), "the performance review" (S1 to S4, M1 to M6, C1 to C8, R1 to R3), "the
  annotations review" (K6, C2...), "research/02 section 2.3" (#383). `git grep` over every revision finds the codes
  only in test comments, never their definitions. They also cite a private evaluation set: "APD's tools/wpd-baseline",
  "APD-Bench", "the APD evaluation set", "in the eval set, agents separated them by hand in 32 of 93 charts" (#398),
  "46 of 93 eval charts were black and white" (#400). No public automeris-io repo named APD exists (checked the org).

That last point matters for the inspiration question: WPD's roadmap visibly comes from their own agent evaluation on
their own 93 charts, with failure counts quoted per feature.

## 1. Timeline by theme, with PlotTracer's matching work

Dates: WPD = PR merge date (UTC). PlotTracer = first commit / public release (GitHub release `published_at`).

| Theme | WPD (PR, merged) | PlotTracer (committed / public) | First |
|---|---|---|---|
| Points and calibration follow crop/rotate/flip | #374, 12-16 (non-destructive edit list, perspective, tilt measured by projection profiles) | `engine/imageEdit.ts` in the first public commit b535beb, 07-21; Auto-straighten from axis calibration points | PT, by 5 months |
| Image cleanup (flatten, denoise, Otsu/Sauvola, k-means, remove color) | #378, 12-16 | none | WPD |
| Tick and frame line detection, log detection from minor ticks | #372 `lines` 12-13; #393 `axes` 12-16 (agent CLI only) | Automatic axis detection, v2.7 (commits from 10-31, public 11-09), detector + OCR on pictures, PDF text on drawn figures | PT in the app; WPD's is CLI first |
| Reading tick labels into calibration values | #479, 12-19: `wpd.labelReader`, 411 glyph templates from 26 fonts, no OCR library; robust fit over label pairs, misreads "fixed" or "flagged"; XY sidebar can fill values | v2.4 (09-01) OCR of category names; v2.7 (11-09) picture axes from label positions (`engine/pictureAxes.ts`, `engine/labelCalibration.ts`, PaddleOCR + RF-DETR detector), "two ticks per axis is enough, infer the rest of the sequence" | PT, by 3.5 months (category names) and 6 weeks (numeric axes) |
| Right-hand Y axis | #411 Secondary Y 12-16 (app); #483 draft finds it 12-19 | none: `docs/v2.7-figure-type.md:191` lists "second Y axis on the right is not read" | WPD |
| Broken axes | #413 12-16; #484 12-19 | none (staged work refuses WPD files with `breaks`) | WPD |
| Multi-panel figures | #414 12-16 (panels found, one axes per panel); #475, #478 (figures on a page, skill only) | none (Capture figure is a manual frame) | WPD |
| Plot area restricting extraction | #390 12-16 "Plot Area" mask button from frame detection | "The data area" 11-02, public 11-09 (v2.7), placed on the detected plot frame | PT, by 6 weeks |
| Legend and text detection, left out of extraction | #391 12-16 (rule-based glyph/swatch detection, "Legend/Text" mask) | Mask an area 09-12 (v2.5, 09-13); Auto detect legend v2.7 (11-09, detector based); legend entry names series | PT |
| Series colors from the image | #385 12-16 (CIELAB mode seeking, anti-alias folding, per-color distance; eyedropper averages around the click) | v1.4 (07-27) "the pipette is a pipette"; v2.6 (10-10) pipette takes the line's own ink, not the pale edge; v2.7 "no legend needed: the inks in the data area" | PT for the pipette fix; WPD's palette with per-color distance is more developed |
| Algorithm chosen for a color | #397 12-16: stroke class -> suggested algorithm and parameters, Apply button | v2.7 (11-02 commit, 11-09 public) Auto-extract all series: each legend entry read with the tool that suits it | PT for auto choice; WPD's measured parameters (stroke width, marker size) are a different, useful idea |
| Same-color curves that cross, one dataset each | #398 12-16 greedy tracker; #415 12-16 tracker v2 (joint assignment, BIC line/quadratic pairing) | Find lines, v2.6 (10-09 commits, public 10-10): crossings, touching, labels cutting lines; bridged/shared points marked | PT, by 2 months |
| Swap two curves after a crossing | #399 12-16 (X key in Adjust Point) | Cut / Join with / Move N selected to, v2.6 (10-10) | PT (different gestures) |
| Guided trace (livewire) | #400 12-16 (Dijkstra over color coverage), #419 12-17 | Follow guide points (spline between clicks, fill marked derived), since 07-21 | Different features; WPD's livewire is new |
| Snap to feature on click | #404 12-16 (marker centre, line foot, crossings, bar edge/corner, sub-pixel; calibration and Add Point) | Measure snap-to-point (v1.1, 07-23); bar start snaps to a placed point | WPD for image-feature snapping |
| Separate same-ink series by marker shape | #482 12-19 | v2.7 (11-05 commit, 11-09 public) "Series told apart by their markers" | PT, by 6 weeks |
| Separate same-ink series by dash pattern | #486 12-19 | v2.7 (11-05 to 11-08, public 11-09) "Series told apart by their line style"; dotted lines read 96 to 100% | PT, by 6 weeks |
| Markers that overlap / sit on their line | #402 12-16 Marker Finder (greedy "explain away" of templates) | `algorithms/markerFit.ts` 11-05 (greedy fit of merged markers), `algorithms/blobDetect.ts` `markerCentres` 11-04 (opening strips error bars) | PT, by 6 weeks |
| Keep hand-placed points when an algorithm reruns | #396 12-16 (`manual` flag on points) | "A reading you placed by hand is never overwritten" (spider, 07-27); v2.6 "Find lines again keeps any line you renamed"; v2.7 manual/auto mix | PT |
| Post-run quality report, located problems, click to go there | #394 12-16 ink check (render and compare), #395 note, #420 12-17 one line per problem with Show and a fix | "Places to check" v2.6 (10-10), "every problem is said once" v2.7 | PT for the located list; WPD's render-and-compare measure is new |
| Bars: baseline runs, sub-pixel ends, histograms | #387 12-16 | v2.0 (08-03) auto-extract by color proposes boxes | PT for colour-based bar proposals; WPD's sub-pixel end estimate is more refined |
| Grouped and stacked bars, categories, base/segment | #388 12-16 (comma-separated category names typed at calibration, labels by category slot, `Base`/`Segment` columns) | v2.0 (08-03): bars as intervals, stacked segment as its own span, names from the bar they sit under not click order; v2.5 (09-13) Stacked bar chart type | PT, by 4.5 months |
| Outline and hatched bars | #389 12-16 (value at the middle of the top stroke) | v2.4 (09-01) "A hatched bar is one bar again", "measured to the outside of its own outline" | PT, by 3.5 months (note the different measurement convention) |
| Area charts (incl. stacked, translucent) | #409 12-16 | none | WPD |
| Grid removal | #467, #468, #469 12-18; #470 12-19: finds the grid itself, repairs crossings, "Ignore grid lines" in extraction | color wipe only (`algorithms/gridRemoval.ts`, ported from engauge-algos, 07-21); heatmap grid detection v2.2 | WPD |
| Polar grid detection | #480 12-19 (centre vote, ring and spoke fit) | v2.5 (09-13) tilted/squashed polar calibration; no grid detection | WPD for auto detection |
| Vector PDF figures read exactly | #476 12-19 (agent CLI only; "the app renders PDF pages as images") | v2.7 (10-15 commits, public 11-09) in the app: Find lines, markers, bars, axis labels from the drawing | PT, by 5 weeks, and in the app |
| Calibration math bugs | #351 12-12 (date rollover #205, log zero/mixed sign #197, X step on log #317); #466 12-18 circular chart recorder clockwise | PT fixed date rollover 07-22/23 (v1.0.1), log guards 07-31; CCR pen side fixed today (819cd7c) | PT first on date and log; WPD first on CCR |
| Project format | v5.4 gzip `.tar.gz` (07-27 commit, master 12-09); #436 migration chain 12-16; #374 `misc.imageEdits`; #459 original image bytes 12-17; new types RadarAxes, PieAxes; `breaks`, `secondaryOf`, point flags `manual`/`interpolated` | Own zip format; WPD `.tar` import since 07-28; `.tar.gz` import today (7d05119) | see section 5 |
| Desktop app | #367 12-12 Electron 45, sandboxed renderer, single instance | Electron app with OS sandbox and CSP since 07-22 | PT |
| Tests | #368 12-12 Playwright e2e and CI; #384 regression suite of synthetic charts; #431 more cases | vitest + Playwright e2e from v1.0; accuracy page; samples with committed truth | PT |
| Security | #461, #462 12-18 (HTML escaping, SVG import sandbox, CSV formula guard) | React escapes by default; CSV formula guard `engine/tableFormats.ts:75` since 07-31 | PT for the CSV guard |
| Outside digitizing | #375 to #382 12-15/16: annotations, canvases, drawing tools, ImageJ-style analysis, smart objects, chart objects, vector PDF writer, poster templates; then #421 12-17 removed about 6,400 lines of it (brackets, insets, charts, PDF writer, Analyze row) | none, by choice | n/a |

On David's question about WPD's workflow and UI: there is UI work (icon-based image-edit panel, measurement sidebar,
toolbar toggles, quality note and suggestion lines, Remove Grid sidebar, panel-by-panel calibration, paste image,
crisper points), but the workflow skeleton is unchanged: axes popup, calibration sidebar, Automatic Extraction sidebar
with an algorithm menu, plus new buttons on it (Plot Area, Legend/Text, Separate Curves, Separate by Style/Shape,
Ignore grid lines). Much of the new automation is explicitly agent-CLI only: #476 vectors, #478 figures on a page,
#481 inline series labels, the `draft` command. PlotTracer v2.7 made the opposite choice (automation inside the cards,
mixing freely with manual work).

## 2. Feature comparison where both have work

**Label reading.** WPD #479: template matching of glyphs (12x12 grids, 411 templates, 42 KB), no OCR dependency, runs
anywhere, linear/log fit with misread repair; app use is limited to filling XY sidebar values. PlotTracer: RF-DETR
detector + PaddleOCR on pictures, exact PDF text on drawn figures, measured 76.6% axes right / 2.1% wrong on CHART-Info
PMC splits 4+5 (`engine/pictureAxes.ts` header). WPD publishes no accuracy on real figures for its reader ("tried on 8
real figures from the APD evaluation set", #393). PlotTracer ahead on measured accuracy and integration; WPD ahead on
footprint (no model).

**Same-ink series.** WPD: figure-first. `lineStyles.js` names patterns (solid, dashed, long-dash, dash-dot, dotted)
by chaining dashes; `markerShapes.js` clusters markers into named shapes (circle, hollow square, triangle-up...),
then `matchLegend`. PlotTracer: legend-first. `algorithms/lineStyle.ts` measures period and duty along the path the
same way on the legend sample and the found line ("what survives drawing"); `engine/markerSeries.ts` assigns each
marker to the most similar legend marker and reports doubt counts. WPD works without a legend (names datasets
"dataset dotted"); ours ties the series to the legend's names and reports doubt. Different designs, zero code overlap.

**Crossing curves.** WPD's tracker is column-wise prediction with joint assignment and a BIC-chosen line/quadratic
pairing at merged stretches; flags crossing points `interpolated`, drawn hollow, not exported ("not point metadata,
so no new column appears", #396). PlotTracer's Find lines (ported from measured research, v2.6) marks `bridged` and
`shared` points in the export's `Point` column and lists doubts in Places to check. PlotTracer's record is more
honest (Tenet 9); WPD's tracker has published synthetic error tables (#415) that would be a useful benchmark.

**Quality report.** WPD's ink check renders the points back over the color's ink and measures what is unexplained:
an objective, cheap self-check. PlotTracer's Places to check comes from the extraction's own doubts. WPD's
render-and-compare is worth evaluating as an additional, independent check (section 5).

**Bars.** WPD reads an outline bar's value at the middle of the top stroke; PlotTracer v2.4 measures "to the outside
of its own outline". These are different conventions for the same figure; worth a deliberate look, not a copy.
WPD's category names are typed comma-separated at calibration; PlotTracer reads them (v2.4) and keeps one canonical
list (v2.0).

**Image edits.** Both move points with geometric edits. WPD adds perspective correction, tilt measured from the
image, resampling choices and a cleanup suite, all stored as a replayable list. PlotTracer has rotate/flip/crop/
straighten and auto-straighten from calibration.

## 3. Mechanical code-similarity scan

Method (`scan.py`): our TS/TSX/CJS (core, algorithms, engine, ui/src, ui, tools, scripts; 716 files, tests
included) against WPD JS at 10b93820 (master on 2026-07-01 and still on 07-21; 101 files, 22,032 lines) and at
HEAD (282 files, 91,413 lines). Comments and strings split out; TS type words removed. Measures: identifier-sequence
n-grams (8, 12), full token 10-grams, new shared identifiers, comment word 6- and 8-grams, 4+ word string literals.
"New-only" means present in ours and WPD HEAD but absent from WPD 07-01.

| Measure | Shared ours/WPD HEAD | Also in WPD 07-01 (ported) | New-only |
|---|---|---|---|
| identifier 8-grams | 1,703 | 1,047 | 656 |
| identifier 12-grams | 930 | 720 | 210 |
| token 10-grams (4+ identifiers) | 5,971 | 2,094 | 3,877 |
| comment 6-grams | 35 | 8 | 27 |
| comment 8-grams | 6 | 5 | 1 |
| string literals (4+ words) | 30 | 24 | 6 |

What the new-only matches are:
- **Identifier 8-grams:** of 656, only 32 contain three or more distinctive identifiers; all 32 are WPD's own API
  used the same way in tests on both sides (`plotData addAxes ... JSON parse JSON stringify plotData serialize`,
  `addPoint calib addPoint`), WPD's own date fix (below), and `taninverse pyi this yChart` from the circular chart
  recorder we ported. The rest are loop idioms (`for let y y h y for let x x w x`).
- **Identifier 12-grams:** the top pair (33 grams) is `algorithms/findLines/raster.ts` vs `javascript/core/vision.js`:
  the Felzenszwalb and Huttenlocher 1-D distance transform, whose variable names (f, v, z, q, k, s) come from the
  paper, written independently from it on both sides (ours 10-10, theirs 12-15). Next is union-find. Textbook.
- **Token 10-grams:** dominated by Playwright boilerplate (`await page . locator ( STR ) . click (`).
- **Strings:** `data image png base64`, a PDF writer's `type catalog pages 2 0 r`, `rgba 255 255 255 0.9`.
- **Shared new identifiers:** 214, all generic (`clientX`, `devicePixelRatio`, `getOperatorList`,
  `DecompressionStream`...). None of our coined names (`paperColour`, `markerCentres`, `inkTest`, `splitBlob`,
  `assignStyles`, `PlacesToCheck`...) appears in WPD.

Targeted pairs (`pairs.py`, identifier 6-gram containment, % of our file's grams found in WPD's file):

| Ours | WPD | 6-gram | 10-gram |
|---|---|---|---|
| core/axes/xy.ts (ported, baseline) | core/axes/xy.js | 9.4% | 5.9% |
| core/plotData.ts (ported, baseline) | core/plotData.js | 7.0% | 3.8% |
| algorithms/findLines/raster.ts | core/vision.js | 6.6% | 4.1% (distance transform, textbook) |
| engine/imageEdit.ts | core/imagePipeline.js | 1.9% | 0.7% |
| algorithms/markerShape.ts | curve_detection/markerShapes.js | 1.7% | 0.0% |
| engine/pdfDrawing.ts | scripts/digitize/vectors.js | 0.4% | 0.1% |
| algorithms/lineStyle.ts | curve_detection/lineStyles.js | 0.0% | 0.0% |
| algorithms/markerFit.ts | curve_detection/markerFinder.js | 0.1% | 0.0% |
| engine/legendRead.ts | core/legendDetection.js | 0.1% | 0.0% |
| engine/dataArea.ts | core/plotFrame.js | 0.0% | 0.0% |
| engine/labelCalibration.ts | core/labelReader.js | 0.0% | 0.0% |
| algorithms/findLines/lines.ts | curve_detection/curveTracker.js | 0.1% | 0.0% |
| engine/autoExtract.ts | controllers/autoDetectionAdvice.js | 0.0% | 0.0% |

**No code in WPD's new work resembles our new work.** The only shared code is what we ported in July and textbook
algorithms implemented from the same papers.

Prose (`docscan.py` plus a per-feature control): our docs, release notes, MANUAL, website and code comments against
all 126 PR bodies, WPD's CLAUDE.md, the skill docs and WPD's new code comments, 6- and 8-word shingles, minus
anything in WPD before. 8-grams: only hits are our own untracked `docs/v2.9-groundwork.md` quoting WPD. 6-grams, per
feature group (shingles unique to that group within WPD and present in ours):

| WPD feature group | 6-grams | Unique and shared with ours |
|---|---|---|
| Separate by Shape/Style (#482, #486) | 3,083 | 3 (one 7-word phrase: "opened by a disc a little wider than") |
| grid removal | 3,802 | 1 ("a dot of a dotted line") |
| legend/text | 1,318 | 2 ("a line with a marker on it") |
| inkCheck | 2,095 | 2 ("within gap px of each other") |
| labelReader | 2,494 | 1 ("box is cut out with a") |
| polar | 1,194 | 1 ("at least a fifth of the") |
| tracker, marker finder, bars, snap | 1,210 to 2,998 | 0 |

So incidental phrase overlap runs at 0 to 2 per feature everywhere; the shape/style group is not an outlier by count.

## 4. Inspiration and copying evidence, graded

Context that applies to every item: both projects are now written largely by the same model family through Claude
Code (WPD's PR footers; PlotTracer's Co-Authored-By lines). Shared phrasing habits ("told apart", "a little wider
than", "in plain words", subject lines of the form "Topic: what it does") are expected from that alone, so prose
coincidences carry little weight unless they are distinctive to us. A counter-indicator: WPD switched to American
spelling on 12-15 (939dc034) while PlotTracer code is written in British spelling ("colour" about 1,000 times in
`engine/` alone); a model or person lifting from our code would tend to carry "colour" along.

**Grade A (verbatim or near-verbatim code, comments, test data): none found.** No shared test data either: WPD draws
its test charts at test time; none of our sample subjects (tensile, crosslink, viability, weld, pore size...) occurs
in WPD.

**Grade B (distinctive identifiers or phrasings from our code/docs): none that survives disproof.** Two candidates,
both in the same WPD PRs (#482, #486, merged 12-19, commit c730d128 and 6fdb94be):
1. "told apart by their markers / line style / dash pattern". Ours: section titles of `docs/v2.7-workflow-walk.md`,
   cited in `engine/markerSeries.ts:3`, `engine/styleSeries.ts:3`, `algorithms/lineStyle.ts:2`, MANUAL.md:243-247
   (from 11-05, public 11-09), website `docs/releases.html:107` "Series in one ink are told apart by their dash
   pattern or their marker" (11-09). WPD: CLAUDE.md:180-181, `tests/regression/cases.js:519,1319`,
   `scripts/digitize/cli.js:1084-1086`, PR #486 "told apart by their dash pattern". Disproof: plain English; WPD's
   author uses "told apart" for unrelated things in the same week (#479: "Small marks are told apart by where they
   sit"); none of our distinctive vocabulary appears anywhere in WPD ("Places to check", `bridged`/`shared` point
   roles, "Tenet", "record first", "plausible wrong number", "offered, not written", "data area"); WPD names the
   feature "Separate by Style/Shape", not ours. Grade D.
2. "opened by a disc a little wider than ...". Ours `algorithms/blobDetect.ts:156` (11-04, public 11-09): "the blob
   OPENED by a disc a little wider than a line", separating a marker from its error bar. WPD
   `core/curve_detection/markerShapes.js:341` (12-19): "opened by a disc a little wider than the strokes", separating
   markers from lines. Same technique, same purpose, 7 identical words. Disproof: morphological opening with a
   structuring element just wider than the stroke is the textbook way to strip thin lines from blobs, and the
   per-feature control shows 1 to 2 such incidental phrases per WPD feature against our text; the surrounding code
   shares no 10-gram with ours. Grade C at most (technique), D for the wording.

**Grade C (same specific design choice in WPD after ours was public, no earlier WPD trace).** Each is real; each has
a strong independent explanation.
1. Same-ink series split by line style and by marker shape. PT public 11-09; WPD 12-19. Independent motivation stated
   in WPD (46 of 93 eval charts black and white, #400); opposite design (figure-first named classes vs legend-first
   measured period/duty); 0.0% code overlap.
2. Crossing same-color curves split into one series each, with points not drawn from ink flagged. PT 10-10 (Find
   lines, `bridged`/`shared`, exported); WPD 12-16 (#398, `interpolated`, hollow, not exported). Motivation stated
   (32 of 93 eval charts); different algorithm; WPD's flag is display-only, unlike our record.
3. A located problem list after automatic extraction, click to go to each place. PT "Places to check" 10-10; WPD
   #420 12-17 ("Show steps through the places"). WPD's underlying mechanism (render and compare, #394) is its own,
   introduced to cut agent review cost; located issue lists are common UI.
4. Vector PDF figures read from pdf.js operator lists. PT commits 10-15, public 11-09, in the app; WPD #476 12-19,
   CLI only. pdf.js `getOperatorList` is the only route in JavaScript; handling transforms, form XObjects, clips and
   dashes is what any interpreter must do; 0.4% overlap (generic min/max lines).
5. Points and calibration move with image edits. PT 07-21 (b535beb), MANUAL wording 11-08; WPD #374 12-16, fixing
   its own B1 to B7 bugs (a crop left everything in place and was lost on save). Obvious correctness requirement.
6. Bars labeled by the category slot they sit in, not click order. PT v2.0 08-03; WPD #388 12-16. Natural once
   several series are extracted at once.
7. Greedy "explain away" of overlapping markers. PT `algorithms/markerFit.ts` 11-05; WPD `markerFinder.js`
   `explainAway` 12-16. Matching pursuit / CLEAN, decades old; scoring, thresholds and sub-pixel step all differ.

**Grade D (generic or parallel), listed so they are not re-raised:** stacked bars recorded as base + segment (PT
08-03, WPD 12-16; it is matplotlib's own `bottom=` model); plot/data area restricting extraction (PT 11-02, WPD
12-16); legend left out of extraction; keeping hand-placed points on rerun (PT 07-27, WPD 12-16); date rollover fix
(PT 07-22, WPD 12-12, closing WPD issue #205 from 2020-03-31; both note that `Date.UTC` maps years 0 to 99 to the
1900s, which is standard JavaScript lore); log-scale zero/mixed-sign refusal (PT 07-31, WPD 12-12, WPD issue #197
from 2020); CSV formula-injection guard (PT 07-31, WPD 12-18, OWASP standard); export formats MATLAB/Excel/Python on
07-27, four days after our R export (on a PR branch opened 06-14, and different formats); commit subjects in plain
words with a topic prefix (both are Claude Code output); item codes such as "(U4, A1)" vs our case IDs (A1 to A25, M1
to M13, P1 to P11 in `docs/v2.8-mcp-cases.md`): WPD's are review-checklist item numbers from private documents, put
in parentheses at the end; ours are named design cases ("Given X, the screen shows Y") prefixed to the subject.
Prefix-plus-number IDs are generic.

Other awareness signals checked: no "plottracer" or "katalyst" anywhere in WPD's tree, history, issues or PRs; a
GitHub-wide issue search for "plottracer webplotdigitizer" finds two unrelated repos; the WPD maintainer's public
starred list does not include PlotTracer; PlotTracer has 3 stars and 0 forks (the stargazer list itself is not
readable with this token).

**Verdict.** No evidence that WPD took code from PlotTracer, and no prose or identifier evidence that survives the
controls. Several of WPD's December features arrive after the same features were public in PlotTracer (same-ink
series by style and marker, crossing curves, located problem lists, vector PDF, the data area), and two phrase
coincidences sit in one pair of PRs, so awareness cannot be ruled out; but each feature has an independent,
documented motivation in WPD's own 93-chart agent evaluation, a different design and zero code overlap, and the
overall pattern (dormant for four months, then 120 Claude Code PRs in eight days driven by a private proposal
document and eval set) reads as a planned push of their own, much of it aimed at agent automation, not as catching
up to us. Most likely reading: parallel development with the same tools on the same problem list.

## 5. What we may need to pull in

### 5a. Bug fixes in math we ported

1. **Circular chart recorder, clockwise / pen side (#466).** Our HEAD before today had the same bug
   (`core/axes/circularChartRecorder.ts` at ddd1377, `pixelToData` lines 183-205: one side of the pen arc assumed per
   direction). **Fixed today in 819cd7c** (pen side measured from the T0 clicks, `core/__tests__/ccrPenSide.test.ts`).
   Still open: WPD also clamps the `acos` argument so a point just beyond the pen's reach reads at the arc's end
   instead of NaN; ours (`core/axes/circularChartRecorder.ts:201-204` in 819cd7c) still yields NaN there. Decide
   whether to clamp, or refuse with a message (more in keeping with Tenet 9).
2. **Date rollover (#205): already fixed in ours** since 07-22/23 (`core/dateConversion.ts:65-88`: day seeded to 1,
   impossible dates rejected). No action.
3. **Log scale with zero or mixed signs (#197): already guarded** in ours since 07-31 (`core/axes/xy.ts:105-106`,
   `core/axes/polar.ts:141`, `core/axes/bar.ts:129`). WPD also resets stale log flags on recalibration; ours never
   resets `isLogScaleXNegative`/`isLogScaleYNegative` (`core/axes/xy.ts:110,121`) or `isLog` (`core/axes/polar.ts:142`).
   Latent only: every calibration path builds a fresh axes object (`engine/axesTypeConfigs.ts:1508, 2223, 3612`,
   `core/plotData.ts:689-695, 789-809`). A two-line hardening, not a live bug.
4. **X Step on log axes (#317), template matcher speed (#384):** not applicable, we did not port those algorithms.
5. **#428 B3 (project load not awaited), B4, B5:** WPD UI code we did not port. Not applicable.

### 5b. Project format changes our WPD import must read (Tenet 6)

1. **gzip `.tar.gz` (default since WPD 5.4, merged 12-09):** before today we refused them (sniff only on raw `ustar`,
   extensions `['tar']`). **Handled today in 7d05119** (`engine/importRegistry.ts:132-134`,
   `engine/projectContainer.ts:182`).
2. **RadarAxes (#412) and XY `breaks` (#413):** staged work in the tree lists and refuses them correctly.
3. **`misc.imageEdits` (#374): not handled, and it is the one that matters most.** WPD 5.5 stores the ORIGINAL image
   in the archive and saves calibration points, data points, measurements and masks in the coordinates of the EDITED
   image (crop, rotate, flip, perspective, resize; `controllers/imageEditing.js:595-676`). `engine/wpdImport.ts` never
   reads `misc`, so a WPD project with a crop opens with every point offset from the picture. Values still compute
   (calibration and points share the frame) but the overlay is visibly wrong and any new click lands in the wrong
   frame. Either replay the geometric ops on import or refuse such a figure with the reason, like the breaks case.
   Non-geometric ops (tones, cleaning, grid removal) can be ignored.
4. **`PieAxes` name collision.** WPD 5.5 now writes `type: 'PieAxes'` with a two-point model (Center, Start) plus
   tilt/inner settings (`core/axes/pie.js:206-211`); our own `PieAxes` (since 07-29) is an outline of three or more
   points with `pieTotal`/`pieSweep` metadata. Today WPD's pie is refused because `WPD_AXES_TO_CONFIG` has no entry
   (`engine/wpdImport.ts:68-75`), but `core/plotData.ts` still deserializes it through our PieAxes branch
   (calibrate fails with two points, result ignored). Worth a test that pins the refusal and its message.
5. **Image bytes (#459):** JPEG/WebP now stored under their original names, still loaded as `image/png`. Chromium
   decodes by content, so our `mimeFor` (`engine/wpdImport.ts:77-82`) still works, but its comment ("converts
   everything else to PNG on save") is now stale.
6. **Point flags `manual` and `interpolated`, `secondaryOf` metadata, `Base`/`Segment`, `Lo`/`Hi` metadata keys:**
   readable as is; a secondary Y axes is an ordinary XYAxes with its own calibration. Mapping `interpolated` to our
   derived-point role would keep WPD's own provenance (Tenet 9) instead of dropping it.

### 5c. Ideas worth evaluating (rebuilt as our own, Tenet 4)

- **Render-and-compare ink check** (#394, #420): draw the extracted series back over its ink and report unexplained
  ink and points off the ink. An independent instrument for Places to check, and cheap.
- **Grid removal that finds the grid and repairs crossings** (#467 to #470), and "Ignore grid lines" for extraction.
  Ours is still a color wipe (MANUAL.md:463).
- **Secondary Y and broken axes** (#411, #413): gaps on our side, and a WPD file with them can now only be refused.
- **Snap to feature** for calibration clicks (#404): sub-pixel tick/axis crossings, marker centres, bar corners.
- **Livewire trace** (#400): points that sit on measured ink between clicks, which fits Tenet 9 better than a spline
  fill for hand tracing.
- **Multi-panel detection** and figures-on-a-page (#414, #478).
- **Polar grid detection** (#480) for the centre that is often hidden.
- **Per-color distance from the image palette** (#385) and parameters measured from stroke width or marker size
  (#397).
- **Area charts** (#409), including translucent overlapping layers.
- **Their outline-bar convention** (middle of the top stroke, #389) against ours (outside of the outline, v2.4):
  check which one matches the generators in reverse (Tenet 11).
- **A model-free label reader** (#479) as a fallback when PaddleOCR is unavailable, measured against ours.
- **Their regression suite** (#384, #431: about 80 synthetic charts with per-feature metrics) as an extra benchmark
  for our accuracy page.
