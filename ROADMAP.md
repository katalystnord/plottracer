# PlotTracer roadmap

Updated 2026-12-31. What is open comes first, what is done after it. It lives beside the code so that it changes in the
same commit as the work. Where a line says *suggested*, it is Claude's suggestion and David has not decided it.

## Where things stand

| | |
|---|---|
| **PlotTracer 3** (Rust) | 3.8.0 out 2026-12-31 for Linux, Windows and Mac. |
| **Next** | 3.9: a figure with several plots is offered to be split into a figure for each, and the data and plot model reviewed. |
| **The web version** | Every release has it as a zip. The address where it opens is not decided yet. |
| **PlotTracer 2** (TypeScript) | 2.9.8 was its last version. Its code is public in `plottracer-ts`. |

**Before everything else in this file:** what bothers David when he uses PlotTracer on his own figures.

The versions and their order are David's (2026-12-28). The old roadmap had only a name for the typed error cells, 3.7 and
3.9: what they say is Claude's reading of it, for David to correct.

## The completely automatic run

A figure goes in and its data comes out, with nobody helping. It has no number yet: that is David's to give. The open items
of 3.8 are here.

- [ ] Error bars on the markers of a line chart (*suggested by Claude*)
- [ ] The numbers printed on the cells of a heatmap, in the same way (*David, 2026-12-30*)
- [ ] A pie drawn so that its slices cannot be measured: names and numbers from the print, and it says so (*suggested by
      Claude*)
- [ ] Polar and ternary figures, which stop at their axes
- [ ] A donut of several rings (*suggested by Claude*)
- [ ] Lines on figures never measured before. A second set of 150 (`SET=2`), from papers without a figure in the first,
      gives 37 right with 3.8 where the first set gives 58 (3.4: 17 and 19); of its 30 line charts 1 is right. One line comes
      out in many pieces, a line is left where it runs along the frame, and words and arrows are read as lines
- [ ] The same 150 figures measured again after each release

## 3.9: figures with several plots, and the data and plot model reviewed

- [ ] A picture with several plots in it, side by side or stacked, is offered to be split into a figure for each (*David,
      2026-12-31*)
  - [x] Finding the plots (`panels.rs`): all of them on 30 of 39 published figures with several plots; one of 30 single
        charts is wrongly divided
  - [ ] The offer in the window, with frames that can be corrected first, and in `plottracer read`
  - [ ] Pies, which have no numbers along an axis to tell them from a photograph
- [ ] What each graph type records, against what is needed to draw the figure again

## 4.0: the web version

- [ ] Where it opens: David's to decide. *Suggested: plottracer.com/app*
- [ ] A host that takes a 29 MB file. With the two headers of `web/build.sh` the models run on up to four threads,
      without them on one, so slower
- [ ] A "Try it in your browser" button on the website (*suggested*)
- [ ] Tried in Safari. Firefox 162 runs it (2026-12-24)

## Beside the versions

- An agent working by itself in the app: David starts those sessions himself
- Speed and memory on a slower computer, a real one: holding the app to two cores gave no trustworthy numbers (2026-12-24)
- What outside contributors agree to, before the first contribution is accepted (*suggested*)
- The marker model where each series has an ink of its own, for "Keep only the markers". Tried 2026-12-29 on the lines
      of 312 published line charts: where today's way names markers too, it finds more of the true points (347 against 226
      of 522). Where today's way says nothing, the model names some on 85 more lines but all of them on only 15 to 18, and
      the button would then drop measured points. Not kept; it needs a model taught on colored lines with markers
      (*suggested by Claude, for David to try and correct*)
- Check against figure for bars and boxes too (*suggested by Claude*)

## Done

