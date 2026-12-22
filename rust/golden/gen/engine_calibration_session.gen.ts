/**
 * Golden scripts for engine/calibrationSession.ts. The session is stateful, so a case is a SCRIPT: a graph type and
 * a list of public-method calls. The generator replays it on a real TypeScript session and records, after every
 * call, what it returned and an observation of the whole session (its undo snapshot, which carries every dataset
 * through the project model's serializer, plus the walk's and the table's getters). The Rust replays the same
 * script and must match after every step.
 *
 * Where the scripts come from:
 *  1. RECORDED from the repository's own tests: every engine test that drives a CalibrationSession is run here with
 *     the session's methods wrapped, so each session the tests build yields the calls they made, in order. A call
 *     whose arguments are not plain data (an image, an axes object, a callback) ends that session's script, as does
 *     a session built from a config that is not one of the declared graph types.
 *  2. SEEDED random walks on every graph type in ALL_AXES_TYPE_CONFIGS (clicks, typed values from per-type pools,
 *     options, reuse, chosen steps, repeats, series management, undo restores).
 * Only the methods the Rust port supports so far are replayed (SUPPORTED); a script is cut at its first other call.
 *
 * Dates are read in the process's zone and a bare time on today's date, so this runs in UTC at a fixed "now":
 *   TZ=UTC npx vitest run --config rust/golden/vitest.golden.config.ts rust/golden/gen/engine_calibration_session.gen.ts
 */
import { afterAll, it, vi } from 'vitest';
import { readdirSync } from 'node:fs';
import path from 'node:path';
import { CalibrationSession, ALL_AXES_TYPE_CONFIGS } from '../../../engine/calibrationSession';
import type { AxesTypeConfig, CalibratedAxes } from '../../../engine/calibrationSession';
import { Golden, encode, rng } from './_golden';
import { PlotData } from '../../../core/plotData';
import { serializeProject } from '../../../engine/projectFile';
import { buildExportJson } from '../../../engine/exportAssembly';
import { buildSpreadsheetSeries } from '../../../engine/spreadsheetModel';
import type { Dataset } from '../../../core/dataset';
import type { CategoryAxis } from '../../../core/categoryAxis';
import { buildCanvasMarkers, buildSeriesLines, radialLabelCentre } from '../../../engine/canvasOverlays';
import { categoryAidGlyphs, categoryTickMarkers } from '../../../engine/categoryTickOverlay';
import { DATA_EXTRACTION_TOOLS, autoExtractModesFor, dataExtractionToolGreyed, dataExtractionToolsFor, findLinesKind } from '../../../engine/toolMode';
import type { ToolMode } from '../../../engine/toolMode';
import { describeCaptureProgress } from '../../../engine/captureProgress';
import { heatmapAxisKinds, heatmapAxisSpans, heatmapBandCounts, heatmapBounds, heatmapGridToParams, initialGridFor, resolveHeatmapGrid } from '../../../engine/heatmapRun';
import type { HeatmapFrameCarrier } from '../../../engine/heatmapRun';
import { guidanceTip, noPointsHint } from '../../../engine/guidanceTip';
import { autoExtractAllGreyed, autoExtractTools, planAutoExtract } from '../../../engine/autoExtract';
import { HEALTHY_PIXELS } from '../../../engine/__tests__/fixtures/anyType';

const NOW = Date.UTC(2024, 2, 5, 12);

/** The public methods the Rust replays. Grows area by area. */
const SUPPORTED = new Set<string>([
  // construction, config, the walk
  'getSteps', 'getRepeatCount', 'addRepeat', 'removeRepeat', 'getOptions', 'setOption', 'setImageHeight',
  'getCalibrationInputs', 'adoptCalibration', 'showsLastCalibration', 'isCalibrated', 'getCurrentStep',
  'getStepIndex', 'getPlacedPoints', 'getPendingPixel', 'getCalibrationError', 'getGlobalFieldValues',
  'setGlobalFieldValue', 'handleCalibrationClick', 'isStepChosen', 'chooseStep', 'getReusableSteps',
  'reuseStepPixel', 'withdrawReusedPixels', 'confirmCalibrationValues', 'runCalibration', 'setSpokeName',
  'setCalibrationValues', 'updateCalibPointPixel',
  // category ticks (calibration half)
  'supportsCategoryTicks', 'setCategoryCount', 'markCategories', 'setCategoryTickConvention', 'moveCategoryTick',
  'applyDetectedCategoryTicks',
  // layers
  'getNotDataRegions', 'setNotDataRegions', 'getLegendRegion', 'setLegendRegion', 'moveNotDataRegionCorner',
  'getDataArea', 'setDataArea', 'moveDataAreaCorner',
  // series management
  'seriesWithReadings', 'setActiveDataset', 'addDataset', 'datasetNameError', 'removeDataset', 'renameDataset',
  'giveBackName', 'setDatasetColor', 'getDatasetCount', 'getActiveDatasetIndex', 'getDatasetInfos', 'getDataPoints',
  // reset, undo
  'reset', 'captureState', 'restoreState',
  // capture: points, slots, tuples
  'addDataPoint', 'addSegmentFillPoints', 'addAnchorPoint', 'getDataPointRoles', 'getDataPointRolesFor',
  'getTupleLabel', 'setTupleLabel', 'getPointLabels', 'setPointLabel', 'categoryAxisIncomplete', 'categoryIndexOfBand',
  'categoryBandAt', 'getMetadataKeys', 'hasSlots', 'getSlotNames', 'getErrorSlotNames', 'setSlotNames',
  'applyBoxPlotGroups', 'getCurrentSlotIndex', 'getCurrentTupleIndex', 'firstPixelOfTuple', 'pixelsOfTuple',
  'tupleIndexOfPixel', 'setSlotCursor', 'getCurrentSlotLabel', 'setNextSectorExploded', 'isAwaitingExplodedApex',
  'getExplodedStage', 'cancelExplodedSector', 'getExplodedEdgesPlaced', 'getSectorApex', 'nextSlot', 'previousSlot',
  'ringClosingPixel', 'getSpokeIndexOfPoint', 'previewSpiderCapture', 'removeLastPoint', 'removeDataPointAt',
  'removeDataPoints', 'activeHasErrorSeries', 'removeTuple', 'canSortByNearestNeighbour', 'sortByNearestNeighbour',
  'errorCapDragLine', 'updateDataPointPixel', 'setDataPointValue', 'getSuppliedDimsFor', 'setStackedHeight',
  'clearPoints',
  // loading, image edits
  'loadCalibrated', 'transformAllPixels',
  // error capture and the error record
  'getDatumPixelIndices', 'getErrorColumns', 'getErrorRows', 'getErrorRowsByTuple', 'getErrorDeltaRowsByTuple',
  'getErrorDeltaRows', 'getCapPixelRoles', 'getContourLevel', 'setContourLevelFromText', 'setContourLevel',
  'getErrorRelation', 'setErrorRelation', 'getResolvedErrorBars', 'getErrorCapDeltas', 'nearestDatumPixel',
  'captureErrorCap', 'findErrorBars', 'findErrorBarsEverySeries', 'getErrorCarrierNames', 'getErrorWhiskers',
  'removeErrorFromDatum', 'getValueColumns',
  // tables, exports, glyphs
  'getTupleRows', 'getSpiderTable', 'getLayeredNotice', 'getBarCategoryTable', 'valuePointIndexFor', 'renameCategory',
  'getHistogramBins', 'getBoxPlotGlyphs', 'getCandlestickGlyphs', 'setCandleRising', 'setCandlesFlipped',
  'candlesFlipped', 'getAllDatasetsData', 'getExportFields', 'getTableValueLabels', 'getTableDateFormats',
  'recordsPoints', 'getExportShape', 'getExportRows', 'getCalibrationPreview',
  // found lines
  'addFoundLines', 'getLinePoints', 'isGuidePointLine', 'foundLineId', 'seriesNamesForLine', 'closeLine', 'cutLineAt',
  'joinLines', 'movePointsToLine', 'eraseLinesInRect', 'eraseInRect', 'removeLinePoints', 'lineNearest',
  'moveSelectionToLine', 'replaceableFoundLines', 'getLabelRead', 'setLabelRead',
  // automatic capture, the category detectors' inputs
  'addSpiderTracePoints', 'addBarDetectBoxes', 'detectCategoryTicks', 'categoryDividersForDetect',
  'baselinePixelForDetect', 'severingRulePixelForDetect', 'getTupleGlyphs', 'readCandleDirections',
  // the seams: what the project file, the export and the spreadsheet read through the session
  '__seams__',
]);

