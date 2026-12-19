# Error bars and box plots: upstream WPD (Dec 2026) against PlotTracer

Study date 2026-12-19. WPD clone at HEAD `4871123d` (2026-12-19). PlotTracer at `v2.9` branch, `ddd1377`.
Nothing in the PlotTracer repo was modified. No WPD code was run.

## 0. Context that matters for everything below

- **WPD's whole Dec 2026 burst is written with Claude Opus 5.5.** Every commit studied here (`411e6411`
  error bars, `53498ea1` box plots, `da5b28eb` marker finder, `94ff5cda` digitize tool, `1e9ca626`, `cb0f3ec4`)
  carries `Co-Authored-By: Claude Opus 5.5` and a `Claude-Session:` URL; PR bodies end "Generated with
  Claude Code". PlotTracer is written with the same model family. **Shared phrasing habits (short
  "given X" style sentences, "the screen shows", colon-joined comment lines, "found right", "what is
  drawn") are therefore expected from a common author model and are weak evidence of copying.** This is
  the single largest confounder in grading section B.
- WPD's PRs refer to an "approved checklist" / "approved proposals" with codes (CT1, CT2, CT5 error bars,
  CT6 box plots, A7 marker finder, U19, Waves 1 to 4). The checklist itself is not in the repo or in any
  public issue I could find (searched issues/PRs for "checklist", "approved checklist"). Its provenance
  cannot be checked.
