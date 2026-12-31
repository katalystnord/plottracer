# PlotTracer - User Manual

A short, task-oriented guide to getting numbers out of a figure. For features,
install instructions, and keyboard shortcuts see the [README](README.md).

PlotTracer's workflow is: open → capture → calibrate → mark the legend → extract →
correct → export. Each step is one card, and each card holds every way of doing that
step: a click, the guided order, an automatic detection.
They all make the same marks, any of them can finish or correct what another
started, and nothing records which one was used.

The canvas is the figure; everything else floats above it. The left rail holds the
tools, each with its number key: **0** Pan, **1** Edit image, **2** Calibrate, **3**
Legend, **4** Data extraction; then **5** Select, **6** Error bars and the Eraser;
then **7** Measure, **8** Curve fit, **9** Geometry. The top bar is document actions
(open, save, export); the right panel is your extracted data. The ring in the lower
right corner turns while a long operation runs.

---

## 1. Open a figure

**Open Image** (top bar), or drag an image onto the canvas, or paste from the
clipboard (`Ctrl+V`). Supported: PNG, JPG, GIF, BMP, WebP, SVG, JPEG 2000, TIFF, and **PDF**
(multi-page - you pick the page). Zoom with the scroll wheel (⌘/Ctrl+scroll on a
trackpad); pan with the middle mouse button or `Space`+drag;
fit the view with `Ctrl+0`.

A new picture takes the place of the one that is open. While that one holds work you
have not saved or exported, PlotTracer asks first, and **Keep both** opens the new
picture as another figure of the same project; the arrows at the top of the picture go
from one to the other. **Close** (top bar, `Ctrl+W`) puts everything away and leaves an
empty window, after the same question. Each figure of a project keeps the PDF it came
from.

## 2. Capture the figure

Frame the figure in the window (on a whole page, zoom and pan to it) and press
**Capture figure**. This freezes what is framed as the working image of record -
what you see is what you captured - so the data always traces back to a stable
source. Edit image's crop can cut it down further later. With a PDF, the captured
figure and its page are remembered in the project, and the calibration card says
whether the figure is **drawn** in the PDF, a **picture**, or partly each: a drawn
figure is read from its drawing, exactly, by the tools that can (Find lines,
markers, bars, the axes' labels), and past 100% zoom it is redrawn sharp.

**Edit image** (`1`) turns and trims the figure: **Rotate ↺ / ↻** and **Flip
H / V** in quarter turns, **Crop...** to a dragged rectangle (the area to keep; then **Apply crop**), and
**Straighten** a scan by up to 15 degrees with the slider and **Apply**.
**Auto-straighten** sets the angle from the X axis's calibration points once an XY
chart is calibrated. Calibration points, data points and measurements move with the
image, so no value changes. To leave something out of the reading without changing
the picture, use **Mask an area** on the Legend card (section 4).

## 3. Choose the graph type and calibrate

Pick the graph type from the **card picker** in the top bar - each type shows its
own icon, so a bar chart and a histogram are told apart by their shape rather than
by reading two similar names. The types are **XY** (linear/log/date), **Bubble**, **Contour**,
**Bar**, **Span chart**, **Stacked bar**, **Mosaic**, **Polar**, **Spider / Radar**,
**Pie / Donut**, **Heatmap**, **Ternary**, **Area** (maps and
micrographs), **Circular chart recorder**,
**Histogram**, **Box plot**, **Candlestick**, **Forest plot** (names down the side,
a marker with an interval on each row), or **Line** (categorical X).

PlotTracer looks at a picture the moment it is opened, dropped or pasted, and at a page
of a document once its figure is captured, and may **suggest** a graph type: that type's
card in the picker is outlined green with **Suggested** under its name. While nothing has
been done to the figure yet, the type switches to it. A type you pick yourself, even the
same one, is your choice and is never overridden. It can suggest XY, Bar, Box plot, Pie, Area, Heatmap, Spider,
Ternary, Polar and Contour, and says nothing when it is not sure or when the figure
is of a type it cannot name. Polar and contour figures are the ones it misses most.

The picker is grouped by what the data **is**, not by what the chart looks like:
Bar, Span chart and Stacked bar share a row because all three measure an extent
against a baseline, while the box plot and the candlestick sit under them because
both name several values at one category. A histogram sits with them because it
describes a distribution rather than a set of separate magnitudes.

Error bars are not a graph type - they are **rail tool 6**, captured on top of
whichever series they belong to.

The **Calibration** card opens after Capture figure. It is always on screen, at
least folded, so you can always see whether the figure is calibrated; clicking
**Calibrate** on the rail unfolds it.

**The data area comes first.** Drag a box from one corner of the plot to the
opposite corner: that is where the automatic tools search, so labels, titles and
axes outside it are never read as data. It never stops a point you place by hand
and never cuts the record. Its four square grips can be dragged while the card is
open. (Measured: with no data area, Find lines took the labels, title and axes for
lines on every bundled figure tried.)

**Then the calibration points, on labeled tick marks.** For XY, two X points and
two Y points: click a labeled tick mark on the X axis and enter the number printed
there, then a second one with a different number, and the same for Y. **Common
origin** shares one point between X1 and Y1 when the corner where the axes meet is
labeled on both. A **category axis** (Bar, Stacked bar, Line with categories, Box
plot, Candlestick, Span chart) is calibrated on two tick marks too: **Cat 1** where
the first category's tick mark meets the axis line, **Cat n** where the last one's
does, then how many categories the figure has. A bar's value is its end away from 0
on the value axis; only where that axis has no 0 (a log axis, or one that starts
above 0) is the line the bars stand on measured at Cat 1. In the **Categories** stage after Calibrate you say whether the
figure draws its ticks at the categories' centers (the default) or between them;
the tick marks move on screen to show which, and Cat 1 and Cat n stay where you
clicked them. On a **Forest plot** these two are **Row 1**, the one at the top, and **Row n**. While you calibrate, the card names this stage last, in gray
("Categories: next, after Calibrate"). Calibrate opens the card straight into it:
the heading reads **Calibrated ✓**, the count ("5 categories") and **Mark
categories**, the button that finishes the step, where **Calibrate** stood; under
it are two rows, **Ticks at** (the two conventions and **Find the figure's own
ticks**) and **Names** (whatever writes the category names: names offered by
detection, or **Read labels from the figure**). Folding the card hides the rows and
leaves the heading as it is. **Mark categories** folds the card to **Calibrated ✓
Categories marked ✓**. A heatmap's card works the same way: its heading reads the
grid's size ("5 × 5 cells") and **Read cells**, and its rows are **Grid**,
**Boundaries** and **Names**. If no grid was found, the heading says "No grid yet",
and **Detect grid** or **Overlay even grid** makes one.

**[Automatic axis detection]**, just under the card's header, does the same walk
for you on XY, Contour, Histogram, Heatmap and the bar family: it sets the data area to the plot's
frame and places every point it can read, each on a labeled tick with the number
printed there (on a bar chart, Cat 1 and Cat n where the first and last category
labels are centered, with the count). On a **Heatmap** it places the outer corners,
says whether each axis holds values or categories and how many columns and rows there
are, and finds the color key with two of its printed values; a count it cannot see
in the cells is left for you. On a **Contour** figure it finds the color key as well,
once **Color key** is ticked. A drawn PDF figure is read from its own text
and drawing; a picture by a chart-element detector and the OCR, offline. Check the
points, move any of them or retype a number, place a missing one by clicking its
chip and then the figure, and press **Calibrate**. On a bar chart, Calibrate then
reads the category names from the same labels and offers them: each appears in
italic under its own tick mark, in the tick marks' purple so it is not mistaken for
the figure's own print, and the Categories stage's **Names** row says how many were
read, with **Use them** and **Check them**. **Use them** writes them all in one Undo step, and
they leave the figure for the table; **Check them** opens the review card to correct
them first. Nothing is written until you do. If nothing could be read, the bottom
bar says no calibration points could be fixed, with the warning triangle. A
message with the warning triangle stays until you pick another tool, open another
figure or change the graph type.

Where the numbers along an axis do not fit the scale read from them, or where it rests on two numbers only, that is said:
compare the scale with the figure before you use the data.

**A broken axis** leaves out a stretch, marked by two slashes or a gap. Tick **Broken X**
or **Broken Y** (**Broken axis** where there is one value axis) and three steps join the
walk: the **break** itself, and two labeled ticks **past** it. Each side is then read by
its own numbers, so the two scales may differ. A bar that goes through the break is one
bar. A number typed in the table that lies in the stretch left out is not taken, as it has
no place on the figure. Automatic axis detection ticks the box and places the break by
itself where at least five numbers show it, two or more on each side; it puts the break
halfway between the numbers around it, so check that against the figure's own mark.

You can click any point's chip and then the figure at any time to place or move
it. **Any change to the calibration loses it** - a moved point, even a one-pixel
nudge, an edited value, an option such as Log X - and **Calibrate** sets it again.
While the figure is not calibrated the data table keeps its rows and grays out
the values.

**Spider / radar charts** work differently, because the number of axes belongs to
the figure rather than to the tool. You click the **center** and give the value
every axis starts from (0 unless the chart says otherwise), then for each spoke you
click one point of known value on it and type that value and the axis's name - one
click supplies the ray's direction *and* its scale. Use **+ Add axis** for as many
as the chart draws; going clockwise keeps you in step, but nothing forces the order.
Each axis keeps its **own range**, so a chart with tensile strength on one spoke and
a cost index on the next reads correctly with no rescaling.

Capturing then steps round the axes for you: the live one is drawn in magenta on
the figure, the tips bar names it, and your click is recorded where it crosses that
ray - points sit **on** the axis, so what you see is the number recorded. The table
reads one row per axis and one column per series. Click the point on the image,
then type the axis value it represents. A map's degrees can be typed as they are
printed, such as `12°30'W`, and are recorded as decimal degrees. Log and date axes
are options on the card.
When every reference is placed, press **Calibrate**. The card shows **Calibrated ✓**.

**Pie and donut charts** are read by two buttons. **Automatic outline detection** places points on the rim; press
**Calibrate**, and **Auto-extract all slices** finds the edges of every slice, names the slices from the legend or from
what is printed beside them. A number printed on a slice is its value where it is what is drawn. Where it is not, it is
listed under **Places to check** with both numbers, and so is a sum that is not 100. One slice pulled out of the pie is
measured between the edges of its two neighbors. Tilted pies, half pies, gauges and pies whose slices all stand apart are
read the same way: the options and numbers below are filled in from what was measured. Where a figure has several pies, add
a graph for each; the button takes the next one that has none. A donut of several rings is read by hand, as follows, and so
is anything you want to correct.

By hand a pie is calibrated from the **outline**, not from the center.
Click three or more points around the rim - three fit a circle exactly, five or more
fit an ellipse and let the app tell you how well the rim really is one - and the
center is worked out from them. Nothing asks you to click the middle, because a
donut has no middle to click. The fitted rim and a crosshair at the fitted center
are drawn back over the figure, so you can see whether the fit landed before you
record anything.

Then two numbers, both prefilled with the answer for an ordinary pie:

- **Total** (`100`) - what the whole circle is worth. Leave it and the slices read
  as percentages; type the figure's own total (the number printed in a donut's
  hole, say) and they read in its units. The unit is yours; the whole circle is
  always all of it.
