import { describe, expect, it } from 'vitest';
import { BY_HAND_REASON, DATA_EXTRACTION_TOOLS, dataExtractionToolGreyed, dataExtractionToolsFor } from '../toolMode.js';
import { ALL_AXES_TYPE_CONFIGS } from '../axesTypeConfigs.js';
import { resolveDigit, type KeyboardState } from '../keyboardActions.js';
import { guidanceTip, noPointsHint } from '../guidanceTip.js';
import { routeCanvasClick } from '../canvasClickRoute.js';
import {
  XY_AXES_CONFIG,
  CONTOUR_AXES_CONFIG,
  POLAR_AXES_CONFIG,
  TERNARY_AXES_CONFIG,
  MAP_AXES_CONFIG,
  CIRCULAR_CHART_RECORDER_AXES_CONFIG,
  BAR_AXES_CONFIG,
  STACKED_AXES_CONFIG,
  SPAN_AXES_CONFIG,
  HISTOGRAM_AXES_CONFIG,
  SPIDER_AXES_CONFIG,
  BOX_PLOT_AXES_CONFIG,
  CANDLESTICK_AXES_CONFIG,
  PIE_AXES_CONFIG,
  CATEGORICAL_LINE_CONFIG,
  HEATMAP_AXES_CONFIG,
} from '../axesTypeConfigs.js';

/**
 * The Data extraction tool, rail 4 (David, 2026-10-31 and 2026-11-01; docs/v2.7-workflow-walk.md, The Data
 * extraction card). Place point, Auto-extract and Cut become one tool with one card. Every tool keeps its place in
 * the card on every graph, and one that does not apply is greyed there; the card opens with nothing picked.
 */

type Cfg = Parameters<typeof dataExtractionToolsFor>[0];
const offered = (config: Cfg) => dataExtractionToolsFor(config);

describe('the Data extraction card', () => {
  it('holds six tools, in the order of the settled card', () => {
    expect(DATA_EXTRACTION_TOOLS).toEqual(['find-lines', 'color-trace', 'segment-fill', 'interpolate', 'place-point', 'cut']);
  });

  it('on XY and Contour every tool applies', () => {
    expect(offered(XY_AXES_CONFIG)).toEqual(DATA_EXTRACTION_TOOLS);
    expect(offered(CONTOUR_AXES_CONFIG)).toEqual(DATA_EXTRACTION_TOOLS);
  });

  it('on Polar, Ternary, Map and the chart recorder, Find lines and Split a line do not apply', () => {
    for (const c of [POLAR_AXES_CONFIG, TERNARY_AXES_CONFIG, MAP_AXES_CONFIG, CIRCULAR_CHART_RECORDER_AXES_CONFIG]) {
      expect(offered(c as Cfg), c.id).toEqual(['color-trace', 'segment-fill', 'interpolate', 'place-point']);
    }
  });

  it('on bars, spans, histograms and spiders only Colour trace and Place points apply', () => {
    for (const c of [BAR_AXES_CONFIG, STACKED_AXES_CONFIG, SPAN_AXES_CONFIG, HISTOGRAM_AXES_CONFIG, SPIDER_AXES_CONFIG]) {
      expect(offered(c as Cfg), c.id).toEqual(['color-trace', 'place-point']);
    }
  });

  it('on a box plot, candlestick, pie or line with categories only Place points applies', () => {
    for (const c of [BOX_PLOT_AXES_CONFIG, CANDLESTICK_AXES_CONFIG, PIE_AXES_CONFIG, CATEGORICAL_LINE_CONFIG]) {
      expect(offered(c as Cfg), c.id).toEqual(['place-point']);
    }
  });

  it('on a heatmap no tool applies: its cells are read at the end of the calibration card', () => {
    expect(offered(HEATMAP_AXES_CONFIG as Cfg)).toEqual([]);
  });
});