| Release | Date | What |
|---|---|---|
| 2.7 | 2026-11-09 | One workflow: the automatic tools inside the cards, PaddleOCR, figures drawn in PDFs |
| 2.8 | 2026-11-30 | Agents can use PlotTracer (MCP) |
| 2.9 | 2026-12-21 | Find error bars, the graph type suggested on opening, models run natively and on graphics cards |
| 2.9.1 to 2.9.6 | 2026-12-22 and 23 | Fixes, most of them found while porting and reviewing the Rust app |
| 3.0 | 2026-12-27 | The whole app rebuilt in Rust, under the GPL, with a web version |
| 3.1 | 2026-12-28 | Export at chosen X values, degrees and minutes, JPEG 2000 |
| 3.2 | 2026-12-28 | Several graphs on one figure, keys drawn in bands, the command line |
| 3.3 | 2026-12-28 | Bubble charts, mosaic charts, areas |
| 3.4 | 2026-12-28 | Bands around a line |
| 3.5 | 2026-12-29 | Box plots and candlesticks read by themselves, errors typed in the table |
| 3.6 | 2026-12-29 | Forest plots, broken axes, horizontal bars by themselves, scatter markers and bands over each other read better |
| 3.7 | 2026-12-29 | What was read is checked against the figure by a second method |
| 3.8 | 2026-12-31 | Improved detection: pies, bars, box plots, lines, scatter plots, spiders and legends |

## Done, in detail

### 3.8: improved detection

Everything built so far to find and read series better, in the workflow there is, and no new one (*David, 2026-12-30*). On 139
published figures (`SET=3`), read right with 3.7 and with 3.8: bars 16 and 28 of 60, box plots 13 and 14 of 19, lines 3 and 7
of 30, scatter plots 3 and 6 of 30. The bars and boxes were first looked at after that; some of the lines and scatter plots were
looked at while the lines in pieces were mended.

What it is measured by is the completely automatic run of `plottracer read`. Measured with 3.4 on 150
published figures, 30 of each kind (`tools/autotrace/score.py`). Right: at least 95% of the values found, and at least 90%
of what was read is true.

| | Right | At least 80% and 80% | Axes not read |
|---|---|---|---|
| Vertical bars | 9 of 30, now 13 | 12, now 20 | 11, now 1 |
| Lines | 6 of 30, now 9 | 8, now 11 | 5, now 1 |
| Scatter | 4 of 30, with 3.6: 6, now 9 | 6, with 3.6: 9, now 14 | 2, now 0 |
| Horizontal bars | 0 of 30, with 3.6: 10, now 12 | 0, with 3.6: 15, now 18 | 29, with 3.6: 5, now 0 |
| Box plots | 0 of 30, with 3.5: 15 | 0, with 3.5: 22, now 23 | 4, now 2 |

- [x] Horizontal bars: it saw that they are horizontal and asked for a box to be ticked; now it ticks the box (done in 3.6)
- [x] The axes of vertical bars: slanted names, whose boxes lie over each other, were taken for one name, and close rows of
      names too. Each is a category now, and where no names are found the bars themselves say where the categories are
- [x] A line over names: taken for a Line chart, and recorded at each name (`docs/v3.8-autotrace-cases.md`)
- [x] The words of slanted names, numbers close under the plot or along its top, "50 000", and numbers printed beside their
      ticks by a constant step
- [x] On a scatter plot with no legend, printed names, underlines and outlines were read as series of their own. The figure's
      markers together say it is a scatter plot, and a color without markers is then data only where it draws a line across the
      plot. Of 103 published scatter plots whose axes were set by hand, 52 are read right, from 45; of 312 line charts 115, from 114
- [x] A scatter plot whose points have a color each: every one is recorded. Markers in two shades are recorded once
- [x] Gridlines were read as series, in the color of a dark one or of their own: they are taken out while the figure is read.
      Hairlines in compressed pictures were read as a few markers, or not at all. Of 312 published line charts whose axes were
      set by hand, 133 are read right, from 115
- [x] Legends found only in part, names with a wide space in them, and samples right of their names. The frame of the plot,
      in pieces between its ticks, was recorded as markers of a gray or pale series
- [x] With no legend, the mixed shades of bands over each other were read as series, and so were gridlines seen through a
      band. In `fixtures/bands/three.png` the three lines are read whole, and three short bits of gridline stay
- [x] Error bars and bands recorded without being asked for: by `plottracer read`, wherever Auto-extract sees some, and on
      bar charts where a stem stands free on a quarter of the bars or more. The columns are called Error, or what
      `--errors` says