- **Sweep** (`360`) - how much of a turn the chart actually draws. A half-pie or a
  gauge is a smaller sweep, and getting it wrong silently halves every value, so it
  is measured rather than assumed.

Tick **Tilted / 3D pie** for a chart drawn in perspective. The top face of a 3D pie
is a complete ellipse - the extrusion hides none of it - so it is fully recoverable,
and it matters: read flat, a tilted 7% slice can read 13%, *and the slices still sum
to 100*, so nothing looks wrong. In true perspective the slices meet a little above
the middle of that ellipse. **Slices meet above the middle (%)** says how far, in
percent of its half height; it is measured for you, and `0` is a pie drawn without
perspective.

Capture one click per boundary. Slices share their edges, so the click that closes
one sector opens the next - a ten-slice pie is ten clicks, not twenty, and no line
gets measured twice. Clicks near the rim are tidied onto it; this never changes a
reading, because a slice's value comes from the *angle*, and moving a point straight
out along its own radius does not change its angle. That is also why a **donut**
needs no special handling: click any ring you like, at any radius, and one
calibration reads them all.

When you come back round, the first boundary offers **"click to close the ring"** -
click it and the last sector completes without opening another. Nothing closes the
ring for you, because only the figure knows whether it should: a half-pie does not.

**Exploded slices** - a wedge pulled out of the pie - use the **Exploded slice**
button in the bottom-right of the canvas. It folds out three steps: click the
slice's own **tip**, then its two edges. The reading is then taken about *that* tip
rather than the pie's center, which is the whole of what explosion needs, since
sliding a wedge sideways does not turn it. This matters more than it looks:
measured against the shared center instead, a 27% slice reads about 23% - and the
figure still adds up to 100, so the error is invisible. The button arms **one**
slice; the next sector goes back to the pie's center.

**Polar charts** are calibrated from the center and two known points, and the card
asks one question about the figure first: **Shape - Circular, or Tilted or
squashed.**

Leave it on **Circular** for an ordinary polar plot. Click the center, then two
points along one spoke whose radii you know, and give each its value. That is the
whole walk.

Choose **Tilted or squashed** when the figure's rings are ellipses rather than
circles - a chart rescaled to fit a column, printed from a squashed layout, or
photographed off a page. The walk then asks for two more things, because those are
what the shape costs: P2's **angle** as well as its radius, placed at a *different*
angle from P1, and the **radial value at the center** (usually 0, and printed on
most figures). Two points at different angles are exactly enough to measure the
frame the figure was drawn in, so radii and angles are then read through the
figure's own shape rather than through an assumed circle. On a test figure
squashed to 60% of its height with a shear, readings came back within about 1% of
the true values; read as a circle, the same figure is wrong everywhere at once,
and nothing on screen says so.

The **Direction** setting is offered only for a circular figure. On a tilted one
the two angles tell PlotTracer which way the chart runs, so it is measured rather
than declared - and a setting that cannot change anything is not shown.

**Ternary diagrams** take all three corners, and all three are used. The reading is
the composition of the pixel within the triangle you clicked, so a diagram drawn as
a right-angled triangle - an ordinary convention - reads correctly rather than
being read as though it were equilateral. Three corners in a line are refused: a
triangle with no area has no interior for a composition to sit in.

## 4. Mark the legend

**Legend** (`3`) has three buttons. **Mark legend**: drag a box round the figure's
legend. **Auto detect legend** finds it for you (if it finds nothing, the bottom bar
says so). **Mask an area**: drag a box over anything else that is not data - text,
arrows, an inset, a reference line. The legend and a masked area are rectangles
laid over the figure, shaded in two colors: the picture stays as it was, every
reader leaves them out, and their corners can be moved while the card is open. A
marked legend is masked by itself. What is read from the legend (each entry's name
and the color beside it) is used to name series and by the automatic extraction;
only the legend's corners are shown.

## 5. Extract the data

**Data extraction** (`4`) is one card for every way to get points. When it opens
no tool is picked; pick the one that suits the figure (a tool that does not apply to
the graph type is grayed).