/** The project file, the JSON export and the spreadsheet, each built by its own module from this session. */
function seams(s: CalibrationSession<CalibratedAxes>): unknown {
  const project = serializeProject(s, 'data:image/png;base64,AA', 'figure.png');
  const axes = s.getAxes();
  const json = axes ? JSON.parse(buildExportJson({ session: s, axes, configId: s.getConfig().id, scope: 'all', precision: 'auto', measures: [] } as never)) : null;
  const sheet = buildSpreadsheetSeries(s.getAllDatasetsData(), s.getDatasetInfos(), s);
  return JSON.parse(JSON.stringify({ project, json, sheet, ...screen(s) }));
}

/** A legend's entries for the auto-extract plan: names that match a series, one that does not, one with no name, two in
 * one ink, a sample with no color. */
const PLAN_ENTRIES = [
  { name: 'Series 1', colour: [200, 30, 30], sample: 'line', textBox: { x0: 0, y0: 0, x1: 10, y1: 0 } },
  { name: 'Bee', colour: [30, 30, 200], sample: 'marker', textBox: { x0: 0, y0: 10, x1: 10, y1: 10 } },
  { name: '', colour: [30, 30, 200], sample: 'marker', textBox: { x0: 0, y0: 20, x1: 10, y1: 20 } },
  { name: 'Fresh', colour: [30, 160, 30], textBox: { x0: 0, y0: 30, x1: 10, y1: 30 } },
  { name: 'None', colour: null, textBox: { x0: 0, y0: 40, x1: 10, y1: 40 } },
  { name: '', colour: [255, 127, 14], textBox: { x0: 0, y0: 50, x1: 10, y1: 50 } },
];

/** What the screen draws and says from the session's state, each built by its own module the way the Workspace builds
 * it: the canvas markers and series lines in four tool states, the category ticks, the tool rail, the capture progress,
 * the heatmap frame, the tips bar and the auto-extract plan. */
function screen(s: CalibrationSession<CalibratedAxes>): Record<string, unknown> {
  const config = s.getConfig();
  const axes = s.getAxes();
  const ai = s.getActiveDatasetIndex();
  const dataPoints = s.getDataPoints();
  const n = dataPoints.length;
  const placed = s.getPlacedPoints();
  const capRoles = s.getCapPixelRoles(ai);
  const first = dataPoints[0];
  const ringClosingIndex = config.axesKind === 'pie' && axes && first && s.ringClosingPixel(first.px, first.py) === 0 ? 0 : null;
  const allDatasetsData = s.getAllDatasetsData();
  const datasetInfos = s.getDatasetInfos();
  const base = {
    steps: s.getSteps(), placedPoints: placed, pendingPixel: s.getPendingPixel(), pendingPixelColor: '#pending', dataPoints,
    dataPointRoles: s.getDataPointRoles(), capRoles, allDatasetsData, datasetInfos, fallbackColor: '#fallback',
    axesKind: config.axesKind, isCalibrated: axes !== null, labelAway: radialLabelCentre(config.axesKind, axes), ringClosingIndex,
    activeDatasetIndex: ai,
  };
  const uis = overlayUis(n, Object.keys(placed)[0] ?? null, ai);
  const markers = uis.map((ui) => buildCanvasMarkers({ ...base, ...ui }));
  const lines = buildSeriesLines({ hasSlots: s.hasSlots(), allDatasetsData, dataPoints, datasetInfos, fallbackColor: '#fallback' });
  const ca = s.getCategoryAxis();
  const overlay = { edges: ca.getAxisEdges(), tickPoints: ca.getTickPoints() };
  const category = { glyphs: categoryAidGlyphs(overlay), markers: categoryTickMarkers(overlay) };
  const tools = [false, true].map((byHand) => ({
    applies: dataExtractionToolsFor(config, { byHand }),
    greyed: DATA_EXTRACTION_TOOLS.map((m) => dataExtractionToolGreyed(m, config, { byHand })),
  }));
  const toolMode = { tools, autoModes: autoExtractModesFor(config.autoExtractKind, config.id), findLines: findLinesKind(config.id) };
  const tupleNoun = config.tupleNoun ?? 'box';
  const progress = describeCaptureProgress({ slotLabel: s.getCurrentSlotLabel(), tupleIndex: s.getCurrentTupleIndex(), tupleNoun, dataset: s.getDataset() });
  let heatmap: unknown = null;
  if (axes) {
    const carrier = axes as unknown as HeatmapFrameCarrier;
    const bounds = heatmapBounds(carrier);
    const counts = heatmapBandCounts(carrier);
    const frame = heatmapAxisSpans(placed, axes);
    const grid = bounds ? initialGridFor(bounds, counts) : null;
    const params = grid && frame ? heatmapGridToParams(grid, frame) : null;
    heatmap = {
      kinds: heatmapAxisKinds(carrier), bounds, counts, frame: frame ? { x: frame.x, y: frame.y } : null, grid, params,
      resolved: params && frame ? resolveHeatmapGrid(params, frame) : null,
    };
  }
  const step = s.getCurrentStep();
  const pending = s.getPendingPixel();
  const roles = s.getDataPointRoles();
  const lastAnchor = roles.lastIndexOf('anchor');
  const active = [n ? n - 1 : null, null, null, null, lastAnchor >= 0 ? lastAnchor : null];
  const tips = (['place-point', 'calibrate', 'select', 'extract', 'interpolate'] as ToolMode[]).map((mode, k) =>
    guidanceTip({
      canvasHasImage: true, mode, figureCaptured: true, eyedropper: null, cropMode: false, hasCropRect: false,
      hasActiveMeasure: false, settingScale: false, pendingMeasureCount: 0, hasScaleDraft: false, measureError: null,
      measureTool: null, measureScaleUnit: null, isCalibrated: axes !== null, config, isCalibrating: step !== null,
      hasPendingPixel: pending !== null,
      currentStep: step ? { label: step.label, prompt: step.prompt, ...(step.reusedPrompt ? { reusedPrompt: step.reusedPrompt } : {}) } : null,
      pendingValueFieldCount: step?.valueFields.length ?? 0, stepIndex: s.getStepIndex(), stepCount: s.getSteps().length,
      selectedPointCount: k === 2 ? Math.min(n, 2) : 0, dataPointCount: n, activePointIndex: active[k]!, capRoles,
      activePointIsAnchor: active[k] != null && roles[active[k]!] === 'anchor', hasActiveHandle: k === 1 && Object.keys(placed).length > 0,
      hasSlots: s.hasSlots(), currentGroupLabel: s.getCurrentSlotLabel(), currentTupleIndex: s.getCurrentTupleIndex(), tupleNoun,
      captureProgressText: progress.text, categoryAxisUnplaced: s.categoryAxisIncomplete(),
    })
  );
  const hints = (['place-point', 'color-trace', 'find-lines'] as ToolMode[]).map((mode) => noPointsHint({ mode, config }));
  const auto = {
    tools: autoExtractTools(config),
    greyed: [false, true].map((byHand) => autoExtractAllGreyed(config, { byHand })),
    plan: planAutoExtract(config, PLAN_ENTRIES as never, datasetInfos),
  };
  return { markers, lines, category, toolMode, progress, heatmap, tips, hints, auto };
}

/** The four tool states the canvas markers are built in: placing points (the last one active), selecting (the first two),
 * the calibration card open (its first handle active), linking error bars to the active series. */
function overlayUis(n: number, firstHandle: string | null, ai: number) {
  return [
    { mode: 'place-point', calibrationCardOpen: false, activeHandleKey: null, activePointIndex: n ? n - 1 : null, selectedPointIndices: [], errorTargetIndex: ai },
    { mode: 'select', calibrationCardOpen: false, activeHandleKey: null, activePointIndex: null, selectedPointIndices: n > 1 ? [0, 1] : [], errorTargetIndex: ai },
    { mode: 'calibrate', calibrationCardOpen: true, activeHandleKey: firstHandle, activePointIndex: null, selectedPointIndices: [], errorTargetIndex: ai },
    { mode: 'error-bars', calibrationCardOpen: false, activeHandleKey: null, activePointIndex: n ? 0 : null, selectedPointIndices: [], errorTargetIndex: ai },
  ];
}