- [x] Pies and donuts, which stopped at their axes: the outline, every slice and its name are read in one go, in the window
      by two buttons. Of 240 drawn at random (2 to 10 slices, half of them compressed or small), 202 are read with every
      share within 0.7 of a percent, and 90% of their names; about ten cannot be read, as two slices beside each other have
      one color and no line between them
- [x] Spider charts, which stopped at their axes: the center, every axis with its name and numbers, and every series, in the
      window by two buttons. Of 120 drawn at random, 104 are read; every third of them measured gives 92% of the values it
      reads within 2% of the range. Of 34 published ones the number of axes is right on 30 and the numbers are read on 23
- [x] A second Y axis: a series in the color of the axis at the right is read on it, in a graph of its own, by `plottracer
      read`; in the window Auto-extract leaves it to that graph. Of 60 figures drawn at random, 49 say by color which series
      is whose: on 39 both are read right, on 10 only the one at the left. Where no color says it, all are read on the left
      axis and it says so, as before
- [x] A thick line with round markers shed short pieces at the edges of its markers, as in that example
- [x] A spider with three or four axes was often not recognized as one. Where the classifiers are unsure, the web and the
      names of the figure settle it: all of 60 drawn at random are recognized (51 before), and of 80 published ones 5 more
- [x] The numbers of a spider with three or four axes were not found on 10 of those 60, now on 2. Of their 572 values 519 are
      read (447 before), all within 5% of the range
- [x] Every kind of pie, not only a round one: tilted, also in perspective; half pies and gauges; all slices apart; several
      on one figure, each in a graph of its own. The model has where the slices of a tilted pie meet. Of pies drawn at random
      and not looked at while building: 219 of 240 ordinary ones have every share within 0.7 of a percent (5 more cannot be
      told apart), 54 of 60 tilted, 55 of 60 half ones and gauges, 59 of 60 apart, and 204 of 219 where there are several
- [x] The numbers printed on a pie are its values where they are what is drawn; where they are not, both numbers are shown as
      a place to check (*David, 2026-12-30*). Its legend is found by the same press
- [x] It says which figures it doubts: after several pictures `plottracer read` names those that have something to check. Of 145
      published figures, 78% of those with nothing to check were read right, and 32% of the others
- [x] Bars: none that is found is dropped, white ones are read, and bars that touch are each in their own category. A
      category with no bar is said. Of 59 published bar charts, looked at while this was made, 31 are read right, from 17; of
      72 drawn ones 68
- [x] The numbers printed on bars are their values, as on pies: a wrong one is said, and they are the scale where the value
      axis has no numbers
- [x] Words printed in the plot are no lines or points, and on a scatter plot neither are zero lines, rings and arrows. Whether a
      figure is a scatter plot is asked of the model that knows it. Of 60 published figures not looked at before, 13 are read
      right, from 10 (`docs/v3.8-word-cases.md`)
- [x] An axis that rests on two numbers, or that the other numbers along it do not bear out, is said
      (`docs/v3.8-axis-doubt-cases.md`)
- [x] Flat boxes, caps as wide as their box, and boxes without names under them are read (`docs/v3.8-flat-box-cases.md`):
      18 of 30 published box plots right, 12 before
- [x] A line in pieces is followed in its own ink from one to the next (`docs/v3.8-broken-line-cases.md`)

### 3.7: extraction checked by a second method

- [x] What was read is checked by another way of reading it, and what disagrees is shown: **Check against figure** lays
      the record back over the picture, and asks the model that sees markers. By itself after Auto-extract, or by its button
      after any other way of recording. XY and Line. Cases and measurements: `docs/v3.7-check-cases.md` (*suggested by
      Claude, for David to try and correct*)

### 3.6: lines and points read better, and forest plots

- [x] Bands of three lines and more over each other told apart: the bands' own strengths and the order they lie in are worked
      out from the figure's colors, so each color says which bands it is made of. On 200 newly drawn figures, with three
      bands: 5 of 192 not seen (40 before), 96.9% of the edges found (85.8%), 3.0% of those more than 3 px off (5.2%). With
      two: 98.0% found (94.2%). With one: as before
- [x] Scatter markers read as lines: on 29 of 103 published scatter plots an ink with a frame, an outline or names beside
      its markers was followed as a line, with thousands of points along it. The marker model now says where markers stand
      by themselves. Points off any marker: 22,734 before, 14,106 now, and no figure lost by it; line charts gained too.
      This was also most of what stood here before as markers read into two series
