# Error bars - the model

**14 source files cite this document, and until v2.3 it did not exist.** That
is the whole reason it does now: a citation pointing at nothing is worse than no
citation, because it reads as though the reasoning was written down somewhere.

⚑ **This page ADDS NOTHING.** Every claim below is already stated, in the file
that enforces it, and is named here beside the claim. That is deliberate:
CLAUDE.md's third gate says a comment may not assert what the design requires
unless something enforces it, and a design DOCUMENT has the same failure mode in
a larger form. So read this as an index, and the code as the authority.

---

## 1. The premise, agreed with David 2026-07-16

> **We only need to give the user the numbers, and he can decide the
> interpretation.**

Everything else follows from tenet 9. An error bar is a pair of readings taken
off the pixels; what those readings MEAN - standard deviation, standard error, a
95% interval - is printed in the figure's caption, not drawn in its geometry.

**So there is no `errorKind` field, and there never was one.** Asking the user to
type the kind means offering a default, and a default is LabPlot's +/-30 all over
again: a value that looks like a measurement and is not. The meaning lives in the
series' NAME, which the user writes.
→ `engine/errorRelation.ts` (header, "No `errorKind`").

## 2. The gesture: the drag IS the link

You press on a datum, drag out to where the figure draws the cap, and release.
Two caps are placed, one on each side; the one you dragged to is where you
released, and its opposite is mirrored across the datum.

**The mirrored cap is a starting position, not a claim.** It is an ordinary
reading - drag it, edit it, delete it. Nothing enforces that the pair stays
symmetric and nothing downstream assumes it did. So there is no symmetric mode,
no asymmetric mode and no modifier: *an asymmetric bar is just a bar whose cap
you moved.*
→ `algorithms/errorCapture.ts` (header).

**Capture works in PIXEL space**, which is what makes it available on every graph
type rather than only the ones with an invertible `dataToPixel`.
→ `algorithms/errorCapture.ts` (header, "This file works in pixel space").

## 3. Where a cap is STORED: the last four slots of its own series (B4, v2.3)

A cap is a member of the datum's own tuple, appended after the type's own slots:

    XY   ['Value', 'Upper', 'Lower', 'Left', 'Right']       roles at 1..4
    Bar  ['Corner', 'Opposite corner', 'Upper', 'Lower', ... ]   roles at 2..5

*(Bar's own two slots were renamed `Corner`/`Opposite corner` in v2.5, from
`Bar start`/`Bar end` - the capture names the gesture, not the record. The
offset below is unaffected: it works off position in the slot list.)*

**The offset is derivable from the slot list itself**, so nothing extra is stored
and nothing can disagree with the thing it describes. The test is the NAMES, not
the count - a five-slot box plot would otherwise read Q1/Median/Q3/Whisker Hi as four
error roles, silently, with plausible magnitudes.
→ `algorithms/errorExtent.ts` (`errorSlotBase`, `hasErrorSlots`).

⚠️ **This supersedes the original "an error series is a separate series"
arrangement** for capture. The relation below still exists and is still read; see
§4.

## 4. The RELATION: an error series is an ordinary series plus a stored
relationship to another series

The relation is the error model's one piece of stored state, and it binds by
**name**, mirroring how a dataset already binds to its axes (`axesName`). An
index is not stable across the delete of an earlier series; a name is mutable,
which is what `retargetErrorRelations` / `clearErrorRelationsTo` exist to pay for.

**No format invention** - both halves already round-trip: the series is a
`Dataset` in `datasetColl`, and the relationship is a key in that dataset's own
metadata, which `core/plotData.ts` serializes generically. Upstream WPD
deep-clones metadata keys it does not recognise, so a WPD user can still open our
file.
→ `engine/errorRelation.ts`, `engine/seriesNames.ts`.

## 5. Which datum a cap belongs to is RESOLVED, not stored

The stored link is series-to-series; the cap-to-datum pairing is derived at read
time.

**So drawing the whisker is required, not decorative.** A cap that silently
attached to the neighbouring point looks exactly like one that attached
correctly, so rendering the resolution per point is what turns an invisible
mistake into a visible one - the same argument as the CCR arc preview.
→ `engine/errorBarGlyph.ts` (`computeWhisker`), `engine/__tests__/errorWhiskerResolution.test.ts`.

⚠️ **This is also the model's known soft spot**, and it is written down rather
than glossed: because the link is derived, no guard at the model's entrance can
enforce it. See the memory note `project_errorbar_workflow_rework`.