/** A white figure with each complete candle's body filled in one of two colors (some hollow, some off the figure). */
function candlesImage(probe: CalibrationSession<CalibratedAxes>, r: () => number): ReturnType<typeof rle> {
  const W = 620;
  const H = 620;
  const data = new Uint8ClampedArray(W * H * 4).fill(255);
  const ds = probe.getDataset();
  const colors = [[214, 39, 40], [44, 160, 44], [20, 20, 20]];
  for (const t of ds.getAllTuples()) {
    const o = t?.[1];
    const c = t?.[2];
    if (o == null || c == null) continue;
    const a = ds.getPixel(o);
    const b = ds.getPixel(c);
    const col = colors[Math.floor(r() * (r() < 0.1 ? 3 : 2))]!;
    const cx = Math.round((a.x + b.x) / 2);
    const half = 4 + Math.floor(r() * 10);
    const [y0, y1] = [Math.round(Math.min(a.y, b.y)), Math.round(Math.max(a.y, b.y))];
    for (let y = y0; y <= y1; y++)
      for (let x = cx - half; x <= cx + half; x++) {
        if (x < 0 || y < 0 || x >= W || y >= H) continue;
        const i = (y * W + x) * 4;
        data[i] = col[0]!;
        data[i + 1] = col[1]!;
        data[i + 2] = col[2]!;
      }
  }
  return rle({ data, width: W, height: H });
}

/** Every method the recorder watches: the supported ones plus the ones not yet ported (so a script is cut there,
 * rather than silently missing a call that changed the state). */
/** The TypeScript's private methods: called from inside, never part of a script. */
const PRIVATE = new Set('activeEntry addCapTo adoptTickClicks afterPlacing anyPointLabels applyAxesDerivedSlots applyCalibratedCategoryAxis buildDatasetEntry candleSampleWidth capRoleInTuples capturedAsCorners categoryCoordOf categoryDirection categoryFrameFor categoryIndexOfTuple categoryPositionOfTuple chainToNextTuple completeValuelessStep computeSlotCursorFor dataOf datasetAt dataValuesOf datumCount discardTuple dropAxislessPoints endColumnOrder errorAnchorFor errorBaseWord errorCarrierSlots errorRowsByTuple fixPendingExplodedAfterTupleRemoval freeDatasetName hasGivenName isCandleRising isFoundLine isHistogramBinShape liveSpokeStepKey loseCalibration orderTupleSlotsByValue otherDatasetNames ownSlots pieceName placeErrorCap positionFrameKind problemWith rebuildInterpolation registerCategoryIndexMetadataKey registerLabelMetadataKey registerRoleMetadataKey removeErrorCapsForDatum removeLinePointsWhere renumberGivenNames rideStackAbove roundErrorAt setSectorApex setSuppliedDims snapToRim snapToSpoke spokeIndexOfPoint stackBaseFor stackedFarCornerOf stackedNearOf stackedRideContext stackedTopOf suppliedDimsAt switchActiveDataset tupleCentresAlong tupleIndexAtDatum tuplePositionSpan usesCategoryAxis wantsAutoCategoryPrefill writeLinePoints writeTupleCategoryIndex'.split(' '));
const PUBLIC = Object.getOwnPropertyNames(CalibrationSession.prototype).filter((n) => n !== 'constructor' && !PRIVATE.has(n));

type Op = [string, ...unknown[]];
interface Script {
  type: string;
  ops: Op[];
}

const configId = (c: unknown): string | null => {
  const hit = ALL_AXES_TYPE_CONFIGS.find((x) => x === c);
  return hit ? hit.id : null;
};

/** Plain data only: numbers, strings, booleans, null, arrays and plain objects of those. */
function plain(v: unknown, depth = 0): boolean {
  if (depth > 12) return false;
  if (v === null || v === undefined) return true;
  const t = typeof v;
  if (t === 'number' || t === 'string' || t === 'boolean') return true;
  if (Array.isArray(v)) return v.every((x) => plain(x, depth + 1));
  if (t === 'object' && Object.getPrototypeOf(v) === Object.prototype) return Object.values(v as object).every((x) => plain(x, depth + 1));
  return false;
}

// ---------------------------------------------------------------------------------------------------------------
// 1. Recording the tests' sessions
// ---------------------------------------------------------------------------------------------------------------

const recorded: Script[] = [];
const live = new WeakMap<object, { script: Script; open: boolean; snaps: WeakMap<object, number> }>();
let depth = 0;

const proto = CalibrationSession.prototype as unknown as Record<string, (...a: unknown[]) => unknown>;
const originals: Record<string, (...a: unknown[]) => unknown> = {};
for (const name of PUBLIC) {
  const desc = Object.getOwnPropertyDescriptor(proto, name);
  if (!desc || typeof desc.value !== 'function') continue;
  originals[name] = desc.value;
  proto[name] = function (this: object, ...args: unknown[]) {
    if (depth === 0) note(this, name, args);
    depth++;
    try {
      const out = originals[name]!.apply(this, args);
      if (depth === 1 && name === 'captureState') {
        const rec = live.get(this);
        if (rec && rec.open && out && typeof out === 'object') rec.snaps.set(out, rec.script.ops.length - 1);
      }
      return out;
    } finally {
      depth--;
    }
  };
}

function note(session: object, name: string, args: unknown[]): void {
  let rec = live.get(session);
  if (!rec) {
    const id = configId(originals.getConfig!.call(session));
    rec = { script: { type: id ?? '', ops: [] }, open: id !== null, snaps: new WeakMap() };
    live.set(session, rec);
    if (id !== null) recorded.push(rec.script);
  }
  if (!rec.open) return;
  if (name === 'restoreState') {
    const at = rec.snaps.get(args[0] as object);
    if (at === undefined) {
      rec.open = false;
      return;
    }
    rec.script.ops.push([name, { __snap__: at }]);
    return;
  }
  if (name === 'loadCalibrated') {
    const enc = loadArgs(args);
    if (!enc) rec.open = false;
    else rec.script.ops.push([name, ...enc]);
    return;
  }
  if (name === 'detectCategoryTicks' && args[0] && typeof args[0] === 'object') {
    const img = rle(args[0] as { data: ArrayLike<number>; width: number; height: number });
    if (img.__rle__.length > 12000) {
      rec.open = false;
      return;
    }
    args = [img];
  }
  if ((name === 'findErrorBars' || name === 'findErrorBarsEverySeries') && args[0] && typeof args[0] === 'object') {
    const o = args[0] as { image?: { data: ArrayLike<number>; width: number; height: number } };
    if (o.image) {
      const img = rle(o.image);
      // a noisy figure would swamp the data file: such a script stops here
      if (img.__rle__.length > 12000) {
        rec.open = false;
        return;
      }
      args = [{ ...o, image: img }];
    }
  }
  if (!args.every((a) => plain(a))) {
    rec.open = false;
    return;
  }
  rec.script.ops.push([name, ...(JSON.parse(JSON.stringify(args, (_k, v) => (v === undefined ? '__undefined__' : v))) as unknown[])]);
}

/** loadCalibrated's objects as plain data: the axes, datasets and category axis through the project model's own
 * serializer (which the replay reads back on both sides), the layers as they are. */
function loadArgs(args: unknown[]): unknown[] | null {
  const [axes, datasets, cat, layer, regions, area] = args as [unknown, Dataset[], CategoryAxis | undefined, unknown, unknown, unknown];
  if (!axes || !Array.isArray(datasets) || ![layer, regions, area].every((a) => plain(a))) return null;
  try {
    const pd = new PlotData();
    pd.addAxes(axes as never);
    if (cat) pd.addCategoryAxis(cat);
    for (const d of datasets) {
      pd.addDataset(d);
      pd.setAxesForDataset(d, axes as never);
    }
    const doc = JSON.parse(JSON.stringify(pd.serialize()));
    return [{ __plotData__: doc, cat: !!cat }, ...JSON.parse(JSON.stringify([layer ?? null, regions ?? null, area ?? null]))];
  } catch {
    return null;
  }
}