- [x] **Forest plots:** categories down the side, a marker with an interval on each row. A graph type of its own, read
      whole by itself, names and intervals too (`docs/v3.6-forest-cases.md`). *That it is a type of its own, beside Line,
      is suggested by Claude, for David to try and correct*
- [x] **Broken axes:** an axis that leaves out a stretch, with a number scale on each side of the break
      (`docs/v3.6-broken-axes-cases.md`). Found by automatic axis detection too, where its numbers show it. *How it is
      asked for is suggested by Claude, for David to try and correct*

### 3.5: boxes, and errors typed in

- [x] **Box plots read automatically:** the two whisker ends, the quartiles and the median of every box, upright and
      sideways, filled and not, several to a category. On 629 boxes of 88 published figures: 592 found, 476 with all five
      marks within 3 pixels, 17 found that are none. With nobody helping (`plottracer read`): 15 of 30 figures right,
      where 3.4 had none
- [x] **Candlesticks** by the same method: they are boxes with whiskers too
- [x] **Categories take their names** in `plottracer read`, for bars, boxes and candles
- [x] **Outliers:** the points drawn beyond a box's whiskers, in a series beside the boxes. On 300 figures drawn at random:
      877 of 1120 found within 2 pixels, 27 found that are none; what is missed lies mostly over another. That they are a
      series of their own is *suggested by Claude, for David to try and correct*
- [x] **`plottracer read` recognizes** bubble and mosaic charts without `--type`, by their marks. Stacked bars and
      candlesticks the same way (*suggested by Claude, for David to try and correct*). On 150 published figures none is
      taken for one of these wrongly
- [x] **Error cells that can be typed in:** an error's value typed in the table moves its cap on the figure. Found on the
      way: the error of a bar drawn from its baseline up was exported as a difference from the baseline. Corrected

### 3.4: bands around a line

- [x] **Bands:** the shaded band around a line (a confidence interval, a standard deviation, a range) is read by the button
      that reads error bars, both edges at every point, into the same columns. Cases: `docs/v3.4-bands-cases.md`
      (*suggested by Claude, for David to try and correct*). Measured on 200 figures drawn in random styles
      (`fixtures/bands/many.py`):

      | lines with a band on the figure | edges found | of those, more than 3 px off |
      |---|---|---|
      | one | 98.4% | 0.8% |
      | two | 91.1% | 1.4% |
      | three | 84.9% | 5.5% |

      32 of the bands were not seen at all, most of them where three lie over each other. On 415 published figures
      without a band none was read.
- [x] **Find error bars for AI agents:** the tool `find_error_bars` (*suggested by Claude*)

### 3.3: more kinds of figure

- [x] **Area:** the Map type becomes points, lines and areas, with their lengths and areas, holes and islands, a region's
      outline in one click, and GeoJSON. Cases: `docs/v3.3-area-cases.md` (*the record agreed 2026-10-07; the buttons and
      the words suggested by Claude, for David to try and correct*)
- [x] **Mosaic charts:** each tile by its four edges, read automatically with the columns' names. Cases:
      `docs/v3.3-mosaic-cases.md` (*suggested by Claude, for David to try and correct*)
- [x] **Bubble charts:** each bubble's middle and width, and its size by the figure's own key. Cases:
      `docs/v3.3-bubble-cases.md` (*suggested by Claude, for David to try and correct*)
- [x] **Bubbles beside names, and color as a value:** names on either axis or both, and a value read off the color key,
      as enrichment plots have. Cases 11 to 20 of `docs/v3.3-bubble-cases.md` (*suggested by Claude, for David to try
      and correct*)
- [x] **A picture pasted, dropped or opened over unsaved work** can stand beside it: "Keep both" makes it another figure of
      the project. And **Close** empties the window (*suggested by Claude, for David to try and correct*)

### 3.2: several graphs on one figure

Bars with a line, two Y axes, insets and panels. A figure holds several graphs over one picture, each with its type, its
axes and its series, so which series belongs to which axis is given by where it is, and the export says it. Design and
cases: `docs/v3.2-graphs-cases.md` (*suggested by Claude, for David to try and correct*).