- WPD merges its own PRs within 3 to 5 minutes of opening, with 0 reviews and 0 comments (#407: opened
  17:26:23Z, merged 17:29:49Z; #408 likewise). There is no review trail to inspect.
- Grep of WPD tree, commit messages and `.agents/` skills: no mention of plottracer, katalyst, Engauge,
  LabPlot, xyscan, metaDigitise or StarryDigitizer anywhere since 2026-07-01 (only an About-panel
  licence line matched the regex).

### Dates

| Item | PlotTracer: committed / public on GitHub | WPD |
| --- | --- | --- |
| Manual error-bar capture (drag from datum, mirrored opposite cap, pixel space) | in the old app before the rebuild; `algorithms/errorCapture.ts`, `errorBar.ts` public 2026-07-21 (`b535beb`, repo created public 2026-07-21T15:39Z) | none (only point groups, 2021, #254) |
| No error-kind field (user names the series) | design 2026-07-16; `errorRelation.ts` public 2026-07-21 | no kind field in #407 (Dec 16) |
| Absolute ends recorded, deltas derived | `errorBar.ts` header, public 2026-07-21; deltas in exports v2.0.1 (2026-08-03) | absolute pixel ends on the point, Dec 16 |
| Error cap as a member of its datum's row | v2.3.0, released 2026-08-29 | `errorBars` stored on the point, Dec 16 |
| Bar's whisker from the bar's centre/end | v2.3.0 (2026-08-29), `barErrorCapAnchor.test.ts` | "a marker's center or a bar's end", Dec 16 |
| Error-bar design doc | `docs/error-bars-design.md` public 2026-08-21, last 2026-09-03 | n/a |
| Vector drawings: error bars recognized and left out (E1 to E4) | `algorithms/findLines/fromDrawing.ts`, 2026-10-15/16, v2.7.0 (released 2026-11-09) | `vectors.js` #476 (Dec 19) has no error-bar handling |
| Marker pulled along its same-colour error bar (blob centroid) | fixed 2026-11-04 (`77aebf1`, on master on GitHub), released v2.7.0 2026-11-09 | problem reported to WPD in **issue #60, 2016-03-01**; solved by Marker Finder #402 (2026-12-16) and featureSnap erosion depth (`048d2c6c`, 2026-12-16) |
| Automatic error-bar finder | **none** (v2.9 groundwork item 3) | `errorBarFinder.js`, #407, 2026-12-16 |
| Box plot | five-slot manual walk (Min, Q1, Median, Q3, Max) since v2.0 (2026-08-03), box glyph public 2026-07-21 | Box Plot tool + `boxFinder.js`, #408, 2026-12-16 |
| Error bars in WPD's agent tool | (our MCP server v2.8, 2026-11-30; does not find error bars) | #473, 2026-12-19 |

## A. Feature comparison

### A1. Error bars

| Aspect | PlotTracer (v2.8 / v2.9 branch) | WPD (#407, #473) | Ahead |
| --- | --- | --- | --- |
| Capture gesture | Press on a datum, drag to the cap, release: role (upper/lower/left/right) read from drag direction; opposite cap mirrored in pixel space (`algorithms/errorCapture.ts` `roleFromDrag`, `mirrorCap`). Cap drag locked to the whisker line (v2.0.1). Fully manual, works without any detection | Click a point: the finder runs there; Find All runs at every point. Drag an end along the stem. Delete removes **both** ends of the selected point's bar for the current direction (`errorBarTool.js` `onKeyDown`). **No manual placement: if the finder returns null the status says no error bar and nothing can be placed by hand** (`onMouseClick`, `findAt`) | WPD on speed; PlotTracer on the fallback (a figure the finder cannot read is still capturable here and not in WPD) |
| Automatic finding: stem following | None | Follows the stem row by row from the point, tolerates a one-row gap, lines crossing the stem are passed (wider run followed by narrow rows) | WPD |
| Caps | Drawn as glyph only; position is where the user releases | Cap = wider run after the stem; end = ink-weighted centre of the cap rows beside the stem, sub-pixel | WPD |
| Uncapped bars | User releases at the stem end | Stem end at half coverage of the next row | WPD |
| Hollow / white-filled markers | n/a for capture (manual). For **point placement**, the v2.7 opening (disc r = 2) removes a thin ring entirely, then falls back to the whole-blob centroid, so a hollow marker on a same-colour bar is probably still pulled (inferred from reading `algorithms/blobDetect.ts` `markerCentres`; not run) | Body skipped by width (`withBody`), or two narrow in-line rows (`narrow(k) && narrow(k+1)`), handles hollow and white markers; measured 180/180 each | WPD |
| Bars drawn over bar bodies | Manual | Stem colour learned where it runs over paper, then followed inside the bar as "what stands out from the fill beside it" | WPD |
| Unseen side | Mirror is a starting position for every capture; nothing records that it was not moved | Mirrored only when the finder cannot see a side; end carries `mirrored: true` in the project, drawn dashed; flag cleared when dragged. **Flag is not exported** (`dataProviders.js` `errorBarColumns` writes only values) | WPD on provenance in the project file; neither carries it to CSV |
| One-sided bars (only an upper arm drawn) | A cap can be deleted, so one role can exist alone; "a role that was never measured has no column" (design doc §6) | Always two ends per direction; a one-sided bar is recorded as a mirrored pair. Cannot record "no lower bar" | PlotTracer |
| What is recorded | Absolute cap positions as tuple slots after the type's own slots (`errorExtent.ts` `errorSlotBase`), XY: Value, Upper, Lower, Left, Right | Absolute ends in image pixels on the point: `errorBars: {y: [{x,y,mirrored?},{x,y}], x: [...]}` | Equivalent in kind (both absolute) |
| x and y | Both, any combination of four roles | `y`, `x` or both; per direction a pair | Equal |
| Absent side vs zero | Absent role = no slot, no column; "a missing field means not captured, never zero" (`errorBar.ts`) | Absent direction = no key; absent side inside a direction cannot exist (mirrored instead) | PlotTracer |
| Which value an error measures | Role read from on-screen drag direction | `errorBarValueIndex`: the data coordinate that changes most per pixel of its own scale, so a quarter-turned image still yields Y | WPD (rotation-robust); worth reading |
| Export columns | Per measured role, under the user's word: `SD upper` absolutes **and** deltas (`calibrationSession.ts` `getErrorColumns`, `getErrorDeltaRows`); on spans per end (`Min SD upper`) | `Y Lo`, `Y Hi` (`X ...`, `Value ...` on bar axes), absolutes only, sorted min/max; dates formatted as their axis | PlotTracer (deltas ready for `yerr`, names carried) |
| Error kind (SD/SEM/CI) | Deliberately not a field; the name is the user's | Not a field; no name either (fixed `Lo/Hi`) | PlotTracer slightly (user's label reaches the file) |
| Log axes | Ends read through `pixelToData`, correct; mirror is in pixels (geometric symmetry on a log axis) and nothing flags it | Same: ends through `pixelToData`; mirror `2*along - end` in pixels; no log tests in `tests/error_bar_tests.js` | Equal; both mirror wrongly for additive error on log axes |
| Graph types | XY, bar, span (each end), histogram, spider, pie, categorical line (`errorBarsOnEveryType.test.ts`); box plot and candlestick refuse | XY, bar, image, map | PlotTracer |
| Image edits | n/a in the same form | Ends move with crop/rotate; quarter turn swaps direction (`imageTransform.js`) | WPD |
| Agent / automation | MCP server does not find error bars | Digitize tool `"errorBars": "y"|"x"|"both"`, prints `y error bars 5 of 5 (n mirrored)` | WPD |
| Accuracy evidence | No error-bar accuracy published (not on `docs/accuracy.html`). Marker fix: 7 real-sample points within 2 px (820 to 817.4 etc.) | Synthetic only, 180 bars per kind: median 0.10 px capped, 0.29 px uncapped, p95 up to 1.19 px for 3 px stems; 177/180 horizontal. No real published figures | WPD (synthetic); neither on real figures |

### A2. Box plots

| Aspect | PlotTracer | WPD (#408) | Ahead |
| --- | --- | --- | --- |
| Elements captured | Five marks walked bottom up: minimum, lower quartile, median, upper quartile, maximum (MANUAL.md l.354 to 361; slots `Min, Q1, Median, Q3, Max`) | Box sides, Q1/Q3 edges (outline middle or fill edge at half coverage), median (strongest cross stroke, paper-coloured counts on filled boxes), whiskers (`errorBarFinder.followSide`), outliers (compact marks beyond whiskers, overlapping pairs split) | WPD |
| Outliers | Not captured anywhere (grep: no `outlier` in box-plot code) | Separate dataset `"<name> Outliers"` on the same axes, labelled with the box's category on bar axes | WPD |
| Notches, mean marker | No | No | Neither |
| Recording | Tuple of five slot readings, category from the category axis | Point = median's middle, `box: {dir, edges[2], whiskers[2 or null], half}` in pixels | Comparable |
| Naming of whisker ends | `Min` / `Max` and "the minimum ... the maximum" in the manual: an interpretation, since many styles (matplotlib, seaborn, ggplot default) draw whiskers at 1.5 IQR, not at the extremes | `Whisker Lo` / `Whisker Hi`: names what is drawn | **WPD** (closer to our own Tenet 9) |
| Absent whisker | Slot absent | Table substitutes the box edge value: "a side with no whisker ends at its edge" (`dataProviders.js` `boxColumns`), i.e. absent written as zero-length | PlotTracer |
| Automation | Auto-extract declined on Box Plot (manual says greyed out); figure-type classifier can suggest Box plot | Find All in plot frame; digitize tool `box-plot`; `series` says "looks like box plots: N vertical boxes" | WPD |
| Accuracy | None published | Synthetic, ~90 boxes per style, five styles: all boxes within 1.5 px, median 0.14 to 0.21 px; outliers 74/80 to 96/107 | WPD |

### A3. Bars where they touch

- PlotTracer records a bar as an extent (Corner / Opposite corner, 1.5D) since v2.0; whisker anchored at the
  end nearer the cap, centred across the bar (v2.3, `barErrorCapAnchor.test.ts`), floating bars get an outward
  whisker at each end.
- WPD bars (#387, #388, Dec 16): bar end on a found baseline; stacked/floating bars gain `Base` and `Segment`
  columns. Error bar finder starts at "a bar's end" and handles a black stem over a coloured bar. WPD cannot
  record an error on each end of a floating bar (one point per bar).

## B. Inspiration / copying evidence

Mechanical check: `errorbars/tokens.py` (output `errorbars/tokens.out`). It takes every identifier of 6+
characters and every 5-word comment phrase in WPD's new error-bar/box files and the added lines of
`411e6411`, `53498ea1`, `94ff5cda`, keeps those that also occur in PlotTracer's `algorithms/ engine/ core/
ui/ docs/ release-notes/ CLAUDE.md`, and removes anything already in WPD's tree at `10b93820` (last commit
before 2026-07-01).

- **Identifiers (19):** `PieAxes Uint8ClampedArray WeakMap _label angleOf byIndex calibrateXY errorBars
  getRadius getSpokeCount gridRemoval imageToScreen maxLength pointAt selectOption textContent toBeCloseTo
  toBeLessThan toEqual`. All are platform/test-framework names, generic English, or (pie/radar ones) from
  the `94ff5cda` digitize diff. `errorBars` in PlotTracer is a local field in `ui/src/Workspace.tsx`
  (a count), unrelated in meaning. **None distinctive.**
- **Comment 5-grams (14):** e.g. "a cap at each end", "order along the category axis", "the chart looks like
  a", "end of the first spoke", coordinate lists "x y x y". All generic English describing the same objects.
  **None distinctive.** No PlotTracer coined term (`errorSlotBase`, `computeWhisker`, `roleFromDrag`,
  `mirrorCap`, "the drag IS the link", "presence is the signal", "starting position, not a claim",
  `markerCentres`, "letter-values", "opposite corner") occurs in WPD.

Graded items:

| # | Suspicion | Our date (public) | WPD date | Disproof attempt | Grade |
| --- | --- | --- | --- | --- | --- |
| 1 | Unseen side mirrored across the datum in pixel space | 2026-07-21 (`errorCapture.ts`) | 2026-12-16 | Obvious default; WPD issue #248 (2021-03-27) commenter: "as they're symmetric the other could be determined with a simple calculation vs the mean". WPD's use differs (only when unseen, flagged, dashed); ours is for every capture with no flag | D |
| 2 | Absolute ends recorded rather than deltas | 2026-07-21 | 2026-12-16 | ggplot ymin/ymax; and WPD's own point groups (#254, 2021) already stored error ends as ordinary absolute points in tuples. PlotTracer inherited that lineage, not the other way | D |
| 3 | Error stored with its datum, not as a separate series | v2.3.0 2026-08-29 | 2026-12-16 | Natural design; WPD's mechanism (pixel ends as a property on the point object, keyed by direction) shares nothing with our tuple-slot mechanism | D |
| 4 | No SD/SEM/CI field | 2026-07-21 | 2026-12-16 | An absence; WPD #248's requester listed kinds but WPD never had a field; nothing to copy | D |
| 5 | Columns only for directions measured | v2.0.1 / v2.3 | 2026-12-16 | Generic; WPD always writes both Lo/Hi for any direction present (unlike our per-role presence) | D |
| 6 | Bar's error starts at the bar's end, centred | v2.3.0 | 2026-12-16 | That is where every plotting library draws it | D |
| 7 | Marker pulled along its same-colour error bar | fix 2026-11-04, public same day, released 2026-11-09 | 2026-12-16 | **WPD knew the exact problem in 2016 (issue #60, same-colour error bars swamp point detection; Rohatgi: "Error bars are hard to detect in a automated manner").** WPD's solutions are different mechanisms: Marker Finder = learned template + greedy "explain away" + parabola sub-pixel (#402); featureSnap = erosion-depth core thicker than the leaving strokes, grown back (`featureSnap.js` l.418 ff., `048d2c6c`); errorBarFinder skips the body by run width. Ours = fixed radius-2 opening by chamfer distance with an 80% keep rule and centroid fallback. Test fixtures differ in all specifics except trivia (both use ~10 px discs and 1.5 px stems, generic; WPD colour `#1f77b4` matplotlib default, ours `#1f4e79`). Opening and template matching for marker-on-line are textbook image processing | D |
| 8 | Box plot whiskers via the error-bar stem follower | n/a (we have no finder) | 2026-12-16 | We never built this; nothing to copy | D |
| 9 | Outliers / box elements | we capture none | 2026-12-16 | Nothing on our side | D |
| 10 | Vector-PDF error bars | v2.7 E1 to E4, 2026-10-16 | #476 Dec 19 | WPD's `vectors.js` has no error-bar logic at all | D (no overlap) |

**Verdict for this area: no A, B or C evidence. Every overlap is grade D.** WPD's error-bar and box-plot
work is algorithmically far beyond ours (we have no finder) and shares no code, identifiers, coined terms,
test data or distinctive design choices with PlotTracer. Where designs coincide (absolute ends, mirroring,
no error kind, error attached to its point) the choice is either the obvious one or traceable to WPD's own
earlier history (#60 in 2016, #248 and point groups #254 in 2021). The common author model (Claude
Opus 5.5 on both sides) explains the similar prose register. Absence of evidence is not proof of no
awareness: WPD's "approved checklist" is not public and could have been informed by any survey, ours
included; nothing in the visible record points to that.

Not verified in this session: how LabPlot, xyscan and metaDigitise capture error bars (the metaDigitise
vignette confirms mean_error and boxplot plot types exist, but the page section read did not say what is
clicked or recorded; the LabPlot docs URL tried returned 404). `docs/v2.9-groundwork.md` §3 already has a
prior-art survey for error bars.

## C. What to learn or check for v2.9 "error bars read as the series' error" (not a design)

Learn or check:

1. **WPD's finder is the peer model 11(b) wanted.** `errorBarFinder.js` (431 lines, DOM-free) is AGPL and
   readable. Points worth studying as ideas, to be rebuilt as our own (Tenet 4): row runs along the stem with
   a width limit set from the first measured rows; cap end as ink-weighted centre beside the stem; uncapped end
   at half coverage; crossing line vs cap told by whether narrow rows follow; stem colour learned over paper and
   then tracked inside a bar by contrast with the fill beside it.
2. **Provenance of the unseen side.** WPD flags a mirrored end (`mirrored: true`) and draws it dashed; we record
   nothing, so an untouched mirror in our file is indistinguishable from a measured cap. For an automatic reader
   that will mirror more often, Tenet 9 / pattern 3 ("assert only what was measured; everything else is
   offered") points at the question; WPD's weakness is that the flag never reaches the CSV.
3. **One-sided bars and "absent vs zero".** WPD cannot represent a one-sided bar and fills an absent whisker
   with the box edge. Our model can; an automatic reader should keep it so (a side not found is absent, or
   offered, never zero and never silently mirrored).
4. **Log axes.** Both mirror in pixels. Our `errorCapture.ts` header records the decision to mirror in pixel
   space on purpose; an automatic reader that mirrors more often on log axes makes that decision matter more.
5. **Value axis from geometry.** WPD's `errorBarValueIndex` (which data coordinate changes most per pixel)
   is a cheap rotation-robust alternative to screen-direction roles.
6. **Hollow markers and the v2.7 opening.** By reading `markerCentres`, a ring marker thinner than about 5 px is
   removed by the r = 2 opening and falls back to the whole-blob centroid, so it is probably still pulled along
   a same-colour bar. Worth a red test (hollow marker on a long one-sided bar) before v2.9 builds on Colour
   trace points. WPD measured hollow and white-filled markers explicitly.
7. **Accuracy evidence.** WPD publishes synthetic numbers only. We could publish real-figure numbers using our
   two error-bar samples and ChartMimic's error-bar charts (groundwork §3).
8. **Box plots (outside v2.9 item 3 but surfaced here):** our `Min`/`Max` names for whisker ends assert extremes
   the figure may not show (1.5 IQR is the default in matplotlib, seaborn and ggplot). WPD's `Whisker Lo/Hi` is
   closer to Tenet 9. Outliers are not capturable in PlotTracer at all.

WPD project-file additions our importer (`engine/wpdImport.ts` -> `core/plotData.ts` `_deserializeVersion4`)
would need to read faithfully. WPD did **not** bump the format: still `version: [4, 2]`
(`projectMigrations.js` `CURRENT`), so our reader accepts these files and today silently drops the new
per-point keys (it reads only `x, y, metadata, tuple, group`):

| WPD key (per data point unless noted) | Shape | What we would need |
| --- | --- | --- |
| `errorBars` | `{y?: [{x,y,mirrored?},{x,y,mirrored?}], x?: [...]}`, image pixels, ends sorted toward smaller then larger image coordinate | Map to our error roles (y: smaller image y = Upper on a normal axis, but decide by data value as WPD does, since axes can be inverted); keep or note `mirrored` |
| `box` | `{dir: 'y'|'x', edges: [{x,y},{x,y}], whiskers: [{x,y}|null, {x,y}|null], half}`; the point itself is the median | Map to the five box slots; a `null` whisker must stay absent (not the edge value WPD exports); `half` is presentation |
| dataset named `"<name> Outliers"` | ordinary dataset on the same axes, label metadata on bar axes | Read as an ordinary series; we have no box-outlier role, so say so in an import note rather than drop the link |
| `manual`, `interpolated` (booleans) | added earlier in the same burst | `interpolated` marks estimated (curve-crossing) points: arguably must not import as measured readings without a note |
| axes metadata `categories` (bar axes, #388) | comma-separated names | Category names for our category axis |
| `Base` / `Segment` | table columns only, not stored | nothing to read |

Also relevant: WPD writes point `metadata` as objects now (migration step "4.x point metadata arrays to
objects", `675ac05f`, 2026-12-16); `core/plotData.ts` already accepts both arrays and objects.