/** The replay's side of loadArgs. Null when the document holds no axes. */
function loadObjects(args: unknown[]): unknown[] | null {
  const [doc, layer, regions, area] = args as [{ __plotData__: unknown; cat: boolean }, unknown, unknown, unknown];
  const pd = new PlotData();
  pd.deserialize(structuredClone(doc.__plotData__) as never);
  const axes = pd.getAxesColl()[0];
  if (!axes) return null;
  return [axes, pd.getDatasets(), doc.cat ? pd.getCategoryAxisColl()[0] : undefined, layer ?? undefined, regions ?? undefined, area ?? undefined];
}

/** An RGBA image as plain data: runs of [count, rgba as one 32-bit number]. */
function rle(img: { data: ArrayLike<number>; width: number; height: number }): { __rle__: number[]; width: number; height: number } {
  const out: number[] = [];
  const d = img.data;
  for (let i = 0; i < img.width * img.height; i++) {
    const v = ((d[i * 4]! << 24) >>> 0) + (d[i * 4 + 1]! << 16) + (d[i * 4 + 2]! << 8) + d[i * 4 + 3]!;
    if (out.length && out[out.length - 1] === v) out[out.length - 2]! += 1;
    else out.push(1, v);
  }
  return { __rle__: out, width: img.width, height: img.height };
}

function unrle(r: { __rle__: number[]; width: number; height: number }): { data: Uint8ClampedArray; width: number; height: number } {
  const data = new Uint8ClampedArray(r.width * r.height * 4);
  let at = 0;
  for (let k = 0; k < r.__rle__.length; k += 2) {
    const v = r.__rle__[k + 1]!;
    for (let n = 0; n < r.__rle__[k]!; n++, at += 4) {
      data[at] = v >>> 24;
      data[at + 1] = (v >>> 16) & 255;
      data[at + 2] = (v >>> 8) & 255;
      data[at + 3] = v & 255;
    }
  }
  return { data, width: r.width, height: r.height };
}

/** An op's arguments as the session takes them: run-length images decoded. */
function liveArgs(args: unknown[]): unknown[] {
  return args.map((a) => {
    if (a && typeof a === 'object' && '__rle__' in (a as object)) return unrle(a as { __rle__: number[]; width: number; height: number });
    if (a && typeof a === 'object' && 'image' in (a as object)) {
      const o = a as { image: { __rle__: number[]; width: number; height: number } };
      if (o.image && '__rle__' in o.image) return { ...o, image: unrle(o.image) };
    }
    return a;
  });
}

/** A white figure with a dark error bar (stem and caps, some sides missing) on each of the given points. */
function barsImage(points: { x: number; y: number }[], r: () => number): ReturnType<typeof rle> {
  const W = 620;
  const H = 620;
  const data = new Uint8ClampedArray(W * H * 4).fill(255);
  const ink = (x: number, y: number) => {
    if (x < 0 || y < 0 || x >= W || y >= H) return;
    const i = (y * W + x) * 4;
    data[i] = 20;
    data[i + 1] = 20;
    data[i + 2] = 20;
  };
  for (const p of points) {
    const cx = Math.round(p.x);
    const cy = Math.round(p.y);
    for (const sign of [-1, 1]) {
      if (r() < 0.2) continue;
      const len = 8 + Math.floor(r() * 40);
      for (let k = 0; k <= len; k++) ink(cx, cy + sign * k);
      if (r() < 0.8) for (let k = -5; k <= 5; k++) ink(cx + k, cy + sign * len);
    }
  }
  return rle({ data, width: W, height: H });
}

/** readCandleDirections takes the image's pixels, width and height as three arguments; a script carries the image. */
function candles(s: CalibrationSession<CalibratedAxes>, args: unknown[]): number {
  const img = unrle(args[0] as { __rle__: number[]; width: number; height: number });
  return args[1] === undefined ? s.readCandleDirections(img.data, img.width, img.height) : s.readCandleDirections(img.data, img.width, img.height, args[1] as boolean);
}

/** transformAllPixels' map as plain data: x' = a x + c y + e, y' = b x + d y + f. */
function affine(m: number[]): (px: number, py: number) => { x: number; y: number } {
  const [a, b, c, d, e, f] = m as [number, number, number, number, number, number];
  return (x, y) => ({ x: a * x + c * y + e, y: b * x + d * y + f });
}

const AFFINES = [
  [0, 1, -1, 0, 600, 0], // a quarter turn clockwise
  [0, -1, 1, 0, 0, 480], // anticlockwise
  [-1, 0, 0, 1, 640, 0], // flipped left to right
  [1, 0, 0, -1, 0, 480], // top to bottom
  [-1, 0, 0, -1, 640, 480], // a half turn
  [1.5, 0, 0, 1.5, -3.25, 7], // a scale and shift
];

const testDir = path.resolve(__dirname, '../../../engine/__tests__');
const testFiles = readdirSync(testDir)
  .filter((f) => f.endsWith('.test.ts'))
  .filter((f) => !/ocr|Corpus|RealPng|realFigure|RealFigure/i.test(f))
  .sort();
for (const f of testFiles) {
  const text = (await import('node:fs')).readFileSync(path.join(testDir, f), 'utf8');
  if (!text.includes('CalibrationSession')) continue;
  try {
    await import(path.join(testDir, f));
  } catch {
    /* a test file that cannot be loaded here contributes nothing */
  }
}

// ---------------------------------------------------------------------------------------------------------------
// 2. Seeded walks on every graph type
// ---------------------------------------------------------------------------------------------------------------

const VALUE_POOL = ['0', '1', '10', '100', '-5', '2.5', '1e3', '', ' 7 ', 'abc', '45', '90', '360', '3', '4', '5', '0.5', '12:30', '2020-01-01'];