- [x] Add a graph with the same X and its own Y axis, on the same axes, or with its own
- [x] Undo, crop and rotate, projects, exports, and the agents' tools cover all graphs of a figure
- [x] Another program's project with several axis sets opens whole
- [x] Automatic axis detection of a Y axis at the right
- [x] Rows at common X values over graphs that share their X axis

### What Engauge Digitizer did and PlotTracer did not

From its user manual (12.1) against our code, 2026-12-25. Its author stopped in 2022 and removed the repository; others keep
it running.
- [x] **Export at chosen X values** (3.1): every curve's Y at the X values of all curves, of one, or at an even step, in
      one table
- [x] **Several coordinate systems in one picture** (3.2): graphs, below
- [x] **Degrees, minutes and seconds** as axis values (3.1), typed or read from the labels; recorded as decimal degrees
- [x] **Import and export from the command line** without a window (3.2): `plottracer export` and `plottracer read`,
      `docs/v3.2-command-line-cases.md` (*suggested by Claude, for David to try and correct*)
- [x] **JPEG 2000** pictures (3.1)

### More read automatically

- [x] **Automatic axis detection on heatmaps** (David, 2026-11-04), color key included: the corners, values or
      categories, how many columns and rows, and the key's strip and two of its values (branch `heatmap-axes`,
      2026-12-24). A contour figure's color key too, once Colour key is ticked. A key drawn in bands too (3.2): each cell is then the range of its band, `docs/v3.2-banded-keys-cases.md`
- [x] **Labels printed as powers of ten** are read on pictures (2026-12-24). They were refused, or worse read as 101,
      102, 103 on a straight scale
- [x] **Auto-extract for heatmaps and spider charts** (David, 2026-11-29), on the same branch: a heatmap's grid, the
      names beside its columns and rows, and every cell. A spider's series were read once its legend was marked; now
      without one too
- [x] **Smaller models**, on the branch `smaller-models`: 42 MB, was 150. The detector and the graph-type models in 8
      bits, the text reader in 16-bit floats (`models/build.sh`). On 887 published charts 92.4% of the axes are
      within 1%, against 92.8% with the originals, and 21 are wrong against 22; on 197 real heatmaps 94 color keys are
      read, against 91. The first reading takes 0.1 to 0.2 s longer and memory rises some 60 MB; after that the speed is
      the same. The largest file is 29 MB
- [x] **A line's markers recorded as its points** (David, 2026-11-05), on the branch `line-markers`: where a line read by
      Find lines or Auto-extract has markers drawn on it, the card says how many and offers "Keep only the markers"
      (*the wording and the button are suggested*). On 312 published line charts it speaks up on 82 lines; two of three
      of the markers it names lie within 3 px of a point in the benchmark's own data; on nine figures looked at by eye
      nearly all were markers. It misses many: lines read in pieces, dashed lines, and small or JPEG-blurred markers
- [x] An agent's way to keep only the markers: the tool `keep_markers`
- [x] **Series told apart by pattern**, such as a plain and a hatched bar in one color (David, 2026-11-03): Auto-extract
      gives each bar to the legend entry filled as it is, by tone, strength of pattern and its direction. A bar that
      could be two entries', or is none's, is a place to check. On 200 real bar charts with a legend 73.4% of the bars
      are read into their own series, 37.0% before
- [x] **Spider, ternary, polar and contour charts are recognized** when a figure is opened, on the branch
      `more-graph-types` (2026-12-25): they opened as XY before. On 536 published figures checked by hand 445 get the
      right type, or rightly none, and 31 a wrong one (332 and 94 before): spider 47 of 53, ternary 19 of 26, contour 12
      of 33, polar 7 of 15, heatmaps 28 of 33 (13 before), and the common charts about as often as before. Not in today's app
      Taught again 2026-12-26 with 100 more contour and 185 more polar figures, picked by eye: no better on the same 536
      (contour 6 of 33, polar 5 of 15, and 435 right in all), so the first one stays. Contour figures in papers differ more
      from each other than the ones found by searching for them
