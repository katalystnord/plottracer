# Upstream WebPlotDigitizer, December 2026: what they merged, against our designs

Asked by David on 2026-12-19: what has upstream WebPlotDigitizer (WPD) been doing, what do we need to pull in, how
does it compare with our designs, and have they been inspired by or taken code from PlotTracer.

Method: a clone of github.com/automeris-io/WebPlotDigitizer at 4871123d (2026-12-19), read and never run; `gh api`
for PR bodies, reviews and dates; our own git history and GitHub push dates. One study per area, each graded on
the same evidence scale and told to try to disprove every suspicion. The full area reports, with every citation,
are in docs/wpd-study-2026-12/ (paths in them under /tmp are scratch files from that night, not kept).

Evidence grades: **A** verbatim or near-verbatim code, comments or test data; **B** distinctive identifiers or
phrasings from our code or docs, rare elsewhere; **C** the same specific design choice appearing in WPD after it was
public in ours, with no earlier WPD trace; **D** generic, or with an earlier upstream origin.

## The timeline

Upstream commits per month (their master, from the clone):

| Period | Commits |
|---|---|
| Sep 2025 to May 2026 | 1 (a Dependabot bump); no commit by a person for nine months |
| June 2026 | 15 (their CLAUDE.md added 2026-06-14) |
| July 2026 | 7, all on 26 and 27 July (MATLAB, Excel and Python exports; gzip project files) |
| Aug to Nov 2026 | 0 |
| December 2026 | 271, all by Ankit Rohatgi, from 2026-12-09; 158 dated 2026-12-16 |

Ours over the same months: repository public 2026-07-21; 2.5.0 on 2026-09-13, 2.6.0 on 2026-10-10, 2.7.0 on
2026-11-09, 2.8.0 on 2026-11-30.

- Nearly every December commit carries `Co-Authored-By: Claude Opus 5.5` and a `Claude-Session:` link; 122 of 200
  PRs say "Generated with Claude Code". Each feature PR is one squashed commit merged 3 to 9 minutes after it was
  opened, with no review or comment, so the dates say when work landed, not when it was done.
- The PRs cite an internal "approved checklist" (CT4 pie, CT5 error bars, CT6 box plots, CT10 radar, A7 marker
  finder; also U4, A1, D3, D6, U9) and a "research/02" document. Neither is public.
- The December start follows the removal of their cloud "AI Assist" and login on 2026-12-11 (aaef722e); their first
  agent PR is #372 two days later.
- No file, commit message, issue or PR anywhere in WPD mentions PlotTracer, Katalyst or any other digitizer.

## Have they taken from us? No evidence of copied code; awareness is established.

**They knew PlotTracer existed.** David wrote to the maintainer asking politely for collaboration and got no
answer (David, 2026-12-19; the letter's date is not recorded here). So the question is not whether WPD knew of us,
but whether anything of ours was taken; on that, the code says:

Across heatmap, radar and pie, error bars and box plots, and agents: **nothing at grade A or B.** A handful of weak
C items, each with an ordinary explanation:

- The heatmap matrix export's corner header `y \ x` (ours engine/csvExport.ts:778, 2026-08-11; theirs
  dataExport.js:108, 2026-12-16). A known cross-tab convention.
- Per-spoke ranges on a radar. Real radar figures often have per-axis scales, and theirs is built differently (one
  common range with optional overrides, where we store both values on every spoke).