function seededScripts(): Script[] {
  const out: Script[] = [];
  const r = rng(4217);
  const pick = <T>(xs: readonly T[]): T => xs[Math.floor(r() * xs.length)]!;
  const pix = () => Math.round(r() * 600 * 4) / 4;
  for (const config of ALL_AXES_TYPE_CONFIGS) {
    for (let k = 0; k < 10; k++) {
      // a probe session decides which calls are valid at each step; the script records them
      const probe = new CalibrationSession(config as AxesTypeConfig<CalibratedAxes>);
      const ops: Op[] = [];
      const run = (op: Op) => {
        ops.push(op);
        if (op[0] === 'restoreState') {
          const snap = snaps.get((op[1] as { __snap__: number }).__snap__);
          if (snap) probe.restoreState(snap);
          return;
        }
        try {
          if (op[0] === 'loadCalibrated') {
            const objs = loadObjects(op.slice(1));
            if (objs) (probe.loadCalibrated as (...a: unknown[]) => void)(...objs);
            return;
          }
          if (op[0] === '__seams__') return;
          if (op[0] === 'readCandleDirections') {
            candles(probe, op.slice(1).map((a) => (a === '__undefined__' ? undefined : a)));
            return;
          }
          if (op[0] === 'transformAllPixels') {
            probe.transformAllPixels(affine((op[1] as { __affine__: number[] }).__affine__));
            return;
          }
          const out = (probe as unknown as Record<string, (...a: unknown[]) => unknown>)[op[0]]!(...liveArgs(op.slice(1)));
          if (op[0] === 'captureState') snaps.set(ops.length - 1, out as never);
        } catch {
          /* the replay records the throw */
        }
      };
      const snaps = new Map<number, ReturnType<CalibrationSession<CalibratedAxes>['captureState']>>();
      const length = 10 + Math.floor(r() * 70);
      const opts = config.options ?? [];
      for (let i = 0; i < length; i++) {
        const x = r();
        const step = probe.getCurrentStep();
        const pending = probe.getPendingPixel();
        if (probe.isCalibrated() && r() < 0.7) {
          captureOp(probe, run, r, pick, pix);
          continue;
        }
        if (pending && step && x < 0.75) {
          // mostly a good value, sometimes an odd one
          const vals = step.valueFields.map((vf, fi) => (r() < 0.75 ? String(goodValue(config.id, step.key, fi, vf.field)) : pick(VALUE_POOL)));
          run(['confirmCalibrationValues', r() < 0.05 ? vals.slice(1) : vals]);
        } else if (step && x < 0.6) {
          run(['handleCalibrationClick', pix(), pix()]);
        } else if (!step && !probe.isCalibrated() && x < 0.7) {
          run(['runCalibration']);
        } else if (x < 0.66 && opts.length > 0) {
          const o = pick(opts);
          const v = o.kind === 'checkbox' ? (r() < 0.5 ? 'true' : 'false') : o.kind === 'choice' ? pick(o.choices!.map((c) => c.value)) : pick(VALUE_POOL);
          run(['setOption', o.key, v]);
        } else if (x < 0.7 && config.globalFields.length > 0) {
          run(['setGlobalFieldValue', pick(config.globalFields).key, pick(VALUE_POOL)]);
        } else if (x < 0.74) {
          const steps = probe.getSteps();
          if (steps.length) run(['chooseStep', r() < 0.9 ? pick(steps).key : 'nope']);
        } else if (x < 0.77) {
          const reusable = probe.getReusableSteps();
          run(['reuseStepPixel', reusable.length && r() < 0.8 ? pick(reusable).key : pick(probe.getSteps()).key, r() < 0.5]);
        } else if (x < 0.79) {
          run(['withdrawReusedPixels']);
        } else if (x < 0.82) {
          const placed = Object.keys(probe.getPlacedPoints());
          if (placed.length) run(['updateCalibPointPixel', pick(placed), pix(), pix()]);
        } else if (x < 0.85) {
          const placed = Object.keys(probe.getPlacedPoints());
          const key = placed.length ? pick(placed) : 'x1';
          const st = probe.getSteps().find((s) => s.key === key);
          const n = st ? st.valueFields.length : 1;
          run(['setCalibrationValues', key, Array.from({ length: n }, (_, fi) => (r() < 0.6 && st ? String(goodValue(config.id, key, fi, st.valueFields[fi]!.field)) : pick(VALUE_POOL)))]);
        } else if (x < 0.87) {
          run([r() < 0.5 ? 'addRepeat' : 'removeRepeat']);
        } else if (x < 0.89) {
          run(['captureState']);
        } else if (x < 0.91 && snaps.size > 0) {
          run(['restoreState', { __snap__: pick([...snaps.keys()]) }]);
        } else if (x < 0.93) {
          const y = r();
          if (y < 0.4) run(['addDataset', ...(r() < 0.5 ? [] : [pick(['Series 1', 'A', ' A ', 'Series 3', ''])])]);
          else if (y < 0.6) run(['removeDataset', Math.floor(r() * 4) - 1]);
          else if (y < 0.8) run(['renameDataset', Math.floor(r() * 3), pick(['B', 'Series 2', '', ' B ', 'Line 4'])]);
          else if (y < 0.9) run(['setActiveDataset', Math.floor(r() * 4) - 1]);
          else run(['giveBackName', Math.floor(r() * 3), r() < 0.5 ? {} : { relationsStay: true }]);
        } else if (x < 0.95) {
          const y = r();
          if (y < 0.3) run(['setDataArea', { x: pix(), y: pix(), width: pix() - 100, height: pix() - 100 }]);
          else if (y < 0.5) run(['moveDataAreaCorner', pick(['tl', 'tr', 'br', 'bl']), pix(), pix()]);
          else if (y < 0.7) run(['setLegendRegion', { x: pix(), y: pix(), width: pix() / 4, height: pix() / 4 }]);
          else if (y < 0.85) run(['setNotDataRegions', [{ x: pix(), y: pix(), width: pix() / 4 - 20, height: pix() / 4 }, { x: 1, y: 2, width: 3, height: 4, kind: 'legend' }]]);
          else run(['moveNotDataRegionCorner', Math.floor(r() * 3), pick(['tl', 'tr', 'br', 'bl']), pix(), pix()]);
        } else if (x < 0.96) {
          run(['setImageHeight', pick([0, 480, 600])]);
        } else if (x < 0.98 && probe.supportsCategoryTicks()) {
          const y = r();
          if (y < 0.3) run(['setCategoryTickConvention', pick(['centred', 'edge', 'edge', 'boundaries'])]);
          else if (y < 0.5) run(['setCategoryCount', pick([0, 1, 3, 5, 2.5])]);
          else if (y < 0.7) run(['markCategories']);
          else if (y < 0.85) run(['moveCategoryTick', Math.floor(r() * 5), { x: pix(), y: pix() }]);
          else run(['applyDetectedCategoryTicks', [0, 0.3, 0.6, 1].slice(0, Math.floor(r() * 5))]);
        } else if (x < 0.99) {
          run(['reset']);
        } else if (r() < 0.3) {
          run(['transformAllPixels', { __affine__: pick(AFFINES) }]);
        } else if (r() < 0.6) {
          run(['getCalibrationPreview', ...(r() < 0.5 ? [] : [Math.floor(r() * 5) - 1])]);
        } else {
          run(['getCalibrationInputs']);
        }
      }
      if (k % 3 === 0) ops.push(['__seams__']);
      out.push({ type: config.id, ops });
    }
  }
  return out;
}

/** Every type calibrated the way the cross-type tests calibrate it (their healthy pixels, values 10, 20, 30...), then
 * points captured, an error bar dragged and, on a candlestick, its candles' directions read off a figure; the screen's
 * seams are read at each stage, so every type's markers, tips and heatmap frame are compared calibrated. */
function guidedScripts(): Script[] {
  const out: Script[] = [];
  const r = rng(9031);
  for (const config of ALL_AXES_TYPE_CONFIGS) {
    const pixels = HEALTHY_PIXELS[config.id];
    if (!pixels) continue;
    for (let k = 0; k < (config.id === 'candlestick' ? 3 : 2); k++) {
      const probe = new CalibrationSession(config as AxesTypeConfig<CalibratedAxes>);
      const ops: Op[] = [];
      const run = (op: Op) => {
        ops.push(op);
        if (op[0] === '__seams__') return;
        if (op[0] === 'loadCalibrated') {
          const objs = loadObjects(op.slice(1));
          if (objs) (probe.loadCalibrated as (...a: unknown[]) => void)(...objs);
          return;
        }
        if (op[0] === 'readCandleDirections') {
          candles(probe, op.slice(1));
          return;
        }
        try {
          (probe as unknown as Record<string, (...a: unknown[]) => unknown>)[op[0]]!(...op.slice(1));
        } catch {
          /* the replay records the throw */
        }
      };
      // a heatmap whose columns are categories marked at their centres and whose rows are categories marked at edges
      if (config.id === 'heatmap' && k === 1) for (const o of ['xIsCategory', 'xTicksCentred', 'yIsCategory']) run(['setOption', o, 'true']);
      let n = 0;
      for (let i = 0; i < 40; i++) {
        const step = probe.getCurrentStep();
        if (!step) break;
        const [px, py] = pixels[Math.min(i, pixels.length - 1)]!;
        run(['handleCalibrationClick', px, py]);
        run(['confirmCalibrationValues', step.valueFields.map(() => String((n++ + 1) * 10))]);
      }
      for (const gf of config.globalFields) run(['setGlobalFieldValue', gf.key, '100']);
      run(['runCalibration']);
      run(['__seams__']);
      if (config.id === 'candlestick' && k === 2) {
        // narrow bodies at unequal spacing, so the sampling strip is measured off the figure's own pitch
        let x = 120;
        for (let c = 0; c < 7; c++) {
          x += c % 2 ? 40 : 16;
          for (const y of [460, 330, 230, 140]) run(['addDataPoint', x, y]);
        }
        const W = 620;
        const data = new Uint8ClampedArray(W * W * 4).fill(255);
        probe.getDataset().getAllTuples().forEach((t, ti) => {
          const a = probe.getDataset().getPixel(t[1]!);
          for (let y = 230; y <= 330; y++)
            for (let xx = Math.round(a.x) - 4; xx <= Math.round(a.x) + 4; xx++) data.set(ti % 2 ? [214, 39, 40] : [44, 160, 44], (y * W + xx) * 4);
        });
        run(['readCandleDirections', rle({ data, width: W, height: W })]);
      } else if (config.id === 'candlestick') {
        for (let c = 0; c < 4 + k * 3; c++) {
          const x = 130 + c * 45 + Math.round(r() * 6);
          const [a, b] = [200 + Math.round(r() * 120), 200 + Math.round(r() * 120)];
          for (const y of [460, Math.max(a, b), Math.min(a, b), 140]) run(['addDataPoint', x, y]);
          if (c === 1) run(['__seams__']);
        }
        run(['readCandleDirections', candlesImage(probe, r)]);
        run(['__seams__']);
        run(['setCandlesFlipped', true]);
        run(['readCandleDirections', candlesImage(probe, r)]);
        run(['readCandleDirections', candlesImage(probe, r), false]);
      } else {
        for (let c = 0; c < 9; c++) {
          run(['addDataPoint', 140 + c * 35 + Math.round(r() * 8), 150 + Math.round(r() * 300)]);
          if (c === 2) run(['__seams__']);
        }
        if (config.id === 'xy') {
          run(['addAnchorPoint', 200, 220]);
          run(['__seams__']);
        }
      }
      const pts = probe.getDataPoints();
      const d = pts[0];
      if (d) run(['captureErrorCap', { targetIndex: probe.getActiveDatasetIndex(), datumPixel: { x: d.px, y: d.py }, capPixel: { x: d.px, y: d.py - 25 }, baseName: 'SD' }]);
      run(['__seams__']);
      if (k === 1 && config.id === 'bar') {
        // a WebPlotDigitizer import: calibrated on its value axis, the category axis still to place
        run(['loadCalibrated', { __plotData__: JSON.parse(JSON.stringify(probe.captureState().plotData)), cat: false }, null, null, null]);
        run(['__seams__']);
      }
      if (k === 1) {
        run(['addDataset', 'B']);
        run(['addDataPoint', 222, 333]);
        run(['__seams__']);
        run(['setActiveDataset', 0]);
        run(['__seams__']);
      }
      out.push({ type: config.id, ops });
    }
  }
  return out;
}

