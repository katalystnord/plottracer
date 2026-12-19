# WPD vs PlotTracer: radar/spider and pie/donut (study, 2026-12-19)

Scope: upstream WebPlotDigitizer (WPD) PR #406 (pie/donut), #412 (radar), #473 (digitize tool: pie and radar),
#480 (polar grid finder), commit 063610cc (pie finder speedup), ca6fcce3 (circular chart recorder fix), and older
WPD issues; against PlotTracer's Pie and Spider types. WPD clone read at 4871123d. PlotTracer read at the v2.9
working tree (no files modified).

Abbreviations: "WPD:" cites the WPD clone (paths relative to its root) or a PR; "PT:" cites the PlotTracer repo.

---

## 0. Dates (the timeline everything else rests on)

| Event | Date | Source |
|---|---|---|
| WPD issue #7 "Support digitization of pie charts" opened; Ankit's reply lists three options, option 1 "pick off the slices and label them 1, 2, 3" | 2011-10-10 | `gh api .../issues/7` |
| Comment in #7 pointing to piechartocr (MIT), claiming support for "elliptic 3D pie charts, ring pie charts with a hole" and exploded slices | 2022-01-10 | same thread |
| PlotTracer repo created public | 2026-07-21 | `gh api repos/katalystnord/plottracer` |
| PT spider axes class (d433dd1), spider trace along spokes (72fe597) | 2026-07-27 | git log |
| **PT v1.4.0 released with Spider** | 2026-07-27 19:02 UTC | GitHub releases |
| PT PieAxes (5ed169d), outline fit, tilted/3D ellipse, exploded slices, chained boundary capture | 2026-07-29 | git log |
| **PT v1.6.0 released with Pie** | 2026-07-29 17:39 UTC | GitHub releases |
| PT spider trace: middle-vs-outer-end by run length (af1ecb4), released in v2.1.0 | 2026-08-11 | git log, release-notes/v2.1.0.md:30-43 |
| WPD has no pie/radar/donut/spider code at its last pre-July commit (10b93820, 2026-06-18) and none until December | | `git log`, `git grep` |
| **WPD PR #406 Pie and donut charts** (opened 17:00, merged 17:09 UTC, no reviews) | 2026-12-16 | `gh api .../pulls/406` |
| **WPD PR #412 Radar charts** (opened 19:16, merged 19:20 UTC, no reviews or comments) | 2026-12-16 | `gh api .../pulls/412` |
| WPD 063610cc pie finder speedup; cb0f3ec4 regression cases for pie and radar | 2026-12-16 | git log |
| WPD #473 digitize tool reads pie and radar; #480 polar grid finder | 2026-12-19 | PRs |

So both PlotTracer types were public about 4.5 months before WPD's. Any shared design choice therefore has the
right direction in time for grade C, and the question is only whether there is a WPD trace or a generic reason.

Two facts that matter for interpretation:

- **Every WPD commit in this area is co-authored by Claude Opus 5.5**, all from one Claude Code session
  (`session_01FtKFhD5hCwSkKbu9mAossb`), and PR bodies end with "Generated with Claude Code". PlotTracer's own
  code is written with Claude Opus too. A shared vocabulary ("the ink", "a fill's outer end", "DOM-free") is
  therefore expected from the shared model family and is weak evidence of anything.
