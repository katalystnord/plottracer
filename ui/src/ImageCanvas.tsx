import { Fragment, forwardRef, useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from 'react';
import { WarningLine } from './panels/WarningLine.js';
import Konva from 'konva';
import { Stage, Layer, Group, Circle, Line, Rect, Image as KonvaImage, Text as KonvaText } from 'react-konva';

// Mouse model (David 2026-07-20): the middle button pans the view, so it must NOT
// also drag a Konva shape. Konva's default is [0, 1] (left AND middle) -- restrict
// shape-dragging to the left button so middle is purely a pan. (Ctrl+Left also
// pans; that shares button 0 with marker drags, so it is disarmed per-marker via
// onDragStart below rather than here.)
Konva.dragButtons = [0];

// macOS reserves Ctrl+click for its own context menu, so Ctrl+Left must not pan
// there (see onStageMouseDown). Platform detection lives in ./platform.
import { IS_MAC } from './platform.js';
import { fitToContainer, zoomAt, zoomByFactor, panBy, screenToImage, imageToScreen, isClick, DEFAULT_VIEW_LIMITS, type ViewState } from '../../engine/canvasView.js';
import type { BoxPlotGlyphSegment } from '../../engine/boxPlotGlyph.js';
import type { CandlestickGlyph } from '../../engine/candlestickGlyph.js';
import type { GlyphSegment } from '../../engine/histogramGlyph.js';
import type { AidGlyph } from '../../engine/categoryTickOverlay.js';
import { LIVE_STEP_COLOR, type CalibrationPreview } from '../../engine/calibrationPreview.js';
import type { AgentMark } from './agent/agentMarks.js';
import { computeWhiskerGlyph } from '../../engine/errorBarGlyph.js';
import type { WhiskerGlyph } from '../../engine/calibrationSession.js';
import { pagedDocumentFormat } from '../../engine/pdfDetect.js';
import { bytesToBase64 } from '../../engine/projectContainer.js';
import type { CropRect } from '../../engine/imageEdit.js';
import type { AvoidRect } from '../../engine/loupePosition.js';
import { Loupe } from './Loupe.js';
import { CATEGORY_TICK_COLOR } from '../../engine/categoryTickOverlay.js';
import { fmtValue, rgbToHex } from './format.js';
import { roundToResolution } from '../../core/exportPrecision.js';
import { theme, withAlpha } from './theme.js';
import { reporting } from './asyncAction.js';

// The formats PlotTracer can open, as a human-readable list for tooltips/hints.
// The raster/vector types decode straight through Chromium's <img> (what
// loadImageFromSrc relies on); PDF is opened via pdf.js instead (checkpoint 96),
// so it's listed too. Keep this in sync with electron-ipc.cjs's IMAGE_FILTERS
// (the native Open dialog's extension list) -- two files, one truth, same
// discipline as the preload's MENU_EVENT_CHANNELS allowlist vs its TS type.
export const SUPPORTED_IMAGE_FORMATS = 'PNG, JPG, GIF, BMP, WEBP, SVG, PDF, TIFF';

// Shared message when a file can't be opened -- a dropped/pasted unsupported
// type, or one forced through the "All Files" filter that then fails to decode.
// Names what does work and why the file didn't, rather than failing silently
// (the Parallel-Universe-David "no hidden failures" rule). PDF and TIFF (incl.
// multipage) ARE supported now (B7) -- routed by content to their decoders before
// this ever fires; this only catches a genuinely undecodable/corrupt file.
function unsupportedFileMessage(name: string): string {
  return `Can't open ${name} - PlotTracer reads ${SUPPORTED_IMAGE_FORMATS}.`;
}

/** Decode a `data:<mime>;base64,<payload>` URL to raw bytes -- used to hand a
 * PDF chosen via the native dialog (which returns a data URL) up to Workspace
 * as bytes, the same shape the drop/paste path produces from a File. */
function dataURLToBytes(dataURL: string): Uint8Array {
  const bin = atob(dataURL.slice(dataURL.indexOf(',') + 1));
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}

/**
 * Thin React wrapper around engine/canvasView.ts's pure view-transform
 * math (checkpoint 2 of the engine/ui spike, see CLAUDE.md). This
 * component owns only DOM/canvas plumbing and React state; the actual
 * zoom/pan/click-vs-drag math lives in engine/ so it's framework-agnostic
 * and independently tested. imageSmoothingEnabled is forced off per the
 * zoom-quality fix already noted in CLAUDE.md's Phase 2 history
 * (nearest-neighbor scaling is what a plot digitizer needs when zoomed in
 * on pixel data, not smoothed interpolation).
 *
 * The base image stays plain Canvas2D; the marker overlay (calibration
 * handles, placed points) renders on a Konva layer stacked on top
 * (checkpoint 10/11, see CLAUDE.md) - per the original Product #1 design
 * of Canvas2D for the base image, Konva for the overlay. Since checkpoint
 * 12, the Konva Stage is the interactive surface: wheel-zoom, drag-pan and
 * click-to-add-point handlers live on the Stage (not the plain canvas
 * underneath), because a CSS `pointer-events: none` wrapper - needed while
 * the overlay was non-interactive - blocks Konva from ever seeing an event
 * regardless of its own `listening` flag. A background click/drag (where
 * `e.target === stage`) runs the existing pan/click logic unchanged;
 * a mousedown that lands on a draggable Circle instead bubbles from the
 * shape and is left alone so Konva's own built-in drag takes over.
 *
 * Also renders the floating cursor-following zoom loupe (see Loupe.tsx)
 * while hovering a loaded image, plus a small persistent x/y readout as
 * a fallback for continuous coordinate awareness (CLAUDE.md "Product #1
 * - rebuild design").
 *
 * Since checkpoint 22, an optional `boxPlotGlyphs` prop (image-pixel-space
 * segments from engine/calibrationSession.ts's getBoxPlotGlyphs, computed
 * by engine/boxPlotGlyph.ts) renders as non-interactive Konva Lines on the
 * same overlay layer as the point markers -- converted to screen space here
 * via imageToScreen, same as every marker already is. Decorative only:
 * `listening={false}`, same reasoning as marker labels.
 *
 * Since checkpoint 24, the "Choose Image…" button carries the Ketcher-
 * derived open.svg icon (icons.tsx) alongside its label -- see
 * Workspace.tsx's own header comment for the rest of that checkpoint's
 * icon-toolbar restructuring.
 *
 * Since checkpoint 25 (project save/load, see CLAUDE.md and
 * engine/projectFile.ts), this component is wrapped in forwardRef and
 * exposes an imperative handle (loadImageFromSrc/getImageDataURL/
 * getImageFileName) instead of only the internal "Choose Image…" button --
 * Workspace.tsx's "Open Project" action needs to load an image
 * programmatically (the data URL embedded in a project file, not a fresh
 * native file pick), and "Save Project" needs to read back whichever image
 * is currently loaded, however it got there. The original data URL string
 * is tracked in its own bit of state (imageSrc) rather than re-derived from
 * the loaded HTMLImageElement via an offscreen canvas + toDataURL(), which
 * would silently re-encode/re-compress the image on every save.
 *
 * Since checkpoint 26 (Segment Fill auto-trace, see CLAUDE.md and
 * engine/segmentFillRun.ts), the imperative handle also exposes
 * getImageData(): native-resolution pixel data for the loaded image,
 * needed because the visible <canvas> is drawn at container/view scale
 * (zoomed/panned), not the image's own pixel grid -- flood-filling that
 * would trace at the wrong resolution and shift with every zoom level. A
 * `useEffect` keyed on `image` draws once into an offscreen canvas sized to
 * the image's native width/height and caches the resulting ImageData in a
 * ref, so a Segment Fill click reads the cached buffer instead of
 * redrawing/re-extracting pixel data on every single click.
 *
 * Since checkpoint 27 (Curve Fit panel, see CLAUDE.md and
 * engine/curveFitPanel.ts), an optional `curveFitLine` prop -- already
 * converted to image-pixel space by Workspace.tsx via the axes' own
 * dataToPixel -- renders as a single non-interactive Konva Line, same
 * `listening={false}` decorative-overlay pattern as boxPlotGlyphs.
 *
 * Since checkpoint 28 (Grid Line Removal, see CLAUDE.md and
 * algorithms/gridRemoval.ts), the imperative handle also exposes
 * applyImageTransform(data, width, height): replaces the loaded image with
 * a same-dimensions transformed pixel buffer (Grid Removal's masked
 * output), reusing loadImageFromSrc's own draw-to-offscreen-canvas-then-
 * reload-as-an-<img> approach so the transformed result flows through the
 * exact same display/getImageData/getImageDataURL paths a freshly opened
 * image would -- but skipping the fitToContainer view reset, so reviewing
 * the result doesn't jar the user out of whatever zoom level they were
 * inspecting grid lines at.
 */

/**
 * Where a marker's label sits, and how it is aligned.
 *
 * Without `labelAway` this is the historical fixed offset: up and to the right. With
 * it, the label is pushed along the outward direction (marker minus that point), so on
 * a radial figure the labels fan into the white space outside the rim rather than all
 * leaning the same way into the ink. Right-aligned when it points left, so the text
 * grows away from the marker rather than back across it.
 */
function labelPlacement(
  screenX: number,
  screenY: number,
  gap: number,
  away?: { x: number; y: number },
  below?: boolean
): { x: number; y: number; align: 'left' | 'right' } {
  // ⚑ `below` wins over the outward ray: a marker asking to stagger is telling
  // us its NEIGHBOURS are the problem, which leaning outward cannot fix - on a
  // straight colour key every handle's outward direction is the same direction.
  if (below === true) return { x: screenX + gap, y: screenY + 8, align: 'left' };
  if (!away) return { x: screenX + gap, y: screenY - 20, align: 'left' };
  const dx = screenX - away.x;
  const dy = screenY - away.y;
  const len = Math.hypot(dx, dy);
  // Dead on the point it should flee: no direction to use, so keep the old behaviour.
  if (len < 1e-6) return { x: screenX + gap, y: screenY - 20, align: 'left' };
  const ux = dx / len;
  const uy = dy / len;
  const reach = gap + 6;
  const leftwards = ux < 0;
  return {
    x: screenX + ux * reach,
    // Konva Text is positioned by its TOP edge, so half the line height centres it on
    // the ray instead of hanging below it.
    y: screenY + uy * reach - 7,
    align: leftwards ? 'right' : 'left',
  };
}

/* ⚑ `CanvasMarker` and `SeriesLine` now live in `engine/canvasOverlays.ts`, with
 * the code that DECIDES them (v2.1, the Workspace split). They are pure data
 * shapes -- what to draw, never how -- so they belong beside the decision, not
 * beside the renderer. Re-exported here so every existing import site is
 * unchanged. */
import type { CanvasMarker, SeriesLine } from '../../engine/canvasOverlays.js';
import type { ChallengeReveal } from '../../engine/traceChallenge.js';
export type { CanvasMarker, SeriesLine };

/** An on-canvas measurement drawing (checkpoint: measure). Geometry is in
 * image-pixel space, like every other overlay here; converted to screen space
 * at render. A line/polyline through `points` (closed for an area), a dot at
 * each vertex, and a `label` anchored at `labelAt`. Non-interactive. */
export interface MeasureOverlay {
  id: string;
  points: { x: number; y: number }[];
  closed?: boolean;
  label: string;
  labelAt: { x: number; y: number };
  color?: string;
  /** Fills a closed shape: a masked area is shaded so it reads as covered (v2.7). */
  shade?: string;
  /** Drawn only: its corners take no click. The data area, the masked areas and the legend (v2.7) are rectangles,
   * not measurements, and a measuring click on one of their corners was swallowed (found by the data area's tests). */
  inert?: boolean;
}

/** The Select tool's four sub-modes (v1.1 #6, mirroring Ketcher's select
 * multi-tool). 'rectangle' and 'lasso' bear a background gesture; 'point' and
 * 'series' are click-only (a marker click selects one point / the whole series). */
export type SelectGesture = 'rectangle' | 'lasso' | 'point' | 'series';

/** ⚑ The same violet the CATEGORY TICKS use, which the heatmap's handles now
 * take too (Workspace's HEATMAP_GRID_COLOR aliases it): the line you see and the
 * dot you grab have to read as one thing, or the handle looks like a stray data
 * point - and a boundary placed on an axis is the same mechanism whether the
 * figure is a bar chart or a matrix, so it should not be a different colour. */
/** ⚑ THE SHARED STRUCTURE VIOLET, imported rather than restated. This was a
 * SECOND constant holding the same hex as `CATEGORY_TICK_COLOR`, which is
 * exactly the duplication the "reuse the tick graphics" instruction was about -
 * the shapes were reused and the colour was copied. Kept as a local alias only
 * so the many `GRID_OVERLAY_COLOR` uses below still read as "the grid's colour". */
const GRID_OVERLAY_COLOR = CATEGORY_TICK_COLOR;

interface ImageCanvasProps {
  /** v2.7 V30: the part of a drawn PDF figure in view, redrawn sharp from the
   * PDF, and the region of the picture it covers. Painted over the picture
   * only; every reader keeps reading the picture's own pixels. */
  sharpLayer?: { canvas: HTMLCanvasElement; region: { x: number; y: number; width: number; height: number } } | null;
  /** Markers to overlay, in image-pixel space (not screen space). */
  points?: CanvasMarker[];
  /** Per-series connecting polylines drawn beneath the markers (checkpoint 131). */
  seriesLines?: SeriesLine[];
  /** Box-and-whisker glyph segments (one array per completed tuple), in
   * image-pixel space -- see engine/calibrationSession.ts's getBoxPlotGlyphs. */
  boxPlotGlyphs?: BoxPlotGlyphSegment[][];
  /**
   * ⚑ Candlestick overlays (v2.5). Not folded into `boxPlotGlyphs` because a
   * candle carries one thing a box does not: WHICH WAY the period moved, which
   * the figure draws as a filled or hollow body. Passing it as plain segments
   * would drop exactly the fact the type exists to record.
   */
  candlestickGlyphs?: CandlestickGlyph[];
  /** Histogram bin glyphs (checkpoint 66), image-pixel space -- see
   * engine/histogramGlyph.ts. Same decorative, listening={false} treatment as
   * boxPlotGlyphs: they mark what was captured, they aren't hit targets. */
  tupleGlyphs?: GlyphSegment[][];
  /**
   * The adjustable AIDS - category ticks, heatmap grid boundaries - each one
   * mark and its grip as a SINGLE object that knows which handle it is.
   *
   * ⚑⚑ ITS OWN PROP, not more entries in `tupleGlyphs`. They were merged into that
   * list, which meant they were painted in the bin layer's BLACK and with
   * `listening={false}` - so the violet handle beside them was a different
   * colour and the only grabbable thing. Two pieces for one mark. See `AidGlyph`.
   */
  aidGlyphs?: AidGlyph[];
  /**
   * Error whiskers (checkpoint 70; reshaped for B1/B2 in v2.3), image-pixel
   * space - see engine/errorBarGlyph.ts.
   *
   * ⚑⚑ NOT decorative like the others, and that is the point. The BAR is
   * display-only, but the CAP is the thing the user grabs: its tick is the only
   * drawing of the cap there is (B1 - the ball is gone, so nothing is left to
   * drift away from it), and while its marker is being dragged this layer
   * redraws both parts from the live position rather than from a model that
   * updates on release.
   *
   * ⚑ B2: the bar takes the SERIES' colour, the cap is black. The bar says which
   * series this uncertainty belongs to; the black end says where the reading is.
   */
  errorBarGlyphs?: WhiskerGlyph[];
  /** The geometry the calibration IMPLIES (checkpoint 84), image-pixel space --
   * see engine/calibrationPreview.ts. Drawn UNDER the handles and non-interactive:
   * it exists so a mis-clicked handle stops being invisible, and it must never
   * be a thing you can grab. */
  calibrationPreview?: CalibrationPreview;
  /** v2.8 P1: the agent's numbered marks, in figure pixels, drawn on top of everything. */
  agentMarks?: readonly AgentMark[] | null;
  /** Curve Fit overlay polyline, in image-pixel space (already converted
   * from engine/curveFitPanel.ts's data-space sampleCurveFitLine via the
   * axes' own dataToPixel -- see checkpoint 27 in CLAUDE.md). */
  curveFitLine?: { x: number; y: number }[];
  /** When set, the fitted curve becomes CLICKABLE (v1.1): clicking it selects the
   * fit / opens Curve Fit to edit it. Only wired in inspect modes where a canvas
   * click isn't already busy placing/measuring, so it never hijacks those. */
  onCurveFitClick?: () => void;
  /** Geometry overlay (v1.1): the derived result drawn on the figure. `area` (image
   * pixels) is the closed polygon whose enclosed area was measured -- shaded fill;
   * `maxCurvature` (image pixels) is ringed. Both listening=false (display only). */
  geometryOverlay?: { path?: { x: number; y: number }[]; closed?: boolean; maxCurvature?: { x: number; y: number } };
  /** Trace Challenge reveal (v1.2): the TRUE answer drawn over the figure at the
   * end of a round, in image-pixel space. `curves` are dashed polylines (one per
   * truth series); `markers` are hollow dots for a scatter's true points. Display
   * only (listening=false). */
  challengeReveal?: ChallengeReveal | null;
  /**
   * The heatmap grid (v2.2): one polyline per divider, in image-pixel space.
   *
   * ⚑ Drawn, never grabbed - `listening={false}` like every other overlay here.
   * A divider is adjusted from the Heatmap card, not by dragging the line: the
   * line is what tells the user WHERE the boundary the app is using actually
   * sits, which is the whole reason a proposed grid is safe to propose.
   */
  gridOverlay?: { x: number; y: number }[][] | null;
  /**
   * The four corners of the CELL the user has picked, in image pixels.
   *
   * ⚑ A heatmap's record has no markers on the figure - the cells are the
   * record, and until now nothing on screen tied a row of the results to the
   * square it came from. David: *"if you are on a square in the matrix, it is
   * highlighted in the heatmap?"* Drawn as a filled outline rather than a dot,
   * because what is selected is an AREA, and the figure already shows its
   * colour.
   */
  gridSelection?: { x: number; y: number }[] | null;
  /**
   * The picked cell's position ON THE COLOUR KEY - the third axis's own marker.
   *
   * ⚑⚑ THE THIRD AXIS IS AN AXIS, so it gets a handle you can drag, exactly as
   * x and y do. Everything else in this app has both halves - drag the marker or
   * type the value - and the colour key had only the typed one. `from`/`to` are
   * the strip's ends in IMAGE coordinates and `t` is where along it the cell
   * sits; the cursor is drawn from those rather than from a pixel, so it follows
   * the key when the figure is zoomed, panned or recalibrated.
   *
   * ⚠️ `from`/`to` must be the strip's CENTRELINE, not the two corner clicks -
   * `keyCursorStrip` is the one place that decides, and it is the same line the
   * sampler reads. `thickness` is the bar's measured depth, in IMAGE units.
   */
  keyCursor?: {
    from: { x: number; y: number };
    to: { x: number; y: number };
    t: number;
    thickness: number;
  } | null;
  /**
   * WHAT THE COLOUR KEY READS AT ITS TWO ENDS - the third axis's calibrated
   * extent, printed on the key itself.
   *
   * ⚑⚑ WHY IT IS ON SCREEN AT ALL (2026-08-17). These two numbers were already
   * computed, already held, and already written into every export as the
   * `Colour key` section - and shown nowhere. David calibrated a key printed
   * `10¹`/`10²` without ticking **Log**, so the key was read LINEARLY, exactly
   * as instructed, and thirty cells came out on a span of **−38 … 169**: several
   * of them negative, for an IC50, which cannot be. Nothing objected, because
   * nothing was wrong - a linear key that goes negative is a perfectly legal
   * diverging key. With **Log** ticked the same figure reads **3 … 589**.
   *
   * ⚑⚑ The two spans are unmistakable side by side, and they are available the
   * moment the key is calibrated - BEFORE a single cell is read. That is the
   * whole of the fix: not a new measurement, a number we already had, put where
   * the choice that decides it is made.
   *
   * ⚠️ NUMBERS ONLY - nothing is flagged, and a zero crossing least of all.
   * David: *"There can easily be instances where crossing zero is perfectly
   * reasonable. Just think of temperature on a heatmap."* Quite: the bundled
   * example's own key is *Peak temperature (°C)*, and anomaly maps, elevation
   * and log-fold change all cross zero as a matter of course. A warning that
   * fires on ordinary figures teaches the user to ignore it - the bar chart's
   * `regenerateWarning` rule, and tenet 9 besides. We report the extent we
   * measured and let the reader do the reading.
   *
   * ⚑ `strip` is the CENTRELINE, from the same `keyCursorStrip` the cursor above
   * uses, so the two cannot disagree about where the key is.
   */
  keySpan?: {
    from: number;
    to: number;
    /** Half a pixel's worth of value along the strip - the finest increment this
     * key can resolve, so the readout rounds to it rather than printing digits
     * the pixels never supported. Measured in `keySpanFromClicks`; APPLIED here,
     * because formatting stays in ui/. */
    halfStep: number;
    strip: { from: { x: number; y: number }; to: { x: number; y: number }; thickness: number };
  } | null;
  /** Live, while the cursor is being dragged - for the colour preview. */
  onKeyCursorDrag?: (t: number) => void;
  /** Committed, on release. */
  onKeyCursorDragEnd?: (t: number) => void;
  /** On-canvas measurement drawings (distance/angle/area/slope + the in-progress
   * one), in image-pixel space. */
  measureOverlays?: MeasureOverlay[];
  /** Select a measurement's vertex for keyboard nudge (checkpoint 128). Wired
   * only in Measure mode; makes recorded measurement vertices clickable. */
  onMeasureVertexClick?: (id: string, vertex: number) => void;
  /** The currently selected measurement vertex, highlighted (checkpoint 128). */
  selectedMeasureVertex?: { id: string; vertex: number } | null;
  /** A colour-match preview overlay (checkpoint 121): an offscreen canvas the
   * size of the native image, with the matched pixels painted and the rest
   * transparent. Drawn under the markers, scaled/positioned exactly onto the base
   * image, non-interactive -- so the user sees what Auto-trace by colour would
   * capture before committing. Null/undefined => nothing drawn. */
  maskOverlay?: HTMLCanvasElement | null;
  /** Fired with image-pixel coordinates on a plain click (not a drag-pan). */
  onImageClick?: (x: number, y: number) => void;
  /** Fired with a marker's id and its new image-pixel coordinates once a drag ends. */
  onMarkerDragEnd?: (id: string, x: number, y: number) => void;
  /** Fired when a marker is clicked (not dragged) - selects it as the active
   * point (checkpoint 58). `shiftKey` lets the Select tool toggle multi-select. */
  onMarkerClick?: (id: string, shiftKey?: boolean) => void;
  /** Mouse model (David 2026-07-20): true only when Pan is the active tool, so a
   * plain left-drag pans. In any other tool a left-drag is NOT a pan (it does the
   * tool, or nothing) - panning then lives on Ctrl+Left and the middle button,
   * which pan from ANY tool regardless of this flag. */
  leftButtonPans?: boolean;
  /**
   * Every overlay mark is off the figure (v2.5, David 2026-09-02: *"a separate
   * button on the canvas that can turn off/on ALL marks on there at once"*).
   *
   * ⚑⚑ IT TAKES TWO HALVES AND BOTH LIVE HERE. `visible` on the one overlay
   * Layer is what the user sees; `listening` on the same Layer is what stops a
   * mark they CANNOT see being grabbed. Konva hit-tests a hidden shape happily,
   * so `visible` alone leaves every handle exactly where it was, draggable and
   * invisible - the picture lying while the model is correct, which
   * `canvasOverlays.ts`'s header memo names as the worst pairing.
   *
   * ⚑ The third half is the STAGE, and it is not covered by either: a press on
   * bare canvas never touches a layer's hit graph, so without the gate in
   * `onStageMouseDown` you could hide every mark and go on stippling invisible
   * points across the figure. That gate reuses the existing pan arming rather
   * than adding a branch of its own -- while the marks are off, a plain left
   * press LOOKS (pans) instead of working, which is the whole intent.
   */
  marksHidden?: boolean;
  /** Right-click a data-point marker → the caller shows a context menu at the
   * given viewport coordinates. The caller decides what the id means and what it
   * offers (keeping this canvas ignorant of series/points), exactly like linkSnap. */
  onPointContextMenu?: (id: string, clientX: number, clientY: number) => void;
  /** Right-click a recorded measurement vertex → context menu for that measurement. */
  onMeasureContextMenu?: (id: string, clientX: number, clientY: number) => void;
  /** Right-click empty canvas (the stage background) → context menu with view
   * actions. Fired only when nothing interactive was under the cursor. */
  onCanvasContextMenu?: (clientX: number, clientY: number) => void;
  /** Crop (checkpoint 63): when true, a background drag draws a selection
   * rectangle instead of panning, reported (image-pixel space) via onCropRect.
   * `cropRect` is the confirmed pending rectangle to keep showing after the drag. */
  cropMode?: boolean;
  onCropRect?: (rect: { x: number; y: number; width: number; height: number }) => void;
  cropRect?: { x: number; y: number; width: number; height: number } | null;
  /** Auto-extract region restrict (B1): when true, a background drag draws a
   * rectangle reported (image-pixel space) via onRegionRect -- the same gesture as
   * crop, but non-destructive. `regionRect` is the persistent region to keep
   * drawn (distinct amber, vs crop's teal) so a trace can be limited to it. */
  regionMode?: boolean;
  onRegionRect?: (rect: { x: number; y: number; width: number; height: number }) => void;
  regionRect?: { x: number; y: number; width: number; height: number } | null;
  /**
   * Shapes the last bar trace found and HELD BACK, in image pixels.
   *
   * ⚑⚑ SO A REFUSAL IS SOMETHING THE READER CAN SEE. The card says how many
   * shapes were kept out of the record; only the figure can say WHICH. Without
   * this the user is asked to accept a count on trust, and "he can only use what
   * he sees" is a hard rule, not a preference.
   * ⚑ Drawn like `regionRect` - dashed, unlistening, no handle - because it is
   * the same kind of mark: a rectangle the app is pointing at, not a datum.
   * A different colour, because it means something else.
   */
  heldBackRects?: readonly { x: number; y: number; width: number; height: number }[] | null;
  /** Points SELECTED on lines other than the active one (v2.6), image pixels -
   * ringed exactly like a selected point, so "selected" looks the same on every line. */
  extraSelected?: readonly { x: number; y: number }[] | null;
  /** Bar capture (v2.0): when true, a background drag draws a rectangle
   * reported (image-pixel space) via onBoxRect -- the SAME shared gesture as
   * crop/region/select-marquee (one drag mechanism, four destinations), but
   * this one commits real data: its two opposite corners become a bar's two
   * measured ends the instant the drag ends, no separate Apply step. Styled
   * distinctly (solid, not dashed) for exactly that reason -- a dashed
   * rectangle here reads as "select first, decide later"; this one is the
   * measurement itself. No persistent rect prop, unlike crop/region: once
   * committed it's a captured bar, drawn as the bar's own on-canvas glyph.
   *
   * ⚑ Reports RAW start/end (image-pixel space), NOT a normalized box like
   * onCropRect/onRegionRect/onSelectRect -- a floating (no-baseline) bar's
   * sign comes from which corner was pressed first, which normalizing into
   * {x,y,width,height} would destroy. */
  boxMode?: boolean;
  onBoxRect?: (start: { x: number; y: number }, end: { x: number; y: number }) => void;
  /**
   * Read text (v2.4): when true, a background drag draws a rectangle reported
   * (image-pixel space) via `onBandRect` - the FIFTH destination of this one
   * gesture, after crop, the auto-extract region, bar box-capture and the Select
   * marquee.
   *
   * ⚑ It commits nothing. What the band becomes is one region per category, cut
   * at the category axis's own dividers (`engine/ocrRegion.ts`), each read
   * separately and OFFERED in the review card - so the rectangle itself is a
   * question, which is why it wears the same dashed live outline as crop and
   * region rather than box-capture's solid one.
   *
   * ⚑ NOT the Select tool's marquee, deliberately. That gesture's destination is
   * a set of data-point indices in the active series; this one usually runs when
   * nothing is captured at all, so there is no selection for it to mean.
   *
   * ⚠️ IT OUTRANKS `boxMode`, and the order in `endDrag` is what enforces that -
   * not a rule about when each is armed. Bar capture is live all through Add
   * points, which is precisely when someone wants the names read, so the two ARE
   * live together and the band has to win.
   */
  bandMode?: boolean;
  onBandRect?: (rect: { x: number; y: number; width: number; height: number }) => void;
  /** Select tool sub-mode (v1.1 #6, Ketcher's select multi-tool), or null when the
   * Select tool isn't active. Only the gesture-bearing sub-modes touch the canvas
   * background here: 'rectangle' drags a marquee box (-> onSelectRect), 'lasso'
   * traces a freeform loop (-> onSelectLasso). 'point'/'series' are click-only --
   * a data-marker click fires onMarkerClick and the caller decides single vs whole
   * series -- so a background press in those does nothing (no box, no pan).
   * (The 2026-07-21 marquee was the sole boolean predecessor of this.) */
  selectMode?: SelectGesture | null;
  onSelectRect?: (rect: { x: number; y: number; width: number; height: number }) => void;
  /** Lasso finished: the freeform loop the user drew, in image-pixel space (an
   * open ring -- the first point is not repeated). The caller tests each data
   * point against it (algorithms/geometry pointInPolygon). */
  onSelectLasso?: (polygon: { x: number; y: number }[]) => void;
  /** Error-bar capture (checkpoint 79): when set, a background press near a datum
   * starts a *link* drag instead of a pan -- the gesture that records a cap.
   *
   * `linkSnap` maps the press's image-pixel position to the datum it should
   * anchor on, or null to fall through to a normal pan. Asking the caller keeps
   * the canvas ignorant of series, relations and roles: it only knows it is
   * dragging a line from A to B. onLinkDrag reports the finished gesture in
   * image-pixel space; onLinkDragMove reports the live end so Workspace can draw
   * the rubber-band (the line you drag IS the relationship, so it has to be
   * visible while you drag it).
   */
  linkSnap?: ((x: number, y: number) => { x: number; y: number } | null) | null;
  onLinkDragMove?: (from: { x: number; y: number }, to: { x: number; y: number }) => void;
  onLinkDrag?: (from: { x: number; y: number }, to: { x: number; y: number }) => void;
  /** The in-flight link drag was abandoned (cursor left the canvas) - clear the
   * rubber-band. Distinct from onLinkDrag, which records. */
  onLinkDragCancel?: () => void;
  /** Live deskew preview (checkpoint 64): CSS-rotates the drawn canvas + overlay
   * by this many degrees (clockwise) WITHOUT re-sampling pixels, so the fine-angle
   * slider gives smooth feedback; the actual bake happens on Apply. 0 = no preview. */
  previewRotationDeg?: number;
  /** Fired whenever the view (scale/offset) or image-loaded state changes
   * (checkpoint 42/47) -- lets Workspace.tsx render the top-bar zoom control
   * and the bottom-bar view-state readout while the canvas keeps owning the
   * view state. */
  /** imageHeight/imageWidth are the image's *natural* pixel size (0 with no
   * image). Added at checkpoint 68: MapAxes's bottom-left origin -- WPD's own
   * default -- reads the image height to flip y, and the session has no other
   * way to learn it. */
  /** ⚑⚑ `imageEpoch` COUNTS PICTURES, and nothing else in this report says one
   * arrived. Scale, offset and the dimensions are all identical across two
   * figures of the same size, so every consumer that SAMPLED the pixels - the
   * colour key, the heatmap's cell read - had no way to learn they had been
   * replaced, and went on answering from the outgoing figure's ink. Bumped once
   * per decoded image (a load, a switch, an image edit), never on a zoom or pan. */
  onStatusChange?: (status: { scale: number; offsetX: number; offsetY: number; hasImage: boolean; imageWidth: number; imageHeight: number; imageEpoch: number }) => void;
  /** Consulted before the Open Image dialog (button or menu) so Workspace can
   * confirm discarding unsaved work; returning false aborts the open. */
  beforeOpenImage?: () => boolean;
  /** Fired after a fresh image is opened via Open Image, so Workspace can start
   * a clean document (new graph = new calibration) rather than leaving the old
   * calibration overlaid on an unrelated image. */
  /** `name` is the opened file's name (v0.8) -- Workspace uses it as the default
   * export filename. Undefined for a paste (a clipboard blob carries no name). */
  onImageOpened?: (name?: string) => void;
  /** A PDF was chosen (dialog/drop/paste). <img> can't decode a PDF, so instead
   * of loading it as an image the canvas hands the raw bytes up to Workspace,
   * which owns PDF state, rendering (ui/src/pdfRender.ts) and page navigation
   * (checkpoint 96). ImageCanvas stays image-only; the rendered page comes back
   * through loadImageFromSrc like any other picture. */
  onPdfBytes?: (bytes: Uint8Array, fileName?: string) => void | Promise<void>;
  /** When true (a placement/pick tool is active), the idle canvas cursor is a
   * crosshair rather than the pan "grab" hand -- the hand wrongly implied
   * panning while the user was aiming a calibration/point click. A live drag
   * still shows "grabbing" since a background drag pans in any mode. */
  crosshairCursor?: boolean;
  /** The open tool card / rail rectangle (container-local), so the loupe and
   * the cursor readout dodge it instead of hiding behind it (David: "overlay +
   * dodge", 2026-07-20). Null when nothing worth avoiding is open. */
  avoidRect?: AvoidRect | null;
  /** The open card's OWN rect (container-local, no rail union) -- the loupe HIDES
   * while the cursor is over it (click-through cards leak hover to the canvas).
   * Null when no card is open. */
  loupeHideRect?: AvoidRect | null;
}

export interface ImageCanvasHandle {
  /** Loads an image from a data URL (or any <img> src), the same path the
   * internal "Choose Image…" button uses -- exposed so Workspace.tsx's
   * "Open Project" action can load a project file's embedded image
   * programmatically instead of through a native file-pick dialog. */
  /**
   * Load an image programmatically.
   *
   * ⚑⚑ IT RESOLVES WHEN THE IMAGE HAS ACTUALLY DECODED, and callers that need
   * the picture to be THERE must await it. It used to return `void` while the
   * decode ran on, which is how the Trace Challenge started a round's clock and
   * accepted clicks before the figure existed - the player losing time they
   * never had, and every click in that window landing on an empty canvas.
   * Callers that genuinely do not care may still ignore the promise.
   */
  loadImageFromSrc: (src: string, fileName?: string) => Promise<void>;
  /** Unload the image -> blank "Open an image" state (Trace Challenge reset). */
  clearImage: () => void;
  /** The currently loaded image's original src -- null if none is loaded. */
  getImageDataURL: () => string | null;
  getImageFileName: () => string | null;
  /** Native-resolution pixel data for the loaded image, for Segment Fill's
   * flood fill -- null if none is loaded. See this file's header comment. */
  getImageData: () => ImageData | null;
  /** Replaces the loaded image with a transformed pixel buffer of the same
   * dimensions (e.g. engine/gridRemoval.ts's output) -- a no-op if no image
   * is loaded. Unlike loadImageFromSrc, deliberately does not reset the
   * view (zoom/pan): the current app's own equivalent operation is tagged
   * `keepZoom: true` (see algorithms/gridRemoval.ts), and re-fitting after
   * every Grid Removal click would be a jarring way to review the result
   * at whatever zoom level the user was already inspecting grid lines at. */
  applyImageTransform: (data: Uint8ClampedArray, width: number, height: number, refit?: boolean) => void;
  /** Open the native image-pick dialog -- exposed (checkpoint 42) so the
   * "Choose Image…" button can live in Workspace.tsx's top bar instead of a
   * strip inside the canvas region. */
  openImage: () => void;
  /** Open a file's content as the Open dialog would after its choice (v2.7 M6). */
  openFileContent: (dataURL: string, name: string | undefined) => Promise<void>;
  /** Zoom actions, exposed so the zoom control can render in the top bar
   * (checkpoint 42). Same callbacks the native menu already drives. */
  zoomIn: () => void;
  zoomOut: () => void;
  zoomFit: () => void;
  zoom100: () => void;
  zoomTo: (scale: number) => void;
  /** Bring image point (x, y) to the middle of the view, zooming in to at least
   * `minScale` - how Places to check takes the user to a place (v2.6, K1). */
  centreOn: (x: number, y: number, minScale?: number) => void;
  /** A PNG snapshot of the canvas exactly as shown -- the base image with the
   * overlay (calibration handles, placed points, glyphs, measurements) drawn
   * over it -- as a `data:image/png;base64,...` URL. Null if no image is
   * loaded. Checkpoint 93: composites the plain-Canvas2D base and the Konva
   * overlay layer, the same two layers on screen, so the export is truly WYSIWYG
   * (whatever pan/zoom the user is viewing). The floating loupe is a separate
   * DOM element and is deliberately not part of either layer, so it never
   * appears in the snapshot. */
  getCompositePngDataURL: () => string | null;
  /** A PNG of one region of the figure, in the image's own pixels, at `scale`
   * picture pixels per image pixel, with the marks drawn over it (v2.7, M4).
   * The same two layers as getCompositePngDataURL, rendered for that region
   * rather than for the screen, so an agent looking never moves the view. */
  getRegionPngDataURL: (region: { x: number; y: number; width: number; height: number; scale: number; marks?: boolean }) => string | null;
  /** The currently VISIBLE region of the image, in image-pixel coordinates,
   * clamped to the image bounds -- i.e. what the user has framed in the view
   * (checkpoint 102). Null if no image is loaded or nothing is visible. Used by
   * the "Capture figure" step to crop the source to exactly what the user sees,
   * at native resolution. */
  getViewImageRect: () => CropRect | null;
}

export const ImageCanvas = forwardRef<ImageCanvasHandle, ImageCanvasProps>(function ImageCanvas(
  { sharpLayer, points, seriesLines, calibrationPreview, agentMarks, boxPlotGlyphs, candlestickGlyphs, tupleGlyphs, aidGlyphs, errorBarGlyphs, curveFitLine, onCurveFitClick, geometryOverlay, challengeReveal, gridOverlay, gridSelection, keyCursor, keySpan, onKeyCursorDrag, onKeyCursorDragEnd, measureOverlays, maskOverlay, onImageClick, onMarkerDragEnd, onMarkerClick, leftButtonPans = false, marksHidden = false, onPointContextMenu, onMeasureContextMenu, onCanvasContextMenu, onMeasureVertexClick, selectedMeasureVertex, cropMode, onCropRect, cropRect, regionMode, onRegionRect, regionRect, heldBackRects, extraSelected, boxMode, onBoxRect, bandMode, onBandRect, selectMode, onSelectRect, onSelectLasso, linkSnap, onLinkDragMove, onLinkDrag, onLinkDragCancel, previewRotationDeg = 0, onStatusChange, beforeOpenImage, onImageOpened, onPdfBytes, crosshairCursor, avoidRect, loupeHideRect },
  ref
) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const [image, setImage] = useState<HTMLImageElement | null>(null);
  // setImageSrc still fires on each load/transform (drives a re-render); the value
  // itself is read only through imageSrcRef now, so the binding is intentionally
  // dropped to keep it out of the imperative-handle deps.
  const [, setImageSrc] = useState<string | null>(null);
  // A SYNCHRONOUS mirror of the current image src. Both loadImageFromSrc and
  // applyImageTransform commit their src to React state inside an async
  // `img.onload`, so `imageSrc` (state) lags a load/transform by a tick -- and
  // getImageDataURL() reading it returned the PREVIOUS image (the same lag the
  // figure-switch stash guards against, Workspace ~L720). Image-edit undo needs
  // captureDoc() to read the JUST-baked src synchronously, so getImageDataURL()
  // reads this ref, which every src change updates up-front. See applyImageTransform.
  const imageSrcRef = useRef<string | null>(null);
  const [imageFileName, setImageFileName] = useState<string | null>(null);
  const [view, setView] = useState<ViewState>({ scale: 1, offsetX: 0, offsetY: 0 });
  const [isDragging, setIsDragging] = useState(false);
  /** The colour key's caliper is being dragged, so the loupe is PINNED to it and
   * stays visible even over a card (David: *"otherwise it is really difficult to
   * see what colour you are selecting"*). */
  const [keyCursorDragging, setKeyCursorDragging] = useState(false);
  // `panning` distinguishes a view-pan gesture (Pan tool, Ctrl+Left, or middle
  // button) from a plain-left tool press that is only tracked for click-vs-drag
  // detection. onMouseMove pans only when panning is true; endDrag places a point
  // only for a non-panning press that stayed within click tolerance.
  const dragStartRef = useRef<{ x: number; y: number; offsetX: number; offsetY: number; panning: boolean } | null>(null);
  // Space-bar-to-pan (David 2026-07-21): holding Space arms a device-neutral pan
  // (Space+Left drags the view), the one pan gesture that works on a Mac trackpad
  // where Ctrl+Left is the OS context menu. Gated to when NO text field is focused
  // -- Space is the space character, so a focused numeric field must still receive
  // it (the reason an earlier ungated attempt was reverted). The ref is the
  // synchronous read for onStageMouseDown; the state drives the grab cursor so the
  // user sees pan is armed before pressing.
  const spaceHeldRef = useRef(false);
  const [spaceHeld, setSpaceHeld] = useState(false);
  const [hover, setHover] = useState<{ x: number; y: number } | null>(null);
  /**
   * The error cap being dragged right now, in SCREEN space.
   *
   * ⚑⚑ B1's other half. Deleting the ball leaves one drawn cap - the whisker's
   * own tick - but that tick comes from the MODEL, which updates on release, so
   * on its own it would sit still while the cursor walked away. This is what
   * lets the drawing follow the drag, and it is the same trick `hover` already
   * uses for the loupe: Konva captures the pointer during a shape drag, so the
   * live position is only available from the marker's own `onDragMove`.
   */
  const [capDrag, setCapDrag] = useState<{ id: string; x: number; y: number } | null>(null);
  /**
   * Which caps are selected, by marker id - so the whisker layer can draw the
   * selection where the cap actually IS.
   *
   * ⚑ Read off the markers rather than tracked separately: "selected" already
   * has an owner, and a second copy of it is how two answers to one question
   * start. Built once per render instead of per whisker, which is the same
   * reason `runCoverage` is hoisted out of its own loop.
   */
  const selectedCapIds = useMemo(
    () => new Set((points ?? []).filter((p) => p.kind === 'cap' && p.selected).map((p) => p.id)),
    [points]
  );
  /**
   * The aid mark currently under the cursor, in SCREEN coordinates.
   *
   * ⚑ The same mechanism `capDrag` is, and for the same reason: Konva moves the
   * dragged node and nothing else, so a mark drawn from the model is frozen
   * until release. Without this the tick's mark stayed behind while its grip
   * moved - the two-objects-drifting-apart picture, one layer down.
   */
  const [aidDrag, setAidDrag] = useState<{ id: string; x: number; y: number } | null>(null);
  // Crop selection drag (checkpoint 63): the canvas-relative screen start, plus
  // the live current point for drawing the selection rectangle.
  const cropDragRef = useRef<{ x: number; y: number } | null>(null);
  const [cropCurrent, setCropCurrent] = useState<{ x: number; y: number } | null>(null);
  // Select-tool LASSO drag (v1.1 #6): the freeform path of canvas-relative screen
  // points being traced. The ref is the synchronous accumulator; the state drives
  // the live dashed outline. Both null when no lasso is in flight.
  const lassoRef = useRef<{ x: number; y: number }[] | null>(null);
  const [lassoCurrent, setLassoCurrent] = useState<{ x: number; y: number }[] | null>(null);
  /** The datum an error-bar link drag is anchored on (image-pixel space), or
   * null when no such drag is in flight (checkpoint 79). */
  const linkDragRef = useRef<{ x: number; y: number } | null>(null);
  /** The Konva overlay layer, so the loupe can show your own points (ckpt 83). */
  const overlayLayerRef = useRef<Konva.Layer>(null);
  const agentLayerRef = useRef<Konva.Layer>(null);
  /** Handed to the loupe so it resolves the overlay canvas at EFFECT time --
   * refs are attached after render, so reading .current while rendering yields
   * null on the pass the loupe mounts. */
  const getOverlayCanvas = useCallback(() => overlayLayerRef.current?.getNativeCanvasElement() ?? null, []);
  const [stageSize, setStageSize] = useState({ width: 0, height: 0 });
  // Checkpoint 39: the canvas now fills its grid cell (was a fixed 500px), so
  // the container's size settles asynchronously after layout -- the image's
  // one-shot onload fit can run against a not-yet-final size. A ResizeObserver
  // (below) re-fits when the container settles or the window resizes, but only
  // while the user hasn't taken manual control of the view -- once they zoom or
  // pan, a resize keeps their scale/offset (just redrawn at the new size)
  // rather than snapping back to fit. Set false again by "Fit to Window",
  // which is an explicit request to re-fit.
  const userAdjustedRef = useRef(false);
  // Auto-fit-on-resize is one-shot *per image*: it exists only to catch the
  // container settling to its real size just after the image loads (the fixed-
  // 500px container settled synchronously; the fill-cell one doesn't). Once
  // that first real fit lands, later resizes -- including internal UI reflows
  // like the "Box Plot Groups" button appearing/disappearing, which must NOT
  // move an already-calibrated view out from under placed points -- only
  // redraw at the new size, preserving scale/offset. Reset when a new image
  // loads.
  const didInitialFitRef = useRef(false);
  /**
   * Whoever is waiting for this image to be ON SCREEN.
   *
   * ⚑⚑ DECODED IS NOT FITTED, and the difference is a real window of wrong
   * answers. `img.onload` deliberately does not fit (see below): the fit runs in
   * an effect, after the container has been laid out. Between the two, the
   * picture exists at a view that has not been sized to it, so a click converts
   * to the wrong image pixel. `loadImageFromSrc` resolves at the FIT for that
   * reason - its callers want a picture they can click on, not a decoded blob.
   */
  const awaitingFitRef = useRef<(() => void) | null>(null);

  const [openError, setOpenError] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false); // drag-and-drop hint (checkpoint 45)
  const originalImageDataRef = useRef<ImageData | null>(null);
  // See `imageEpoch` on the status report: which picture we last announced, and
  // how many have been announced in all.
  // Starts at the empty canvas's own value, so "no image yet" is not counted as
  // a picture arriving.
  const lastImageRef = useRef<HTMLImageElement | null>(null);
  const imageEpochRef = useRef(0);

  const loadImageFromSrc = useCallback((src: string, fileName?: string) => new Promise<void>((resolve) => {
    // Update the synchronous src mirror up-front so getImageDataURL() is correct
    // the instant this returns (state below lags to img.onload). Reverted on a
    // decode error so a failed open doesn't leave a bad src behind.
    const prevSrc = imageSrcRef.current;
    imageSrcRef.current = src;
    const img = new Image();
    img.onload = () => {
      userAdjustedRef.current = false;
      didInitialFitRef.current = false; // a fresh image gets one initial fit
      setOpenError(null); // a successful load clears any prior "can't open" message
      setImage(img);
      setImageSrc(src);
      setImageFileName(fileName ?? null);
      // The fit is deliberately NOT done here -- see the initial-fit effect
      // below. onload can fire before the canvas-dominant grid cell has laid
      // out, so fitting against the container here gave a wrong (often 100%)
      // size; doing it in an effect guarantees the container is measured after
      // layout. ⚑ And that fit is what `resolve` waits for - parked here and
      // called by the initial-fit effect below.
      awaitingFitRef.current = resolve;
    };
    // PDF/TIFF are routed to their decoders by content before <img> ever sees
    // them (B7); this net catches a genuinely undecodable / corrupt file so the
    // canvas doesn't go blank with no explanation.
    img.onerror = () => {
      imageSrcRef.current = prevSrc; // a failed decode never became the current image
      setOpenError(unsupportedFileMessage(fileName ? `"${fileName}"` : 'that file'));
      // ⚑ RESOLVES rather than rejects: the message above is the report, and a
      // caller awaiting this wants to stop waiting, not to handle an exception
      // for a case already surfaced on screen. No fit is coming, so it resolves
      // here rather than parking a waiter nothing will ever call.
      awaitingFitRef.current = null;
      resolve();
    };
    img.src = src;
  }), []);

  // Load an image File/Blob (checkpoint 45) -- shared by drag-and-drop onto
  // the canvas and paste (Ctrl+V). Reads it to a data URL (same shape
  // loadImageFromSrc already handles) so the image is self-contained, exactly
  // like the native file-open path.
  // Load a dropped/pasted File/Blob (checkpoint 45; reworked at checkpoint 98).
  // Detects by CONTENT, not mime: read the bytes once, and a PDF -- however it
  // is labelled -- goes to Workspace's PDF path (which <img> can't decode). This
  // is the fix for a real defect: checkpoint 96 keyed on file.type, but the drop
  // and paste handlers pre-filtered to image/* before ever calling this, so the
  // PDF branch was dead and a dropped PDF was reported as an unsupported image.
  // A successfully-loaded image fires onImageOpened so the document resets --
  // without it, dropping an image while a PDF was open left the PDF's page/
  // provenance state stale and it was saved as if the image came from that PDF.
  const loadImageFile = useCallback(
    (file: File | Blob) => {
      // ⚑ THE UNSAVED-WORK GUARD, at the DROP and PASTE entrances too. It used
      // to run only on the file-dialog path below, while this shared body --
      // reached by dropping a file on the canvas or pressing Ctrl+V -- called
      // straight through and the document was reset with no prompt. That is
      // the project's own recurring shape: a guard living at one entrance
      // while the model has another. And these are not obscure doors: the
      // app's own first-run tip advertises them ("or drag-and-drop / paste one
      // onto the canvas"). (v2.0 audit, round 2.)
      if (beforeOpenImage && !beforeOpenImage()) return;
      const name = file instanceof File ? file.name : undefined;
      void file.arrayBuffer().then((buf) => {
        const bytes = new Uint8Array(buf);
        // A paged document <img> can't decode (PDF, or TIFF/multipage TIFF) goes to
        // Workspace's paged-source path. Checked by CONTENT before the image/ check,
        // since a TIFF's mime is image/tiff yet <img> still can't decode it (B7).
        if (pagedDocumentFormat(bytes)) {
          onPdfBytes?.(bytes, name);
          return;
        }
        if (!file.type.startsWith('image/')) {
          setOpenError(unsupportedFileMessage(name ? `"${name}"` : 'that file'));
          return;
        }
        // Rebuild the data URL from the same bytes (equivalent to
        // FileReader.readAsDataURL, which we no longer need since we already
        // have the bytes for the PDF check).
        loadImageFromSrc(`data:${file.type};base64,${bytesToBase64(bytes)}`, name);
        onImageOpened?.(name);
      });
    },
    [loadImageFromSrc, onPdfBytes, onImageOpened, beforeOpenImage]
  );

  // Paste an image from the clipboard (Ctrl+V), anywhere in the window -- but
  // not while a text field has focus, so pasting into a data-value/rename input
  // still works normally.
  useEffect(() => {
    function onPaste(e: ClipboardEvent) {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) return;
      // Accept a pasted image OR PDF file (checkpoint 98); ignore text/other
      // clipboard content silently (pasting text elsewhere is normal).
      const item = Array.from(e.clipboardData?.items ?? []).find(
        (i) => i.kind === 'file' && (i.type.startsWith('image/') || i.type === 'application/pdf')
      );
      const file = item?.getAsFile();
      if (file) {
        e.preventDefault();
        loadImageFile(file);
      }
    }
    window.addEventListener('paste', onPaste);
    return () => window.removeEventListener('paste', onPaste);
  }, [loadImageFile]);

  // Space-bar-to-pan arming (David 2026-07-21). Holding Space arms a Space+Left
  // view pan and turns the cursor into the grab hand as feedback; releasing it
  // disarms. We preventDefault on the arming keydown to stop the page from eating
  // it as a scroll -- but ONLY when no focusable control owns Space (see below).
  useEffect(() => {
    // Do NOT arm (and do NOT preventDefault) when a focusable control has focus,
    // because Space is that control's own activation key: a text field must
    // receive the character; a <button> (incl. the Capture/Calibrate actions) must
    // click; a MUI <Select> renders a div[role=combobox]/[role=button] that opens
    // on Space. An earlier version armed regardless of a focused button (Figma
    // model), but because this listener is window-global it also swallowed Space
    // from the graph-type dropdown and every action button app-wide (v1.0 audit
    // findings B1/C4). Space pans only when focus is on the canvas/body/non-control
    // -- the normal working state (keyboard tool-select via digits leaves focus on
    // the body, so Space pans immediately; after clicking a rail tool button, pan
    // via Space needs a canvas interaction first, or use middle/Ctrl+Left/the Pan
    // tool -- all still available).
    function ownsSpace(el: EventTarget | null): boolean {
      const t = el as HTMLElement | null;
      if (!t || !t.tagName) return false;
      const tag = t.tagName;
      if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || tag === 'BUTTON' || tag === 'A') return true;
      if (t.isContentEditable) return true;
      const role = t.getAttribute?.('role');
      return role === 'button' || role === 'combobox' || role === 'menuitem' || role === 'option' || role === 'link';
    }
    function onKeyDown(e: KeyboardEvent) {
      if (e.code !== 'Space' && e.key !== ' ') return;
      if (e.repeat) return; // autorepeat while held -- arm once
      if (ownsSpace(document.activeElement)) return;
      e.preventDefault();
      spaceHeldRef.current = true;
      setSpaceHeld(true);
    }
    function onKeyUp(e: KeyboardEvent) {
      if (e.code !== 'Space' && e.key !== ' ') return;
      spaceHeldRef.current = false;
      setSpaceHeld(false);
    }
    // Losing focus (Alt+Tab, clicking a native menu) can swallow the keyup, so
    // clear the armed state on blur to avoid a stuck pan mode.
    function onBlur() {
      spaceHeldRef.current = false;
      setSpaceHeld(false);
    }
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', onBlur);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', onBlur);
    };
  }, []);

  const applyImageTransform = useCallback((data: Uint8ClampedArray, width: number, height: number, refit = false) => {
    if (!image) return;
    const offscreen = document.createElement('canvas');
    offscreen.width = width;
    offscreen.height = height;
    const ctx = offscreen.getContext('2d');
    if (!ctx) return;
    // Copied into a freshly allocated Uint8ClampedArray rather than passed
    // through directly -- guarantees a plain ArrayBuffer-backed array (what
    // the ImageData constructor's typings require), regardless of what
    // backing buffer the caller's array happened to have.
    const plainData = new Uint8ClampedArray(width * height * 4);
    plainData.set(data);
    ctx.putImageData(new ImageData(plainData, width, height), 0, 0);
    const dataUrl = offscreen.toDataURL('image/png');
    imageSrcRef.current = dataUrl; // synchronous mirror, so an image edit's commit captures the baked src (not the pre-edit one)
    const img = new Image();
    img.onload = () => {
      setImage(img);
      setImageSrc(dataUrl);
      // Normally no setView (see the handle doc comment) -- Grid Removal keeps the
      // zoom. But when the dimensions change (checkpoint 62's rotate), refit so the
      // new orientation fills the container instead of using the old fit.
      if (refit) {
        const container = containerRef.current;
        if (container) {
          userAdjustedRef.current = false;
          setView(fitToContainer(img.width, img.height, container.clientWidth, container.clientHeight));
        }
      }
    };
    img.src = dataUrl;
  }, [image]);

  // Native-resolution pixel data, cached once per image load rather than
  // re-extracted on every Segment Fill click -- see this file's header
  // comment. Drawn into an offscreen canvas, deliberately never attached to
  // the DOM (the visible <canvas> is at container/view scale, not native
  // image resolution).
  useEffect(() => {
    if (!image) {
      originalImageDataRef.current = null;
      return;
    }
    const offscreen = document.createElement('canvas');
    offscreen.width = image.width;
    offscreen.height = image.height;
    const ctx = offscreen.getContext('2d');
    if (!ctx) return;
    ctx.drawImage(image, 0, 0);
    originalImageDataRef.current = ctx.getImageData(0, 0, image.width, image.height);
  }, [image]);

  // The tail every open shares - the dialog's, and an agent's open_figure (v2.7
  // M6), which arrives already checked and read by the main process.
  const openFileContent = useCallback(async (dataURL: string, name: string | undefined) => {
    setOpenError(null);
    // A paged document <img> can't decode (PDF, or TIFF/multipage TIFF -- B7)
    // goes to Workspace's paged-source path. Detected by CONTENT (the actual
    // bytes), not the dataURL's mime, so it matches loadImageFile's routing
    // exactly. beforeOpenImage (the unsaved-work guard) already ran.
    const bytes = dataURLToBytes(dataURL);
    if (pagedDocumentFormat(bytes)) {
      await onPdfBytes?.(bytes, name);
      return;
    }
    const loaded = loadImageFromSrc(dataURL, name);
    onImageOpened?.(name);
    await loaded;
  }, [loadImageFromSrc, onImageOpened, onPdfBytes]);

  const openImage = useCallback(async () => {
    if (!window.electronAPI) {
      setOpenError('electronAPI is not available - this UI must run inside the Electron dev harness (npm run ui:electron).');
      return;
    }
    if (beforeOpenImage && !beforeOpenImage()) return; // unsaved-work guard declined
    const result = await window.electronAPI.openImage();
    if (!result) return; // dialog was cancelled
    await openFileContent(result.dataURL, result.filePath.split(/[\\/]/).pop());
  }, [beforeOpenImage, openFileContent]);

  // Checkpoint 32's four zoom actions, named and shared rather than left as
  // inline lambdas inside the menu effect below -- checkpoint 34's
  // on-canvas ZoomControls widget calls these exact same callbacks, so the
  // native menu and the on-canvas control can never drift apart into two
  // slightly different zoom behaviors. Zoom In/Out/Actual Size all reduce
  // to engine/canvasView.ts's zoomByFactor centered on the container's own
  // center point, since neither a menu click nor a button click has a
  // mouse position to recenter on the way wheel-zoom does. No-ops with no
  // image loaded -- nothing to zoom -- rather than silently changing an
  // otherwise-invisible view state.
  /**
   * Is a drag in progress whose anchor is stored in RAW SCREEN pixels?
   *
   * ⚑ ZOOMING MID-DRAG SILENTLY MOVES THE ANSWER. The crop / region /
   * select-marquee / lasso / bar-capture anchor is kept in screen coordinates
   * and only converted to image space at drag-END, using whatever `view` is
   * current then. Change `view` in between and the stored anchor is never
   * re-projected, so the rectangle recorded is not the one the user drew - for
   * boxMode (v2.0 Bar capture) that is a wrong READING, not a cosmetic glitch.
   *
   * ⚑ `onWheel` has refused this since the v2.0 pre-launch audit, but the
   * refusal lived inline in `onWheel` alone - while the SAME view change is
   * reachable from the zoom buttons, the zoom slider, and the Ctrl +/-/0/1
   * menu accelerators. The keyboard ones are reachable with the mouse button
   * still held, which is exactly the situation the guard exists for. Shared
   * here so the file's own "there is one zoom code path" rule covers the
   * refusal too, instead of one path being right and four being wrong.
   */
  const gestureInProgress = useCallback(
    () => cropDragRef.current != null || lassoRef.current != null || linkDragRef.current != null,
    []
  );

  const zoomIn = useCallback(() => {
    const container = containerRef.current;
    if (!container || !image || gestureInProgress()) return;
    userAdjustedRef.current = true;
    setView((prev) => zoomByFactor(prev, container.clientWidth / 2, container.clientHeight / 2, 1.25));
  }, [image, gestureInProgress]);

  const zoomOut = useCallback(() => {
    const container = containerRef.current;
    if (!container || !image || gestureInProgress()) return;
    userAdjustedRef.current = true;
    setView((prev) => zoomByFactor(prev, container.clientWidth / 2, container.clientHeight / 2, 0.8));
  }, [image, gestureInProgress]);

  const zoomFit = useCallback(() => {
    const container = containerRef.current;
    if (!container || !image || gestureInProgress()) return;
    userAdjustedRef.current = false; // an explicit re-fit re-enables auto-fit-on-resize
    setView(fitToContainer(image.width, image.height, container.clientWidth, container.clientHeight));
  }, [image, gestureInProgress]);

  const zoom100 = useCallback(() => {
    const container = containerRef.current;
    if (!container || !image || gestureInProgress()) return;
    userAdjustedRef.current = true;
    setView((prev) => zoomByFactor(prev, container.clientWidth / 2, container.clientHeight / 2, 1 / prev.scale));
  }, [image, gestureInProgress]);

  // Checkpoint 37 (zoom Slider, see CLAUDE.md): zoom to an *absolute* scale,
  // recentering on the container's own center like the discrete zoom
  // buttons do. Expressed through zoomByFactor (scale / prev.scale is the
  // factor that lands exactly on the requested scale) so there is still one
  // zoom code path, not a second one to drift from the buttons/menu.
  const zoomTo = useCallback((scale: number) => {
    const container = containerRef.current;
    if (!container || !image || gestureInProgress()) return;
    userAdjustedRef.current = true;
    setView((prev) => zoomByFactor(prev, container.clientWidth / 2, container.clientHeight / 2, scale / prev.scale));
  }, [image, gestureInProgress]);

  const centreOn = useCallback((x: number, y: number, minScale = 2) => {
    const container = containerRef.current;
    if (!container || !image || gestureInProgress()) return;
    userAdjustedRef.current = true;
    setView((prev) => {
      const scale = Math.min(DEFAULT_VIEW_LIMITS.maxScale, Math.max(prev.scale, minScale));
      return { scale, offsetX: container.clientWidth / 2 - x * scale, offsetY: container.clientHeight / 2 - y * scale };
    });
  }, [image, gestureInProgress]);

  // Checkpoint 93: a WYSIWYG PNG of the two on-screen layers composited. The
  // base canvas is at CSS resolution; the Konva overlay's native canvas may be
  // devicePixelRatio-scaled (larger), so draw it into an offscreen sized to the
  // base canvas with the 4-arg drawImage, which scales it back down to match.
  // Result is at the base canvas's resolution -- upscaling the CSS-res base to
  // the overlay's pixel ratio would only blur the image, which is the part that
  // matters for a digitizer proof. Returns null with no image loaded (nothing
  // to snapshot but the empty-state background).
  const getCompositePngDataURL = useCallback((): string | null => {
    if (!image) return null;
    const base = canvasRef.current;
    if (!base) return null;
    const out = document.createElement('canvas');
    out.width = base.width;
    out.height = base.height;
    const ctx = out.getContext('2d');
    if (!ctx) return null;
    ctx.drawImage(base, 0, 0);
    const overlay = getOverlayCanvas();
    if (overlay) ctx.drawImage(overlay, 0, 0, out.width, out.height);
    return out.toDataURL('image/png');
  }, [image, getOverlayCanvas]);

  const getRegionPngDataURL = useCallback(
    (r: { x: number; y: number; width: number; height: number; scale: number; marks?: boolean }): string | null => {
      if (!image) return null;
      const out = document.createElement('canvas');
      out.width = Math.max(1, Math.round(r.width * r.scale));
      out.height = Math.max(1, Math.round(r.height * r.scale));
      const ctx = out.getContext('2d');
      if (!ctx) return null;
      ctx.imageSmoothingEnabled = r.scale < 1;
      ctx.drawImage(image, r.x, r.y, r.width, r.height, 0, 0, out.width, out.height);
      // The overlay lives in screen space at the current view; Konva renders any
      // part of it, on screen or not, at the pixel ratio that turns the view's
      // scale into the one asked for.
      // v2.8 P6: the agent's own marks too, as the person sees them
      for (const layer of [overlayLayerRef.current, agentLayerRef.current]) {
        if (!layer || !layer.visible() || r.marks === false) continue;
        const marks = layer.toCanvas({
          x: view.offsetX + r.x * view.scale,
          y: view.offsetY + r.y * view.scale,
          width: r.width * view.scale,
          height: r.height * view.scale,
          pixelRatio: r.scale / view.scale,
        });
        ctx.drawImage(marks, 0, 0, out.width, out.height);
      }
      return out.toDataURL('image/png');
    },
    [image, view]
  );

  // The visible image region in image-pixel space (checkpoint 102): map the two
  // canvas corners back through the view transform and clamp to the image. This
  // is exactly "what the user has framed", which the Capture-figure step crops
  // the source to.
  const getViewImageRect = useCallback((): CropRect | null => {
    if (!image) return null;
    const tl = screenToImage(view, 0, 0);
    const br = screenToImage(view, stageSize.width, stageSize.height);
    const x0 = Math.max(0, Math.floor(Math.min(tl.x, br.x)));
    const y0 = Math.max(0, Math.floor(Math.min(tl.y, br.y)));
    const x1 = Math.min(image.width, Math.ceil(Math.max(tl.x, br.x)));
    const y1 = Math.min(image.height, Math.ceil(Math.max(tl.y, br.y)));
    if (x1 - x0 < 1 || y1 - y0 < 1) return null;
    return { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
  }, [image, view, stageSize]);

  // Placed here (not up by the state) so the zoom callbacks + openImage it
  // exposes are already declared -- their consts can't be named in the deps
  // array before their `const` lines (temporal dead zone).
  // Unload the current image, returning the canvas to its blank "Open an image"
  // state (used when the Trace Challenge finishes and resets the app). Symmetric
  // to loadImageFromSrc: clears the src mirror, the pixel buffer and the image.
  const clearImage = useCallback(() => {
    imageSrcRef.current = null;
    originalImageDataRef.current = null;
    setImageFileName(null);
    setImage(null);
  }, []);

  useImperativeHandle(
    ref,
    () => ({
      loadImageFromSrc,
      clearImage,
      // The synchronous mirror, not the (tick-lagged) imageSrc state -- so a
      // caller reading this right after a load/transform gets the new src.
      getImageDataURL: () => imageSrcRef.current,
      getImageFileName: () => imageFileName,
      getImageData: () => originalImageDataRef.current,
      applyImageTransform,
      openImage,
      openFileContent,
      zoomIn,
      zoomOut,
      zoomFit,
      zoom100,
      zoomTo,
      centreOn,
      getCompositePngDataURL,
      getRegionPngDataURL,
      getViewImageRect,
    }),
    [loadImageFromSrc, clearImage, imageFileName, applyImageTransform, openImage, openFileContent, zoomIn, zoomOut, zoomFit, zoom100, zoomTo, centreOn, getCompositePngDataURL, getRegionPngDataURL, getViewImageRect]
  );

  // Notify Workspace of scale / image-loaded changes (checkpoint 42) so the
  // top bar can render the zoom control and Choose Image button.
  useEffect(() => {
    // A new Image object IS a new picture: every load and every image edit
    // allocates one, and nothing else replaces it. Counted here rather than at
    // each call site so no future loader can forget to announce itself.
    if (lastImageRef.current !== image) {
      lastImageRef.current = image;
      imageEpochRef.current += 1;
    }
    onStatusChange?.({
      scale: view.scale,
      offsetX: view.offsetX,
      offsetY: view.offsetY,
      hasImage: image !== null,
      imageWidth: image?.naturalWidth ?? 0,
      imageHeight: image?.naturalHeight ?? 0,
      imageEpoch: imageEpochRef.current,
    });
  }, [view.scale, view.offsetX, view.offsetY, image, onStatusChange]);

  // One-shot initial fit, done in an effect rather than the img.onload
  // callback (checkpoint 39): effects run after React commits the new image
  // *and* the browser has laid the container out, so container.clientWidth
  // here is the real, settled size -- eliminating the load-timing race where
  // onload's fit ran against a not-yet-sized cell and read 100%. If the
  // container somehow still isn't sized (clientWidth 0), didInitialFit stays
  // false and the ResizeObserver below catches it as a fallback.
  useEffect(() => {
    if (!image || didInitialFitRef.current) return;
    const container = containerRef.current;
    if (!container || container.clientWidth === 0) return;
    didInitialFitRef.current = true;
    setView(fitToContainer(image.width, image.height, container.clientWidth, container.clientHeight));
    // ⚑ The picture is now sized to its container, which is the first moment a
    // click on it means what the clicker intended. Anyone awaiting
    // `loadImageFromSrc` has been waiting for exactly this.
    const waiting = awaitingFitRef.current;
    awaitingFitRef.current = null;
    waiting?.();
  }, [image]);

  // Re-fit (fallback for the not-yet-sized case above) or redraw when the
  // container settles / the window resizes. Observes the canvas container;
  // while the user hasn't taken manual control and the one-shot fit hasn't
  // landed yet, fits; otherwise preserves scale/offset and just forces a
  // redraw at the new size (a shallow view copy re-runs the draw effect, which
  // reads container.clientWidth). Never re-fits after the initial fit, so an
  // internal reflow (e.g. the Box Plot Groups button appearing) can't move an
  // already-calibrated view out from under placed points.
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    const observer = new ResizeObserver(() => {
      setView((prev) => {
        // Keep the image fitted while the container is still settling to its
        // real size (window/layout can resize over several frames after load,
        // and the window size itself varies) -- but only until the user takes
        // control (see userAdjustedRef: set on zoom, pan, AND the first
        // content click). After that the view is locked: a resize just redraws
        // at the new size, so an internal reflow (e.g. the Box Plot Groups
        // button vanishing) can't shift an established view between a
        // calibration click and the data clicks that depend on it.
        if (image && !userAdjustedRef.current && container.clientWidth > 0) {
          return fitToContainer(image.width, image.height, container.clientWidth, container.clientHeight);
        }
        return { ...prev };
      });
    });
    observer.observe(container);
    return () => observer.disconnect();
  }, [image]);

  // ⚑ Open Image and the four zoom actions used to arrive here as `menu:*` IPC
  // events from the native menu. The menu went in v1.6 (so Alt could carry the
  // key-tips), and with it the only sender those channels ever had -- the
  // listeners would have sat here forever, registered and unreachable. The
  // accelerators are now bound in Workspace.tsx and reach these same callbacks
  // through this component's imperative handle (zoomIn/zoomOut/zoomFit/zoom100/
  // openImage are all on it already, exposed for the top bar's zoom control).

  useEffect(() => {
    const canvas = canvasRef.current;
    const container = containerRef.current;
    if (!canvas || !container) return;
    const cssWidth = container.clientWidth;
    const cssHeight = container.clientHeight;
    // v2.0 pre-launch audit: this canvas's backing store used to be sized in
    // CSS pixels with no devicePixelRatio scaling, while Konva's overlay
    // layer (the markers/handles drawn on top) auto-scales its own backing
    // canvas to devicePixelRatio. On any HiDPI display -- the default on
    // macOS, one of this app's three shipping platforms -- the browser
    // upscales this low-res buffer with SMOOTH interpolation to fill the
    // physical pixels, defeating `imageSmoothingEnabled = false` just below:
    // nearest-neighbour scaling is exactly what a plot digitizer needs when
    // zoomed in on pixel data, and a low-res backing store never gets the
    // chance to apply it. The figure rendered visibly soft under the crisp
    // Konva markers sitting on top of it -- a real precision loss for
    // exactly the audience most likely to notice. `canvas.style.width/height`
    // pin the on-screen (CSS) size so the element's LAYOUT footprint stays
    // unchanged; only the backing buffer -- and the transform below, which
    // must map CSS-pixel view coordinates to this now-larger buffer -- scale.
    const dpr = window.devicePixelRatio || 1;
    canvas.width = cssWidth * dpr;
    canvas.height = cssHeight * dpr;
    canvas.style.width = `${cssWidth}px`;
    canvas.style.height = `${cssHeight}px`;

    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.imageSmoothingEnabled = false;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = theme.color.background.canvas;
    ctx.fillRect(0, 0, canvas.width, canvas.height);

    if (image) {
      ctx.setTransform(view.scale * dpr, 0, 0, view.scale * dpr, view.offsetX * dpr, view.offsetY * dpr);
      ctx.drawImage(image, 0, 0);
      if (sharpLayer) {
        // drawn at the screen's own resolution, so no smoothing is needed or wanted
        const r = sharpLayer.region;
        ctx.drawImage(sharpLayer.canvas, r.x, r.y, r.width, r.height);
      }
      ctx.setTransform(1, 0, 0, 1, 0, 0);
    }
    canvas.dataset['sharp'] = sharpLayer ? '1' : '0';

    // CSS-pixel size, NOT the (now devicePixelRatio-scaled) backing buffer --
    // this feeds Konva's <Stage> width/height, which are CSS-pixel dimensions
    // by contract (Konva scales its own backing canvas separately), and
    // getViewImageRect's screenToImage calls, which expect CSS-pixel mouse
    // coordinates (getBoundingClientRect() is always CSS pixels).
    setStageSize({ width: cssWidth, height: cssHeight });
  }, [image, view, sharpLayer]);

  const onWheel = useCallback((e: Konva.KonvaEventObject<WheelEvent>) => {
    e.evt.preventDefault();
    // v2.0 pre-launch audit: the crop/region/select-marquee/lasso/bar-capture
    // drag anchor is stored in RAW SCREEN pixels and only converted to image
    // space at drag-end, using whatever `view` is current THEN -- unlike the
    // error-bar link-drag, which converts to image space immediately at
    // mousedown and so is immune to this. A wheel-zoom mid-drag changes
    // `view` without re-projecting the stored anchor, so the reported
    // rectangle/polygon silently no longer matches where the drag actually
    // happened relative to the figure -- for boxMode (v2.0 Bar capture) a
    // genuine silent-wrong-reading defect. Refusing the zoom while any of
    // these gestures is in progress is simpler and more robust than
    // re-deriving the coordinate model to stay live-correct through a zoom
    // (tenet 10); completing or cancelling the drag first is the same
    // one-gesture-at-a-time discipline `onStageMouseDown`'s own pan-vs-tool
    // ordering already imposes.
    if (gestureInProgress()) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const mouseX = e.evt.clientX - rect.left;
    const mouseY = e.evt.clientY - rect.top;
    userAdjustedRef.current = true;
    setView((prev) => zoomAt(prev, mouseX, mouseY, e.evt.deltaY));
  }, [gestureInProgress]);

  const onStageMouseDown = useCallback(
    (e: Konva.KonvaEventObject<MouseEvent>) => {
      const canvas = canvasRef.current;
      // Right button never starts a drag here -- the context menu is raised by
      // onContextMenu (which also suppresses the native browser menu).
      if (e.evt.button === 2) return;
      // Mouse model (David 2026-07-20/21): the MIDDLE button, Ctrl+Left, and
      // Space+Left pan the view from ANY tool and over ANY target -- checked first
      // so they override a marker drag, crop, or link-drag underneath.
      //
      // On macOS, Ctrl+click IS the system context-menu gesture, so Ctrl+Left is
      // NOT a pan there (it would clash). Space+Left (armed by holding Space, see
      // the keydown effect above) is the device-neutral pan that covers a Mac
      // trackpad, where there is no middle button and Ctrl+Left is taken -- it was
      // reverted once for eating Space in numeric fields, and is back gated to when
      // no text field/button is focused (David, 2026-07-21).
      const middle = e.evt.button === 1;
      const ctrlLeft = e.evt.button === 0 && e.evt.ctrlKey && !IS_MAC;
      const spaceLeft = e.evt.button === 0 && spaceHeldRef.current;
      // ⚑⚑ AND SO DOES A PLAIN LEFT PRESS WHILE THE MARKS ARE HIDDEN (v2.5).
      // David settled that hiding them makes the canvas inert - "no placing, no
      // grabbing, no selecting" - but NOT frozen: panning places nothing and
      // grabs nothing, and a look mode you cannot move around in would be worse
      // than no button at all. Folded into this branch rather than given one of
      // its own because it wants exactly these three lines; a second branch
      // arming the same drag is the parallel mechanism the REUSE rule forbids.
      // ⚠️ It must sit HERE, above every tool gesture below (crop, region, band,
      // select, box, link) - each of those arms before the pan fallback at the
      // end, so a gate placed lower would leave them live with nothing on screen
      // to show for it.
      if (middle || ctrlLeft || spaceLeft || marksHidden) {
        e.evt.preventDefault(); // suppress middle-button autoscroll
        dragStartRef.current = { x: e.evt.clientX, y: e.evt.clientY, offsetX: view.offsetX, offsetY: view.offsetY, panning: true };
        setIsDragging(true);
        return;
      }
      // Beyond here it is a plain LEFT press (the active tool's own interaction).
      // An error-bar link drag (checkpoint 79) is tested FIRST, before the
      // landed-on-a-marker bail below -- because pressing *on a datum* is
      // exactly this gesture, and the datum has a marker drawn on it. Found by
      // driving the real app: with the bail first, the one press the tool exists
      // for was the one press it ignored.
      //
      // Safe to pre-empt: linkSnap answers only for a DATUM, so pressing a cap
      // returns null and falls through to that cap's own marker drag -- which is
      // how caps stay freely adjustable.
      //
      // ⚠️⚑⚑ THIS SENTENCE WAS FALSE FOR A WHOLE RELEASE, and it is why the
      // defect below survived. It used to justify itself with "a cap lives in a
      // *different*, related series", which stopped being true at v2.3 B4: a cap
      // is now a pixel of its datum's OWN series. `nearestDatumPixel` went on
      // returning caps, so pressing one armed a link drag AND Konva's marker
      // drag, both fired on release, and each committed. One undo then restored
      // half the change, and the link path's direction-derived role wrote the
      // OPPOSITE cap. David found it on an asymmetric error figure, 2026-08-29.
      // Fixed in `nearestDatumPixel`, which now excludes caps, so this comment
      // describes the code again. Gate 3: a comment asserting an invariant
      // nothing enforced.
      // ⚑ Workspace's `draggable` gate must stay scoped to the target series for
      // that fall-through to have anywhere to land; a blanket mode check froze
      // every cap (v1.3 gate). Pressing empty canvas also falls through, to a
      // pan, so the tool never traps the view and a cap can never be hung off
      // nothing.
      if (linkSnap && canvas) {
        const rect = canvas.getBoundingClientRect();
        const img = screenToImage(view, e.evt.clientX - rect.left, e.evt.clientY - rect.top);
        const datum = linkSnap(img.x, img.y);
        if (datum) {
          linkDragRef.current = datum;
          onLinkDragMove?.(datum, datum);
          return;
        }
      }
      // A mousedown that landed on a marker (not empty stage background)
      // bubbles up here too, but should drive that shape's own Konva drag
      // instead of starting a background pan.
      if (e.target !== e.target.getStage()) return;
      if (selectMode === 'lasso' && canvas) {
        // Start tracing a freeform lasso loop (v1.1 #6) instead of a pan. Like the
        // marquee it only ever starts on empty canvas (a marker press returned
        // above and single-selects); endDrag reports the enclosed points.
        const rect = canvas.getBoundingClientRect();
        const p = { x: e.evt.clientX - rect.left, y: e.evt.clientY - rect.top };
        lassoRef.current = [p];
        setLassoCurrent([p]);
        return;
      }
      if ((cropMode || regionMode || bandMode || selectMode === 'rectangle' || boxMode) && canvas) {
        // Start a rectangle drag instead of a pan: a crop selection (checkpoint 63),
        // an auto-extract region (B1), the Select tool's marquee, or a bar capture
        // (v2.0). Same gesture; endDrag routes by mode. (A press ON a marker
        // returned above, so the marquee only ever starts on empty canvas -- a
        // marker press single-selects.)
        const rect = canvas.getBoundingClientRect();
        const p = { x: e.evt.clientX - rect.left, y: e.evt.clientY - rect.top };
        cropDragRef.current = p;
        setCropCurrent(p);
        return;
      }
      // A plain-left background press. It pans only when Pan is the active tool
      // (leftButtonPans); in any other tool it is tracked purely for click-vs-drag
      // detection, so a click places a point and a drag does nothing (pan having
      // moved to Ctrl+Left / middle above).
      dragStartRef.current = { x: e.evt.clientX, y: e.evt.clientY, offsetX: view.offsetX, offsetY: view.offsetY, panning: leftButtonPans };
      setIsDragging(true);
    },
    [view, cropMode, regionMode, bandMode, selectMode, boxMode, linkSnap, onLinkDragMove, leftButtonPans, marksHidden]
  );

  const onMouseMove = useCallback(
    (e: Konva.KonvaEventObject<MouseEvent>) => {
      const canvas = canvasRef.current;
      if (canvas) {
        const rect = canvas.getBoundingClientRect();
        setHover({ x: e.evt.clientX - rect.left, y: e.evt.clientY - rect.top });
      }

      if (cropDragRef.current && canvas) {
        const rect = canvas.getBoundingClientRect();
        setCropCurrent({ x: e.evt.clientX - rect.left, y: e.evt.clientY - rect.top });
        return;
      }

      if (lassoRef.current && canvas) {
        const rect = canvas.getBoundingClientRect();
        const next = [...lassoRef.current, { x: e.evt.clientX - rect.left, y: e.evt.clientY - rect.top }];
        lassoRef.current = next;
        setLassoCurrent(next);
        return;
      }

      if (linkDragRef.current && canvas) {
        const rect = canvas.getBoundingClientRect();
        const img = screenToImage(view, e.evt.clientX - rect.left, e.evt.clientY - rect.top);
        onLinkDragMove?.(linkDragRef.current, img);
        return;
      }

      const start = dragStartRef.current;
      if (!start) return;
      // Only a pan gesture moves the view; a plain-left tool press is tracked but
      // does not pan (mouse model, David 2026-07-20).
      if (!start.panning) return;
      setView(() => panBy({ scale: view.scale, offsetX: start.offsetX, offsetY: start.offsetY }, e.evt.clientX - start.x, e.evt.clientY - start.y));
    },
    [view, onLinkDragMove]
  );

  const endDrag = useCallback(
    (e: Konva.KonvaEventObject<MouseEvent>) => {
      // Finalize a lasso (v1.1 #6): hand the traced loop to the caller in image-
      // pixel space. A too-short trace (a stray click on empty canvas) hands over
      // an EMPTY polygon so the caller clears the selection -- matching the marquee
      // (an empty box clears) and a plain background click, instead of stranding
      // whatever was selected before.
      if (lassoRef.current) {
        const pts = lassoRef.current;
        lassoRef.current = null;
        setLassoCurrent(null);
        const canvas = canvasRef.current;
        if (canvas && onSelectLasso) {
          onSelectLasso(pts.length >= 3 ? pts.map((p) => screenToImage(view, p.x, p.y)) : []);
        }
        return;
      }

      // Finalize a crop selection (checkpoint 63): report the dragged rectangle
      // in image-pixel space; the card confirms Apply/Cancel.
      if (cropDragRef.current) {
        // v2.0 pre-launch audit: every OTHER content interaction (a plain
        // point-placement click, a completed link-drag, direct zoom/pan) sets
        // this so a later ResizeObserver-driven reflow can't move an
        // already-calibrated view out from under placed points (see this
        // effect's own comment above). This gesture -- crop/region/select
        // marquee/bar-box -- is just as much a content interaction (boxMode
        // in particular COMMITS real data on completion), so it must arm the
        // same latch or a reflow right after a deliberate capture could still
        // silently re-fit the view.
        userAdjustedRef.current = true;
        const startP = cropDragRef.current;
        cropDragRef.current = null;
        const canvas = canvasRef.current;
        if (canvas) {
          const rect = canvas.getBoundingClientRect();
          const endP = { x: e.evt.clientX - rect.left, y: e.evt.clientY - rect.top };
          const a = screenToImage(view, startP.x, startP.y);
          const b = screenToImage(view, endP.x, endP.y);
          // ⚠️⚑⚑ THE BAND IS TESTED FIRST, AND IT HAS TO BE. `boxMode` is live
          // throughout Add points on a bar chart, which is exactly when a user
          // wants to read the labels - so with this branch second, the band drag
          // was swallowed by bar capture and drew a BAR across the label row
          // instead of reading it. Found by driving the real app; the first
          // version of this file's own comment claimed the collision was
          // impossible, which is why the claim is now a routing order rather
          // than a sentence.
          if (bandMode) {
            if (!isClick(startP.x, startP.y, endP.x, endP.y)) {
              onBandRect?.({
                x: Math.min(a.x, b.x),
                y: Math.min(a.y, b.y),
                width: Math.abs(b.x - a.x),
                height: Math.abs(b.y - a.y),
              });
            }
          } else if (boxMode) {
            // Raw press->release order, NOT normalized -- see onBoxRect's own doc.
            // No click-vs-drag guard here, unlike the branch below: a plain
            // click IS a meaningful Bar gesture (one corner placed), handled
            // by handleBoxRect's own isClick check -- see its comment.
            onBoxRect?.(a, b);
          } else if (!isClick(startP.x, startP.y, endP.x, endP.y)) {
            // v2.0 pre-launch audit: a zero-/near-zero-area rectangle means
            // nothing for crop/region/select -- was three independent,
            // inconsistent guards (onCropRect had NONE at all; onRegionRect
            // and onSelectRect each reimplemented their own width/height
            // threshold, one with the wrong boolean operator). Consolidated
            // into the one click-vs-drag check the plain-click path already
            // uses (isClick, engine/canvasView.ts), so all three modes agree
            // on what "just a click" means.
            //
            // Route the finished rectangle by mode: select marquee, region-
            // restrict (B1), or crop -- all three want a normalized box.
            const report =
              selectMode === 'rectangle' ? onSelectRect : regionMode ? onRegionRect : onCropRect;
            report?.({ x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(b.x - a.x), height: Math.abs(b.y - a.y) });
          } else if ((selectMode === 'rectangle' || regionMode) && !cropMode) {
            // ⚑ A plain CLICK in a marquee mode is still a click. It used to be
            // dropped here as "too small to be a box", so a click ON a drawn line
            // (lines do not listen; the press lands on the stage) did nothing -
            // and picking a found line meant hunting for it in the series list
            // (David, 2026-10-10). The router decides what a click means per
            // mode: in Select it picks the line under it.
            onImageClick?.(b.x, b.y);
          }
        }
        setCropCurrent(null);
        return;
      }

      // Finalize an error-bar link drag (checkpoint 79). Reported even when it
      // is short: the session refuses a zero-length one and says why, which is
      // better than the canvas silently deciding a deliberate gesture was a
      // click.
      if (linkDragRef.current) {
        const from = linkDragRef.current;
        linkDragRef.current = null;
        const canvas = canvasRef.current;
        if (canvas && onLinkDrag) {
          const rect = canvas.getBoundingClientRect();
          const to = screenToImage(view, e.evt.clientX - rect.left, e.evt.clientY - rect.top);
          userAdjustedRef.current = true;
          onLinkDrag(from, to);
        }
        return;
      }

      const start = dragStartRef.current;
      dragStartRef.current = null;
      setIsDragging(false);

      if (!start) return;
      const moved = !isClick(start.x, start.y, e.evt.clientX, e.evt.clientY);
      // A pan gesture (Pan tool / Ctrl+Left / middle): if the view actually moved,
      // take manual control so a later resize doesn't snap it back to fit. A pan
      // that didn't move (e.g. a Ctrl+Left or middle click) places nothing.
      if (start.panning) {
        if (moved) userAdjustedRef.current = true;
        return;
      }
      // A plain-left tool press: a click places a point; a drag beyond tolerance is
      // ignored (it is NOT a pan any more -- pan is Ctrl+Left / middle).
      if (moved) return;
      if (!onImageClick) return;

      // The user is placing points now -- lock the view so a later container
      // reflow can't re-fit it out from under the coordinate mapping these
      // (and subsequent) clicks establish.
      userAdjustedRef.current = true;

      const canvas = canvasRef.current;
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      const screenX = e.evt.clientX - rect.left;
      const screenY = e.evt.clientY - rect.top;
      const imagePoint = screenToImage(view, screenX, screenY);
      onImageClick(imagePoint.x, imagePoint.y);
    },
    [onImageClick, view, onCropRect, onLinkDrag, regionMode, onRegionRect, bandMode, onBandRect, boxMode, onBoxRect, selectMode, onSelectRect, onSelectLasso]
  );

  const cancelDrag = useCallback(() => {
    dragStartRef.current = null;
    setIsDragging(false);
    cropDragRef.current = null;
    setCropCurrent(null);
    // A link drag that leaves the canvas is abandoned, matching the existing
    // crop/pan behaviour here. (WPD deliberately *finalizes* a drag that leaves
    // its canvas -- parity gap "A drag leaving the canvas is discarded" -- but
    // that gap is about the crop/mask tools where dragging to the edge is the
    // normal case; an error cap is placed on the figure, well inside it.)
    linkDragRef.current = null;
    onLinkDragCancel?.();
    // ⚑ THE LASSO TOO. Left out, a Select-Lasso drag that leaves the stage --
    // which is the ordinary way to lasso points near the plot edge, since the
    // cursor passes over the rail, the sidebar or the window edge -- leaked
    // the ref permanently. Four consequences, all persistent and none
    // explained on screen: `onWheel` bails on `lassoRef.current`, so
    // WHEEL-ZOOM DIES; the polygon keeps growing on every mouse move with no
    // button held; the stale dashed loop stays drawn; and the next mouseup is
    // consumed by the lasso branch, so THE NEXT PLACEMENT CLICK DOES NOTHING.
    // (v2.0 audit, round 2.)
    lassoRef.current = null;
    setLassoCurrent(null);
  }, [onLinkDragCancel]);

  const onStageMouseLeave = useCallback(() => {
    cancelDrag();
    setHover(null);
  }, [cancelDrag]);

  // Right-click on empty canvas -> view-action context menu. Always suppresses the
  // native browser menu. Marker / measurement right-clicks handle themselves and
  // stop bubbling (cancelBubble), so this only runs for the stage background.
  const onStageContextMenu = useCallback(
    (e: Konva.KonvaEventObject<PointerEvent>) => {
      e.evt.preventDefault();
      if (e.target === e.target.getStage()) onCanvasContextMenu?.(e.evt.clientX, e.evt.clientY);
    },
    [onCanvasContextMenu]
  );

  const onMarkerDragEndInternal = useCallback(
    (id: string, e: Konva.KonvaEventObject<DragEvent>, at: { x: number; y: number }) => {
      // A Ctrl+Left pan that happened to start on this marker armed a shape drag
      // (button 0); onDragStart stopped it, which fires this dragend. Never report
      // it as a move -- the point must not shift because the user panned over it.
      if (dragStartRef.current?.panning) return;
      const imagePoint = screenToImage(view, e.target.x(), e.target.y());
      onMarkerDragEnd?.(id, imagePoint.x, imagePoint.y);
      // ⚑⚑ PUT THE NODE BACK WHERE THE MODEL LAST HAD IT, and let the re-render
      // move it to wherever the model now says. David: *"Why are the tick marks
      // not bound to the axis???"*
      //
      // Dragging MUTATES the Konva node's position, but React re-applies only a
      // prop whose VALUE CHANGED. Every CONSTRAINED handle therefore drifts and
      // STAYS drifted: a heatmap x-divider keeps only the drop's x, a category
      // tick is projected onto its axis line, so the perpendicular coordinate
      // never changes in state and is never re-applied. Worse on a REFUSED move
      // -- a boundary dragged past its neighbour, or a spline-DERIVED sample
      // that is not writable -- where NO state changes at all, nothing
      // re-renders, and the marker simply stays where the mouse let go. The
      // picture lies and the data does not.
      //
      // The reset takes the PROP position, not `e.target` at dragend -- that is
      // the DROPPED position, so resetting to it is a no-op. The first version
      // of this fix did exactly that, passed two tests, and fixed nothing.
      //
      // HERE, not in either branch: the calibration reticle and the data marker
      // both call this, so bars, category ticks, heatmap dividers and refused
      // data-point moves are covered once. The bar chart has had this since
      // v2.1 -- it just reads as sloppiness on a horizontal axis rather than as
      // obviously wrong against a grid.
      e.target.position(at);
    },
    [view, onMarkerDragEnd]
  );

  // Cancel a marker drag that a pan gesture (Ctrl+Left) started on top of a
  // marker, so the gesture pans instead of moving the point.
  const cancelDragIfPanning = useCallback((e: Konva.KonvaEventObject<DragEvent>) => {
    if (dragStartRef.current?.panning) e.target.stopDrag();
  }, []);

  const hoverImagePoint = hover ? screenToImage(view, hover.x, hover.y) : null;
  const container = containerRef.current;

  // Live deskew preview: rotate the drawn canvas + overlay about their shared
  // centre (both are container-sized, positioned at the container's top-left).
  // Applied to each layer individually rather than a wrapper div so the render
  // tree -- and thus Konva hit-testing -- is unchanged when no preview is active.
  const previewCss = previewRotationDeg
    ? { transform: `rotate(${previewRotationDeg}deg)`, transformOrigin: '50% 50%', transition: 'transform 0.06s linear' }
    : {};

  return (
    // Fills the canvas-dominant grid cell. The Choose Image button and zoom
    // control that used to sit in a strip above the canvas moved to
    // Workspace's top bar (checkpoint 42), so the canvas container now takes
    // the whole cell.
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column', minHeight: 0, minWidth: 0, flex: 1 }}>
      <div
        ref={containerRef}
        data-testid="canvas-container"
        style={{
          width: '100%',
          flex: 1,
          minHeight: 0,
          position: 'relative',
          // Clip the rotated-canvas corners during a live deskew preview so they
          // don't poke out over the sidebar/top bar (checkpoint 64).
          overflow: previewRotationDeg ? 'hidden' : undefined,
          outline: dragOver ? `2px dashed ${theme.color.primary.main}` : 'none',
          outlineOffset: -2,
        }}
        onDragOver={(e) => {
          // Only offer to accept file drops (checkpoint 45).
          if (Array.from(e.dataTransfer.items).some((i) => i.kind === 'file')) {
            e.preventDefault();
            setDragOver(true);
          }
        }}
        onDragLeave={() => setDragOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragOver(false);
          const files = Array.from(e.dataTransfer.files);
          // Pick the first openable file (image OR PDF -- checkpoint 98); fall
          // back to the first file so loadImageFile can report why it can't be
          // opened. loadImageFile detects PDF by content, so a file whose type
          // is missing/wrong still routes correctly.
          const file = files.find((f) => f.type.startsWith('image/') || f.type === 'application/pdf') ?? files[0];
          if (file) loadImageFile(file);
        }}
      >
        <canvas data-testid="base-canvas" ref={canvasRef} style={{ display: 'block', ...previewCss }} />
        {dragOver && (
          <div
            data-testid="drop-hint"
            style={{
              position: 'absolute',
              inset: 0,
              display: 'flex',
              flexDirection: 'column',
              gap: 4,
              alignItems: 'center',
              justifyContent: 'center',
              background: 'rgba(22, 119, 130, 0.06)',
              color: theme.color.primary.main,
              pointerEvents: 'none',
            }}
          >
            <span style={{ fontSize: 15, fontWeight: 600 }}>Drop an image to digitize</span>
            <span style={{ fontSize: 12, opacity: 0.75 }}>{SUPPORTED_IMAGE_FORMATS}</span>
          </div>
        )}
        {/* First-run guidance: a blank canvas otherwise gives no hint of what
            to do or what can be opened (the "can only use what he sees" rule).
            Only when there is genuinely no image and no drag in progress. */}
        {!image && !dragOver && (
          <div
            data-testid="empty-state"
            style={{
              position: 'absolute',
              inset: 0,
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
              alignItems: 'center',
              justifyContent: 'center',
              textAlign: 'center',
              color: theme.color.text.secondary,
              padding: 24,
              // Let drags/clicks fall through to the canvas container beneath
              // (its onDragOver drives the drop hint); only the button opts back in.
              pointerEvents: 'none',
              // ⚑⚑ ABOVE THE KONVA STAGE, which is rendered AFTER this block and
              // so wins on DOM order alone. The stage is transparent with no
              // image, so the button was plainly visible and completely
              // unclickable: every press went through it into the stage, which
              // routed it as a canvas click and answered "Capture the figure
              // first" on an app with nothing open. David met it as the first
              // thing he pressed.
              // ⚑ Raising only THIS block is safe because it is click-through
              // itself - drags still reach the stage and the drop target, and
              // the button alone opts back in.
              zIndex: 2,
            }}
          >
            <span style={{ fontSize: 16, fontWeight: 600, color: theme.color.text.primary }}>
              Open an image to start digitizing
            </span>
            <button
              type="button"
              data-testid="empty-state-open"
              // ⚑ audit F6: a read that throws in main rejects the IPC, and an
              // unhandled rejection here left the empty state simply sitting there.
              // ⚑⚑ AND IT MUST NOT REACH THE CANVAS BENEATH IT. The overlay is
              // click-through so drags land on the drop target, and this button
              // opts back in - but the press still BUBBLED, so the canvas saw it
              // too and answered in red "Capture the figure first", on a clean
              // open, about a figure that did not exist. David met it as the
              // first thing he pressed.
              onClick={(e) => {
                e.stopPropagation();
                void reporting('Could not open the image', openImage, setOpenError)();
              }}
              style={{
                pointerEvents: 'auto',
                cursor: 'pointer',
                border: `1px solid ${theme.color.primary.main}`,
                background: theme.color.primary.main,
                color: '#ffffff',
                borderRadius: 6,
                padding: '8px 16px',
                fontSize: 14,
                fontWeight: 600,
              }}
            >
              Open Image…
            </button>
            <span style={{ fontSize: 12, opacity: 0.85 }}>
              …or drag &amp; drop or paste one
            </span>
            <span style={{ fontSize: 12, opacity: 0.7 }}>Supported: {SUPPORTED_IMAGE_FORMATS}</span>
          </div>
        )}
        {openError && (
          <p
            data-testid="open-error"
            style={{
              position: 'absolute',
              left: 8,
              top: 8,
              margin: 0,
              background: theme.color.background.panel,
              padding: '2px 6px',
              borderRadius: 4,
            }}
          >
            <WarningLine id="open-error-text" text={openError} />
          </p>
        )}
        {stageSize.width > 0 && stageSize.height > 0 && (
          <div style={{ position: 'absolute', left: 0, top: 0, cursor: isDragging ? 'grabbing' : spaceHeld ? 'grab' : crosshairCursor ? 'crosshair' : 'grab', ...previewCss }}>
            <Stage
              width={stageSize.width}
              height={stageSize.height}
              onWheel={onWheel}
              onMouseDown={onStageMouseDown}
              // ⚑ A drag keeps the pointer until it is released. Leaving the figure cancels a drag, and the cards float
              // over the figure: a drag whose path crossed one of their buttons was cancelled half-way (a bar box
              // dragged past the Data extraction card's Auto-extract button recorded nothing).
              onPointerDown={(e) => {
                if (e.evt.button !== 2) e.target.getStage()?.content.setPointerCapture?.(e.evt.pointerId);
              }}
              onMouseMove={onMouseMove}
              onMouseUp={endDrag}
              onMouseLeave={onStageMouseLeave}
              onContextMenu={onStageContextMenu}
            >
              {/* The overlay layer is captured by ref so the LOUPE can composite
                  it over the magnified image (checkpoint 83). Konva already
                  renders it to its own <canvas>, so this costs nothing to read -
                  no re-render, no toCanvas(), just a drawImage from a canvas
                  that already exists. WPD has to alpha-composite two contexts
                  pixel-by-pixel (graphicsWidget.js:566-579) because its data
                  layer isn't separable; ours is, which makes the same feature
                  cheaper for us than for the reference. */}
              <Layer ref={overlayLayerRef} visible={!marksHidden} listening={!marksHidden}>
                {/* Colour-match preview (ckpt 121) - FIRST so it sits UNDER every
                    handle/point/glyph: it is context for what a trace would grab,
                    never a hit target (`listening={false}`). The offscreen canvas
                    is native-image-sized, so it positions at the image origin and
                    scales by view.scale exactly like the base image underneath. */}
                {maskOverlay && (
                  <KonvaImage
                    image={maskOverlay}
                    x={imageToScreen(view, 0, 0).x}
                    y={imageToScreen(view, 0, 0).y}
                    scaleX={view.scale}
                    scaleY={view.scale}
                    listening={false}
                  />
                )}
                {/* The calibration's implied geometry (ckpt 84) - FIRST in the
                    layer so it sits UNDER the handles: it is a check on where
                    they are, so it must never obscure or outrank them. Also
                    `listening={false}` - decorative, never a hit target, same as
                    every other derived overlay here. Being on this layer means it
                    shows in the LOUPE too (ckpt 83), which is how you place a
                    handle precisely AND see what it implies at the same time. */}
                {calibrationPreview?.segments.map((seg, i) => {
                  const a = imageToScreen(view, seg.from.x, seg.from.y);
                  const b = imageToScreen(view, seg.to.x, seg.to.y);
                  // ⚑ One segment may be the LIVE one (v1.4, Spider: the axis the
                  // capture cursor is filling). It draws solid, thicker and at full
                  // strength while its siblings fade back, so "which axis am I on?"
                  // is answered by the figure itself rather than by remembering the
                  // order the spokes were calibrated in. The dimming is conditional
                  // on something being emphasised at all, so every other graph
                  // type's preview is untouched.
                  const anyEmphasis = calibrationPreview.segments.some((s) => s.emphasis);
                  return (
                    <Line
                      key={`calib-seg-${i}`}
                      points={[a.x, a.y, b.x, b.y]}
                      stroke={seg.color}
                      strokeWidth={seg.emphasis ? 3 : 1.5}
                      dash={seg.emphasis ? undefined : [6, 4]}
                      opacity={seg.emphasis ? 1 : anyEmphasis ? 0.3 : 0.75}
                      listening={false}
                    />
                  );
                })}
                {calibrationPreview?.circles.map((c, i) => {
                  const centre = imageToScreen(view, c.cx, c.cy);
                  // A marker is a POSITION, not a measurement: solid, fully opaque,
                  // crosshaired, and at a fixed screen size so it stays findable at
                  // any zoom. See PreviewCircle.marker for why the two differ.
                  if (c.marker) {
                    const arm = c.r * 1.9;
                    return (
                      <Group key={`calib-circle-${i}`} listening={false}>
                        <Line
                          points={[centre.x - arm, centre.y, centre.x + arm, centre.y]}
                          stroke={c.color}
                          strokeWidth={2}
                          listening={false}
                        />
                        <Line
                          points={[centre.x, centre.y - arm, centre.x, centre.y + arm]}
                          stroke={c.color}
                          strokeWidth={2}
                          listening={false}
                        />
                        <Circle
                          x={centre.x}
                          y={centre.y}
                          radius={c.r}
                          stroke={c.color}
                          strokeWidth={2.5}
                          listening={false}
                        />
                      </Group>
                    );
                  }
                  return (
                    <Circle
                      key={`calib-circle-${i}`}
                      x={centre.x}
                      y={centre.y}
                      radius={c.r * view.scale}
                      stroke={c.color}
                      strokeWidth={1.5}
                      dash={[6, 4]}
                      opacity={0.75}
                      listening={false}
                    />
                  );
                })}
                {/* Connecting polylines beneath the markers (checkpoint 131): a
                    dense traced curve reads as one clean line, not 500 overlapping
                    dots. Non-interactive; one Konva Line per contiguous run. */}
                {seriesLines?.flatMap((series, si) =>
                  series.runs.map((run, ri) => (
                    <Line
                      key={`sl-${si}-${ri}`}
                      points={run.flatMap((p) => {
                        const s = imageToScreen(view, p.x, p.y);
                        return [s.x, s.y];
                      })}
                      stroke={series.color}
                      strokeWidth={1.8}
                      lineCap="round"
                      lineJoin="round"
                      listening={false}
                    />
                  ))
                )}
                {extraSelected?.map((p, i) => {
                  const q = imageToScreen(view, p.x, p.y);
                  return <Circle key={`xsel-${i}`} x={q.x} y={q.y} radius={7.5} stroke={theme.color.primary.main} strokeWidth={2.5} listening={false} />;
                })}
                {points?.map((point) => {
                  const { x: screenX, y: screenY } = imageToScreen(view, point.x, point.y);
                  const interactive = point.draggable ?? false;
                  // labelAway is given in image coordinates, like everything else a
                  // caller hands us; the placement is computed on screen so it does not
                  // stretch with zoom.
                  const awayOf = (m: CanvasMarker) =>
                    m.labelAway ? imageToScreen(view, m.labelAway.x, m.labelAway.y) : undefined;
                  if (point.kind === 'calibration') {
                    // A crosshair reticle (ring + center dot + 4 ticks) so an axis
                    // handle reads as a precise reference, not a data dot. Drawn in
                    // a draggable Group; an invisible-but-listening hit disc catches
                    // the drag/click so the thin strokes don't have to (checkpoint 59).
                    return (
                      <Fragment key={point.id}>
                        <Group
                          x={screenX}
                          y={screenY}
                          draggable={interactive}
                          onClick={(e) => onMarkerClick?.(point.id, e.evt.shiftKey)}
                          onDragStart={cancelDragIfPanning}
                          onDragMove={(e) => setHover({ x: e.target.x(), y: e.target.y() })}
                          onDragEnd={(e) => onMarkerDragEndInternal(point.id, e, { x: screenX, y: screenY })}
                        >
                          <Circle radius={12} fill="#000000" opacity={0} listening={interactive} />
                          {point.selected && (
                            // Keyboard-nudge selection highlight (checkpoint 127).
                            <Circle radius={11} stroke={theme.color.primary.main} strokeWidth={2.5} listening={false} />
                          )}
                          <Circle radius={7} stroke={point.color} strokeWidth={2} listening={false} />
                          <Circle radius={1.6} fill={point.color} listening={false} />
                          <Line points={[-12, 0, -8, 0]} stroke={point.color} strokeWidth={1.6} listening={false} />
                          <Line points={[8, 0, 12, 0]} stroke={point.color} strokeWidth={1.6} listening={false} />
                          <Line points={[0, -12, 0, -8]} stroke={point.color} strokeWidth={1.6} listening={false} />
                          <Line points={[0, 8, 0, 12]} stroke={point.color} strokeWidth={1.6} listening={false} />
                        </Group>
                        {(() => {
                          const lp = labelPlacement(screenX, screenY, 12, awayOf(point), point.labelBelow);
                          return (
                            <KonvaText
                              x={lp.align === 'right' ? lp.x - 200 : lp.x}
                              y={lp.y}
                              width={200}
                              align={lp.align}
                              text={point.label}
                              fontSize={12}
                              fontFamily="system-ui, sans-serif"
                              fill={theme.color.overlay.stroke}
                              listening={false}
                            />
                          );
                        })()}
                      </Fragment>
                    );
                  }
                  if (point.kind === 'cap') {
                    // ⚑⚑ AN ERROR CAP HAS NO MARK OF ITS OWN - B1, and the
                    // reason it is a fix rather than a preference. It used to
                    // draw a "ball" here while the whisker drew a tick at the
                    // same place: two objects for one thing, one moved live by
                    // Konva and the other frozen until release, so they visibly
                    // separated while the record stayed perfectly correct.
                    // David: *"they are moved independently from the bars when
                    // moving them, and it just does not look so good."*
                    //
                    // So this marker draws NOTHING. Its whole job is to be
                    // grabbable, and the cap you see is the whisker's own tick
                    // - drawn black, and recomputed from `capDrag` while this
                    // marker is under the cursor. There is no second object
                    // left that COULD drift.
                    //
                    // ⚑ The invisible hit disc is the same trick the reticle and
                    // the `aid` square already use, so a thin mark is still easy
                    // to grab.
                    //
                    // ⚑⚑ AND THE SELECTION IS DRAWN ON THE WHISKER, NOT HERE.
                    // A ring survived B1's sweep, so a selected cap was announced
                    // by a CIRCLE while a cap is a BAR - David: *"Why do we mark
                    // it with a sphere when we are dragging, and then a handlebar
                    // once it is set? It should always be a handle bar, no?"* It
                    // was round only because every other selectable thing is. The
                    // convention this file already keeps is that the highlight
                    // takes the SHAPE of the thing it highlights: a dot gets a
                    // ring at radius + 4, the aid's square grip gets a square at
                    // r + 3. So a cap gets a heavier bar along its own tick, and
                    // it is drawn where the cap is drawn - which is the only
                    // place that follows the drag live.
                    const interactive = point.draggable ?? false;
                    // ⚑⚑ BOUND TO ITS AXIS ON SCREEN, not only in the record.
                    // The model already puts a cap back on its datum's value
                    // axis on release (`errorCapDragLine` + `constrainCap`), and
                    // that was invisible until the whisker started following the
                    // drag: the bar then leaned diagonally under the cursor and
                    // snapped straight afterwards, teaching the user that a
                    // diagonal error bar is something they might get. Pattern 4,
                    // and the SAME projection the colour key's handle uses.
                    //
                    // ⚑ The line arrives in image space and is projected in
                    // SCREEN space, which is exact: `imageToScreen` is a uniform
                    // scale plus a translation, so a direction converts by scale
                    // alone and the projection is the same operation either way.
                    //
                    // ⚑ Absent for an axes that cannot say which way its value
                    // runs - there the cap is free, which is the documented
                    // default, and Konva gets no bound at all.
                    const line = point.dragLine;
                    const dragBound = line
                      ? (pos: { x: number; y: number }) => {
                          const o = imageToScreen(view, line.origin.x, line.origin.y);
                          const ux = line.direction.x;
                          const uy = line.direction.y;
                          const along = (pos.x - o.x) * ux + (pos.y - o.y) * uy;
                          return { x: o.x + ux * along, y: o.y + uy * along };
                        }
                      : undefined;
                    return (
                      <Group
                        key={point.id}
                        x={screenX}
                        y={screenY}
                        draggable={interactive}
                        {...(dragBound ? { dragBoundFunc: dragBound } : {})}
                        onClick={(e) => onMarkerClick?.(point.id, e.evt.shiftKey)}
                        onContextMenu={(e) => {
                          e.evt.preventDefault();
                          e.cancelBubble = true;
                          onPointContextMenu?.(point.id, e.evt.clientX, e.evt.clientY);
                        }}
                        onDragStart={cancelDragIfPanning}
                        onDragMove={(e) => {
                          setHover({ x: e.target.x(), y: e.target.y() });
                          setCapDrag({ id: point.id, x: e.target.x(), y: e.target.y() });
                        }}
                        onDragEnd={(e) => {
                          // Cleared BEFORE the commit, so the one frame between
                          // "drag finished" and "model updated" draws from the
                          // model rather than from a stale live position.
                          setCapDrag(null);
                          onMarkerDragEndInternal(point.id, e, { x: screenX, y: screenY });
                        }}
                      >
                        <Circle radius={11} fill="#000000" opacity={0} listening={interactive} />
                      </Group>
                    );
                  }
                  if (point.kind === 'aid') {
                    // ⚑⚑ AN AID DRAWS NOTHING HERE ANY MORE. Its whole job is to
                    // be GRABBABLE, exactly as `cap` above: the tick you see is
                    // drawn once, in `aidGlyphs`, together with its grip, and it
                    // follows this drag live. There is no second object left that
                    // COULD drift.
                    //
                    // ⚠️ WHAT THIS REPLACED, so nobody rebuilds it: a violet
                    // square drawn HERE, beside a mark painted in the bin-glyph
                    // layer in BLACK with `listening={false}`. Two objects, two
                    // colours, 14px apart, and only the square could be moved -
                    // so reaching for the tick did nothing, and during a drag the
                    // mark stayed frozen while the square left it. David, reading
                    // the loupe: *"Why is the tick marker these two separate
                    // pieces and you can only move one?"* It is the error-bar cap
                    // defect that was fixed for `cap` and never swept to `aid`.
                    //
                    // ⚑⚑ THE HIT AREA IS THE GRIP'S DISC, AND THAT IS A MEASURED
                    // DECISION, not a retreat. The first version added an
                    // invisible thick line spanning the whole mark, so the tick
                    // could be grabbed anywhere along it - and the mark's inner
                    // end sits ON the category axis, which on a chart whose
                    // categories run along the value baseline is exactly where a
                    // bar's drag-box starts. The tick then swallowed the bar
                    // capture. Caught by the e2e (`types a category name and
                    // prefills it into the next series`), where series 1's
                    // second bar simply never appeared.
                    // ▶ The disc is 11px and the mark is 14px, so it already
                    // covers everything except the ~3px nearest the axis - which
                    // is precisely the part that overlapped. Nearly all of "grab
                    // the mark, not the square" survives, and the collision does
                    // not.
                    // ⚑⚑ BOUND TO ITS AXIS ON SCREEN - the same projection the
                    // cap above uses, and for the same reason. `moveTick` has
                    // always projected the drop point onto the axis and clamped
                    // it between its neighbours, so the record was right while
                    // the picture leaned off and snapped back. Pattern 4.
                    const aidLine = point.dragLine;
                    const aidBound = aidLine
                      ? (pos: { x: number; y: number }) => {
                          const o = imageToScreen(view, aidLine.origin.x, aidLine.origin.y);
                          const ux = aidLine.direction.x;
                          const uy = aidLine.direction.y;
                          const along = (pos.x - o.x) * ux + (pos.y - o.y) * uy;
                          return { x: o.x + ux * along, y: o.y + uy * along };
                        }
                      : undefined;
                    return (
                      <Group
                        key={point.id}
                        x={screenX}
                        y={screenY}
                        draggable={interactive}
                        {...(aidBound ? { dragBoundFunc: aidBound } : {})}
                        onClick={(e) => {
                          if (point.clickThrough) {
                            const at = e.target.getStage()?.getPointerPosition();
                            if (at) {
                              const p = screenToImage(view, at.x, at.y);
                              onImageClick?.(p.x, p.y);
                            }
                            return;
                          }
                          onMarkerClick?.(point.id, e.evt.shiftKey);
                        }}
                        onDragStart={cancelDragIfPanning}
                        onDragMove={(e) => {
                          setHover({ x: e.target.x(), y: e.target.y() });
                          setAidDrag({ id: point.id, x: e.target.x(), y: e.target.y() });
                        }}
                        onDragEnd={(e) => {
                          // Cleared BEFORE the commit, so the one frame between
                          // "drag finished" and "model updated" draws from the
                          // model rather than from a stale live position.
                          setAidDrag(null);
                          onMarkerDragEndInternal(point.id, e, { x: screenX, y: screenY });
                        }}
                      >
                        <Circle radius={11} fill="#000000" opacity={0} listening={interactive} />
                        {point.label && (
                          // ⚑ An aid's own text is an OFFER (v2.7: a category name read from the figure's labels,
                          // until it is used): italic in its mark's colour, centred under the grip, in the Group so it follows a drag, and
                          // haloed in white so it reads over the figure's own labels and ink.
                          <KonvaText
                            x={-100}
                            y={9}
                            width={200}
                            align="center"
                            text={point.label}
                            fontSize={12}
                            fontStyle={point.labelMuted ? 'italic' : 'normal'}
                            fontFamily="system-ui, sans-serif"
                            fill={point.labelColor ?? (point.labelMuted ? theme.color.text.legend : theme.color.overlay.stroke)}
                            stroke="#ffffff"
                            strokeWidth={3}
                            fillAfterStrokeEnabled
                            listening={false}
                          />
                        )}
                      </Group>
                    );
                  }
                  return (
                    <Fragment key={point.id}>
                      {point.selected && (
                        // Highlight ring for the active/selected point (checkpoint 58).
                        <Circle x={screenX} y={screenY} radius={(point.radius ?? 5) + 4} stroke={theme.color.primary.main} strokeWidth={2.5} listening={false} />
                      )}
                      <Circle
                        x={screenX}
                        y={screenY}
                        radius={point.radius ?? 5}
                        fill={point.color}
                        stroke={point.selected ? theme.color.primary.main : theme.color.overlay.stroke}
                        strokeWidth={point.selected ? 2 : 1}
                        draggable={point.draggable ?? false}
                        // Non-draggable markers must not enter Konva's hit
                        // graph at all: otherwise a click that happens to
                        // land exactly on one (e.g. mid-calibration, before
                        // it's draggable) reports e.target as the Circle
                        // instead of the Stage and gets silently swallowed
                        // instead of registering as the next image click.
                        listening={point.draggable ?? false}
                        // ⚑ Forward `shiftKey`. The caller's Select branch
                        // implements Shift-toggle multi-select and says so in
                        // its own comment, but this handler dropped the event
                        // entirely, so `shiftKey` arrived undefined on every
                        // DATA-point click and Shift always replaced the
                        // selection. The calibration-handle branch above has
                        // always forwarded it, which is exactly why this hid:
                        // the mechanism worked, just never for the markers the
                        // Select tool exists for. (v2.0 audit, round 2.)
                        onClick={(e) => onMarkerClick?.(point.id, e.evt.shiftKey)}
                        onContextMenu={(e) => {
                          // A data point's own context menu -- stop the event
                          // reaching the stage's empty-canvas handler, and suppress
                          // the native browser menu. The caller decides what the id
                          // means (only active-series `point-*` ids get a menu).
                          e.evt.preventDefault();
                          e.cancelBubble = true;
                          onPointContextMenu?.(point.id, e.evt.clientX, e.evt.clientY);
                        }}
                        onDragStart={cancelDragIfPanning}
                        // During a Konva shape drag the Stage's own onMouseMove
                        // doesn't fire (Konva captures the pointer at the window),
                        // so the cursor-following loupe would freeze. Feed the
                        // dragged marker's live position into `hover` so the loupe
                        // tracks the point being moved (checkpoint 58).
                        onDragMove={(e) => setHover({ x: e.target.x(), y: e.target.y() })}
                        onDragEnd={(e) => onMarkerDragEndInternal(point.id, e, { x: screenX, y: screenY })}
                      />
                      {(() => {
                        const lp = labelPlacement(screenX, screenY, 8, awayOf(point));
                        return (
                          <KonvaText
                            x={lp.align === 'right' ? lp.x - 200 : lp.x}
                            y={lp.y}
                            width={200}
                            align={lp.align}
                            text={point.label}
                            fontSize={12}
                            fontFamily="system-ui, sans-serif"
                            fill={theme.color.overlay.stroke}
                            listening={false}
                          />
                        );
                      })()}
                    </Fragment>
                  );
                })}
                {boxPlotGlyphs?.map((segments, glyphIndex) =>
                  segments.map((segment, segmentIndex) => {
                    const from = imageToScreen(view, segment.from.x, segment.from.y);
                    const to = imageToScreen(view, segment.to.x, segment.to.y);
                    return (
                      <Line
                        key={`box-glyph-${glyphIndex}-${segmentIndex}`}
                        points={[from.x, from.y, to.x, to.y]}
                        stroke={theme.color.overlay.stroke}
                        strokeWidth={1.5}
                        listening={false}
                      />
                    );
                  })
                )}
                {candlestickGlyphs?.map((glyph, glyphIndex) => (
                  <Fragment key={`candle-glyph-${glyphIndex}`}>
                    {/* ⚑⚑ A FALLING CANDLE IS FILLED, a rising one hollow - the
                        figure's own convention, and the reason the overlay can
                        CHECK the reading. Direction is not clicked: the walk
                        marks both body edges by POSITION, bottom-up, and the
                        body's own colour names them (`candleDirection.ts`). The
                        two edges are the same rectangle either way round, so the
                        fill is the only thing that shows a colour read the wrong
                        way - and the flip beside the table is what answers it. */}
                    {!glyph.rising && (
                      <Line
                        points={glyph.body.flatMap((p) => {
                          const s = imageToScreen(view, p.x, p.y);
                          return [s.x, s.y];
                        })}
                        closed
                        fill={theme.color.overlay.stroke}
                        opacity={0.35}
                        listening={false}
                      />
                    )}
                    {glyph.segments.map((segment, segmentIndex) => {
                      const from = imageToScreen(view, segment.from.x, segment.from.y);
                      const to = imageToScreen(view, segment.to.x, segment.to.y);
                      return (
                        <Line
                          key={`candle-glyph-${glyphIndex}-${segmentIndex}`}
                          points={[from.x, from.y, to.x, to.y]}
                          stroke={theme.color.overlay.stroke}
                          strokeWidth={1.5}
                          listening={false}
                        />
                      );
                    })}
                  </Fragment>
                ))}
                {tupleGlyphs?.map((segments, glyphIndex) =>
                  segments.map((segment, segmentIndex) => {
                    const from = imageToScreen(view, segment.from.x, segment.from.y);
                    const to = imageToScreen(view, segment.to.x, segment.to.y);
                    return (
                      <Line
                        key={`bin-glyph-${glyphIndex}-${segmentIndex}`}
                        points={[from.x, from.y, to.x, to.y]}
                        stroke={theme.color.overlay.stroke}
                        strokeWidth={2}
                        listening={false}
                      />
                    );
                  })
                )}
                {/* ⚑⚑ ONE OBJECT PER MARK. The tick, its grip and its picked
                    ring are drawn HERE, together, in the aid's own violet - and
                    the marker over them draws nothing at all. They used to be
                    two: a segment in the bin layer (black, `listening={false}`)
                    and a square in the marker layer 14px away, of which only the
                    square could be moved. Same defect the error-bar cap had, and
                    the same cure. */}
                {aidGlyphs?.map((glyph, glyphIndex) => {
                  // ⚑ The live offset, and this is the half that stops the drift:
                  // Konva moves the dragged marker and nothing else, so anything
                  // drawn from the model is frozen until release. When this
                  // mark's own handle is under the cursor, the WHOLE mark is
                  // shifted by how far that handle has travelled.
                  const gripScreen = glyph.grip ? imageToScreen(view, glyph.grip.x, glyph.grip.y) : null;
                  const live =
                    aidDrag && glyph.markerId && aidDrag.id === glyph.markerId && gripScreen
                      ? { dx: aidDrag.x - gripScreen.x, dy: aidDrag.y - gripScreen.y }
                      : { dx: 0, dy: 0 };
                  const r = glyph.gripRadius ?? 4;
                  return (
                    <Fragment key={`aid-glyph-${glyphIndex}`}>
                      {glyph.segments.map((segment, segmentIndex) => {
                        const from = imageToScreen(view, segment.from.x, segment.from.y);
                        const to = imageToScreen(view, segment.to.x, segment.to.y);
                        return (
                          <Line
                            key={`aid-seg-${segmentIndex}`}
                            points={[from.x + live.dx, from.y + live.dy, to.x + live.dx, to.y + live.dy]}
                            stroke={glyph.color}
                            strokeWidth={2}
                            listening={false}
                          />
                        );
                      })}
                      {gripScreen && (
                        <>
                          {glyph.selected && (
                            <Rect
                              x={gripScreen.x + live.dx - r - 3}
                              y={gripScreen.y + live.dy - r - 3}
                              width={(r + 3) * 2}
                              height={(r + 3) * 2}
                              stroke={theme.color.primary.main}
                              strokeWidth={2.5}
                              listening={false}
                            />
                          )}
                          {/* ⚑ A SQUARE. Round is spoken for twice over (a data
                              dot and the calibration reticle's ring), and the
                              difference has to survive at 4px: square reads as a
                              grip. Unchanged from what the marker layer drew -
                              what changed is that it is now part of the mark. */}
                          <Rect
                            x={gripScreen.x + live.dx - r}
                            y={gripScreen.y + live.dy - r}
                            width={r * 2}
                            height={r * 2}
                            fill={glyph.color}
                            stroke={theme.color.overlay.stroke}
                            strokeWidth={1}
                            listening={false}
                          />
                        </>
                      )}
                    </Fragment>
                  );
                })}
                {errorBarGlyphs?.map((whisker, glyphIndex) => {
                  // Which cap the selection belongs to, read off the marker that
                  // IS that cap - one source for "selected", not a second copy.
                  const capSelected = !!whisker.capMarkerId && selectedCapIds.has(whisker.capMarkerId);
                  // ⚑⚑ THE LIVE POSITION, AND THIS IS THE WHOLE OF B1. Konva
                  // moves a dragged marker and nothing else, so anything drawn
                  // from the model is frozen until release - which is exactly why
                  // the old ball and the whisker end separated on screen while
                  // the record stayed perfectly correct (CLAUDE.md pattern 4:
                  // the picture lies and the data does not). The whisker names
                  // the marker its cap IS, so when that marker is under the
                  // cursor the glyph is recomputed from where the cursor is.
                  //
                  // ⚑ Recomputed in IMAGE space, not screen space, so the cap's
                  // tick keeps the size it has at this zoom and the whisker does
                  // not change shape merely because it is being moved.
                  const live =
                    capDrag && whisker.capMarkerId && capDrag.id === whisker.capMarkerId
                      ? computeWhiskerGlyph(
                          whisker.bar.from,
                          screenToImage(view, capDrag.x, capDrag.y)
                        )
                      : whisker;
                  const seg = (s: GlyphSegment) => {
                    const from = imageToScreen(view, s.from.x, s.from.y);
                    const to = imageToScreen(view, s.to.x, s.to.y);
                    return [from.x, from.y, to.x, to.y];
                  };
                  return (
                    <Fragment key={`errorbar-glyph-${glyphIndex}`}>
                      {/* The bar, in the series' colour. Zero-length when a cap
                          sits on its datum, which draws nothing - the honest
                          picture of no extent. */}
                      <Line
                        points={seg(live.bar)}
                        stroke={rgbToHex(whisker.color)}
                        strokeWidth={2}
                        listening={false}
                      />
                      {/* ⚑ The cap. Black and heavier than the bar, because it
                          is the measured endpoint AND the handle - David: "let's
                          keep the end of the handles black, and the line that
                          goes to them a colour". Still listening={false}: the
                          hit area is the marker sitting over it, which is what
                          the drag machinery already knows how to move. */}
                      {capSelected && (
                        /* The selection, in the cap's own form. Drawn under the
                           cap so the black tick stays on top and reads as the
                           measurement, with the highlight around it - the same
                           layering the data dot's ring uses. A round line cap
                           extends by half the stroke, so this stands 4px proud
                           at each end without any geometry of its own: the bar's
                           spelling of the ring's radius + 4. */
                        <Line
                          points={seg(live.cap)}
                          stroke={theme.color.primary.main}
                          strokeWidth={8}
                          lineCap="round"
                          listening={false}
                        />
                      )}
                      <Line
                        points={seg(live.cap)}
                        stroke={theme.color.overlay.capStroke}
                        strokeWidth={3}
                        lineCap="round"
                        listening={false}
                      />
                    </Fragment>
                  );
                })}
                {curveFitLine && curveFitLine.length > 1 && (
                  <Line
                    points={curveFitLine.flatMap((p) => {
                      const s = imageToScreen(view, p.x, p.y);
                      return [s.x, s.y];
                    })}
                    stroke="#7fcf7f"
                    strokeWidth={2}
                    // Clickable only when a handler is wired (inspect modes) -- a
                    // wider hit stroke makes the thin curve easy to hit; the click
                    // is stopped so it doesn't also fall through to the stage.
                    listening={!!onCurveFitClick}
                    hitStrokeWidth={onCurveFitClick ? 12 : 0}
                    onClick={
                      onCurveFitClick
                        ? (e) => {
                            e.cancelBubble = true;
                            onCurveFitClick();
                          }
                        : undefined
                    }
                  />
                )}
                {/* Geometry overlay (v1.1): the measured PATH (points connected in
                    order) so arc length/curvature are legible; shaded fill when
                    closed; a ring on the max-curvature point. Display-only. */}
                {geometryOverlay?.path && geometryOverlay.path.length >= 2 && (
                  <Line
                    points={geometryOverlay.path.flatMap((p) => {
                      const s = imageToScreen(view, p.x, p.y);
                      return [s.x, s.y];
                    })}
                    closed={geometryOverlay.closed ?? false}
                    stroke="#e8912d"
                    strokeWidth={1.5}
                    fill={geometryOverlay.closed ? 'rgba(232, 145, 45, 0.15)' : undefined}
                    listening={false}
                  />
                )}
                {geometryOverlay?.maxCurvature && (() => {
                  const s = imageToScreen(view, geometryOverlay.maxCurvature.x, geometryOverlay.maxCurvature.y);
                  return (
                    <>
                      <Circle x={s.x} y={s.y} radius={9} stroke="#d8412f" strokeWidth={2.5} listening={false} />
                      <Circle x={s.x} y={s.y} radius={2} fill="#d8412f" listening={false} />
                    </>
                  );
                })()}
                {/* Trace Challenge reveal (v1.2): the TRUE answer over the figure --
                    dashed green curves + hollow markers. Display only. */}
                {gridSelection && gridSelection.length > 2 && (
                  <Line
                    points={gridSelection.flatMap((p) => {
                      const sc = imageToScreen(view, p.x, p.y);
                      return [sc.x, sc.y];
                    })}
                    closed
                    stroke={GRID_OVERLAY_COLOR}
                    strokeWidth={2.5}
                    // ⚑⚑ AN OUTLINE, WITH NO FILL AT ALL. This was a translucent
                    // wash, on the reasoning that a wash covers the cell's colour
                    // less than a solid fill would. Taken one step further that
                    // argument ends here: the cell's COLOUR IS the datum being
                    // inspected, so tinting it AT ALL means the one cell the user
                    // picked is the one cell that no longer matches the figure -
                    // and the matrix, which mirrors it, would disagree too.
                    // David: *"absolute MIRRORING… That is the ground truth."*
                    // ⚑ The table's pick is now the same outline, so "picked"
                    // looks like "picked" in both places without being told.
                    listening={false}
                  />
                )}
                {/* ⚑⚑ THE COLOUR KEY'S OWN HANDLE (P1 + David's idea, 2026-08-15).
                    A caliper straddling the strip: a rectangle with a tick out
                    each side and a line down the middle marking the exact
                    position. Deliberately none of the other three shapes - a
                    reticle says "precise reference", a square says "grab and
                    slide", a dot says "datum" - because this is a READING shown
                    on an axis, and it has to be told apart from all of them at a
                    glance.
                    ⚑ The middle line is the SAME purple that already means
                    "picked" in the matrix and on the cell outline, so the three
                    read as one selection rather than three unrelated marks.
                    ⚑⚑ CONSTRAINED TO THE STRIP, and bound to it ON SCREEN.
                    `dragBoundFunc` projects the pointer onto the key's own line,
                    so the handle cannot leave the axis it means something on -
                    pattern 4, which cost v2.2 every constrained handle it had.
                    The SAME projection reports the position for the record
                    (`positionOnStrip`), so what is drawn and what is stored
                    cannot disagree. */}
                {/* ⚑⚑ THE KEY'S CALIBRATED EXTENT, at the ends of the key. See
                    the `keySpan` prop for why these two numbers are on screen -
                    they were computed and exported all along and shown nowhere,
                    which is how a linear reading of a log key produced thirty
                    plausible cells and a negative floor nobody could see.
                    ⚑ Drawn from the SAME strip centreline as the cursor above,
                    so the extent and the reading cannot disagree about where the
                    key is, and it follows zoom, pan and recalibration for free.
                    ⚑ Placed OUTSIDE each end, along the key's own direction, so
                    it never covers the ramp it describes - the caliper already
                    learned that lesson ("the caliper HID THE VERY COLOUR IT
                    POINTS AT"). Non-interactive: it is a readout, not a handle. */}
                {keySpan && (() => {
                  const a = imageToScreen(view, keySpan.strip.from.x, keySpan.strip.from.y);
                  const b = imageToScreen(view, keySpan.strip.to.x, keySpan.strip.to.y);
                  const dx = b.x - a.x;
                  const dy = b.y - a.y;
                  const len = Math.hypot(dx, dy);
                  if (!Number.isFinite(len) || len < 1) return null;
                  const ux = dx / len;
                  const uy = dy / len;
                  // Clear of the bar's own depth, so a thick key does not sit on
                  // its own numbers. The thickness is the user's own two corner
                  // clicks, in IMAGE units, so it scales with the view exactly
                  // as the caliper's does.
                  // ⚑ The minimum clears the step's own marker label ("Key
                  // corner" / "Opposite corner"), which sits at the same end.
                  const gap = Math.max(16, (keySpan.strip.thickness * view.scale) / 2 + 10);
                  const W = 120;
                  const H = 14;
                  return (
                    <Fragment key="key-span">
                      <KonvaText
                        x={a.x - ux * gap - W}
                        y={a.y - uy * gap - H / 2}
                        width={W}
                        align="right"
                        text={fmtValue(roundToResolution(keySpan.from, keySpan.halfStep))}
                        fontSize={12}
                        fontFamily="system-ui, sans-serif"
                        fill={theme.color.overlay.stroke}
                        listening={false}
                      />
                      <KonvaText
                        x={b.x + ux * gap}
                        y={b.y + uy * gap - H / 2}
                        width={W}
                        align="left"
                        text={fmtValue(roundToResolution(keySpan.to, keySpan.halfStep))}
                        fontSize={12}
                        fontFamily="system-ui, sans-serif"
                        fill={theme.color.overlay.stroke}
                        listening={false}
                      />
                    </Fragment>
                  );
                })()}
                {keyCursor && (() => {
                  const a = imageToScreen(view, keyCursor.from.x, keyCursor.from.y);
                  const b = imageToScreen(view, keyCursor.to.x, keyCursor.to.y);
                  const dx = b.x - a.x;
                  const dy = b.y - a.y;
                  const len = Math.hypot(dx, dy);
                  if (!Number.isFinite(len) || len < 1) return null;
                  const at = { x: a.x + dx * keyCursor.t, y: a.y + dy * keyCursor.t };
                  const angle = (Math.atan2(dy, dx) * 180) / Math.PI;
                  // ⚑⚑ HALF THE MEASURED THICKNESS, NOT A CONSTANT. This was a
                  // hardcoded `9`, so on a key of any real depth the caliper read
                  // as a small box floating ON the bar rather than a caliper
                  // STRADDLING it (David: *"it does not take the full width of
                  // the colour key, and that looks wrong"*). The thickness comes
                  // from the user's own two corner clicks - the same measurement
                  // the sampler uses - and it is in IMAGE space, so it scales
                  // with the view like everything else the overlay draws.
                  // ⚑ THE PATTERN, three times in one day: a CONSTANT standing
                  // where a MEASUREMENT already exists.
                  const h = Math.max(5, (keyCursor.thickness * view.scale) / 2);
                  // How far the ticks project beyond the bar, so the ends of the
                  // caliper stay visible against the ink it is sitting on.
                  const tick = Math.max(5, h * 0.5);
                  const tOf = (pos: { x: number; y: number }) => {
                    const along = ((pos.x - a.x) * dx + (pos.y - a.y) * dy) / (dx * dx + dy * dy);
                    return along;
                  };
                  return (
                    <Group
                      x={at.x}
                      y={at.y}
                      rotation={angle}
                      draggable
                      dragBoundFunc={(pos) => {
                        const along = Math.max(0, Math.min(1, tOf(pos)));
                        return { x: a.x + dx * along, y: a.y + dy * along };
                      }}
                      onDragStart={(e) => {
                        cancelDragIfPanning(e);
                        setKeyCursorDragging(true);
                      }}
                      // ⚑⚑ PIN THE LOUPE TO THE CALIPER FOR THE DURATION OF THE
                      // DRAG. David: *"we should hijack the loupe when dragging
                      // the colour key marker, and pin it as part of the drag.
                      // Otherwise it is really difficult to see what colour you
                      // are selecting."* Right, and it matters more here than
                      // anywhere else in the app: the key is a thin band at 1:1
                      // and the user is being asked to MATCH A COLOUR BY EYE,
                      // which is the instrument B7 says their eye is.
                      // ⚑ THE MECHANISM ALREADY EXISTS, twenty lines up: a
                      // dragged data marker feeds its live position into `hover`
                      // for exactly this reason (Konva captures the pointer, so
                      // the Stage's own onMouseMove stops firing and the loupe
                      // would freeze). Same two lines, same reason - not a
                      // second way of driving the loupe.
                      // ⚑ Nothing new to composite: the loupe already draws the
                      // Konva overlay over the magnified image, so it magnifies
                      // the caliper too - which is only useful now that the
                      // caliper is a FRAME rather than a filled white box that
                      // hid the very colour it points at.
                      onDragMove={(e) => {
                        setHover({ x: e.target.x(), y: e.target.y() });
                        onKeyCursorDrag?.(tOf({ x: e.target.x(), y: e.target.y() }));
                      }}
                      onDragEnd={(e) => {
                        setKeyCursorDragging(false);
                        onKeyCursorDragEnd?.(tOf({ x: e.target.x(), y: e.target.y() }));
                      }}
                    >
                      {/* An invisible grab disc, the same trick the reticle uses
                          so thin strokes do not have to be hit exactly. */}
                      <Circle radius={14} fill="#000000" opacity={0} />
                      <Rect
                        x={-5}
                        y={-h}
                        width={10}
                        height={h * 2}
                        // ⚑⚑ A FRAME, NOT A FILLED BOX. It used to be painted
                        // white, so the caliper HID THE VERY COLOUR IT POINTS AT
                        // - and it is magnified in the loupe, where that is most
                        // of what you see. Open, the key's own ink shows through
                        // with the purple line marking the position, which is
                        // the comparison the whole gesture exists for.
                        stroke={theme.color.overlay.stroke}
                        strokeWidth={1.5}
                        listening={false}
                      />
                      <Line points={[0, -h - tick, 0, -h]} stroke={theme.color.overlay.stroke} strokeWidth={2} listening={false} />
                      <Line points={[0, h, 0, h + tick]} stroke={theme.color.overlay.stroke} strokeWidth={2} listening={false} />
                      <Line points={[0, -h, 0, h]} stroke={CATEGORY_TICK_COLOR} strokeWidth={2} listening={false} />
                    </Group>
                  );
                })()}
                {gridOverlay?.map((line, gi) =>
                  line.length > 1 ? (
                    <Line
                      key={`hm-grid-${gi}`}
                      points={line.flatMap((p) => {
                        const s = imageToScreen(view, p.x, p.y);
                        return [s.x, s.y];
                      })}
                      stroke={GRID_OVERLAY_COLOR}
                      strokeWidth={1.5}
                      dash={[6, 4]}
                      listening={false}
                    />
                  ) : null
                )}
                {challengeReveal?.curves.map((curve, ci) =>
                  curve.length > 1 ? (
                    <Line
                      key={`ch-curve-${ci}`}
                      points={curve.flatMap((p) => {
                        const s = imageToScreen(view, p.x, p.y);
                        return [s.x, s.y];
                      })}
                      stroke="#2e9e5b"
                      strokeWidth={2}
                      dash={[8, 5]}
                      listening={false}
                    />
                  ) : null
                )}
                {challengeReveal?.markers.map((p, mi) => {
                  const s = imageToScreen(view, p.x, p.y);
                  return <Circle key={`ch-mark-${mi}`} x={s.x} y={s.y} radius={6} stroke="#2e9e5b" strokeWidth={2} listening={false} />;
                })}
                {measureOverlays?.map((o) => {
                  const scr = o.points.map((p) => imageToScreen(view, p.x, p.y));
                  const lbl = imageToScreen(view, o.labelAt.x, o.labelAt.y);
                  const col = o.color ?? '#e8912d';
                  return (
                    <Fragment key={o.id}>
                      {scr.length >= 2 && (
                        <Line
                          points={scr.flatMap((s) => [s.x, s.y])}
                          stroke={col}
                          strokeWidth={2}
                          closed={o.closed ?? false}
                          {...(o.shade ? { fill: o.shade } : {})}
                          listening={false}
                        />
                      )}
                      {/* Rubber-band (v1.1): while placing a measurement, a dashed
                          line follows the cursor from the last placed point, so the
                          full direction/length is visible before the next click. */}
                      {o.id === 'measure-pending' && hover && scr.length >= 1 && (
                        <Line
                          points={[scr[scr.length - 1]!.x, scr[scr.length - 1]!.y, hover.x, hover.y]}
                          stroke={col}
                          strokeWidth={1.5}
                          dash={[5, 4]}
                          listening={false}
                        />
                      )}
                      {scr.map((s, i) => {
                        // Recorded measurements' vertices are clickable in Measure
                        // mode (checkpoint 128) so the arrow keys can nudge them;
                        // the in-progress 'measure-pending' / 'error-link-pending'
                        // overlays stay inert so a placing click is never swallowed.
                        const interactive = !!onMeasureVertexClick && !o.inert && o.id !== 'measure-pending' && o.id !== 'error-link-pending';
                        const isSel = interactive && selectedMeasureVertex?.id === o.id && selectedMeasureVertex.vertex === i;
                        return (
                          <Fragment key={`${o.id}-v${i}`}>
                            {isSel && <Circle x={s.x} y={s.y} radius={7} stroke={theme.color.primary.main} strokeWidth={2.5} listening={false} />}
                            <Circle x={s.x} y={s.y} radius={3.5} fill={col} listening={false} />
                            {interactive && (
                              <Circle
                                x={s.x}
                                y={s.y}
                                radius={9}
                                fill="#000000"
                                opacity={0}
                                onClick={() => onMeasureVertexClick!(o.id, i)}
                                onContextMenu={(e) => {
                                  e.evt.preventDefault();
                                  e.cancelBubble = true;
                                  onMeasureContextMenu?.(o.id, e.evt.clientX, e.evt.clientY);
                                }}
                              />
                            )}
                          </Fragment>
                        );
                      })}
                      {o.label && (
                        <KonvaText
                          x={lbl.x + 8}
                          y={lbl.y - 18}
                          text={o.label}
                          fontSize={12}
                          fontStyle="bold"
                          fontFamily="system-ui, sans-serif"
                          fill={col}
                          listening={false}
                        />
                      )}
                    </Fragment>
                  );
                })}
                {/* Select-tool lasso (v1.1 #6): the freeform loop being traced,
                    drawn closed + dashed like the marquee rect. Screen-space
                    already, so no view transform. */}
                {lassoCurrent && lassoCurrent.length > 1 && (
                  <Line
                    points={lassoCurrent.flatMap((p) => [p.x, p.y])}
                    closed
                    stroke={theme.color.primary.main}
                    strokeWidth={1.5}
                    dash={[6, 4]}
                    fill="rgba(22, 119, 130, 0.12)"
                    listening={false}
                  />
                )}
                {/* Crop selection (checkpoint 63): the live drag rect, or the
                    confirmed pending rect converted from image-pixel space.
                    Bar capture (v2.0) reuses this same drag but SOLID rather
                    than dashed -- a dashed rectangle reads as "select first,
                    decide later" (crop/region/marquee all are); this one
                    commits the instant the drag ends, so it should look like
                    it's drawing the bar itself, not proposing a selection. */}
                {cropDragRef.current && cropCurrent ? (
                  <Rect
                    x={Math.min(cropDragRef.current.x, cropCurrent.x)}
                    y={Math.min(cropDragRef.current.y, cropCurrent.y)}
                    width={Math.abs(cropCurrent.x - cropDragRef.current.x)}
                    height={Math.abs(cropCurrent.y - cropDragRef.current.y)}
                    stroke={boxMode ? CATEGORY_TICK_COLOR : theme.color.primary.main}
                    strokeWidth={1.5}
                    dash={boxMode ? undefined : [6, 4]}
                    fill={boxMode ? withAlpha(CATEGORY_TICK_COLOR, 0.15) : 'rgba(22, 119, 130, 0.12)'}
                    listening={false}
                  />
                ) : (
                  cropRect &&
                  (() => {
                    const a = imageToScreen(view, cropRect.x, cropRect.y);
                    const b = imageToScreen(view, cropRect.x + cropRect.width, cropRect.y + cropRect.height);
                    return (
                      <Rect
                        x={a.x}
                        y={a.y}
                        width={b.x - a.x}
                        height={b.y - a.y}
                        stroke={theme.color.primary.main}
                        strokeWidth={1.5}
                        dash={[6, 4]}
                        fill="rgba(22, 119, 130, 0.12)"
                        listening={false}
                      />
                    );
                  })()
                )}
                {/* Auto-extract region (B1): the persistent restrict-to rectangle,
                    amber to distinguish it from the teal crop rect. The live drag
                    reuses the crop rect above; this is the committed region. */}
                {heldBackRects?.map((r, i) => {
                  const a = imageToScreen(view, r.x, r.y);
                  const b = imageToScreen(view, r.x + r.width, r.y + r.height);
                  const common = {
                    x: a.x - 1,
                    y: a.y - 1,
                    width: b.x - a.x + 2,
                    height: b.y - a.y + 2,
                    listening: false,
                  };
                  // ⚑⚑ TWO STROKES, BECAUSE THE THING IT OUTLINES IS ALWAYS THE
                  // SERIES INK. Read cold off a screenshot, a single crimson
                  // dash on a magenta legend swatch was nearly invisible - and
                  // the ONE shape this ever draws on is, by construction, a
                  // shape in exactly the colour being traced. A light backing
                  // stroke under a dark dash reads over any fill, which is what
                  // every marching-ants selection does for the same reason.
                  return (
                    <Group key={`held-back-${i}`}>
                      <Rect {...common} stroke="rgba(255,255,255,0.95)" strokeWidth={3.5} />
                      <Rect {...common} stroke="#111827" strokeWidth={1.5} dash={[4, 3]} />
                    </Group>
                  );
                })}
                {regionRect && !cropDragRef.current && (() => {
                  const a = imageToScreen(view, regionRect.x, regionRect.y);
                  const b = imageToScreen(view, regionRect.x + regionRect.width, regionRect.y + regionRect.height);
                  return (
                    <Rect
                      x={a.x}
                      y={a.y}
                      width={b.x - a.x}
                      height={b.y - a.y}
                      stroke="#d97706"
                      strokeWidth={1.5}
                      dash={[6, 4]}
                      fill="rgba(217, 119, 6, 0.10)"
                      listening={false}
                    />
                  );
                })()}
              </Layer>
              {/* v2.8 P1: the agent points at things, on a layer of its own ABOVE
                  the overlay: never under what it points at, and still shown
                  when the person hides PlotTracer's marks with the eye button,
                  since a click on that would take them down (code review,
                  2026-11-28). Magenta, the app pointing at the image; fixed
                  screen size, anchored to figure pixels (P2). */}
              <Layer ref={agentLayerRef} listening={false}>
                {agentMarks?.map((m) => {
                  const badge = (x: number, y: number) => (
                    <Group key={`agent-mark-badge-${m.n}`} x={x} y={y} listening={false}>
                      <Circle radius={10} fill={LIVE_STEP_COLOR} stroke="#fff" strokeWidth={1.5} listening={false} />
                      <KonvaText text={String(m.n)} x={-10} y={-7} width={20} align="center" fontSize={14} fontStyle="bold" fill="#fff" listening={false} />
                    </Group>
                  );
                  if (m.at) {
                    const p = imageToScreen(view, m.at.x, m.at.y);
                    return (
                      <Group key={`agent-mark-${m.n}`} name="agent-mark" listening={false}>
                        <Circle x={p.x} y={p.y} radius={4} stroke={LIVE_STEP_COLOR} strokeWidth={2} listening={false} />
                        <Line points={[p.x + 3, p.y - 3, p.x + 8, p.y - 8]} stroke={LIVE_STEP_COLOR} strokeWidth={2} listening={false} />
                        {badge(p.x + 14, p.y - 14)}
                      </Group>
                    );
                  }
                  const a = imageToScreen(view, m.region.x, m.region.y);
                  const b = imageToScreen(view, m.region.x + m.region.width, m.region.y + m.region.height);
                  const arm = Math.min(12, (b.x - a.x) / 2, (b.y - a.y) / 2);
                  const corners: [number, number, number, number][] = [[a.x, a.y, 1, 1], [b.x, a.y, -1, 1], [a.x, b.y, 1, -1], [b.x, b.y, -1, -1]];
                  return (
                    <Group key={`agent-mark-${m.n}`} name="agent-mark" listening={false}>
                      {corners.map(([x, y, dx, dy], i) => (
                        <Line key={i} points={[x + dx * arm, y, x, y, x, y + dy * arm]} stroke={LIVE_STEP_COLOR} strokeWidth={2.5} listening={false} />
                      ))}
                      {badge(a.x, a.y)}
                    </Group>
                  );
                })}
              </Layer>
            </Stage>
          </div>
        )}
        {image &&
          hover &&
          !isDragging &&
          container &&
          // Hide the loupe when the cursor is over the OPEN CARD itself. Cards are
          // now click-THROUGH (pointer-events:none, so points can be placed under
          // them), which leaks their hover to the canvas -- otherwise the loupe
          // pops into the plot centre (dodging the card) while you're just using
          // the card. Uses the card's OWN rect (not `avoidRect`, which unions in
          // the full-height rail), so hovering the plot below the card still shows
          // the loupe.
          // ⚑⚑ A PINNED CALIPER DRAG OUTRANKS THE HIDE. The colour key is
          // routinely drawn where a card overlaps it, and vanishing mid-drag is
          // worst exactly when the loupe is most needed - the user is matching a
          // colour by eye and cannot see the band at 1:1. The hide exists for a
          // cursor RESTING over a card, which is not what this is.
          (keyCursorDragging ||
            !(
              loupeHideRect &&
              hover.x >= loupeHideRect.left &&
              hover.x <= loupeHideRect.left + loupeHideRect.width &&
              hover.y >= loupeHideRect.top &&
              hover.y <= loupeHideRect.top + loupeHideRect.height
            )) && (
            <Loupe
              image={image}
              view={view}
              cursor={hover}
              containerWidth={container.clientWidth}
              containerHeight={container.clientHeight}
              getOverlayCanvas={getOverlayCanvas}
              overlayVersion={points}
              avoid={avoidRect}
            />
          )}
        {hoverImagePoint && (() => {
          // The readout sits bottom-left by default; a tall open card is
          // anchored there too, so flip it to bottom-right when the card would
          // cover it (David: "readouts avoid cards"). ~150x24px at (8, bottom-8).
          const RW = 150;
          const RH = 24;
          const ch = container?.clientHeight ?? 0;
          const readoutTop = ch - 8 - RH;
          const flip =
            !!avoidRect &&
            ch > 0 &&
            8 < avoidRect.left + avoidRect.width &&
            8 + RW > avoidRect.left &&
            readoutTop < avoidRect.top + avoidRect.height &&
            readoutTop + RH > avoidRect.top;
          return (
            <div
              data-testid="cursor-readout"
              style={{
                position: 'absolute',
                ...(flip ? { right: 8 } : { left: 8 }),
                bottom: 8,
                fontSize: 12,
                color: '#ccc',
                background: 'rgba(0,0,0,0.5)',
                padding: '2px 6px',
                borderRadius: 4,
                pointerEvents: 'none',
              }}
            >
              x: {hoverImagePoint.x.toFixed(1)}, y: {hoverImagePoint.y.toFixed(1)}
            </div>
          );
        })()}
      </div>
    </div>
  );
});