/** One capture call on a calibrated session. */
function captureOp(
  probe: CalibrationSession<CalibratedAxes>,
  run: (op: Op) => void,
  r: () => number,
  pick: <T>(xs: readonly T[]) => T,
  pix: () => number
): void {
  const n = probe.getDataPoints().length;
  const tuples = probe.getDataset().getAllTuples().length;
  if (r() < 0.2) {
    errorOp(probe, run, r, pick, pix);
    return;
  }
  if (r() < 0.12) {
    tableOp(probe, run, r, pick);
    return;
  }
  if (r() < 0.12) {
    lineOp(probe, run, r, pick, pix);
    return;
  }
  if (r() < 0.1) {
    const y = r();
    if (y < 0.3) run(['addSpiderTracePoints', Array.from({ length: Math.floor(r() * 7) }, () => (r() < 0.2 ? null : { x: pix(), y: pix() }))]);
    else if (y < 0.6)
      run(['addBarDetectBoxes', Array.from({ length: Math.floor(r() * 4) }, () => ({ start: { x: pix(), y: pix() }, end: { x: pix(), y: pix() } }))]);
    else if (y < 0.7) run(['detectCategoryTicks', barsImage(probe.getDatasets().flatMap((d) => d.getAllPixels()), r)]);
    else if (y < 0.8) run(['readCandleDirections', candlesImage(probe, r), r() < 0.8 ? '__undefined__' : r() < 0.5]);
    else run([pick(['categoryDividersForDetect', 'baselinePixelForDetect', 'severingRulePixelForDetect', 'getTupleGlyphs'])]);
    return;
  }
  if (r() < 0.015) {
    run(['__seams__']);
    return;
  }
  const anyIndex = () => (n > 0 && r() < 0.9 ? Math.floor(r() * n) : Math.floor(r() * 5) - 1);
  const x = r();
  if (x < 0.45) run(['addDataPoint', pix(), pix()]);
  else if (x < 0.48) run(['removeLastPoint']);
  else if (x < 0.5) run(['removeDataPointAt', anyIndex()]);
  else if (x < 0.53) run(['removeDataPoints', [anyIndex(), anyIndex()]]);
  else if (x < 0.55) run(['removeTuple', Math.floor(r() * (tuples + 1)) - (r() < 0.1 ? 1 : 0)]);
  else if (x < 0.58) run(['setSlotCursor', r() < 0.4 ? null : Math.floor(r() * (tuples + 1)), Math.floor(r() * 6) - 1]);
  else if (x < 0.6) run(['setTupleLabel', Math.floor(r() * (tuples + 1)), pick(['A', 'Group 2', '', 'x'])]);
  else if (x < 0.61) run(['setPointLabel', anyIndex(), pick(['A', 'B'])]);
  else if (x < 0.64) run(['addAnchorPoint', pix(), pix()]);
  else if (x < 0.65) run(['addSegmentFillPoints', Array.from({ length: Math.floor(r() * 5) }, () => ({ x: pix(), y: pix() }))]);
  else if (x < 0.66) run(['sortByNearestNeighbour']);
  else if (x < 0.71) run(['updateDataPointPixel', anyIndex(), pix(), pix()]);
  else if (x < 0.75) run(['setDataPointValue', anyIndex(), Math.floor(r() * 3) - (r() < 0.1 ? 1 : 0), pick([0, 1, 5, 12.5, -3, 100, NaN])]);
  else if (x < 0.77) run(['setStackedHeight', Math.floor(r() * 2), Math.floor(r() * (tuples + 1)), pick([1, 5, -2, 10])]);
  else if (x < 0.8) run(['setNextSectorExploded', r() < 0.8]);
  else if (x < 0.81) run(['cancelExplodedSector']);
  else if (x < 0.82) run([r() < 0.5 ? 'applyBoxPlotGroups' : 'clearPoints']);
  else if (x < 0.83) run(['setSlotNames', pick([['a', 'b'], ['Q1'], []])]);
  else if (x < 0.85) run([r() < 0.5 ? 'nextSlot' : 'previousSlot']);
  else if (x < 0.87) run(['errorCapDragLine', Math.floor(r() * 2), anyIndex()]);
  else if (x < 0.88) run(['getTupleLabel', Math.floor(r() * (tuples + 1))]);
  else if (x < 0.89) run(['ringClosingPixel', pix(), pix()]);
  else if (x < 0.9) run(['previewSpiderCapture', pix(), pix()]);
  else if (x < 0.91) run(['getSectorApex', Math.floor(r() * (tuples + 1))]);
  else if (x < 0.92) run(['getSuppliedDimsFor', 0]);
  else if (x < 0.93) run(['tupleIndexOfPixel', anyIndex()]);
  else if (x < 0.94) run(['pixelsOfTuple', Math.floor(r() * (tuples + 1))]);
  else if (x < 0.95) run(['getPointLabels', 0]);
  else if (x < 0.96) run(['addDataset']);
  else if (x < 0.97) run(['setActiveDataset', Math.floor(r() * 3)]);
  else if (x < 0.975) run(['captureState']);
  else if (x < 0.976) errorOp(probe, run, r, pick, pix);
  else if (x < 0.977) errorOp(probe, run, r, pick, pix);
  else if (x < 0.98) run(['transformAllPixels', { __affine__: pick(AFFINES) }]);
  else if (x < 0.99) {
    // reopen the session's own document, with layers of the caller's choosing
    const doc = JSON.parse(JSON.stringify(probe.captureState().plotData));
    const area = pick([null, { x: 10, y: 20, width: 300, height: 200 }, { x: 0, y: 0, width: 0, height: 5 }]);
    const regions = pick([null, [], [{ x: 5, y: 6, width: 7, height: 8, kind: 'legend' }]]);
    run(['loadCalibrated', { __plotData__: doc, cat: r() < 0.7 }, null, regions, area]);
  } else run(['getDataPointRoles']);
}