- **Auto-extract all series** reads every series the legend names, each with the
  tool that suits it, into a series of that name: a line in the legend with Find
  lines, a marker with Color trace's Scattered points, a bar with the type's own
  shapes. Series drawn in **one ink** are told apart by their **line style**: the
  ink is read once, each line's pattern of dashes and gaps is measured and matched
  to the legend sample it looks like (solid, dashed, dash-dot, dotted, or any other
  pattern), and the pieces of each series are joined into one line. A line that is
  alone in its color is one series too: its pieces are joined, each gap marked
  **bridged**. **Bars** in one color are told apart by their **pattern**: a plain and
  a hatched bar each go to the legend entry filled the same way, and a bar that could
  be two entries', or is none's, is a place to check. Scatter series
  in one ink, and lines in one ink where the legend shows each with a marker of its
  own, are told apart by their **markers**: each marker goes to the entry
  whose legend marker it looks like, and the markers are the series' points. A line that was found in pieces is followed
  along its own ink from one to the next; where nothing is drawn between them, the gap is marked **bridged**. An
  entry whose markers look nearly as much like another entry's has one place to check
  saying how many (move any that are wrong with **Move selected to**), and so has one
  with markers like none in the legend. A short report
  says what each series' read found, one line each; every problem (a line no
  sample matches, a piece that runs alongside its series' line, an entry whose
  style no line has, entries whose styles cannot be told apart) is listed once,
  under **Places to check**. One **Undo** takes the whole read back. Pressed again,
  it replaces what it found before.
  **With no legend marked**, the series are what the figure draws inside the data
  area: on a bar chart, each bar color; on a line or scatter chart, each ink,
  read as a line where it runs in one long piece and as points where it is many
  small markers, also where a frame or an outline is drawn in the same ink, into Series 1, Series 2 and on, the most ink first. An ink's
  lighter edge pixels are part of it, and ink that stays in one small corner (a
  legend inside the plot, an annotation) is not a series. Series drawn in one ink
  come out as one series; mark the legend to have them told apart. On a **Spider**
  chart the figure's own web is searched, with no legend needed.
  On a **bar chart** a number printed on a bar, or at its end, is the bar's value where it is what is drawn. Where one is
  not, the bar keeps what was measured and **Places to check** has both numbers. Where the value axis has no numbers, those
  on the bars give its scale. A category where no bar is seen is listed too.
  On a line or scatter chart, words recognized in the plot are left out. One that is still read as data can be deleted, or
  masked with **Mask an area** before you extract.
  On a **Heatmap** it reads the grid, the names beside it and every cell off the color
  key, as one Undo step; a name you already wrote is kept.
- **Find individual series**: the **Series** row picks the series to read into
  (rename it in place, or **+ Add** one). Then:
  - **Find lines** (XY and Contour) - every line of the picked color becomes its
    **own** line, even where same-color lines cross, touch, run together or are
    cut by their own labels, and each gets its own color on screen. A gap the
    figure drew no ink in (a label, a dash, a crossing) is filled by a fair
    interpolation between the line's ends, marked **bridged**; a **dotted** line is
    read as a line, its dots measured and the spaces between them bridged; a stretch two curves
    share is recorded in **both**, marked **shared**; a spectrum's narrow peaks are
    read through their tips. Where it is unsure it does **not** guess: it leaves
    the pieces apart and lists the place under **Places to check**, including a
    line that stops inside the plot while more of its color lies ahead. **Find
    this line** takes just the line you click. On a **Contour** figure it also
    reads each line's label: *"The label reads 0.4"* is offered beside the line's
    **Level**, and **Use** makes it the level (exported as `Level from: label`).
    **Fill in the other levels** fills unset lines in equal steps from the ones you
    set, and says so if the levels are uneven. Pressing Find lines again replaces
    the lines the last press found (a line you renamed is kept).
  - **Color trace** - every pixel of the picked color inside the data area, in
    one pass; on XY and Contour it reads markers (one point per marker, and markers
    drawn over each other taken apart into one point each), where Find lines reads
    the lines. On Polar, Ternary, Area and the circular chart recorder,
    where Find lines does not run, its **Shape** choice reads a curve or scattered
    points. The series then **takes that color**.
  - **Fill a region** - click one point on a solid curve; it spreads along the
    connected ink inside the data area.
  - **Follow guide points** - for monochrome, dashed or overlapping curves that
    color cannot separate: click a few guide points along one line and a spline
    fills the rest. The guide points are your record; the fill is marked as derived.
- **Trace by hand: Place points** - click along the curve. A zoom loupe follows the
  cursor for precision. This is the reliable default and works on anything.
- **Split a line** - click a line where it should become two.

The color Find lines and Color trace read is shown at the bottom of the card,
beside a small crop of the figure where it was picked, with **Pick from image**.
Every automatic tool shows you what it captured, and one Undo takes it back.

**Bars are captured as a drag-box.** With **Place points** on a Bar chart you
press at one corner of a bar and release at the opposite one. A bar's value is one
point, its end away from 0 on the value axis; the bar is drawn down to 0 only to be
easier to read, and the two corners say which end that is. Plain and grouped bars
work this way, and a bar below 0 reads negative. A bar that floats clear of the axis belongs on a **Span chart**
instead: Bar means measured from a baseline, so a bar that never reaches one
reports a note rather than a plain reading. A plain click places one corner and leaves the bar half-captured -
its row shows a dash until you place the other.

**Color trace also works on Bar, Histogram and Span chart**, for the
same reason: the blob's own *bounding box* is its two ends, so nothing is
averaged or centroided away. It is grayed out for **Heatmap**, **Line**
(categorical X) and **Pie / Donut**: a matrix, a categorical point and a slice
are none of them a bounding box. A pie and a heatmap have readers of their own, and a
Line is read whole:

**A line over names is read at each name.** On a **Line** figure, whose bottom axis
carries names instead of numbers, **Auto-extract all series** follows each line and
records its height at every name, one point to a name. Lines may cross, and names
may be printed at a slant; each keeps its own words. One point by itself is placed
with one click, as before.

**The rows of a forest plot are read whole.** On a **Forest plot**, Auto-extract and
Color trace find the marker of every row and both ends of its interval. The marker is
the row's value; the ends are its error, *Interval upper* and *Interval lower*, or
under the name typed in the Error bars card. An interval that ends in an arrow goes on
past the plot, so that end stays empty. A pooled estimate drawn as a wide diamond has
its ends at the diamond's points. The first row is the one at the top.

