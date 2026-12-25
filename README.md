# PlotTracer

[![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-blue.svg)](https://www.gnu.org/licenses/gpl-3.0)

A fully offline, cross-platform desktop application for extracting quantitative data from charts and graphs. Load a figure, calibrate the axes, place or auto-trace points, export to CSV / JSON / Excel / LaTeX / MATLAB / Python / R - no account, no internet connection, no browser required.

![PlotTracer screenshot](docs/assets/shot-hero.png)

> **New: [3.0.0-rc.1](https://plottracer.com/3.0-rc1.html), the release candidate of PlotTracer 3.0.** Rebuilt in Rust, a quarter of the size, and it reads more of the figure by itself. The version to rely on until 3.0 is finished is [2.9.8](https://github.com/katalystnord/plottracer/releases/tag/v2.9.8).

---

## New in 3.0

- **Lighter.** 62 MB to download instead of 249, and less than half the memory after reading a few figures. The screen, the tools and the keys are the same, and projects and settings from 2.9 carry on.
- **Heatmaps read in two presses:** automatic axis detection finds the corners, the columns and rows and the color key, and Auto-extract reads the names and every cell.
- **Spider, ternary, polar and contour charts are recognized** when a figure is opened. Contour and polar are still missed more often than not.
- **Series told apart by pattern,** such as a plain and a hatched bar in one color.
- **Spider charts** read without marking the legend first, **labels printed as powers of ten**, and **legend names read one by one**.

Everything new, with pictures and measurements: [plottracer.com/3.0-rc1.html](https://plottracer.com/3.0-rc1.html).

---

## Why this exists

An enormous amount of quantitative knowledge exists only as figures. Stress-strain curves, load-displacement data, fatigue life plots, statistical distributions, economic time series, dose-response relationships - published in papers, reports, standards, and regulatory filings, locked inside raster images, unavailable for reanalysis unless someone manually re-extracts the numbers. Plot digitization is not an exotic edge case; it is a routine part of working with any published or legacy dataset.

Engineers, analysts, and researchers doing this work need a tool they can trust. That means:

- **Auditable.** The code that computes your extracted coordinates is open and inspectable. A black-box cloud service cannot be independently verified, and a proprietary binary cannot be scrutinized. Quantitative conclusions depend on the integrity of the tools used to produce them.
- **Available everywhere.** PlotTracer runs on Linux, Windows, and macOS, installs from a single binary, and works fully offline, including in air-gapped environments.
- **Honest about precision.** The tool records what the figure actually shows - pixels first, values derived from the calibration - and never fabricates precision the source never carried.

No account required, no data sent to any server, and no dependency on any company's continued interest in keeping the lights on.

---

## Features

**Chart / axes types** - XY, Bar, Polar, **Spider / Radar** (every spoke calibrated separately, so each axis keeps its own range), **Pie / Donut** (calibrated from the *outline*, so the center is fitted rather than clicked - which is what makes a donut, an **exploded slice** and a **tilted 3D** pie readable), **Heatmap** (x and y each independently a *category* or a *value*, with the color key calibrated as a third axis), Ternary, Map (scale bar), Circular Chart Recorder, Histogram (captures true bin *edges*, not just centers), Box Plot, **Span chart** (a bar that floats clear of the axis - a temperature range, a tornado chart - reporting both measured ends, and carrying its own error bars on each end), **Candlestick** (four marks per candle, walked bottom-up by position, with each period's direction *measured* from the body's own color and a single tick to flip a figure drawn the other way round), Line with a categorical X axis. Error bars are **not** a graph type - they are a rail tool, captured on top of whichever series they belong to.

**Getting points off a figure**
- **Read by itself, checked by you.** The graph type is suggested when a figure is opened. Automatic axis detection places the calibration points and reads their values, the legend is found and its names read, and Auto-extract reads every series, on XY, bar, spider and heatmap figures. Every step can also be done, or corrected, by hand.
- Manual point placement, multiple series, drag-to-reposition, arrow-key nudge, click-to-edit values. On a bar or categorical-X figure a **Category** column carries each bar's name - *you* type it, reading the figure's own tick labels; nothing is inferred from the pixels. On a Bar chart the table is one row per category and one column per series, so a grouped figure shows every series at once, and typing a name once updates every series bound to that category. An unnamed bar reads as a **dash, never an invented "Bar 1"** - a placeholder in an export is indistinguishable from a transcription.
- **Auto-extract** (one wand tool): flood-fill (Segment Fill), auto-trace by color (continuous curve *or* scatter markers), a blob detector, and interpolation-assist (guide points + a centripetal spline). A **live mask preview** shows exactly which pixels a trace will capture before you commit, and you can **restrict a trace to a drawn box**.
- **Bars are captured as a drag-box, corner to corner.** A bar's value is its *extent*, not a point on it, so the two dragged corners **are** the measurement - nothing is averaged or centroided away. That covers plain, grouped and stacked bars, and a bar below the baseline reads negative. A bar that floats clear of the axis is a **Span chart**, a type of its own since v2.5 - so Bar means exactly what its name says, measured from the figure's own origin. **Auto-extract by color works on Bar and Histogram** for exactly the same reason: a bar blob's own *bounding box* is its two ends. Box Plot and Line still decline it - a box's five letter-values and a categorical point are not a bounding box - rather than quietly return the midpoint.
- **Spider charts trace along their own axes.** A value on a spider is where the series crosses one particular spoke, so auto-extract walks each calibrated ray and records the crossing - one reading per axis, in that axis's own row. A ray the color crosses more than once records *nothing* and says which axis it gave up on, so the refusals become the worklist rather than a plausible wrong number.
- **Pie charts are captured one click per boundary.** Slices share their edges, so
  the click that closes one sector opens the next, and the first boundary offers to
  close the ring at the end. A pulled-out wedge is measured about **its own tip**
  rather than the pie's center - sliding a slice sideways does not turn it - which is
  worth several points of share on a real figure *and* invisible without it, because
  the slices still sum to 100 either way.
- **Heatmaps are read from a grid, not clicked.** A heatmap's cells are the record, so you set an adjustable grid of boundaries - detected from the figure's own drawn rules, or laid down by declaring how many categories an axis has - and every cell is read through the calibrated color key. On a **category axis nothing numeric is typed at all**: you click where the first and last category start and end, and say how many there are. The names you read off the figure travel with the values into the export, and the file says which coordinates are *ordinals* so nobody mistakes band 3 for 3 mm.
- **In a heatmap the color *is* the value, so every cell carries its own evidence.** Alongside the number, each cell reports the interval it cannot be told apart from, how far its color sat off the key, how much of the cell was actually that color, and whether it sits against the key's limit - a cell whose data ran past the key is exact, uniform and **clipped**, which no amount of color accuracy can recover. A key drawn as a handful of **discrete bands** is refused by name rather than being averaged into a number the figure never printed.
- Grid-line removal to clean a busy plot first.

**Analysis** - curve fitting (polynomial degree 1-9, plus exponential, power-law, logarithmic, Gaussian and logistic models solved by Levenberg-Marquardt; optional x-range), geometry & statistics (arc length, enclosed area, curvature), and a Check-Calibration overlay that draws the calibrated axis box back onto the image.

**Measurements** - distance, angle, area, slope, and a px→real-unit "Set scale" reference, kept as a separate collection from the series data.

**Images & documents** - PNG, JPG, GIF, BMP, WEBP, SVG, **PDF (multi-page)**, and **TIFF / multipage TIFF** (historic scans). Rotate, flip, crop, and fine-angle deskew - all undoable.

**Multi-figure projects** - one project holds several figures (e.g. every page of a paper), each with its own image, calibration, graph type, and series; flip between them and extract another from the retained source.

**Export** - CSV, TSV, JSON, **OpenDocument (`.ods`)**, Excel (`.xlsx`), LaTeX, MATLAB, Python, R (`data.frame`), plus a WYSIWYG PNG of the digitized figure. Any text format can be saved to a file or copied straight to the clipboard. Exported numbers report at a sensible precision (never finer than the pixel grid), and fitted curves export as their own labeled blocks. Where a series has them, exports also carry a **role** column - `anchor` for a point you judged by eye, `interpolated` for one the app filled in between - so the provenance the project file keeps survives the hand-off to someone else.

**Durable record** - undo/redo across everything, project save/load as a self-contained `.zip` (optionally bundling the source PDF/TIFF), and **one-way import of projects written by other digitizers** - the format is recognized from the file's own bytes, never its name, and more formats are added as entries in one registry. Import only: PlotTracer does not write other tools' formats, and could not carry a third of what it records into them.

**AI agents, if you want them** - an agent on your computer can work in the PlotTracer window over MCP, in plain view and in rounds you approve. Off until you turn it on; see [Connect an AI agent](#connect-an-ai-agent).

**Fully offline** - no account, no telemetry, no cloud calls. PlotTracer itself sends nothing anywhere; if you connect a cloud AI agent, what the agent looks at goes to its provider.

### Mouse & keyboard

| | |
|---|---|
| Left button | the active tool (place / calibrate / trace / measure …) |
| Ctrl + Left, or Middle button | pan |
| Scroll wheel | zoom |
| Right-click | quick context menu (delete point, edit value, fit to view, …) |
| `Enter` | accept the current step (apply crop, finish area, run calibration) |
| `Esc` | back out of the current step / clear the selection |
| `Del` / `Backspace` | delete the active point or measurement |
| `0`-`9` | switch tools (mirrors the rail) |
| Arrow keys | nudge the selected point/handle (Shift = coarse) |
| `Q` / `W` | step to the previous / next point |
| `Ctrl+Z` / `Ctrl+Shift+Z` | undo / redo |

---

## Download and install

Installers for **Linux** (AppImage + `.deb`), **Windows** (`.exe`), and **macOS** (`.dmg`, for Apple chips) are on the [releases page](https://github.com/katalystnord/plottracer/releases):

- **[3.0.0-rc.1](https://github.com/katalystnord/plottracer/releases/tag/v3.0.0-rc.1)**, the release candidate of 3.0
- **[2.9.8](https://github.com/katalystnord/plottracer/releases/tag/v2.9.8)**, the stable version, and the last of PlotTracer 2. Its code is in [plottracer-ts](https://github.com/katalystnord/plottracer-ts).

> The mac and Windows builds are currently **unsigned** - on first launch macOS Gatekeeper needs a right-click → *Open*, and Windows SmartScreen a *More info → Run anyway*. Code-signing is a planned follow-up.

### Linux - AppImage

```bash
chmod +x PlotTracer-<version>-x86_64.AppImage
./PlotTracer-<version>-x86_64.AppImage
```

### Linux - deb (Debian/Ubuntu)

```bash
sudo apt install ./plottracer_<version>_amd64.deb
```

It takes the place of an installed PlotTracer 2 and keeps its settings. To go back, install 2.9.8 again. Both need glibc 2.35 or newer (Ubuntu 22.04, Debian 12).

---

## Connect an AI agent

Since 2.8 an AI agent on your computer can work in the PlotTracer window over MCP (the Model Context Protocol). Every step it takes shows on screen, and it waits for you after each round of steps unless you let it go on by itself.

1. In PlotTracer, open **Settings ▸ Agents** and turn on **Let agents use PlotTracer**.
2. Choose the **Folder agents may open from**. An agent can open figures there and nowhere else. Turn on **Agents may save into the folder** if it should write its exports there too.
3. Press **Copy settings** and paste the block into your agent's MCP configuration. It looks like this, with your own token:

   ```json
   {
     "mcpServers": {
       "plottracer": {
         "type": "http",
         "url": "http://127.0.0.1:47821/mcp",
         "headers": { "Authorization": "Bearer <token>" }
       }
     }
   }
   ```

Where it goes, for the clients we have tried:

- **Claude Code:** save it as `.mcp.json` in the folder you start `claude` from, or pass the file with `claude --mcp-config <file>`. `claude mcp list` should then show `plottracer` as connected.
- **Pi:** add the `plottracer` entry to Pi's `mcp.json`, with `"exposure": "direct"` in it so the tools are offered to the model as tools.

Other MCP clients that speak Streamable HTTP should take the same entry.

Good to know:

- The server listens on this computer only (`127.0.0.1`, port 47821) and only while the switch is on. Set `PLOTTRACER_MCP_PORT` before starting PlotTracer to use another port.
- The token is kept with your settings, so the block stays valid when PlotTracer restarts. A client without it is refused.
- One agent at a time. A second one is refused while the first is connected.
- The agent never places a calibration point by hand: you check the points Automatic axis detection placed and press Calibrate. For a pipeline with no one at the machine, turn on **Agents may calibrate without me**.

---

## Build from source

PlotTracer is written in Rust. With [Rust](https://rustup.rs) 1.96 or later and a C++ compiler installed:

```bash
git clone https://github.com/katalystnord/plottracer.git
cd plottracer/rust
cargo run --release -p plottracer-app      # builds and starts the app
cargo test --release --workspace           # every test
```

The models are in the repository. The build downloads ONNX Runtime once.

### Installers

```bash
rust/packaging/build-deb.sh          # .deb       (Linux)
rust/packaging/build-appimage.sh     # AppImage   (Linux)
rust/packaging/build-windows.sh      # .exe       (on Windows, with NSIS)
rust/packaging/build-mac.sh          # .dmg       (on a Mac)
```

---

## Architecture

One program, in layers that each know only the ones above them in this list:

```
rust/crates/
├── plottracer-core/    ← calibration math, data model, and the algorithms that read a figure
├── plottracer-engine/  ← the calibration session, the tools, import, export and project files
├── plottracer-pdf/     ← PDF and multipage TIFF
├── plottracer-models/  ← the ONNX models: text, chart elements, graph type
└── plottracer-app/     ← the window (egui) and the server for AI agents
```

---

## Attribution

The import filters are verified against project files **the other tools themselves wrote** - a fixture we authored ourselves would only prove that we agree with ourselves.

The WebPlotDigitizer files are generated by running WebPlotDigitizer's own code (releases 3.12 to 4.7, fetched at run time) on PlotTracer's own sample figures and ground truth, so they show what that tool actually writes while the content is ours; no WebPlotDigitizer file is committed. See [`rust/fixtures/engine/wpd/PROVENANCE.md`](rust/fixtures/engine/wpd/PROVENANCE.md). Engauge Digitizer's test corpus is GPL-2.0, which is incompatible with this project's GPL-3.0, so none of it lives in this tree. Its reader was instead verified against all 44 of those files **locally**, and the fixtures committed for it are ones we wrote from the format itself.

Several algorithms (flood-fill curve tracing, grid-line removal, curve fitting, geometry/statistics) are **clean-room** reimplementations of ideas from **Engauge Digitizer** (Mark Mitchell, Jason Nicholson; GPL-2.0) - written from the algorithm descriptions, not translated from the C++ source.

PlotTracer also reads **StarryDigitizer** projects (MATO Tomoya; MIT). Its license permits literal reuse with attribution, but none is taken: only the file FORMAT is read, and the reader is our own code.

> StarryDigitizer - Copyright (c) 2021 MATO Tomoya
> Licensed under the MIT License
> <https://github.com/t29mato/starry-digitizer>

The icon set is derived from **Ketcher** by EPAM Systems (Apache-2.0).

Reading text off a figure (category names, axis labels) uses the **PP-OCRv6** tiny text detection and recognition models from **PaddleOCR** (Apache-2.0), run by **ONNX Runtime** (MIT). Both are **bundled**: the models ship as files inside the app, converted from PaddlePaddle's published format to ONNX (`tools/ocr-model/build.sh` in [plottracer-ts](https://github.com/katalystnord/plottracer-ts) reproduces the conversion) and stored in fewer bits, so no part of a figure, and no request of any kind, leaves the machine to read a label. The license texts and notices ship in `rust/models/ocr-model/`.

> PaddleOCR / PP-OCRv6 - Copyright (c) 2016 PaddlePaddle Authors
> Licensed under the Apache License 2.0
> <https://github.com/PaddlePaddle/PaddleOCR>

> ONNX Runtime - Copyright (c) Microsoft Corporation
> Licensed under the MIT License
> <https://github.com/microsoft/onnxruntime>

Finding a chart's parts (plot area, ticks, labels, titles, legend, color key, bars) uses our own detector, also
bundled: **RF-DETR Nano** by Roboflow (Apache-2.0), fine-tuned by us. It was trained on charts from our own generator
and on the **CHART-Info ICPR 2022** PMC training split: figures from CC BY articles in PubMed Central, with annotations
by the CHART-Info organizers under CC BY-NC-SA 4.0 (<https://chartinfo.github.io/>). The weights are part of
PlotTracer, under the GPL; they contain no copy of the training figures or annotations. Its model card is
[`rust/models/figdet-model/MODEL-CARD.md`](rust/models/figdet-model/MODEL-CARD.md).

> RF-DETR - Copyright (c) Roboflow
> Licensed under the Apache License 2.0
> <https://github.com/roboflow/rf-detr>

Suggesting a figure's graph type uses two bundled classifiers: **DocumentFigureClassifier** v2.5 from the **Docling**
project (MIT), and our own fine-tune of it. See [`rust/models/figtype-model/NOTICE`](rust/models/figtype-model/NOTICE).

> DocumentFigureClassifier - Copyright The Docling Contributors
> Licensed under the MIT License
> <https://huggingface.co/docling-project/DocumentFigureClassifier-v2.5>

---

## Contributing

Issues and pull requests are welcome. Please note:

- All contributions must be **GPL-3.0 compatible**.
- The Engauge-derived algorithms must remain **clean-room** rewrites - do not copy GPL-2.0 C++ source.
- PlotTracer records what a figure *shows* and derives values from the calibration; it does not invent or interpret data. Features that would fabricate precision or infer values the pixels don't carry are out of scope by design.

---

## License

GNU General Public License v3.0 - see [LICENSE](LICENSE) for the full text.