- [x] *Suggested, from walking the web version cold* (3.1): where axis detection finds no points to fix, it asks whether
      the graph type is right. And "Keep only the markers" is pressed once per series: one press takes all the
      listed ones
- [x] What Auto-extract read as bars and floats (error-bar caps, brackets, the paper between two gridlines) is left out
      and listed: a bar stands on the baseline or in a stack. On the same 200 charts 88.8% of what is read as a bar is
      one (85.2% before), 75 charts come out without a fault (67), and 3 real bars of 4,329 are lost
- [x] **A legend's names read one by one**, each in the box the detector sees it in and with its own sample: 90.0% of the
      names on those bar charts exactly right (74.0% before), and 84.8% on 197 line charts (76.2% before)
- [x] **A line read in pieces is one series** where the legend names it, on the branch `legend-lines`: pieces of an ink
      only one legend entry has are joined along x, with a straight step marked bridged across each gap; what runs
      alongside or stands upright stays apart. On the line charts with a legend 78.1% of the drawn points are followed,
      58.5% before
- [x] Lines told apart by pattern alone (a plain and a dashed line in one color) measured on 38 published figures: 51%
      of the lines are followed, 26% under their own name. With an ink each it is 73% and 58%
- [x] A line that goes on as another where two meet is cut there when its own style changes, solid to broken or
      back: 27.0% of the lines in one ink under their own name (25.5% before), 52.6% followed (51.1%)
- [x] A legend whose samples hold two colors, black lines with a marker of its own color each or black markers on
      colored lines, is told apart by the color that differs (2026-12-24). Of 312 line figures it changed three, the
      right ones: lines read under their own name there 0 to 4 of 13
- [x] Where series in one ink are told apart by their markers, stretches of bare line and dashes are no longer read as
      markers (2026-12-24). On the published line figures read that way, points on no true marker went from 312 of 584
      to 189 of 454, and true points under their own name from 184 to 209. On 58 scatter plots 205 points went, 4 true
      markers among them. Unlike today's app, which still reads them
- [x] Lines in one ink given their own names by the *markers* on them (built 2026-12-27, below): 27% is still the weakest number of all, and
      most of the figures where no line gets its name tell them apart by marker shape, not by dashes. Tried
      2026-12-24: comparing a line's markers with the legend's has little to work on yet, as such lines are read in
      pieces between their markers. Following a line *through* its markers comes first. Tried the same day: filling the
      open markers the legend shows, so that the line runs through them, changed nothing over 312 figures (72.8% of
      own-ink lines followed before, 72.4% after): it mends a lone line and melts overlapping markers together
      Tried the same day: finding each legend marker's likes in the plot and keeping the chain of them the ink joins from
      left to right. On 25 figures it gave 420 of 1398 true points their own name at best, the app 437, so it was not
      built. It does better on some figures and worse on others, and nothing seen tells which beforehand
      Looked at once more 2026-12-27, on the same 25 figures: matching the legend's markers finds only 363 of the 1398 true
      points at all, so no better way of sharing them out can pass the app's 437. Used only for the 28 series the app
      leaves empty it adds 43 right points, and 21 of its 76 lie on no true line. Not built. What is missing is a way to *see*
      markers: a detector trained on them (*suggested by Claude*)
      Built the same day (David: "start on 2"): a small model of our own sees the markers (`models/marker-model/MODEL-CARD.md`),
      and Auto-extract gives each to the legend entry with the same marker, where the legend shows a marker for every
      entry in that ink. It changes 15 of the 312 figures. On them, true points under their own name went from 225 to 416
      of 957, and read points on no true line from 2786 of 19166 to 612 of 10287. Two figures got a little worse
      Reviewed 2026-12-27 and measured again: on the 16 line charts it changes, 481 of 981 true points under their own name
      (242 without it); on the 18 scatter plots, 810 of 923 (732 without it)
- [x] **Photographed, blurred and heavily compressed figures** measured on 200 charts made worse on purpose
      (`benchmark/degrade.py`): 100 line charts, and 100 bar charts of which the 47 with a legend are scored for
      their bars. The lines are from before their pieces were joined:

      | | axis within 1% | points on lines | bars in their series |
      |---|---|---|---|
      | as published | 94.6% | 56.2% | 69.0% |
      | half the resolution | 90.3% | 51.0% | 54.7% |
      | blurred | 89.5% | 49.8% | 40.0% |
      | JPEG at quality 10 | 84.4% | 47.4% | 57.5% |
      | as a photograph (light, noise, no tilt) | 93.8% | 48.1% | 56.9% |