// ⚑ David, 2026-11-27: the greyed Fill a region and Follow guide points on the bar family and Spider said only "Not for
// this graph type.", on screen and to an agent. The same failure the auto-extract refusal registry test records for
// Heatmap and Pie in v2.3: a generic fallback that a type joins by default and nothing reports.
describe('a greyed tool on the card says why, in words a user can act on', () => {
  it('every greyed tool on every graph type gives a reason of its own, never the generic one', () => {
    for (const c of ALL_AXES_TYPE_CONFIGS) {
      for (const m of DATA_EXTRACTION_TOOLS) {
        const reason = dataExtractionToolGreyed(m, c as Cfg);
        if (reason === null) continue;
        expect(reason, `${c.id} ${m}`).not.toMatch(/not for this graph type/i);
        expect(reason.length, `${c.id} ${m}: too short to be a reason`).toBeGreaterThan(40);
      }
    }
  });

  it('on a bar chart, Fill a region and Follow guide points say a bar is recorded by its ends, and name the tools that read it', () => {
    const want = 'A bar is recorded by its ends, and a fill or a guide curve gives a shape\u2019s middle. Colour trace reads every bar of one colour whole; Place points marks one by hand.';
    expect(dataExtractionToolGreyed('segment-fill', BAR_AXES_CONFIG as Cfg)).toBe(want);
    expect(dataExtractionToolGreyed('interpolate', BAR_AXES_CONFIG as Cfg)).toBe(want);
  });

  it('on a histogram, a stacked bar and a span chart, the same sentence names the type\'s own shape', () => {
    expect(dataExtractionToolGreyed('segment-fill', HISTOGRAM_AXES_CONFIG as Cfg)).toMatch(/^A bin is recorded by its ends.*every bin of one colour/);
    expect(dataExtractionToolGreyed('segment-fill', STACKED_AXES_CONFIG as Cfg)).toMatch(/^A segment is recorded by its ends.*every segment of one colour/);
    expect(dataExtractionToolGreyed('segment-fill', SPAN_AXES_CONFIG as Cfg)).toMatch(/^A span is recorded by its ends.*every span of one colour/);
  });

  it('on a spider, Fill a region and Follow guide points say a profile is read where it crosses each spoke', () => {
    const want = 'A profile is read where it crosses each spoke, and a fill or a guide curve does not follow the spokes. Colour trace reads a colour once per spoke; Place points marks the crossings by hand.';
    expect(dataExtractionToolGreyed('segment-fill', SPIDER_AXES_CONFIG as Cfg)).toBe(want);
    expect(dataExtractionToolGreyed('interpolate', SPIDER_AXES_CONFIG as Cfg)).toBe(want);
  });
});

describe('the Data extraction tool on the rail and the keys', () => {
  const calibrated = { isCalibrated: true, figureCaptured: true, canvasHasImage: true } as KeyboardState;

  it('4 opens it on every calibrated graph, also where only Place points applies', () => {
    expect(resolveDigit('4', calibrated)).toEqual({ type: 'toggle-data-extraction' });
    expect(resolveDigit('4', { ...calibrated, autoExtractKind: 'none' })).toEqual({ type: 'toggle-data-extraction' });
    expect(resolveDigit('4', { ...calibrated, isCalibrated: false })).toBeNull();
  });

  it('3 is the Legend tool now (legendRegion.test.ts has its cases)', () => {
    expect(resolveDigit('3', calibrated)).toEqual({ type: 'toggle-legend' });
  });
});

describe('the words around the Data extraction tool', () => {
  it('with the card open and nothing picked, the tips bar asks for a tool', () => {
    const tip = guidanceTip({
      mode: 'extract',
      canvasHasImage: true,
      figureCaptured: true,
      isCalibrated: true,
    } as Parameters<typeof guidanceTip>[0]);
    expect(tip).toMatch(/pick a tool/i);
  });

  it('an empty table names Data extraction (4), never the retired Add points or Auto-extract', () => {
    for (const c of [XY_AXES_CONFIG, BAR_AXES_CONFIG, BOX_PLOT_AXES_CONFIG, PIE_AXES_CONFIG, CATEGORICAL_LINE_CONFIG]) {
      for (const mode of ['select', 'pan', 'extract'] as const) {
        const hint = noPointsHint({ mode, config: c as Parameters<typeof noPointsHint>[0]['config'] });
        expect(hint, `${c.id} / ${mode}`).not.toMatch(/Add points|Auto-extract/);
        expect(hint, `${c.id} / ${mode}`).toMatch(/Data extraction|pick a tool/);
      }
    }
  });
});

describe('with the Data extraction card open and nothing picked', () => {
  it('a click on the figure adds nothing (the router falls through to add-point otherwise)', () => {
    expect(routeCanvasClick({ eyedropper: null, mode: 'extract', figureCaptured: true, hasImage: true })).toEqual({ kind: 'ignore' });
  });
});

// docs/v2.7-workflow-walk.md, "The Trace Challenge, by hand" (David, 2026-11-08: "manual-only")
describe('a Trace Challenge round is traced by hand', () => {
  const xy = ALL_AXES_TYPE_CONFIGS.find((c) => c.id === 'xy')!;
  const bar = ALL_AXES_TYPE_CONFIGS.find((c) => c.id === 'bar')!;
  it('given a round on an XY figure, only Place points and Split a line are offered', () => {
    expect(dataExtractionToolsFor(xy, { byHand: true })).toEqual(['place-point', 'cut']);
  });
  it('given a round on a bar chart, only Place points', () => {
    expect(dataExtractionToolsFor(bar, { byHand: true })).toEqual(['place-point']);
  });
  it('given no round, the type\'s own tools, the automatic ones too', () => {
    expect(dataExtractionToolsFor(xy)).toContain('find-lines');
    expect(dataExtractionToolsFor(xy, { byHand: false })).toEqual(dataExtractionToolsFor(xy));
  });
  it('the reason a tool is greyed in a round says so', () => {
    expect(BY_HAND_REASON).toBe('The Trace Challenge is traced by hand.');
  });
});