/** One found-line call: lines added (open, closed, with bridged and shared points and metadata), edited, read. */
function lineOp(
  probe: CalibrationSession<CalibratedAxes>,
  run: (op: Op) => void,
  r: () => number,
  pick: <T>(xs: readonly T[]) => T,
  pix: () => number
): void {
  const count = probe.getDatasetCount();
  const di = () => Math.floor(r() * (count + 1)) - (r() < 0.05 ? 1 : 0);
  const len = (i: number) => probe.getDatasets()[i]?.getCount() ?? 0;
  const rect = () => ({ x: pix() - 100, y: pix() - 100, width: 150 + r() * 200, height: 150 + r() * 200 });
  const x = r();
  if (x < 0.3) {
    const lines = Array.from({ length: 1 + Math.floor(r() * 3) }, () => {
      const n = 2 + Math.floor(r() * 9);
      const pts = Array.from({ length: n }, () => ({
        x: pix(),
        y: pix(),
        role: pick([null, null, null, 'bridged', 'shared']),
        ...(r() < 0.2 ? { meta: { note: pick(['a', 'b']) } } : {}),
      }));
      if (r() < 0.25) pts.push({ ...pts[0]! });
      return pts;
    });
    run(['addFoundLines', lines]);
  } else if (x < 0.4) {
    const i = di();
    run(['cutLineAt', i, Math.floor(r() * (len(i) + 1))]);
  } else if (x < 0.48) run(['joinLines', di(), di()]);
  else if (x < 0.53) run(['closeLine', di()]);
  else if (x < 0.58) {
    const i = di();
    run(['movePointsToLine', i, [Math.floor(r() * (len(i) + 1)), Math.floor(r() * len(i))], di()]);
  } else if (x < 0.64) run([r() < 0.5 ? 'eraseLinesInRect' : 'eraseInRect', rect()]);
  else if (x < 0.69) {
    const i = di();
    run(['removeLinePoints', [{ index: i, point: Math.floor(r() * (len(i) + 1)) }, { index: di(), point: 0 }]]);
  } else if (x < 0.74) {
    const i = di();
    run(['moveSelectionToLine', [{ index: i, point: Math.floor(r() * len(i)) }, { index: di(), point: 1 }], di()]);
  } else if (x < 0.78) run(['lineNearest', pix(), pix(), pick([5, 30, 400])]);
  else if (x < 0.82) run(['setLabelRead', di(), r() < 0.3 ? null : { text: pick(['10', 'x']), value: pick([10, null]), refused: pick([null, 'not a number']), at: [pix(), pix()] }]);
  else
    run(pick([['getLinePoints', di()], ['isGuidePointLine', di()], ['foundLineId', di()], ['seriesNamesForLine', pick([1, 2, 3])], ['replaceableFoundLines'], ['getLabelRead', di()]] as Op[]));
}

/** One read of the tables and exports, or one of their few edits. */
function tableOp(probe: CalibrationSession<CalibratedAxes>, run: (op: Op) => void, r: () => number, pick: <T>(xs: readonly T[]) => T): void {
  const count = probe.getDatasetCount();
  const di = r() < 0.8 ? probe.getActiveDatasetIndex() : Math.floor(r() * (count + 1));
  const tuples = probe.getDataset().getAllTuples().length;
  const ti = Math.floor(r() * (tuples + 1));
  const mode = pick(['auto', 'auto', 'full']);
  run(
    pick([
      ['getTupleRows', ...(r() < 0.5 ? [] : [di])], ['getSpiderTable'], ['getLayeredNotice'], ['getBarCategoryTable'],
      ['valuePointIndexFor', ti, Math.floor(r() * 4) - 1, ...(r() < 0.5 ? [] : [di])], ['renameCategory', Math.floor(r() * 4), pick(['A', '', 'Big'])],
      ['getHistogramBins'], ['getBoxPlotGlyphs'], ['getCandlestickGlyphs'], ['setCandleRising', ti, r() < 0.5],
      ['setCandlesFlipped', r() < 0.5], ['candlesFlipped'], ['getAllDatasetsData'], ['getExportFields'], ['getTableValueLabels'],
      ['getTableDateFormats'], ['recordsPoints'], ['getExportShape'], ['getExportRows', di, mode], ['getExportRows', di, mode],
      ['getCalibrationPreview', ...(r() < 0.5 ? [] : [Math.floor(r() * 5) - 1])],
    ] as Op[])
  );
}

/** One call on the error record: capture, find, relations, levels, and the reads. */
function errorOp(
  probe: CalibrationSession<CalibratedAxes>,
  run: (op: Op) => void,
  r: () => number,
  pick: <T>(xs: readonly T[]) => T,
  pix: () => number
): void {
  const count = probe.getDatasetCount();
  const di = r() < 0.85 ? probe.getActiveDatasetIndex() : Math.floor(r() * (count + 1)) - (r() < 0.2 ? 1 : 0);
  const pixels = probe.getDatasets()[di]?.getAllPixels() ?? [];
  const tuples = probe.getDatasets()[di]?.getAllTuples().length ?? 0;
  const base = pick(['SD', 'SD', 'SE', '95% CI', ' ', 'SD upper']);
  const x = r();
  if (x < 0.3) {
    const p = pixels.length && r() < 0.9 ? pick(pixels) : { x: pix(), y: pix() };
    const off = (r() - 0.5) * 80;
    const cap = r() < 0.7 ? { x: p.x + (r() - 0.5) * 4, y: p.y + off } : r() < 0.5 ? { x: p.x + off, y: p.y + (r() - 0.5) * 4 } : { x: p.x + off, y: p.y + off };
    run(['captureErrorCap', { targetIndex: di, datumPixel: { x: p.x, y: p.y }, capPixel: cap, baseName: base }]);
  } else if (x < 0.4) {
    const pts = probe.getDatasets().flatMap((d) => d.getAllPixels());
    const img = barsImage(pts, r);
    if (r() < 0.7) run(['findErrorBars', { targetIndex: di, baseName: base, image: img }]);
    else run(['findErrorBarsEverySeries', { baseName: base, image: img }]);
  } else if (x < 0.47) {
    const names = probe.getDatasets().map((d) => d.name);
    run(['setErrorRelation', di, r() < 0.2 ? null : { role: pick(['upper', 'lower', 'left', 'right']), of: r() < 0.9 && names.length ? pick(names) : 'nobody' }]);
  } else if (x < 0.52) {
    if (r() < 0.5) run(['setContourLevel', di, pick([null, 0, -1, 2.5, 100]), pick(['typed', 'label', 'key'])]);
    else run(['setContourLevelFromText', di, pick(['', '3', ' 4.5 ', 'abc', '-2', '1e2'])]);
  } else if (x < 0.57) {
    run(['removeErrorFromDatum', di, Math.floor(r() * (tuples + 1)) - (r() < 0.1 ? 1 : 0)]);
  } else if (x < 0.6) {
    run(['nearestDatumPixel', di, { x: pix(), y: pix() }, pick([5, 20, 1000])]);
  } else {
    const mode = pick(['auto', 'auto', 'full']);
    const read = pick([
      ['getDatumPixelIndices', di], ['getErrorColumns', di], ['getErrorRows', di, mode], ['getErrorRowsByTuple', di, mode],
      ['getErrorDeltaRowsByTuple', di, mode], ['getErrorDeltaRows', di, mode], ['getCapPixelRoles', di], ['getContourLevel', di],
      ['getErrorRelation', di], ['getResolvedErrorBars', di], ['getErrorCapDeltas', di, mode], ['getErrorCarrierNames', di],
      ['getErrorWhiskers'], ['getValueColumns', di],
    ] as Op[]);
    run(read);
  }
}

/** A plausible value for a step's field, so most walks calibrate. */
function goodValue(type: string, key: string, fi: number, field: string): string {
  const n = Number(key.replace(/\D/g, '')) || 1;
  if (type === 'polar') return fi === 0 ? String(n * 5) : String(n * 30);
  if (type === 'circularChartRecorder') return fi === 0 ? '12:00' : String(n * 10);
  if (type === 'pie') return String(n * 25);
  if (type === 'spider') return field === 'dz' ? `Axis ${n}` : String(n * 10);
  if (/^c\d|count|cat/i.test(key) || field === 'dz') return String(3 + (n % 3));
  return String((n - 1) * 10);
}

// ---------------------------------------------------------------------------------------------------------------
// Replaying a script on a fresh session
// ---------------------------------------------------------------------------------------------------------------

function observe(s: CalibrationSession<CalibratedAxes>): unknown {
  const state = s.captureState();
  // the project model as its FILE holds it: an undefined member is not written
  state.plotData = JSON.parse(JSON.stringify(state.plotData));
  return {
    state,
    si: s.getStepIndex(),
    cur: s.getCurrentStep()?.key ?? null,
    cal: s.isCalibrated(),
    chosen: s.isStepChosen(),
    last: s.showsLastCalibration(),
    reuse: s.getReusableSteps().map((st) => st.key),
    infos: s.getDatasetInfos(),
    slot: s.getCurrentSlotLabel(),
    stage: s.getExplodedStage(),
    incomplete: s.categoryAxisIncomplete(),
  };
}

/** `{ state: { placed, plotData: { datasetColl: [...] } }, si }` as `{ "state.placed": json, "state.plotData.datasetColl.0": json, ..., "si": json }`. */
function perItem(out: Record<string, string>, key: string, items: unknown[]): void {
  out[`${key}.length`] = JSON.stringify(items.length);
  items.forEach((x, j) => (out[`${key}.${j}`] = JSON.stringify(x)));
}