## 6. What reaches the FILE

Per measured role, under the user's own word for the error ('SD upper'):

- the **absolutes**, because that is what the record holds. In the delta form,
  "no bound" and "a bound of size zero" are the same number, and matplotlib
  accepts a `yerr` of 0 and draws a cap sitting on the value;
- the **deltas** beside them, because that is what `yerr` and Excel take
  directly. A subtraction, not an inference: both ends were measured.

**Presence is the signal.** A role that was never measured has no column and no
key - a vertical-error figure has nothing to say about left and right, and four
columns of blanks assert an emptiness nobody looked for.

**One function answers for the screen and for the file**, so a column cannot
exist on screen and be missing from the record.
→ `engine/calibrationSession.ts` (`getErrorColumns`, `getErrorRows`,
`getErrorDeltaRows`), `engine/exportAssembly.ts` (`errorColumnsFor`),
`engine/__tests__/errorReachesEveryFormat.test.ts`.

## 7. A cap is not a reading of its own

`getExportRows` filters through `getDatumPixelIndices`: a datum's caps are pixels
of its own series, and handing them out as data points meant two readings
exporting as four rows with nothing in the file saying which two were caps - a
curve fitted downstream would run through the error bars.
→ `engine/__tests__/spiderErrorRows.test.ts` (v2.3 re-audit, F20).

## Find error bars (v2.9): proposed by Claude, 2026-12-19, not yet agreed with David

The drag stays exactly as decided on 2026-07-16. Beside it, the card offers **Find error bars**: the same record,
measured from the figure for every point of the series at once (`algorithms/errorBarFind.ts`,
`CalibrationSession.findErrorBars`). Prior art: upstream WebPlotDigitizer added an automatic error-bar finder in
December 2026 (#407); it mirrors a side it cannot see and marks it. This proposal differs on that point on purpose.

Cases, each a named test (`algorithms/__tests__/errorBarFind.test.ts`, `engine/__tests__/findErrorBars.test.ts`,
and the e2e walk "Find error bars is on the card once a point exists, and says what it found and what it did not"):

- Given a calibrated series with points, the card shows **Find error bars**; before that, it does not (the drag's
  own preconditions).
- Given a capped bar, each end is recorded at the middle of its cap; an uncapped stem, where its ink stops.
- Given a side with no bar drawn, **nothing is recorded there and nothing is mirrored**; the side is listed in
  Places to check, saying a drag will add it if the figure has one.
- Given a stem that runs on into other ink to the edge of the data area, the side is absent ("where it ends cannot
  be told"), not guessed.
- Given a cap already placed (dragged, or found before), it is left where it is and counted as kept.
- Given a hollow marker, a black bar on a colored marker, or a pale gridline across the stem, the bar is still
  found; given a bar's lower half hidden inside a bar of its own ink, that side is absent.
- Measured on `errorbar-failure-time-asymmetric`: all 14 ends found, each within 1.5 px of the truth.
- Sideways bars (an XY datum's x error) are recorded where found; their absence is not reported, since most figures
  draw none.

The placement and the wording of what was not found were settled by David on 2026-12-20 (the two "Decided"
sections below).

### Added 2026-12-20, after David drove the 49df3a5 build (still Claude's proposal)

- **Bar charts.** A bar is stored as two corners; Find walks from the middle of the bar's value end (the same anchor
  the whisker is drawn from, `errorAnchorFor`), from the end farther from zero, and names each side it measured
  rather than reading it from a drag's direction. The 49df3a5 build walked from the corners and listed 40 places on
  David's Sales Forecast Accuracy figure; that is what this fixes.
- Given a black error bar drawn down into a colored bar, the lower end is found by the stem's own ink against the
  bar's fill. Given black outlines on light bars, the same. Given an error bar in the bar's own color, the lower half
  is hidden in the bar, and that side is listed, not guessed.
- Given a real seaborn bar chart (`errorbar="sd"`: uncapped, dark gray, half inside the bar;
  `engine/__tests__/fixtures/errorbars/make.py`), all eight ends are found. A narrow run beyond a bar's fill (the
  category tick under the baseline) is never taken for a stem: a marker is at most 14 px long.
- **Auto-extract with no legend:** an ink whose pieces are each a narrow stem with one compact wide part is read as
  markers (Colour trace, Scattered points), and its error bars are said in Places to check, naming Find error bars.
  On errorbar-failure-time-asymmetric it used to read "15 lines, 339 points".

**The end of an uncapped bar is recorded where the figure's ink ends.** (matplotlib's projecting line ends put it
up to about 2 px past the data, ggplot's butt ends exactly at it. That is below what reading a figure can resolve,
so it is not corrected and not a question: David, 2026-12-20.)