- [x] Bars on blurred figures looked into (2026-12-24): nearly all is lost in the legend, which the detector no longer
      sees at that blur. On charts as published it pairs names and samples in 207 of 209 legends, so nothing was built

### 3.0: the Rust app

**Runs everywhere today's app does**
- [x] Linux: AppImage, `.deb`
- [x] Windows: installer built, installed and started on GitHub, all tests pass (2026-12-25). Not used by a person yet
- [x] macOS, Apple chips: built and started on GitHub (2026-12-25). Not used by a person yet; no Intel version
- [x] On the apt server under the name `plottracer`, as an ordinary update (3.0.0-rc.1, 2026-12-25)
      (the preview package asked for the newest glibc, 2.43, and would have been refused on older systems; since
      2026-12-24 it asks for 2.35, as the AppImage does. Installed over 2.9.8 and started on Ubuntu 22.04 and 24.04 and Debian 12 and 13,
      2026-12-27)

**Gaps against today's app**
- [x] The usual kinds of error bars listed with what they stand for, the one a figure prints first (David, 2026-12-24).
      Not in today's app
- [x] The questions over the window: a title, buttons named for what they do, and no taller than their words (David,
      2026-12-24). Not in today's app
- [x] The models on a graphics card, in the Linux app (2026-12-24, GTX 1650): finding a chart's elements takes 0.25 s
      instead of 0.55 to 0.75, with the same elements on 111 published figures. A card is kept only where it is faster and
      answers as the processor does (brick's Intel graphics is not), and one that fails later is left for the processor.
      Needs glibc 2.38 (Ubuntu 24.04); the app runs without it on older systems. Not tried on an AMD card; not in the Windows
      build yet
- [x] Memory the models had already freed goes back to the system (2026-12-24): after reading a figure 453 MB instead of
      620, and 432 on the card
- [x] Fax TIFFs packed two-dimensionally or as Huffman codes (2026-12-24)
- [x] Annotations in PDFs are drawn, and Hebrew and Arabic come out in reading order (2026-12-24)
- [x] Claude Code connects to the agents' server, and two figures read through it from opening to a saved file (2026-12-24).
      Found there and fixed: axes asked for right after opening were thrown away when the suggested graph type came
      while they were being read. Fixed in today's app too, on the branch
      `ts-detect-after-suggestion`, for its next release
- [x] A program that leaves without signing off no longer keeps the next agent out: after ten minutes of silence its place
      is free (2026-12-26; *the ten minutes are suggested*)
- [x] Speed and memory of both apps on a quiet computer (2026-12-24; brick, drawn in software, models on the processor,
      three runs each, today's app 2.9.6). Empty 339 against 215 MB in Rust; a figure open 523 against 328 MB; after
      reading three figures about 1,550 against 660 MB. Ready to use after 0.76 s empty, against 0.61 s in Rust with
      the figure already open. Axes, legend and Auto-extract together: a bar chart 3.2 against 3.0 s, a line chart 4.5
      against 3.7 s
- [x] The detector looks at a picture once: finding the legend took 2.1 s on a bar chart, now 0.06 s (2026-12-24)

**The web version**
- [x] Remembers settings, the panel's width and the best scores between visits (2026-12-24)

**Before the release**
- [x] The accuracy benchmark run on the Rust app (`benchmark/engine-shim`): on all 1,726 figures of the two corpora
      the Rust readers and today's give the same answer, figure by figure. Lines 69.3% and 92.0%, scatter 93.6% and
      60.8%, as on the accuracy page; bars with the detector 79.3% on the real figures, where the page says 79.5%
- [x] The license for 3.0: GPL-3.0 (David, 2026-12-25). 2.9 stays AGPL-3.0
- [x] The Rust code compared with WebPlotDigitizer's: ours (`docs/cleanroom/review-2026-12-23.md`)
- [x] The recognizable names left over from it replaced in the Rust (2026-12-24)