- The PRs cite items of an **"approved checklist"** (#406: "checklist CT4, with the axes-type popup entry U20";
  #412: "checklist CT10"; #411: "CT11"; #382: "X4, X5"). The checklist is not in the WPD repo, its issues or its
  PRs (searched: `git grep`, `gh api search/issues`). Its origin (a competitor survey, a user list, an agent's
  own audit) cannot be determined from public material. This is the one place where awareness of PlotTracer
  could sit unseen; it is an open question, not evidence.

---

## A. Feature comparison

### A1. Radar / spider

| Aspect | PlotTracer Spider | WPD Radar (#412) | Ahead |
|---|---|---|---|
| Model | Each spoke is its own 1-D axis; direction and length come from a click per spoke; no angle is recorded (PT: core/axes/spider.ts:11-17) | Center + tip of the first spoke; N spokes **evenly spaced** from it, clockwise by default (WPD: javascript/core/axes/radar.js:21-27, 144-147) | Different philosophies. PT handles unevenly spaced or rotated-per-spoke figures; WPD needs 2 clicks |
| Calibration gestures | Origin click, then one click per spoke on a known point, with that point's value and the axis name (spider.ts:19-26, 91-158) | Click center and outer end of first spoke; type count, direction, min/max, optional names and ranges (radar.js:51-93; PR #412 body) | WPD faster on regular charts; PT more general |
| Spoke count | Whatever was clicked (spider.ts:331-336) | Typed, or found by **Detect Spokes** (WPD: javascript/core/radarFinder.js:180-437) | WPD (automation) |
| Direction | Not a concept: each spoke's own vector | `isClockwise`; flip of image reverses it | n/a |
| Per-spoke ranges | Always: center value and known value stored per spoke even though the UI asks the center once (spider.ts:28-37, 45-58) | Common `min`/`max`, optional per-spoke override text `", , 0:50"` (radar.js:96-118) | Equivalent capability; PT's is the default, WPD's an override |
| Log spokes | Yes (`isLog`, spider.ts:112-140, 248-276) | No | PT |
| Spoke names | Transcribed per spoke in calibration point `dz`; unnamed falls back to "Axis N" (spider.ts:142-146, 296-311) | Axes metadata `categories`, fallback "Spoke N" (radar.js:162-166) | Equal |
| Assigning a point to a spoke | Capture is locked to a named spoke; off-ray distance reported; live readout uses nearest RAY (not line) to avoid even-count opposite-spoke ties (spider.ts:160-220) | Nearest spoke by angle rounding (radar.js:168-174) | PT safer (explicit), WPD simpler |
| Inverse (`dataToPixel`) | Real, NaN where no pixel (spider.ts:236-266) | Real (radar.js:185-195) | Equal |
| Automatic vertex reading | Color trace along each calibrated ray (PT: algorithms/spiderTrace.ts): runs on a 0.5 px walk; a run reaching the hub = fill, read at outer end; short detached = crossing/marker, read at middle; long detached = spike wedge, outer end (spiderTrace.ts:28-80, 192-218). **Multiple runs = refuse ("ambiguous")**, clipped run = refuse | Radar Vertices (radarFinder.js:439-640): 0.5 px walk, half-pixel side samples; outermost run among those whose best color distance is near the best; long run (> max(14 px, 8% radius)) = fill, outer end, else middle; then **corner fit**: each polygon edge fitted across its stroke between 20% and 80% of the way to the next corner, corner = edge intersection, projected back to the spoke (radarFinder.js:518-637). Second looser color pass for lines tinted by translucent fills (WPD: javascript/core/curve_detection/radar.js:22-27, 70-90) | WPD ahead on stroke joins and translucent fills; PT ahead on refusing instead of guessing |
| Calibration automation | None yet (the v2.9 item; PT: docs/v2.9-groundwork.md:18-20) | Detect Spokes: angular profile of thin dark radial lines at 0.25 deg, radii 0.3 to 0.95 R; most evenly spaced all-present set; center = least-squares meeting point of TLS-fitted spoke lines; tip radius from the outer ring's crossings (radarFinder.js:30-80, 180-355) | WPD |
| Recorded / exported | Per point: axis group + value; export `Axis, Name, Value` (spider.ts:338-344) | Table `Label, Value, Spoke` (WPD: javascript/core/dataProviders.js ~316) | Equal |
| Error bars, typed values | Error caps on spider (release-notes/v2.3.0.md:111, 189); a cell's value can be typed and moves the point (commit e66372f) | "Guided Trace and value overrides are off for radar axes" (#412) | PT |
| Accuracy evidence | Bundled PNG traced against committed truth: mean signed error from +5.18 px to under 1.5 px, 17 of 18 within 0.7% of axis; residual is the spike case, 1.4% low (spiderTrace.ts:52-79; release-notes/v2.1.0.md:30-43) | Synthetic, 100 charts per style: spoke count 499/500; center median 0.05 px; vertices median 0.07 to 0.13% of scale, p95 up to 3.1% with overlapping translucent fills (#412 body) | WPD has a far larger (synthetic) benchmark; neither has real-figure numbers |

### A2. Pie / donut

| Aspect | PlotTracer Pie | WPD Pie (#406) | Ahead |
|---|---|---|---|
| Calibration | Three or more clicks **on the outline**; center and radius **fitted** (circle), or five or more for an ellipse when "tilted" (PT: core/axes/pie.ts:139-246). Rationale recorded: a donut has no visible center; PlotDigitizer's "approximate the origin" is an eyeball guess (pie.ts:143-150) | Click **center** and a rim point where angles start, or **Detect Pie** (WPD: javascript/core/axes/pie.js:22-27, 47-84) | WPD (automation); PT on the manual gesture's robustness |
| Total / units | A total, prefilled 100, stored per series; `value = angle / sweep x total` so values come out in the figure's units (pie.ts:21-38, 119-130, 343-354) | Always percent (`a / 3.6`, pie.js:130-133) | PT |
| Closure | Not forced: the user closes the ring by clicking the first boundary; half pies never close (commit 2e2bcf3, d56bb94). CLAUDE.md: "pie never forces closure to 100%" | **Forced**: each point is a wedge start running to the next point, "so the wedges always add up to 100%" (pie.js:25-27, 147-172) | Design difference; PT records, WPD assumes |
| Sweep (half pie, gauge) | Transcribed sweep, any (0, 360] (pie.ts:40-45, 109-117) | 360 only | PT |
| Exploded slices | Yes, measured about the slice's own apex, per-slice button (pie.ts:47-51; commit 68e01c6) | **Not supported** (#406 "Limits") | PT |
| Tilted / 3D | Ellipse from 5+ outline clicks; angles measured in the conjugate semi-axis basis (affine inverse) (pie.ts:53-60, 204-226, 290-306; commit a33310c) | Ellipse from Detect Pie (hull second moments, then rim refined by trimmed Gauss-Newton); angles in the ellipse's unit-circle frame plus tilt (WPD: javascript/core/pieFinder.js:22-31, 43-75, 138-160, 276-388) | Same geometry; WPD finds it automatically |
| Donut | An inner radius the angle ignores; each ring is its own series with its own total (pie.ts:40-45, 119-130) | Hole ratio `inner` found by Detect Pie; one ring | PT for multi-ring donuts; WPD for automatic hole |
| Slice detection | None automatic. Manual: one click per boundary, chained so a boundary is shared by its two slices; snap to rim provably value-preserving (pie.ts:309-341; commit 2e2bcf3) | **Pie Wedges**: ring-median colors around the pie, boundaries where color changes; separators, blends, AA seams and partial labels rejected (pieFinder.js:464+; WPD: javascript/core/curve_detection/pieWedges.js) | WPD |
| Labels | Slice name as a category (release-notes/v2.0.0.md:59) | Point label, default `Wedge0..`, or axes wedge names; digitize tool maps legend colors to names (#473) | WPD (legend-color naming) |
| Recorded / exported | Value (in the figure's units), category; boundary pixels kept; exploded apex as per-pixel metadata | `Label, Percent, Start, Sweep, Color` (dataProviders.js ~284-298) | Different: WPD records wedge color and start angle; PT records the value that regenerates a bar chart (pie.ts:33-38) |
| Accuracy evidence | Four bundled synthetic figures with committed truth; values to 1e-4 relative, center and radius to 0.05 px (PT: core/__tests__/pieSampleTruth.test.ts:95-213) | 1000 synthetic pies: 999 right wedge count, median boundary 0.04 deg, center 0.03 px, ~150 ms (#406) | WPD larger benchmark; both synthetic |

### A3. Polar and circular (context only)

WPD #480 adds `wpd.polarFinder.detect`: center by structure-tensor votes (along spokes, across rings), rings as
radii where a fifth of the turn meets ink, one shared-center circle fit through ring middles, spoke angles fitted
(WPD: javascript/core/polarFinder.js). ca6fcce3 fixes WPD's own circular chart recorder for clockwise charts. No
PlotTracer counterpart or overlap found; PT's polar has a distorted-frame option (`isCircular`, core/plotData.ts
808-819) that WPD does not.

---

## B. Inspiration / copying evidence, graded

Grades: A verbatim; B distinctive tokens or phrasing; C same specific design choice after it was public in PT,
with no earlier WPD trace; D generic or parallel.

### Mechanical check

Script: `/tmp/claude-1000/s/678249132677/scratchpad/wpd-study/radar-pie/tokens.py`. Compared identifiers
(camelCase or underscore, 6+ chars) and lowercase 5-word phrases between WPD's new files (pie.js, radar.js,
pieFinder.js, radarFinder.js, pieWedges.js, curve_detection/radar.js, polarFinder.js, their unit and e2e tests,
pie_radar.md) and PT's pie/spider code, tests, README, MANUAL, CLAUDE.md and release notes, minus anything already
in WPD's tree at 10b93820 (2026-06-18).

- Shared identifiers (11): `PieAxes`, `_isCalibrated`, `angleAt`, `getRadius`, `getSpokeCount`, `getOptions`,
  `isFinite`, `Uint8ClampedArray`, `toBeCloseTo`, `toBeLessThan`, `toEqual`. `PieAxes` and `_isCalibrated`
  follow WPD's own naming convention (XYAxes, BarAxes, `_isCalibrated` in every WPD axes class), which PT
  inherited; the rest are generic or test-framework names. PT's class is `SpiderAxes`, WPD's `RadarAxes`.
- Shared 5-gram phrases (74): almost all are code shapes (`for let i i n i`, `json parse json stringify`).
  The prose ones, located: "the middle of the ink" (WPD polarFinder.js:211; PT a test name), "null when none is
  set" (WPD radar.js:98; PT calibrationSession.ts:1614 about contour levels), "from one corner to the" (WPD
  radarFinder.js:518 polygon edges; PT a heatmap key prompt), "spoke order" (both), "it is the first one", "a
  fill... its outer end" (WPD radarFinder.js:441; PT spiderTrace.ts:36 table). All ordinary English, used in
  unrelated contexts on at least one side.
- Images: md5 of every tracked PNG/JPG/SVG in both repos: 0 shared. WPD's pieaxes.svg / radaraxes.svg are new
  hand-generated pictures.
- Test data: PT sample values (34/27/21/11/7; 42/23/18/9/8; 45/25/20/10; donut 820/610/...; spider "Tensile
  strength (MPa)" etc.) appear nowhere in WPD; WPD's (35/25/22.5/12.5/5; 0.4/0.35/0.25; "Speed", "Power", "Model
  A") appear nowhere in PT.
- No mention of PlotTracer, Katalyst, Engauge, PlotDigitizer, StarryDigitizer, LabPlot, ChartSense or "Kiviat"
  anywhere in WPD's tree or post-July commit messages.

**Grade A: none. Grade B: none.**

### Design-level items

| # | Shared choice | PT public | WPD | Earlier WPD trace / generic reason | Grade |
|---|---|---|---|---|---|
| 1 | Per-spoke scales on a radar | v1.4.0, 2026-07-27; README line 29 "every spoke calibrated separately, so each axis keeps its own range" | #412, 2026-12-16, as an optional override over a common scale | No WPD radar before. But per-axis scales are common in real radar figures, and WPD's version is structurally different (common min/max plus override text; PT stores both values per spoke always). The opposite assumption (one shared scale) is ChartSense's, per PT's spider.ts:6-9 | C-weak, leaning D |
| 2 | Vertex read at a run's middle when thin, outer end when long (fill) | v2.1.0, 2026-08-11 (spiderTrace.ts:192-218) | #412 (radarFinder.js:500-503) | No earlier WPD trace found (`git grep` of the pre-December tree). Generic: it is the obvious fix once both lines and fills are tested, and WPD's surrounding logic differs (it picks the outermost of several runs by color distance where PT refuses; thresholds differ: max(14 px, 8% R) vs 10% of spoke; PT also has hub-reach and clipped tests, WPD adds a corner fit PT lacks) | D (parallel) |
| 3 | Tilted pie read as the affine image of a circle (angles in the ellipse frame) | v1.6.0, 2026-07-29 | #406 | No earlier WPD code, but piechartocr in WPD's own issue #7 (2022) already claimed elliptic 3D pies. It is standard geometry; WPD's ellipse comes from hull moments, PT's from a fit to clicks | D |
| 4 | Donut support | v1.6.0 | #406 | Donuts are a common chart; piechartocr in #7 (2022) claimed ring pies; PlotDigitizer has a pie mode. Models differ (PT multi-ring series with own totals; WPD one hole ratio) | D |
| 5 | Wedge boundaries as the data points, one point per shared boundary | v1.6.0 (commit 2e2bcf3 "one click per boundary") | #406 "Each data point marks where a wedge starts" | Ankit's 2011 option 1 in #7 ("pick off the slices") points the same way; it is the minimal gesture. Semantics differ: WPD forces closure and fixes 360; PT does neither | D |
| 6 | Spoke names optional with a positional fallback | v1.4.0 | #412 | WPD reuses its own bar `categories` metadata mechanism (radar.js:162-166); generic | D |
| 7 | Overall roadmap: pie, radar, heatmap, error bars, box plots arriving in WPD in one week, all types PT already had | PT across v1.4 to v2.3 | WPD 2026-12-16 | Driven by an unpublished "approved checklist". Requests for pie (2011) exist in WPD; no radar, donut or spider issue exists in WPD's tracker. Cannot be resolved from public material | Open question (not gradable) |

### Disproof attempts and counter-evidence

- **The distinctive PT design decisions are all absent from WPD**, which is the strongest evidence against
  copying: fitted center from outline points (WPD clicks the center, the very gesture PT's pie.ts:143-150 argues
  against); a total in the figure's units; transcribed sweep for half pies and gauges; exploded slices about
  their own apex (WPD lists exploded as unsupported); per-series totals for multi-ring donuts; no forced closure;
  unevenly spaced spokes; log spokes; refusing ambiguous rays; typed spider values. Someone reading PT's pie.ts
  or spider.ts headers would meet these first: they are the first 60 lines of each file.
- WPD's radar assumes **evenly spaced spokes from one calibrated spoke**, the ChartSense-style assumption that
  PT's spider.ts header explicitly rejects. That is a different lineage of thought, not a borrowed one.
- WPD's code builds on WPD's own new infrastructure (`wpd.vision`, `wpd.colorUtils`, `wpd.tuning`, the
  `axesTypes` registry, `categories` metadata, regression suite) and fits its existing style; none of PT's
  structure (Calibration `dz` names, per-spoke records, `SpokeRun.reason`, `snapToRim`, `chainTuples`) appears.
- The shared model family (both sides written with Claude Opus) explains residual similarities in phrasing and
  in "natural" algorithmic choices such as a 0.5 px ray walk.
- ChartSense (CHI 2017) as prior art for radar with a center plus spoke ends is cited from PT's own documents
  (spider.ts:6-9, docs/v2.9-groundwork.md); the paper itself was not re-read for this study.

**Verdict on B:** no evidence of copied code, comments, identifiers, images or test data (A and B: none). No
design choice rises above C-weak, and the one C-weak item (per-spoke ranges) has a generic explanation and a
structurally different implementation. The implementations diverge from PT in exactly the places where PT made
deliberate, documented, unusual choices. Best reading: independent development, from WPD's own 2011 request and
an unpublished checklist, by an agent working in WPD's codebase. Whether that checklist was informed by looking
at PlotTracer's feature list cannot be determined publicly; if it matters, the only way to know is to ask.

---

## C. What we could learn or should check

### C1. Ideas worth evaluating for v2.9 automatic spider calibration (not a design)

1. **Spoke finding from an angular profile** (radarFinder.js:30-80): per 0.25 deg, the share of radii (0.3 to
   0.95 R) where the darkest pixel near the ray is darker than both pixels 5 px beside it. Robust to a center
   clicked a few px off. For PT, the "most evenly spaced, all present" selection (radarFinder.js:404-430) is an
   assumption we do not make; peaks individually would fit our model, with evenness at most a hint.
2. **Center as the least-squares meeting point of the fitted spoke lines** (radarFinder.js:197-246), dropping
   lines that miss it. Sub-pixel, and it removes the hardest click (the hub). WPD's polar finder goes further
   and finds the center with no click by structure-tensor voting (polarFinder.js; #480): worth checking on spider
   webs, whose rings are polygons rather than circles.
3. **Tip radius from the outer ring's crossings** near each spoke (radarFinder.js:260-355), handling polygon vs
   circular rings. PT needs a known point with a VALUE per spoke, so the open half for us is reading the ring
   labels (our OCR) rather than the geometry; WPD sidesteps it by having the user type min/max.
4. **Corner fit for vertices** (radarFinder.js:518-637): the polygon corner as the intersection of its two
   fitted edges, which removes stroke-join bias. Our documented residual is exactly the spike case (1.4% low,
   spiderTrace.ts:73-79). Testable against our committed spider truth before adopting anything.
5. **Second, looser color pass** for series lines tinted by another series' translucent fill (curve_detection/
   radar.js:70-90). Under our tenets it would have to offer candidates, not record them.
6. Their benchmark recipe (100 synthetic charts per style, 3 to 12 spokes, polygon and circle grids, joins,
   markers, translucent fills) is a reasonable stress set; neither project has real-figure radar accuracy.

Pie (not v2.9 scope, noted): WPD's Detect Pie and Pie Wedges would map naturally onto our chained boundary model
(each found boundary becomes a shared click), and their ring-median rejection of labels and separators is the
part worth reading. Exploded slices break their hull-center approach (their own stated limit).

### C2. WPD project-format additions our import would need (verified by probe)

Probe: `/tmp/claude-1000/s/678249132677/scratchpad/wpd-study/radar-pie/probe.ts`, run with the repo's `jiti`
through PT's own `listWpdFigures` on a hand-built WPD 4.2 project (one PieAxes, one RadarAxes, a dataset each).
Result:

```
{"index":0,"name":"Pie","axesType":"PieAxes","configId":null,"unsupportedReason":"PieAxes isn't supported yet",...}
PieAxes Pie calibrated= false
datasets [ 'Shares:2', 'Model A:1' ]
```

Findings:

1. **A WPD RadarAxes figure vanishes silently.** `core/plotData.ts` `_deserializeVersion4` has no branch for
   `RadarAxes`, so `axes` stays null and is never pushed; `listWpdFigures` (engine/wpdImport.ts) maps over the
   parsed axes only, so the radar figure gets **no row at all**, not even an "unsupported" one, while its dataset
   is loaded orphaned. This is the "silently dropping figures" failure wpdImport.ts's own header names.
2. **Name collision on `PieAxes`.** Both projects serialize the type string `PieAxes` with incompatible meanings.
   WPD: 2 calibration points (Center, Start); top-level `isClockwise`, `ratio` (minor/major), `tilt` (radians,
   major axis angle), `inner` (hole radius / rim) (WPD: pie.js:187-211; axesBase.js:117-135). PT: 3+ outline
   points; `pieTotal`, `pieSweep`, `pieTilted` in axes metadata (PT: core/plotData.ts:835-853). Today the PT
   branch runs on WPD data, fails to fit a circle through 2 points, and the figure is listed unsupported, so
   nothing is misread; but simply adding `PieAxes: 'pie'` to `WPD_AXES_TO_CONFIG` would feed WPD's semantics into
   our class. A faithful import needs a translation at the boundary.
3. **What a faithful translation must read.**
   - Pie: ellipse `{c, a = |start - c| in the unit frame, b = a x ratio, phi = tilt}` into our conjugate
     semi-axis frame; `isClockwise: false` reverses boundary order (our sectors run clockwise on screen);
     total 100 and sweep 360 (WPD's model forces both); each dataset point is one boundary, chained; point
     metadata `{label, color}` (the label names the wedge that STARTS there, in WPD's direction). The wedge
     `color` has no home in our record.
   - Radar: `spokes`, `isClockwise`, `min`, `max`, `ranges` (`[[min, max] | null]` per spoke), spoke names in
     axes `metadata.categories`; calibration points Center and Tip. Our spokes would be DERIVED (even spacing,
     tip radius on every spoke), which an import note should state, since our record otherwise holds measured
     directions. Points carry no spoke index: assign by WPD's own rule (nearest spoke by angle, radar.js:168-174)
     so values match what WPD showed.
4. **Format version 4.2 and point metadata as objects.** WPD now writes `version: [4, 2]`
   (projectMigrations.js:29) and point metadata as objects keyed by name (migration at projectMigrations.js:91+);
   PT accepts `version[0] === 4`. The probe loaded object metadata without error, but whether labels arrive
   intact through our Dataset was not checked here. Points may also carry `manual`, `interpolated`, `errorBars`,
   box data (WPD CLAUDE.md:124); out of this area's scope, listed for the import owner.