function flatten(obs: Record<string, unknown>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(obs)) {
    if (k === 'pts' && Array.isArray(v)) {
      perItem(out, 'pts', v);
      continue;
    }
    if (k !== 'state' || !v || typeof v !== 'object') {
      out[k] = JSON.stringify(v);
      continue;
    }
    for (const [k2, v2] of Object.entries(v)) {
      if (k2 !== 'plotData' || !v2 || typeof v2 !== 'object') {
        out[`state.${k2}`] = JSON.stringify(v2);
        continue;
      }
      // one entry per series
      const pd = v2 as Record<string, unknown>;
      for (const [k3, v3] of Object.entries(pd)) {
        if (k3 === 'datasetColl' && Array.isArray(v3)) {
          out['state.plotData.datasetColl.length'] = JSON.stringify(v3.length);
          v3.forEach((d, i) => {
            // and one entry per point, so a long series does not repeat itself at every step
            const { data, ...rest } = d as { data?: unknown[] };
            out[`state.plotData.datasetColl.${i}`] = JSON.stringify(rest);
            perItem(out, `state.plotData.datasetColl.${i}.data`, data ?? []);
          });
        } else out[`state.plotData.${k3}`] = JSON.stringify(v3);
      }
    }
  }
  return out;
}

const MAX_SCRIPT_OPS = 300;

/** A known deviation, cut rather than hidden: a TypeScript tuple written past its end by slot index has HOLES, which
 * `=== null` and `indexOf(null)` do not see as empty slots, while the Rust core's tuples have no holes (an unwritten
 * slot is None like any other). The calls that walk a tuple looking for its empty slots therefore end a script
 * once a hole exists; every other read treats a hole as null on both sides (JSON writes it as null). */
const HOLE_SENSITIVE = new Set(['removeLastPoint', 'previousSlot', 'nextSlot', 'addDataPoint', 'getBoxPlotGlyphs', 'setSlotCursor', 'getCurrentSlotLabel']);
const hasHoles = (s: CalibrationSession<CalibratedAxes>): boolean =>
  s.getDatasets().some((d) => d.getAllTuples().some((t) => t && Array.from({ length: t.length }, (_, g) => g in t).includes(false)));

function replay(script: Script): { ops: Op[]; steps: unknown[] } | null {
  const config = ALL_AXES_TYPE_CONFIGS.find((c) => c.id === script.type)!;
  const s = new CalibrationSession(config as AxesTypeConfig<CalibratedAxes>);
  const snaps = new Map<number, unknown>();
  const ops: Op[] = [];
  const steps: unknown[] = [];
  let prev: Record<string, string> = {};
  // a test that loops thousands of calls adds nothing after its first few hundred, and would swamp the file
  const lastRet = new Map<string, string>();
  const keptIndex = new Map<number, number>();
  script.ops.slice(0, MAX_SCRIPT_OPS).every((op, at) => {
    const [name, ...rawArgs] = op;
    if (!SUPPORTED.has(name)) return false;
    if (HOLE_SENSITIVE.has(name) && hasHoles(s)) return false;
    const args = rawArgs.map((a) => (a === '__undefined__' ? undefined : a));
    let kept: Op = op;
    let ret: unknown;
    try {
      if (name === 'restoreState') {
        const k = keptIndex.get((args[0] as { __snap__: number }).__snap__);
        const snap = k === undefined ? undefined : snaps.get(k);
        if (snap === undefined) return false;
        kept = ['restoreState', { __snap__: k }];
        s.restoreState(structuredClone(snap) as never);
        ret = undefined;
      } else if (name === 'loadCalibrated') {
        const objs = loadObjects(args);
        if (!objs) return false;
        ret = (s.loadCalibrated as (...a: unknown[]) => unknown)(...objs);
      } else if (name === '__seams__') {
        ret = seams(s);
      } else if (name === 'readCandleDirections') {
        ret = candles(s, args);
      } else if (name === 'transformAllPixels') {
        ret = s.transformAllPixels(affine((args[0] as { __affine__: number[] }).__affine__));
      } else {
        ret = (s as unknown as Record<string, (...a: unknown[]) => unknown>)[name]!(...liveArgs(args));
        if (name === 'captureState') snaps.set(ops.length, structuredClone(ret));
      }
    } catch (e) {
      ret = { __throws__: e instanceof Error ? e.message : String(e) };
    }
    // only what CHANGED since the previous step, at the observation's second level (the Rust compares the same way)
    const flat = flatten(encode(observe(s)) as Record<string, unknown>);
    const delta: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(flat)) if (prev[k] !== v) delta[k] = JSON.parse(v);
    for (const k of Object.keys(prev)) if (!(k in flat)) delta[k] = '__gone__';
    // the snapshot is the observation's own `state`, which the step's delta already compares
    if (name === 'captureState') ret = '__state__';
    // likewise the series list; and a step by its key, its contents being the config's, which the configs' own
    // golden cases compare in full
    if (name === 'getDatasetInfos') ret = '__infos__';
    if (name === 'getCurrentStep') ret = (ret as { key: string } | null)?.key ?? null;
    if (name === 'getReusableSteps') ret = (ret as { key: string }[]).map((st) => st.key);
    const encoded = JSON.stringify(encode(ret));
    // a UI polling a getter: a repeat that changed nothing and answered the same tests nothing new
    const callKey = JSON.stringify(op);
    if (name !== 'captureState' && Object.keys(delta).length === 0 && lastRet.get(callKey) === encoded) return true;
    lastRet.set(callKey, encoded);
    keptIndex.set(at, ops.length);
    ops.push(kept);
    steps.push({ ret: JSON.parse(encoded), obs: delta });
    prev = flat;
    return true;
  });
  return ops.length ? { ops, steps } : null;
}

it('the tests above have run', () => {});

afterAll(() => {
  if (process.env.TZ !== 'UTC') throw new Error(`run with TZ=UTC (got "${process.env.TZ}")`);
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  // three files, each under the size the repository keeps a data file to: the tests' scripts in two, the seeded walks
  const write = (name: string, scripts: Script[]) => {
    const g = new Golden(name);
    const kept: { type: string; ops: Op[]; steps: unknown[]; key: string }[] = [];
    const seen = new Set<string>();
    for (const script of scripts) {
      if (!script.type || script.ops.length === 0) continue;
      // many tests build the same session the same way: replay each distinct script once
      const key = script.type + JSON.stringify(script.ops.slice(0, MAX_SCRIPT_OPS));
      if (seen.has(key)) continue;
      seen.add(key);
      const r = replay(script);
      if (r) kept.push({ type: script.type, ...r, key: JSON.stringify(r.ops) });
    }
    // a script that is a prefix of another of its type adds nothing: the longer one replays the same steps
    kept.sort((a, b) => b.ops.length - a.ops.length);
    const out: typeof kept = [];
    for (const k of kept) {
      const prefix = k.key.slice(0, -1);
      if (out.some((o) => o.type === k.type && (o.key === k.key || o.key.startsWith(prefix + ',')))) continue;
      out.push(k);
    }
    for (const k of out) g.cases.push({ fn: 'script', input: encode({ type: k.type, ops: k.ops }), output: k.steps });
    g.write();
  };
  // the recorder is still on, so the replays below would record themselves: only the tests' own scripts count
  const fromTests = recorded.slice();
  // by graph type, in thirds; the seeded walks in halves
  const ids = ALL_AXES_TYPE_CONFIGS.map((c) => c.id);
  const third = Math.ceil(ids.length / 3);
  const part = (k: number) => new Set(ids.slice(k * third, (k + 1) * third));
  // the XY type alone, it being what most tests drive
  const [a, b, c] = [new Set([ids[0]!]), new Set([...part(0), ...part(1)].filter((id) => id !== ids[0])), part(2)];
  write('engine_calibration_session', fromTests.filter((r) => a.has(r.type)));
  write('engine_calibration_session_mid', fromTests.filter((r) => b.has(r.type)));
  write('engine_calibration_session_tail', fromTests.filter((r) => c.has(r.type)));
  const seeded = seededScripts();
  const half = new Set(ids.slice(0, Math.ceil(ids.length / 2)));
  write('engine_calibration_session_seeded', seeded.filter((r) => half.has(r.type)));
  write('engine_calibration_session_seeded2', seeded.filter((r) => !half.has(r.type)));
  write('engine_calibration_session_guided', guidedScripts());
  vi.useRealTimers();
}, 600_000);