- "Separate by Style" and "Separate by Shape" (2026-12-19) after our 2.7 series told apart by line style and by
  marker (public 2026-11-04). The only shared phrase is "told apart by their line style"; their stroke
  classification of 2026-12-16 (#392) already labelled lines dashed or dotted, and the algorithms share nothing.

**The strongest evidence against copying:** none of our deliberate, documented and unusual choices appear in WPD,
though they open our files, and in several places WPD chose the opposite: heatmap centers on a forced even grid
(we record edges, unequal cells); pie closed to 100% (we never force closure); radar spokes evenly spaced (our
spider.ts header rejects that assumption by name); a headless agent that calibrates itself (ours keeps the person
calibrating, in the window). Our coined terms (places to check, plateau, uniformity, medoid, colour key, agent strip,
`point_out`, the drag IS the link) appear nowhere in WPD.

**The main confounder:** both codebases are written largely by Claude Opus models in Claude Code, so similar prose,
commit-subject style and letter-number case IDs are expected without either side reading the other. The timing
fits David's reading that they saw us catching up; with the letter unanswered, where their unpublished checklist
came from cannot be settled from outside.

## Is anything of theirs better than ours? Yes, the automation.

**WPD ahead:**
- Error bars found automatically (#407): stem to the middle of its cap, sub-pixel; uncapped ends; hollow and
  white-filled markers; stems over bars followed by contrast; an unseen side mirrored, flagged `mirrored` and drawn
  dashed. Synthetic accuracy 0.10 px median capped, 0.29 px uncapped. We have no error-bar finder.
- Box plots found automatically (#408), with outliers in their own dataset. Their names ("Whisker Lo/Hi") are more
  faithful to Tenet 9 than our "Min/Max", which asserts extremes a figure drawn at 1.5 IQR does not show.
- Heatmap color bar and its tick marks found automatically (#474); pie center, tilt and donut hole found
  automatically (#406); radar spokes counted and the center snapped (#412), vertices read as the intersection of
  both fitted edges (which targets our documented 1.4% low reading on spiky spiders).
- A render-and-compare "ink check" reporting ink nothing explains (#394), which would give our places to check a
  measured source; an OCR-free tick-label reader (#479).
- Broken axes, a secondary Y axis, multi-panel figures, snap to feature, guided trace.
- Agents: batch work (one fresh agent per figure), token cost measured per figure, a verdict line per run.

**PlotTracer ahead:**
- Heatmap record: edges, unequal cells, the four category and value axis cases, editing a value through the key,
  refusing discrete keys; accuracy on real PNG and JPEG figures and the reverse regeneration test. Theirs is
  centers only on a forced even grid, synthetic accuracy only.
- Pie: values in the figure's own units, half pies and gauges, exploded slices measured about their own tip, donut
  rings as separate series, no forced closure.
- Radar: unequal spoke spacing, a scale per spoke, log scales, an ambiguous crossing refused.
- Error bars: one-sided bars with the absent side absent, deltas as well as absolutes, error bars on span ends,
  spider, pie, histogram and categorical line, and manual placement when nothing is found.
- Agents: MCP inside the watched window, the person calibrates by default, rounds with approve and undo, refusals in
  the cards' own words, a folder limit and a token, the strip and the marks.

In one line: their December work is largely the automation layer our v2.9 plans, built on thinner models. Their
detectors are worth reading as prior art (Tenet 11(b)) and rebuilding as our own code where they earn it; their
record models are not.

## What we had to pull in, done on 2026-12-19 (branch v2.9)

- **819cd7c** Circular chart recorder: the pen's arc may lie on either side of the center-to-pivot line. Upstream
  found it (ca6fcce3); our port carried the same branches. Ours takes the side from all three T0 clicks, because
  upstream's single outer click is undecided when it lies on the line, which is the layout our older tests used.
- **7d05119** Open WebPlotDigitizer projects saved as `.tar.gz` (upstream's default since c773f1e5, 2026-07-27;
  every current WPD project was refused), with gzip inflation bounded like a zip.
- **6f638ee** A WPD 5.5 radar figure is listed as not supported instead of vanishing and shifting the next figure's
  type; an XY figure with axis breaks is refused instead of opening on one scale.

- **74cc78c** A figure whose image was cropped, rotated or otherwise reshaped in WPD 5.5 (`misc.imageEdits` ops) is
  refused by name: its points are in the edited image's coordinates while the archive keeps the original (#459).
  Bundled images are labeled by their bytes, since #459 keeps JPEGs as JPEGs. A test pins WPD's incompatible
  `PieAxes` as refused.

## Still open on the import side (Tenet 6), not done

- Replaying WPD's geometric image edits on import, so a reshaped figure opens instead of being refused.
- WPD's `PieAxes` means something else than ours (center and start clicks, `isClockwise`, `ratio`, `tilt`, `inner`,
  wedge boundaries as data): reading it needs a translation at the boundary. WPD will likely misread OUR pie files
  silently (their loader ignores the calibrate verdict); not run, so not confirmed.
- Radar (`spokes`, `min`/`max`, `ranges`, spoke names) translated into our spider; spoke directions would then be
  derived from even spacing rather than measured, and the import should say so.
- Per-point keys dropped on load: `errorBars` (pixel ends, `mirrored`), `box`, `manual`, `interpolated`; the
  `"<name> Outliers"` datasets' link to their boxes.
- A WPD heatmap opens as a scatter of cell centers; its color bar sits in `autoDetectionData` we keep but never use.
- Secondary Y (`metadata.secondaryOf`) imports as an independent XY; probably acceptable, not checked.
- The circular chart recorder still reads NaN for a point just beyond the pen's reach (unclamped `acos`); upstream
  clamps it to the arc's end. Clamp or refuse is a decision, not made.

## Corrections to our own documents

- docs/attribution-not-deference.md says "WPD has effectively stopped open-source development". v5 was
  open-sourced on 2025-05-26 and is very active now.
- Commit db69070 (2026-08-17) said there is no public AGPL v5.3. The public package.json read `"version": "5.3.0"`
  from 59ba8399 (2025-05-26) to 3e7a1c16 (2026-06-14); untagged, but it existed. Our baseline is v5.3.0, the
  2025-05-26 open-source drop: our core/ is byte-identical to WPD's core between 383c3a62 and 3e36a457.

These are left for David to approve; nothing in those files was changed.

## Everything else upstream merged, and the whole-repo code scan

Full report: docs/wpd-study-2026-12/report-rest-and-scan.md.

**Who was first, theme by theme:**
- PlotTracer first: calibration from tick labels, the data area, legend handling, Find lines through crossings,
  same-ink series told apart by line style and by marker, Places to check, stacked, grouped, hatched and outline
  bars, the vector PDF read in the app; also the date and log-scale fixes and the CSV formula guard (ours July).
- WPD first: a right-hand Y axis, broken axes, multi-panel detection, area charts, grid detection with repair,
  polar grid detection, snap to feature, livewire (guided) trace, image cleanup tools.

**Workflow and UI:** the skeleton is unchanged (the axes popup, the calibration sidebar, the Automatic Extraction
sidebar) with buttons added. Much of the new automation is reachable only from their agent command line (vector
PDF, several figures on a page, inline series labels). On 2026-12-15 they added annotations, canvases, drawing
tools, ImageJ-style analysis, poster templates and a PDF writer, and on 2026-12-17 removed about 6,400 lines of it
again (#421). Their roadmap visibly comes from their own agent evaluation: the PRs cite a private set ("APD",
"93 charts", "agents separated them by hand in 32 of 93").

**Mechanical scan** (identifier 8- and 12-grams, token 10-grams, comment 6- and 8-grams, strings; against WPD at
2026-07-01 and at HEAD): everything shared but new is WPD's own API that we ported, test or loop boilerplate, or a
textbook algorithm written from the same paper (the Felzenszwalb distance transform, union-find). Overlap between
matching feature files is 0.0 to 1.7% of 6-grams; files we ported from WPD score 7 to 9%, which is the baseline a
copy would approach. Two prose candidates in #482/#486 ("told apart by their markers / line style"; "opened by a
disc a little wider than", ours algorithms/blobDetect.ts:156) do not survive the control: the maintainer uses
"told apart" for unrelated things the same week, and a control run finds 0 to 2 such incidental phrases for every
WPD feature against our text. A counter-sign: WPD switched to American spelling on 2026-12-15, while our engine/
says "colour" about a thousand times. The maintainer's public starred list does not include PlotTracer.

**Verdict of this part:** no evidence of taking code, and no prose evidence that survives the controls. The most
likely reading of the code is parallel development with the same tools on the same problem list.

## Their own announcements (read 2026-12-19, rendered in a browser)

automeris.io's posts are drawn by JavaScript, so a plain fetch returns only the page title; that is why the first
pass of this study never read them. Rendered, they say:

- **Version 5.3, dated Aug 9, 2025:** "The WebPlotDigitizer frontend is back to being opensource starting version
  5.3. The AI assist backend is still under development and continues to be closed source." The repository's
  open-source drop is dated 2025-05-26 (383c3a62), so the frontend code was public before the post. The AI Assist
  backend was never published, which is why no study of ours found its source. (No Wayback capture of the post
  exists, so whether it was edited since cannot be checked.)
- **Version 5.4, dated Dec 11, 2026:** AI Assist is retired, and with it the sign-in: "You no longer need an
  account to use WebPlotDigitizer." The stated reason is "a rewrite of WebPlotDigitizer in Rust, with machine
  learning models that run locally on your own computer instead of on a server", aiming "to read charts
  automatically (finding the axes, reading the tick labels and so on) without your images ever leaving your
  computer", with screenshots of automatic axis reading on a photo taken at an angle. It argues that frontier models
  read charts but "it is hard to tell how accurate those numbers are", and that a tool showing "exactly where every
  point came from" is still needed. Not released; "it will be released when it is ready".
- **Self-Hosting and AI Digitization, dated Dec 13, 2026:** self-hosting, a server projects folder, the
  `/digitize` agent skill ("only been tested with Claude Opus 5.5 in Claude Code"), and the Electron 45 desktop
  build.

**Against our dates:** local models for automatic reading shipped in PlotTracer 2.5 to 2.7 (2026-09-13 to
2026-11-09), offline by design (a tenet: "No cloud dependency"); the agent route shipped as an MCP server in 2.8.0
(2026-11-30); our accuracy page measures real figures because "how accurate are those numbers" is the question.
Their December direction (local models, automatic axis reading, offline, verifiable, an agent that saves reviewable
projects) is the direction PlotTracer had already shipped. This shows the same direction, after ours, from a
maintainer who knew of PlotTracer (David's unanswered letter); it does not show copied code, and the study found
none.