**Boxes and candles are read by the marks they are drawn with.** On a **Box plot**
or a **Candlestick**, Auto-extract and Color trace find every box, standing or
lying, filled or not, and record its five marks (a candle's four), each at the
middle of the line drawn for it. A whisker is followed over its dashes to its end.
The points beyond the whiskers go to a series of their own, named after the boxes'
("Dry outliers"), any number to a category; by hand, **Place outliers** beside
**Place points** records them. A mean drawn in the box is not taken
for the median. With a legend, a box goes to the entry whose sample is filled as it
is, so white boxes and gray ones in one outline come apart. With no legend, boxes
that share a category are told apart by color, and otherwise all of them are one
series. A box whose median cannot be told is recorded without it, and the card says
so. Look the marks over: each can be dragged, or nudged with the arrow keys.

**Bars are found whole by the chart-element detector.** On a picture (not a figure
drawn in a PDF, which is read from its drawing), Color trace and Auto-extract ask
the detector, offline, where the bars are. Where it is sure of any bar, each of its
boxes is one bar, placed once with the detector's edges, and it goes to the color
that fills most of it: a hatched bar, which the color read would find in pieces,
is placed whole, and a box mostly of another color, or outside the data area, is
not placed. Where the detector is sure of no bar, the bars are read by color alone,
as before. The first press on a figure loads the detector and can take a few
seconds.

**A stacked bar chart is its own type**, because its segments are connected. You
capture it a series at a time, with the same drag-box - but a segment's bottom is
never a number of its own: it *is* the top of the segment below, and the lowest
segment sits on the baseline. The edge the figure drew once is measured once.

That makes the reported `Value` a **height**, not a position on the axis, which
is the difference from a Bar. A segment running from 2 to 5 reads **3**, and its
`Base` of 2 is shown beside it, derived from the segment underneath. Type a
number into `Value` and it means *this segment is that tall*: the segments above
move up and keep their own values, because their bases moved with it. `Base` is
not editable, because there is nothing there to change that is not the segment
below's top.

Dragging a segment's top on the figure does the same thing: the stack above it
rides with it and keeps its own heights, and it rides straight up or down the
value axis however your hand moved, so a column's corners stay in one line. The
other corner of the box is there to measure the bar's width, so moving it changes
no value.

Order comes from the figure, not from the panel: the segment nearest the baseline
is the first, and each one after it is the next edge outward. So a stack drawn
downward from zero, or one with segments on both sides, needs nothing switched
on.

⚠️ A stacked chart **connects to the baseline**. A column floating clear of it is
a different figure that PlotTracer does not read yet.

**By hand, a box and a candle are walked mark by mark, from the bottom up.** These
two name more than one value per category, so there is no single extent to drag:
you click each mark in turn.

- **Box plot** - five marks: the lower whisker end (Whisker Lo), the lower
  quartile, the median, the upper quartile and the upper whisker end (Whisker
  Hi). A whisker end is where the figure draws it, which is not always the
  data's minimum or maximum.
- **Candlestick** - four: the low, the lower body edge, the upper body edge, the
  high.

A **Span chart** is not one of these. Its two ends are opposite corners, so it is
captured with the same drag-box as a bar, and the lower and upper ends are sorted
by value rather than by which corner you pressed first.

⚠️ The candlestick prompts name PLACES rather than *open* and *close* on purpose,
because which body edge is the open depends on whether the period rose or fell,
and that is not something a click can say. PlotTracer reads it off the figure
instead, by sampling each body's color and grouping the candles into the two
appearances the figure draws, and says what it found on a card at the bottom of
the canvas - *"Read from the figure: 5 rising, 3 falling"*. If it has them the
wrong way round, tick **Swap which color rises** on that card and every candle
changes at once. A figure drawn in a single color has no direction to read, so
every candle is reported rising.

**Spider charts trace along their own axes.** **Color trace** is the
only mechanism offered there, and it does a different job: it walks each calibrated
ray outward and records the value where the series' color crosses it - one reading
per axis, filed into that axis's own row. Where a ray crosses the color more than
once (a grid ring in a similar ink, a second series, a filled polygon's far edge) it
records **nothing** on that axis and names it in the message, because the crossing it
should read is exactly what is in doubt. The same applies where the color runs past
the end of an axis: there is no measured crossing, only the point where the search
stopped, so nothing is recorded and the message says which axis and what to check
(usually a known point calibrated on an inner ring). Those axes stay empty and the
capture cursor lands on them, so what the trace refused is what you are asked for
next. A reading you placed by hand is never overwritten.

### The bubbles of a bubble chart

A **Bubble** chart is calibrated as an XY graph is. Each bubble is recorded by its middle
and its width, and a ring shows on the figure how wide it was measured.

**Auto-extract all series** reads the bubbles, one series for each color or legend
entry, also where they are see-through, drawn in outline, or lie partly over each other.
A bubble narrower than 7 pixels, or more than half under another, is for you to click. **Color
trace** reads the bubbles of one color. With **Place points**, click anywhere on a bubble;
one the tool does not see is drawn by dragging from one side of it to the other.

To turn widths into sizes, open **Legend** (`3`), press **Mark size key** and drag a box
round the key: its circles and the numbers beside them. They are listed on the card. Type
the number of a circle that was not read, or take a circle out with its cross. One circle
is enough, where a bubble's area stands for its size; three or more also tell a chart
whose bubbles are sized by their width. The table then has a **Size** column.
Double-click a size to correct it, and the ring follows.

Where an axis carries **names** instead of numbers, as in the enrichment charts of
biology, choose **Categories** for that axis on the calibration card. Click the first
name and the last one, and type how many there are. The table then says which name each
bubble stands at. **Read row names** and **Read column names** read them off the figure,
and a double-click on a name in the table corrects it.

Where the **color** of a bubble stands for a number, tick **Color is a value, with a
key**. Click two opposite corners of the color key, then two numbers beside it. All the
bubbles are then one series, with a **Value** column. Where the key is drawn in bands of
one color each, the table gives the two ends of the band. **Automatic axis detection**
finds the names and the color key by itself where it can.

### The tiles of a mosaic chart

On a **Mosaic** (Marimekko) chart the width of a column counts as much as the height of
its parts. Where no scale is printed, calibrate on the tiles themselves: the prompts
say how.

**Auto-extract all series** reads the tiles filled with a plain color, one series for each color or legend
entry, and the names printed under or over the columns. **Color trace** reads the
tiles of one color, and with **Place points** you drag from one corner of a tile to
the opposite one. The table has a row for each column with its width and the height of
each tile; double-click a name to edit it. The export gives every tile's four edges, its
width and its height.

### Points, lines and areas on a map or micrograph

On an **Area** figure, calibrated by its scale bar, each series is one of three
things, picked with **Points | Line | Area** on the Data extraction card or over the
table:

- **Points**: each click is a place of its own.
- **Line**: the clicks are joined, and the **length** is shown.
- **Area**: the clicks go round it, the last joined to the first. The inside is
  shaded, and the **area** and the length of the outline are shown.

Changing the kind keeps the points. A click on the line itself puts a point in
between; drag, nudge and delete work as for any point. **Next area** (or **Next
line**, or `Enter`) finishes the one in hand: the next click begins another, in a
series of its own.

**Another ring** gives an area a further outline. One drawn inside is taken off, a
lake in a park; one drawn beside is added, an island. What is shaded is what is
counted.

**Fill a region** on an Area series takes the outline of the region you click, with
names and symbols printed on it left in. The next region you click is an area of its
own.

The export has a row for every point, with its shape and ring, and a second table with
the length and area of each. **GeoJSON** in the Export menu writes the shapes of the
graph in hand for mapping programs. Its coordinates are the figure's own, in the unit
you calibrated, not longitude and latitude.

## 6. Correct

**After Find lines** (a first version - it will sometimes get a line wrong):
- **Check against figure** (beside Split a line, on XY and Line charts) lays
  what is recorded back over the figure and lists where the two disagree: a line that
  goes on without points, a marker without a point, points that are on no marker, and
  points where nothing is drawn. Markers are looked for by their shape, by a model of
  its own, where the reading went by color. Nothing is changed. **Auto-extract all
  series** ends with it; press it yourself after placing or tracing points by hand.
  Points placed some way apart on a line are fine: only what lies before the first and
  after the last is asked about.
- **Places to check** (right panel) lists every place it was unsure - lines
  meeting, pieces left apart, merged ink it could not separate, labels not used.
  Click one to go there; tick it once it is right.
- **Split a line** (Data extraction card) - click a line where it should become
  two. A closed line opens at the cut instead.
- **Join with** (series panel) - joins the active line to another at their
  nearest ends; the gap is bridged and marked as bridged. Two lines with
  different levels are refused.
- **Keep only the markers** (under a line in Places to check) - where a line has
  markers drawn on it, the list says how many were found. This makes the middles of
  the markers the line's points and drops the points between them. With several such
  lines listed, one button over the list does it for all of them.
- **Move N selected to** (Data points header) - moves the points you selected
  with **Select** onto another line, in order along it.
- Two curves swapped at a crossing: **Split** both there, then **Join** the right
  pairs. One **Undo** reverses any of these, or the whole Find lines result.

- **Select** (`5`) - click a point to select it, or drag a box to select a range.
  `Del` removes the selection; the arrow keys nudge selected points (Shift = coarse);
  `Esc` clears. It never selects calibration handles.
- Drag any point to reposition it; drag a calibration handle to re-calibrate live.
- Edit a value directly in the right-panel table, on **every** graph type.
  Typing a number MOVES the datum to match it rather than overwriting the
  reading: on a spider it slides along that axis's own ray, on a heatmap it moves
  along the color key, so the marker and the number can never disagree. A value
  you typed reads in `[square brackets]` wherever it appears.
- **The Eraser** (rail) erases what it touches. Click a point to erase it; drag a
  box to erase every point inside it, in every series, on every graph type (a bar,
  a box or an error bar goes whole). A selection made with Select counts as one
  thing: it stays selected when you pick the Eraser, a click on any selected point
  erases the whole selection in one Undo, and `Del` deletes it there too. A click
  on a point that is not selected erases just that point.
- **Erase one reading** with the Eraser or right-click ▸ Delete point. On a
  spider that removes exactly that axis's reading and leaves the rest of the
  profile standing - the other five axes are separate measurements, not parts of
  one shape.
- On a **Bar** figure the table is **one row per category and one column per
  series** - the same shape as the spider table below - so a grouped chart shows
  every series' bars side by side instead of hiding all but the active one. Type
  each category's name from the figure's tick labels (Flax, Hemp, …) once, in its
  row, and every series bound to it shows the new name immediately; the exports
  carry it in a **Category** column. A category with no bar in some series shows a
  dash in that cell.
- Names are **never invented.** An unnamed category reads as a dash, not as
  "Bar 1" - a placeholder in the Category column of an export is indistinguishable
  from a name someone transcribed. Name them from the Categories stage's **Names**
  row (the names detection offers, or **Read labels from the figure**), or type
  each one once, in its row.
- **Every bar is filed by the category it stands in.** On Bar, Span chart, Stacked
  bar, Box plot, Candlestick and Line (categorical X) the categories are part of
  the calibration: Cat 1, Cat n and how many there are. So every series' readings
  line up by category, whatever order you capture them in and whatever a series
  skips; the table shows a row for every category before you capture anything; a
  run of touching same-colored bars can be split at the category boundaries; and
  if two bars of one series land in the same category, the table says so underneath
  rather than quietly showing one of them. If the figure's ticks are not evenly
  spaced, **Find the figure's own ticks** on the **Ticks at** row looks just outside
  the axis for the tick marks the figure draws and moves the ticks onto them; or
  drag any tick mark along the axis.
- On a **Line** (categorical X) figure the same Category column exists, but the
  names belong to individual *points* rather than to shared rows, since each point
  is its own reading.
- On a **Spider / Radar** figure the table is one row per axis and one column per
  series, and every cell is live:
  - **click a value** to type it, or **click a point's cell** to select that point
    on the canvas - including a point in another series, which the canvas
    deliberately keeps inert so a click can never land on the wrong series;
  - **click an empty cell** (`-`) to aim the next capture at that axis. The cell is
    highlighted and the status line names it, so with two gaps you can fill either,
    in any order - useful after erasing a reading, or where the color trace
    refused an axis;
  - **click an axis name** to type it as the figure prints it. The name is optional
    - an axis whose label is illegible is still a real axis, and an unnamed one
    reads as `-` and exports positionally as `Axis 3`.
- **Grid Removal** (top bar) pipettes a color and wipes every pixel within a
  tolerance of it - useful when gridlines run through the curve you are tracing.
  It knows nothing about charts, only about color, which is why it also strips a
  **spider chart's web** while leaving the spokes you aim along: the bundled radar
  example draws its rings a lighter gray than its rays. That separation belongs to
  the *figure*, not to the tool - plenty of radar charts draw both in one gray, and
  there the rays go too. Check the rays survived before you trace, and undo if not.
- **Mask an area** (Legend, `3`) lays a rectangle over anything that is not data.
  It is also the answer to a **legend drawn inside the plot box** (Mark legend
  masks it by itself): a legend's swatches are the series' own ink at roughly the
  series' own size, so no color filter can tell them from the data they describe.
  A masked area is left out by every reader at once - Find lines, the color trace,
  the bar and scatter detection, Fill a region and the label reader - and Find
  lines carries a line across it. The picture itself is not changed.
- **Undo/redo** (`Ctrl+Z` / `Ctrl+Shift+Z`) covers everything, including image edits.

## 7. Multiple series, graphs and figures

- **+ Add** starts another series on the same calibration - each named and
  color-coded, captured side by side.
- **+ Add a graph** (top of the right panel) is for a figure that shows more than
  one: a second Y axis, a line over bars, an inset, several panels in one picture. A
  graph has a type, axes and series of its own, and everything read on it is read on
  those axes.
  - **Same X axis, its own Y axis** keeps the X axis you calibrated and asks for two
    points on the other Y axis. **[Automatic axis detection]** reads that one: the axis
    at the right goes to the graph added for it. On bars it keeps the categories and asks for two
    values.
  - **The same axes** calibrates the new graph at once: a line over the bars, with
    their category names.
  - **Its own axes** starts from nothing, for an inset or a panel.

  Correct a shared axis on one graph, and the others on it go with it.

  The graphs are listed over the series: click one to work on it. The points of the
  others stay on the figure, faintly. Undo, cropping and rotating cover all of them,
  a project keeps them, and **Export: All graphs** writes each under its own name.
- **Extract another graph** re-enters a multi-page source (e.g. a paper's PDF) as
  a fresh figure. Flip between figures with the ◀ ▶ arrows by the calibration card;
  each keeps its own image, calibration, series, and graph type.

## 8. Error bars (optional)

Error bars are **not a graph type** - they are rail tool `6`, captured on top of
whichever series they belong to.

**Find error bars and bands**, at the top of the card, reads the error bars of every series in one
press, on points and on bars, each into its own columns. From every point it follows the
value axis both ways and records each end the figure draws. Nothing is mirrored: a side
the figure does not draw is recorded as nothing, and a cap you already placed is left
where it is. An end it could not find is listed in **Places to check**. The rest of this
section is the same by hand.

**Bands.** The same press reads a shaded band around a line: a confidence interval, a standard
deviation, a range. At every point of the line both edges are recorded, in the same columns an
error bar has, and drawn on the figure as two lines. Bands of several lines may lie over each
other; each line gets its own. Give every such line its points first: its color tells its band from the others. A band inside a wider one gives both, the wider one as
series of their own named "outer", which are exported with **All series**. Where the band runs out of the figure, or its edge cannot be told, nothing is recorded
there and the place is listed in **Places to check**. Put the points on the line first, by hand
or with **Auto-extract**, which says when a band lies around a line.

**Set up.** Open the tool and fill two fields:

- **Error for** - the series the bars belong to. It needs at least one point
  already; an error bar hangs off a data point.
- **Name** - what this uncertainty is called on the figure: `SD`, `95% CI`,
  `SEM`. The card shows what it becomes - two **columns** on the series you are
  already capturing, **SD upper** and **SD lower**. The arrow in the field lists the
  usual kinds with what each stands for, and one the figure itself prints comes
  first; none is picked for you, since the caption usually says which it is. That name is the only
  meaning PlotTracer records; it never decides what your bars represent.

**Capture.** Drag from a data point out to its cap.

On a **Span chart** each end carries its own error: drag from the low end out to
its cap, then from the high end out to its own. The end you start the drag on is
the end the cap belongs to, and each gets its own columns - **Min SD upper**,
**Max SD upper**. A **Box plot** and a **Candlestick** take no error bars at all:
their five and four values already are the spread, so there is no single value
for a cap to be measured from.

- The **start** of the drag snaps onto a point you already placed, so the bar is
  anchored to a real reading rather than to wherever you pressed.
- The **cap** end is never snapped. That end *is* the measurement.
- Drag up or down and the pair records as `upper` / `lower`; drag left or right
  and it records as `left` / `right`, for horizontal uncertainty.

**⚑ The second cap starts as a mirror, and a mirror is not a measurement.** One
drag places a cap on both sides: the one you dragged, and its reflection through
the datum as a *starting position*. On a symmetric figure that is already right.
On an asymmetric one it is reporting a symmetry the figure never drew, and you
have to move it.

**To move a cap where the figure actually draws it:** drag it where it stands.
A cap belongs to its own data point, so it is part of the series you are already
working on - there is nothing to select first. A cap slides only **along its own
bar** - the sideways part of the drag is discarded - so adjusting one can never
tilt the whisker off its datum, however you drag.

Two bundled examples make the difference visible. *Error bars - tensile strength
± SD* is symmetric, so every mirrored cap happens to land correctly. *Error bars -
asymmetric 95% CI* is lopsided at every point, which is the case a mirror
cannot do for you.

A third, *Lines with a band - stress relaxation, 95% CI*, has two lines, each in its
shaded band, to try **Find error bars and bands** on.

**More than one kind on the same point.** Capture a second bar under a different
name and both are kept. An `SD` bar and a `95% CI` bar on the same datum are
separate pairs; deleting one leaves the other standing.

**Typing an error.** Double-click an error's value in the table and type another:
that end of the bar moves there on the figure. An empty cell makes the end that
was missing. An upper end stays above its point and a lower one below it.

**Deleting.** Deleting a cap removes the whole bar it belongs to - that cap and
its opposite number - and leaves the data point. Deleting the data point takes
its error bars with it.

**Export.** The caps leave as **columns beside the value they belong to**, under
the names you gave them, carrying **both** the **absolute positions** and the
**± delta** from each cap to its data point - so a row reads `Value, SD upper,
SD lower, SD upper delta, SD lower delta`. The positions are what was measured
off the figure, so they are the record; the delta is what a plotting library
asks for - matplotlib's `yerr`
and Excel want deltas, ggplot's `ymin`/`ymax` want the absolutes - so neither
reader has to do arithmetic on the record. A row with no cap leaves the delta
blank rather than reporting an error of zero.

## 9. Measure (optional)

The **ruler** tool (`7`) opens a Measure card: **distance, angle, area, slope** -
in the chart's own units, or a scale you set from any known length on the image.
Measurements are a separate collection from your series data.

## 10. Analyze (optional)

Open **Curve fit** from the tool rail to fit a model through a traced series.

| Model | Form |
| --- | --- |
| Polynomial | `y = a₀ + a₁x + a₂x² + …` (choose the degree) |
| Exponential | `y = a·e^(b·x)` |
| Power | `y = a·x^b` |
| Logarithmic | `y = a + b·ln(x)` |
| Gaussian | `y = a·e^(−(x−b)²/2c²)` |
| Logistic | `y = a / (1 + e^(−b(x−c)))` |

The card reports the equation, its coefficients, R² and RMS, and draws the fitted
curve over the figure. **Degree** applies to the polynomial alone and disappears
for the others.

Some models cannot take some data - a logarithmic fit needs every x above
zero, a power law the same, an exponential every y above zero - and PlotTracer says which requirement is unmet rather than returning a
number it cannot stand behind. Use **Restrict** to fit over a chosen x range.

A high-degree polynomial over very large x values is refused for the same
reason. Fitting raises x to twice the degree, so a degree-9 fit over values
around 10¹⁷ overflows before any arithmetic is done, and no coefficients exist
to report. PlotTracer names the degree and the magnitude and suggests the two
things you can change - a lower degree, or x values shifted closer to zero -
rather than drawing a flat line through zero and calling it a fit. Ordinary
figure ranges and date axes are nowhere near this.

**A fit that did not settle says so.** The nonlinear models are solved
iteratively, and a solver that runs out of iterations still returns *something*.
When that happens the card says the curve is where the solver stopped rather than
a result, and the exported `Curve fit` block carries `settled = no` in its own
column, so the caveat survives the hand-off to whoever opens the file. A
polynomial is solved directly and has nothing to converge, so it reads `n/a`.

The fit is always a **separate block** from the record - the traced points are
never overwritten by the model drawn through them.

## 11. Heatmaps

A heatmap is a **matrix**, not a set of points, so nothing on it is clicked as a
data point. You calibrate the two axes and the color key, put a **grid** over
the cells, and PlotTracer reads every cell through the key.

### Three clicks describe the frame

A heatmap's two axes span exactly one rectangle, so **three of its corners carry
the whole calibration** - there is no fourth click to make and no "common origin"
box to tick. The walk asks for them by naming the bands they lie between:

| | |
|---|---|
| **first column × first row** | the near corner |
| **last column × first row** | across |
| **first column × last row** | up |

The second corner also asks **how many columns** the figure has, and the third
**how many rows** - counted off the figure, in the same breath as the click.

Three is not a shortcut, it is the exact number: two points can never define a
2-D frame, and a fourth can contradict the other three. It also means a
**rotated or skewed** figure - a scanned page, a photographed slide - calibrates
with no extra work, because three points describe a parallelogram just as
happily as a rectangle. The one arrangement that cannot work is three clicks in a
**straight line**; that is refused, saying so.

*Where the prompt says "the outer edge" or "the center" of a band, it is telling
you what your figure's own tick marks show - see the tick convention below.*

### Is each axis a category or a value?

Ask it per axis - a heatmap can be category × category (a correlation or
confusion matrix, genes × samples), category × value (named treatments against
time), or value × value (a continuous field). Tick **X is categories** and/or
**Y is categories** on the Calibration card *before* you start clicking, because
it changes what you are asked for.

The three clicks are the same three corners either way; what changes is only what
you **type** at them.

- **A value axis** asks for the coordinate at each of its two ends, as any XY
  chart does, plus the band count.
- **A category axis** asks for **no coordinate at all** - only for **how many
  categories there are**, because the figure never printed a number to type. The
  count is something you read off the figure by counting; the positions it
  implies (0, 1, 2 …) are ordinals, and the export says so.

Both axes are asked independently, so a category × value figure gets a prompt
with one clause of each kind.

The kind decides two more things, and both are about where the cell boundaries
come from.

- **A category axis is also asked where the figure's marks sit** - between the
  bands, or under them. It has to be asked, because nothing numeric is printed:
  the band positions come from your count plus your two clicks, so answering
  wrongly moves every boundary by half a band.
- **A value axis is asked neither.** Its marks are coordinates that fall where
  they fall, its boundaries are in the ink where Detect grid can read them, and
  your two clicks are taken as the extent exactly as you typed them. The
  convention row grays out there, so you can see the question exists and see
  that this axis is not being asked it.

### The color key

Four more clicks. Two say **where the colored strip is** - click where it
begins and where it ends, *along its length*. Two more say **what it is worth**:
click a **printed tick** on the key and type the number printed there, then a
second one. You do not have to hit the colored band for those two - clicking
the tick mark or its label below the bar works, because only the position along
the key is read.

Those are two separate measurements on purpose. "The key's ends are the minimum
and maximum" is a guess, and on a real figure it is wrong by a measurable amount:
the ramp starts where the ink starts, while the printed numbers sit wherever the
figure's tick machinery put them.

Tick **Log color scale** if the key is logarithmic - reading a log key as
linear is wrong by a factor, not by a rounding.

### The grid

The grid is a set of **boundaries per axis**, and every one of them is
adjustable - published heatmaps have rows of unequal height and columns of
unequal width.

- **Detect grid** finds the boundaries in the figure's own ink (drawn rules, or
  the color discontinuities of a continuous field) and *proposes* them. Enter
  **Columns** / **Rows** first if you know the counts and detection will check
  itself against them - and if it finds fewer boundaries than it needs it
  **says so and places nothing**, rather than filling in a plausible grid whose
  cells are silently twice as wide as the figure's.
- On a **category axis** the count you declared has already placed the
  boundaries, so there is usually nothing to detect.
- **Drag any handle** beside the figure to move a boundary; a boundary will not
  cross its neighbor. **+ Column boundary** / **+ Row boundary** adds one in
  the middle of the widest cell - which is where a missed one usually belongs -
  and clicking a handle offers to **Remove** that boundary.

### Names

Only an axis you declared as **Categories** takes names. A value axis's cells
are identified by their measured coordinates, so its half of this is grayed out
and says why.

Two ways in, and they are the two every other category chart offers:

- **Read column names** / **Read row names** on the Grid stage's **Names** row arms the reader.
  Drag a box round the row of labels beside that axis and every name comes back
  at once, one row per band, with the pixels it was read from. Nothing reaches
  your bands until you press Apply, and a row you clear is left alone.
- **Double-click a name in the Cells table** to type one directly. A name
  belongs to the whole band, so editing it in any cell of that column or row
  edits all of them.

The card tells you how many of each axis are named; naming only some is fine,
and the unnamed bands keep their measured coordinates.

### Reading the cells

**Read cells**, on the card's heading, ends the Grid stage: it reads every cell
through the color key, fills the Cells panel and folds the card to **Calibrated ✓**
and how many cells were read (*35 cells read ✓*). Unfold it to move a boundary or
type names in bulk, and **Read cells** is offered again. (You never have to reopen
it just to name a column - click the column's header in the matrix.)

In a heatmap the color *is* the value, so a
wrong cell has no other symptom - no gap in a trace, no misplaced point - and
every cell therefore reports its own evidence beside its number:

| | |
|---|---|
| **range** | the values this color cannot be told apart from |
| color offset | how far the cell's color sat off the key's ramp |
| *n*% of the cell | how much of the cell was actually the color that was read |
| at the key's limit | the color is the key's extreme, so the figure may have **clipped** the value |

The Cells panel says how many need a look, above the matrix. **A clipped cell is
exact, uniform and wrong** - the figure stopped containing the number - and
nothing but that warning can tell you.

Click a cell to pick it. The line above the matrix then names all three of its
coordinates - its column, its row, and its value - and the figure highlights the
square it was read from.

### Correcting a cell

**You are not the only instrument looking at the figure, and neither are we.** A
hatched cell, an asterisk printed over the fill, a label bleeding into the
color, a texture the sampler averages away - your eye reads all of those better
than a color sampler does, and sometimes it is the only thing that can.

So **pick the cell and type the number you can see** - into the value on the line
above the matrix, or into the value column of the Table view. (In the matrix
itself a cell *is* its value, so clicking one picks it rather than opening an
editor.) The cell
moves *along the color key*: what is recorded is a position on that third axis,
exactly as a data point's position is recorded on the X and Y axes. Recalibrate
the key afterwards and your cell moves with it, together with every other cell in
the matrix - it can never drift into quietly disagreeing with its neighbors.

Every value therefore says which instrument read it, in the table and in the
file:

| | |
|---|---|
| **tinted with the figure's own color** | read from the color key |
| **`[59]`**, in square brackets, no tint | read by you |

The tint makes the matrix a miniature of the figure - a shadowed column shows as
a darker band beside numbers that look perfectly reasonable - and a corrected
cell reads as a hole in that pattern. The brackets are the convention from
scholarly editing, where `[x]` means *editorially supplied*; they are also the
half that survives a copy-paste into a spreadsheet, where the color does not.

**Right-click a cell** to switch it back to **Use number from key**, or to edit
your own value again. A value you typed is a measurement, not an override: the
export names its source in a `value source` column rather than hiding the
difference, because a number read from a color ramp and one read by eye go wrong
in opposite ways.

*A cell you read yourself carries no `range`, no color offset and no clipping
flag - those describe inverting a color, and none of them is true of a reading
taken by eye. How much of the cell was one flat color is still reported: that is
a fact about the ink, and usually the reason you looked twice.*

### A color key drawn in bands

Some keys are not a ramp but a few blocks of color with numbers at their edges. A
cell of such a figure tells which band it is in, so each cell is read as the
**range** of its band: "10 to 20". PlotTracer sees by itself that the key is drawn
so; calibrate it as any other key.

The card then has a **Key bands** row with the value at every edge. They come from
the key's two labeled ticks, or from the numbers printed at the edges when
**[Automatic axis detection]** read them. Where the bands are not equally wide in
value (0, 1, 5, 20, 100), double-click an edge and type the number printed there;
every cell follows. A value you type for a cell puts it in the band that holds it.

The export has **value from** and **value to** for each cell, a matrix of each, and
the edges of the bands.

### What PlotTracer will not do here

- **A radial (polar) heatmap** - concentric rings and angular bands, as
  `holoviews`' RadialHeatMap draws them - **cannot be read.** Its own
  documentation puts it plainly: there is no rectangular plot box with corners.
  PlotTracer cannot *detect* this and so cannot refuse it: three clicks on a
  polar figure are three perfectly ordinary points, and the calibration will
  build without complaint and then report a confident number for every cell that
  means nothing. **This one is on you to spot** - which is why the card says, while
  you calibrate, that the Grid stage needs a rectangular grid of cells.
- **A color key whose colors stand for names** (land cover, clusters) is not read:
  the key has to have numbers on it.
- **Monochrome keys work**, and cost precision rather than accuracy: grays sit
  closer together than a color ramp's steps, so the reported range is wider.
  Note that on a gray key a black or white **cell border** is itself a color on
  the ramp, so a border caught in a cell will not show up as a color offset -
  the *% of the cell* figure is what catches it.
- **A regular hatch or stipple over the cells is a known limitation.** A pattern
  covering up to about a third of a cell is read correctly and flagged, but a
  dense regular pattern can line up with the sampling grid and be read as if it
  were the cell's own color. If your figure is hatched, check the flagged cells
  against the key by eye and type in what you read - see *Correcting a cell*
  above.

### Export

Cells export in two shapes, both written: **one row per cell** - `x min`,
`x max`, `y min`, `y max`, `x centre`, `y centre`, `value`, `value source` plus
the evidence columns - and the **matrix** view for readers that want a 2-D array with
coordinate vectors. Both are written because real consumers need each: some
plotting libraries require *n+1* edges and refuse centers, others take centers.
Where an axis is categorical the header says `(category index)` and the names
travel in their own column.

---

## 12. Export

**Export** (top bar) → **CSV, TSV, JSON, OpenDocument (ODS), Excel (XLSX), LaTeX,
MATLAB, Python, R**,
or a **PNG** of the annotated figure. Any text format can also be copied straight
to the clipboard. Choose **Active** (the current series) or **All series**. Values
are rounded to the figure's real resolution - never padded with false precision,
never collapsed to zero - with a full-precision option when you want every digit.
Fitted curves, geometry and measurements export as their own blocks, kept separate
from the recorded points.

**Rows at common X values** (XY). The recorded points of two curves seldom stand at
the same X. Under **Rows at**, the Export menu makes one table instead: one X
column, and the Y of every exported series there. The rows stand at the X values of
every series together, at those of the active series, or at an even step you type
(so many X values a decade on a log axis, every so many days on a date axis).
Between two recorded points Y is read off the straight line that joins them in the
figure, so along a log axis' own scale; past a series' ends the cell is blank. A
series with several Y at one X, such as a loop or repeated measurements, has no single
Y there: the menu names it and leaves it out, and it also names what else the table
does not hold, such as error bars. With several graphs on the figure, those on the same
X axis are in the table too, each on its own Y axis; one with another X axis is named
and left out. That table is not the record, so exporting it does not count as
saving your work.

**The format menu says what each format will not carry, before you pick one.** No
data format carries the figure image, the axis calibration or the source document -
save a project to keep those - and individual formats name their own limits
(MATLAB becomes a cell array once any cell holds text; the flat text formats put
every block in one stream).

**A value you typed reads in `[square brackets]`, on every graph type.** Double-click
a number in the data panel to correct it and the point MOVES to where that reading
really is - through the axis's own scale, so the marker on the figure, the table and
the export can never disagree. The brackets say one thing, and it is the same thing
on a heatmap cell, an XY point and a spider reading: *this number did not come off
the pixels.* It is not a lesser number - your eye reads a printed label, a marker
hidden under another series or a hatched cell better than any sampler does - it is a
reading taken with a different instrument, and the record says which. Move the point
afterwards and the brackets go: the number came off the pixels again.
**The way back to our reading is undo** (Ctrl+Z), and the value says so when you hover
it. There is no "re-read this point", because a point's position is a reading the
figure never held: your click, or the tracer's, and once a typed value moves the datum
the pixels cannot say where it used to be. A heatmap cell is the exception, and for a
reason - its ink never moves, so it can always be handed back to the color key. In the file
the same fact rides in its own `<column> source` column (`user` or `pixel`), which
appears only for a series you actually typed into.

**The Color tool is a second opinion, on every graph type.** It sits with the
ruler under **Measure**: click any pixel and the Measurements panel records what
that ink actually is - a swatch and its hex code - independently of whatever the
active graph type derived from it. Use it to check a bar's color against a
legend, to tell two series apart where a trace merged them, or to read a point a
heatmap's grid does not cover.
Where the figure has a **calibrated color key**, the row also carries the value
that key gives: `#440154 · 12.57`. That is the ruler's own rule one dimension
over - a distance reads in pixels until you set a scale, a color reads as a
color until a key exists. If the key answers one color in two places, which a
diverging key genuinely does, the row says so instead of picking one: an
ambiguous reading is not a number until you resolve it. Color measurements copy
and export like any other, with the color in its own column.

**Guide-point traces carry a `role` column.** If a series was traced with **Follow
guide points**, its export gains a `role` telling you where each number came from:
`anchor` for a point you placed by eye, `interpolated` for one the spline filled in
between your anchors, and **blank** for an ordinary point you clicked yourself with
Place points. Keep only the anchors if you want strictly what a human put on
the figure. The column appears only for series that were traced this way - an
ordinary trace exports exactly as before.

**Save Project** writes a `.zip` containing everything - image(s), calibration,
series, measurements, and the original source PDF - so the whole extraction reopens
exactly, and any number traces back to its figure.

**Open Project** also reads projects written by other digitizers - currently
WebPlotDigitizer `.tar` archives, Engauge Digitizer `.dig` files, and StarryDigitizer
`.zip` projects. There is no separate command for any of them: the format is
recognized from the file's own bytes, never its name, so you open a project the same
way whatever wrote it, and a file no filter recognizes is refused with the list of
the ones that do work.

A project written by another tool can hold several figures on one image - several
coordinate systems, several axis sets. PlotTracer lists all of them and asks
which to open, whichever tool wrote the file, and shows the ones it cannot open
yet grayed out with the reason rather than hiding them. **Import all** opens every
one at once: those on one image become the graphs of one figure.

This is a **one-way** road. PlotTracer reads those formats but does not write them -
a third of what it records (spider spokes and their per-axis scales, point roles,
box-plot tuples, measurement blocks) has nowhere to go in any of them, so offering
an export back would promise a round trip it could not honor.

### From the command line

A folder of projects can be exported, and a folder of pictures read, without opening the window:

```
plottracer export *.zip --to csv                     each project's data, beside it
plottracer export old.dig --to project               another program's project as a PlotTracer project
plottracer read figures/*.png --out read --to xlsx   read each picture, save a project and its data
plottracer --help                                    every option
```

Error bars and bands are recorded with the values. A picture does not say whether they are a standard deviation or
something else, so their columns are called Error; `--errors SD` gives them the name the caption uses.

**export** writes the same file as the Export menu set to every series, with the digits and the decimal point the menu has
from the start, one for each figure of a project. The formats are
csv, tsv, json, ods, xlsx, latex, matlab, python and r. `--out` names a folder, or the file when there is one; `--out -`
prints the text. A file that is there already is left alone unless you add `--overwrite`, and a file that is being read is
never replaced. `--x-values every`, or a step
such as `--x-values 0.5`, gives one table at common X values.

**read** does what the automatic buttons do: it recognizes the graph type (or takes yours from `--type`; bubbles, mosaics,
stacked bars, candlesticks and forest plots are told by their marks), detects the axes
and the legend, takes the names printed along a category axis, and extracts the series. It saves a project for each picture, to open and check, and prints what is
worth checking in it, such as a second Y axis whose series it read on the first one. After several pictures it names
those that have something to check, which are the ones to open first. With `--out -` or a file for `--out`
you get the data alone. A picture whose axes it cannot read is named, with the reason, and gets no file.

On Windows, `start /wait plottracer ...` makes the command prompt wait until it is done.

---

## 13. The Trace Challenge

**Help ▸ Take The Trace Challenge** is a game: four figures (two easy,
one medium, one hard), each already calibrated, traced against the clock. Read each round's instruction, place the
points, and press **Done**; every point missed or placed off its true value adds
time, and the lowest total time wins.

**It is traced by hand.** It tests your eye and your aim, so during a round the
Data extraction card offers **Place points** (and **Split a line** where lines are
the record). The automatic tools stay in their places, grayed, saying *"The Trace
Challenge is traced by hand."*, and Auto-extract refuses for the round.

## 14. Working with an AI agent

An AI agent, cloud or local, can work in the PlotTracer window over MCP (the Model
Context Protocol). It walks the same workflow you do, with the same cards, and every
step it takes shows on screen. Agents are off until you turn them on.

**Turning it on.** In **Settings** (the gear on the top bar), turn on **Let agents
use PlotTracer**, choose the **Folder agents may open from**, and turn on **Agents
may save into the folder** if it should write its exports there. Press **Copy
settings** and paste the block into your agent's MCP configuration: Claude Code reads
it from `.mcp.json` in the folder you start it from, and Pi from its `mcp.json` (add
`"exposure": "direct"` to the entry). The server listens on this computer only, asks
for the token in that block, and serves one agent at a time.

**Calibrating.** An agent never places a calibration point by hand. After it runs
Automatic axis detection, the strip says it is waiting for you: check the points and
press **Calibrate**. With **Agents may calibrate without me** on, it presses
Calibrate itself, and the strip says no person has checked the calibration.

**The agent strip** along the canvas names the agent and lists its steps. **In
rounds** (5 steps unless you change **Steps in a round**), it waits after each round
for **Approve and continue**, **Undo this round** or **Continue automatically**.
**Automatic**, it goes on until you press **Pause**. **Disconnect** ends its session,
and no agent can connect again until you press **Let it reconnect**. Undo this round
takes back only the agent's own steps, never yours.

**When it points at something,** up to nine numbered magenta marks appear on the
figure, each with its sentence in the strip. A key press, a click or switching window
takes them down; a pan or a zoom leaves them up.

---

*PlotTracer is free and open source (GPL-3.0) and fully offline. PlotTracer itself
sends nothing anywhere; if you connect a cloud AI agent, what the agent looks at goes
to its provider.*