## Forest plots: skipped for now (David, 2026-12-20), built in 3.6 (`v3.6-forest-cases.md`)

Proposed by Claude, not agreed; set aside for now, not decided either way.

- A forest plot (categories down the side, values along the bottom, a horizontal interval on each point) has no
  type of its own: on XY the user must invent Y values the figure does not print, and the category names are lost.
  Proposed: the Line (categorical) type gains Bar's horizontal option.
- Automatic axis detection gave up entirely on it ("No calibration points could be fixed") because one axis is text;
  proposed: keep the axis it could read.

### David's Stata grouped bar chart (2026-12-20)

Fixture: `engine/__tests__/fixtures/errorbars/stata-grouped-bar.png`, the figure as David gave it. Outlined bars,
thin gray whiskers with 4 px caps, some only 6 px tall across the bar's top outline.

- Given its legend, each series is read as its swatch's FILL, not the swatch's darker outline (before: the outline
  colors, which the bars carry only as hairlines, so Auto-extract found no bar for any series).
- Given Hispanic's Middle bar, both caps are found where drawn, 2 rows above and below the outline (before: the
  upper end at the bar's top, the lower listed as running on).
- Given all three Hispanic bars, six ends found and nothing listed in Places to check.

The rules changed to get there: a cap counts at two stem widths and the stem plus 2 px (it was three and plus 4);
the cap search never goes back past where the stem starts; and the walk into a bar takes the stem's strongest pixel
for its color, accepting a stem 40 from the fill (it was 80).
- Given all four series: Hispanic, Asian and Black, all 18 ends found within half a pixel of the ink, including
  Asian Low and Black High whose whiskers run deep into their bars (to rows 130 and 174).
- Given White's whiskers (4 px tall at most; on Middle and High the two caps touch on the bar's outline with no stem
  between), nothing is measured and all six are listed in Places to check.

### Decided by David, 2026-12-20: once one point has error bars, all are expected to

"If one measurement has an error bar, then the expectation is that ALL have one. And if one cannot be detected, then
that should give a warning message to say that something could not be detected. But the expectation is that it is
always there." The cases (engine/__tests__/findErrorBars.test.ts, ui/__tests__/workspace.e2e.test.ts):
- Given any end found or kept in this run, or any series of the figure already carrying error bars, every end not
  found is listed in Places to check as "could not be detected, though the figure has error bars", never as "not
  drawn"; the card's summary says how many could not be detected, with the warning triangle.
- Given no error bar anywhere in the figure, the old wording stays: none is drawn, none recorded.
- So White's six tiny whiskers on the Stata chart are warned as not detected.
- **Decided by David, 2026-12-20:** whiskers under 3 px are not measured. They stay in Places to check, warned, and
  are dragged by hand. (The 3 px stem minimum keeps a marker's own edge from reading as an error bar.)

### Decided by David, 2026-12-20: Find error bars sits where the other automatic buttons sit

"We should try to be consistent with the placement of the automatic workflow on all the cards where we have one."
Find error bars is the first thing on the Error bars card, just under its header, full width, as [Automatic axis
detection] and [Auto-extract all series] are. It is always there: greyed in its place with the reason on hover
(calibrate first; a point on the series first) rather than hidden. Its result line sits directly under it.

### Decided by David, 2026-12-21: one press reads every series

Proposed by Claude and agreed by David ("yes please"). The cases, each a named test (engine/__tests__/findErrorBars.test.ts,
"Find error bars on every series at once"; ui/__tests__/workspace.e2e.test.ts, the base R barplot):

- Given several series with points, one press records each series' error bars into that series' own columns, under
  the name in the card.
- The card says one line per series, as Auto-extract all series does: "poacee: 6 error bar ends found."
- Places to check names the series in each entry.
- A cap already dragged stays where the user put it.
- Once any series has error bars, an end not found in any series is "could not be detected", never "not drawn"; this
  is decided after every series is walked, so the answer does not depend on the order of the series list.
- A series with no points is passed over, not refused. The series the user was working on stays active.
- The Error for picker stays for dragging a cap by hand, one series at a time.

