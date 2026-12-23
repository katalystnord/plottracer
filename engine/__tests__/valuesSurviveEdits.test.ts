import { describe, expect, it } from 'vitest';
import {
  CalibrationSession,
  CIRCULAR_CHART_RECORDER_AXES_CONFIG,
  HISTOGRAM_AXES_CONFIG,
  PIE_AXES_CONFIG,
  POLAR_AXES_CONFIG,
  STACKED_AXES_CONFIG,
  XY_AXES_CONFIG,
  type CalibratedAxes,
} from '../calibrationSession.js';
import { applyImageEditOp, type ImageEditOp } from '../imageEdit.js';
import { walkCategoryAxis } from './helpers/categoryWalk.js';

/**
 * The review of 2026-12-23: readings that changed, or went to the wrong datum, without a word. Each case states the
 * figure and what has to be read from it.
 */

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Any = CalibrationSession<any>;
const W = 600, H = 600;
const mapOf = (op: ImageEditOp) => applyImageEditOp(op, new Uint8ClampedArray(W * H * 4), W, H).mapPoint;
const EDITS: [string, (x: number, y: number) => { x: number; y: number }][] = [
  ['flip left to right', mapOf('flip-h')],
  ['flip top to bottom', mapOf('flip-v')],
  ['quarter turn', mapOf('rotate-cw')],
  ['crop', (x, y) => ({ x: x - 40, y: y - 25 })],
];

const rim = (deg: number): [number, number] => [300 + 150 * Math.cos((deg * Math.PI) / 180), 300 + 150 * Math.sin((deg * Math.PI) / 180)];
function pie(): Any {
  const s = new CalibrationSession(PIE_AXES_CONFIG) as Any;
  for (const d of [0, 90, 180, 270]) {
    s.handleCalibrationClick(...rim(d));
    s.confirmCalibrationValues([]);
  }
  s.setGlobalFieldValue('total', '100');
  s.setGlobalFieldValue('sweep', '360');
  expect(s.runCalibration()).toBe(true);
  return s;
}
const derived = (s: Any) => s.getTupleRows().map((r) => r.derived).filter((v): v is number => v !== null);

describe('a pie keeps its values when the picture is edited', () => {
  it.each(EDITS)('ordinary slices: %s', (_n, map) => {
    const s = pie();
    for (const d of [-90, 0, 40, 160]) s.addDataPoint(...rim(d));
    const before = derived(s);
    expect(before.map((v) => Math.round(v * 10) / 10)).toEqual([25, 11.1, 33.3]);
    s.transformAllPixels(map);
    derived(s).forEach((v, i) => expect(v).toBeCloseTo(before[i]!, 6));
    expect(derived(s)).toHaveLength(3);
  });

  it.each(EDITS)('an exploded slice, measured about its own tip: %s', (_n, map) => {
    const s = pie();
    s.setNextSectorExploded(true);
    s.addDataPoint(330, 330);
    s.addDataPoint(480, 330);
    s.addDataPoint(330, 480);
    expect(derived(s)[0]).toBeCloseTo(25, 6);
    s.transformAllPixels(map);
    expect(derived(s)[0]).toBeCloseTo(25, 6);
  });

  it('the slice in hand goes on where the ring is still open after a flip', () => {
    const s = pie();
    for (const d of [-90, 0, 60]) s.addDataPoint(...rim(d)); // 25 and 16.7, the next begins at 60
    s.transformAllPixels(mapOf('flip-h'));
    // mirrored, the slices taken lie at 120..270 degrees; a click a quarter turn on from their end is 25 more
    const [x, y] = rim(270 + 90);
    s.addDataPoint(x - 1, y);
    expect(derived(s).map((v) => Math.round(v))).toEqual([25, 17, 25]);
  });
});

describe('angles and times keep their direction when the picture is mirrored', () => {
  it.each(EDITS)('a circular polar chart read clockwise: %s', (_n, map) => {
    const s = new CalibrationSession(POLAR_AXES_CONFIG) as Any;
    s.setOption('isClockwise', 'true');
    s.handleCalibrationClick(300, 300);
    s.confirmCalibrationValues([]);
    s.handleCalibrationClick(400, 300);
    s.confirmCalibrationValues(['1', '0']);
    s.handleCalibrationClick(500, 300);
    s.confirmCalibrationValues(['2']);
    expect(s.runCalibration(), s.getCalibrationError() ?? '').toBe(true);
    s.addDataPoint(300 + 150 * Math.cos(0.7), 300 + 150 * Math.sin(0.7));
    const before = s.getDataPoints()[0]!.data!;
    s.transformAllPixels(map);
    s.getDataPoints()[0]!.data!.forEach((v: number, i: number) => expect(v).toBeCloseTo(before[i]!, 6));
  });

  it.each(EDITS)('a circular chart recorder: %s', (_n, map) => {
    const s = new CalibrationSession(CIRCULAR_CHART_RECORDER_AXES_CONFIG) as Any;
    s.setGlobalFieldValue('startTime', '0');
    // a pen of radius 260 about (560, 300); the paper about (300, 300)
    const pen = (a: number): [number, number] => [560 + 260 * Math.cos(a), 300 + 260 * Math.sin(a)];
    const at = (r: number, a: number): [number, number] => [300 + r * Math.cos(a), 300 + r * Math.sin(a)];
    const values = [['0', '0'], [], ['10'], [], []];
    const p2 = pen(Math.PI + 0.9);
    const r2 = Math.hypot(p2[0] - 300, p2[1] - 300);
    [pen(Math.PI + 0.2), pen(Math.PI + 0.5), p2, at(r2, 0.4), at(r2, 2.2)].forEach((p, i) => {
      s.handleCalibrationClick(...p);
      s.confirmCalibrationValues(values[i]!);
    });
    expect(s.runCalibration(), s.getCalibrationError() ?? '').toBe(true);
    s.addDataPoint(...at(120, 1.1));
    const before = s.getDataPoints()[0]!.data!;
    s.transformAllPixels(map);
    s.getDataPoints()[0]!.data!.forEach((v: number, i: number) => expect(v).toBeCloseTo(before[i]!, 4));
  });
});

describe('a stacked segment stands on the segment below it IN ITS OWN CATEGORY', () => {
  const y = (v: number) => 500 - v * 40;
  function stacked(): Any {
    const s = new CalibrationSession(STACKED_AXES_CONFIG) as Any;
    s.handleCalibrationClick(300, 500);
    s.confirmCalibrationValues(['0']);
    s.handleCalibrationClick(300, 100);
    s.confirmCalibrationValues(['10']);
    walkCategoryAxis(s);
    expect(s.runCalibration()).toBe(true);
    return s;
  }
  const seg = (s: Any, x: number, from: number, to: number) => {
    s.addDataPoint(x, y(from));
    s.addDataPoint(x, y(to));
  };
  const cells = (s: Any, i: number) => s.getTupleRows(i).map((r) => r.cells.map((c) => Math.round(c! * 1000) / 1000));

  it('the upper series has nothing in the first category', () => {
    const s = stacked();
    seg(s, 150, 0, 2); seg(s, 250, 0, 5); seg(s, 350, 0, 3);
    s.addDataset('upper');
    seg(s, 250, 5, 7); seg(s, 350, 3, 6);
    expect(cells(s, 1)).toEqual([[5, 2], [3, 3]]);
  });

  it('the bars of the second series were captured from right to left', () => {
    const s = stacked();
    seg(s, 150, 0, 2); seg(s, 250, 0, 5);
    s.addDataset('upper');
    seg(s, 250, 5, 7); seg(s, 150, 2, 6);
    expect(cells(s, 1)).toEqual([[5, 2], [2, 4]]);
  });

  it('a changed height carries the segment above it, and no other category', () => {
    const s = stacked();
    seg(s, 150, 0, 2); seg(s, 250, 0, 5);
    s.addDataset('upper');
    seg(s, 250, 5, 7);
    expect(s.setStackedHeight(0, 0, 3)).toBe(true); // category 1: nothing stands on it
    expect(cells(s, 1)).toEqual([[5, 2]]);
    expect(s.setStackedHeight(0, 1, 6)).toBe(true); // category 2: the upper segment rides up
    expect(cells(s, 1)).toEqual([[6, 2]]);
  });
});

describe('found histogram bars beside an edge placed by hand', () => {
  it('each found bar is a bin of its own', () => {
    const s = new CalibrationSession(HISTOGRAM_AXES_CONFIG) as Any;
    for (const [px, py, v] of [[100, 300, '0'], [400, 300, '10'], [100, 300, '0'], [100, 100, '10']] as [number, number, string][]) {
      s.handleCalibrationClick(px, py);
      s.confirmCalibrationValues([v]);
    }
    expect(s.runCalibration()).toBe(true);
    s.addDataPoint(130, 220);
    s.addBarDetectBoxes([
      { start: { x: 160, y: 200 }, end: { x: 190, y: 300 } },
      { start: { x: 190, y: 150 }, end: { x: 220, y: 300 } },
    ]);
    // the edge placed by hand still waits for its other half
    const whole = s.getHistogramBins().filter((b) => b !== null);
    expect(whole.map((b) => [b.binStart, b.binEnd, b.value].map((v) => Math.round(v * 100) / 100))).toEqual([[2, 3, 5], [3, 4, 7.5]]);
  });
});

function xy(): CalibrationSession<CalibratedAxes> {
  const s = new CalibrationSession(XY_AXES_CONFIG);
  for (const [x, y, v] of [[100, 400, '0'], [500, 400, '10'], [100, 400, '0'], [100, 100, '10']] as [number, number, string][]) {
    s.handleCalibrationClick(x, y);
    s.confirmCalibrationValues([v]);
  }
  expect(s.runCalibration()).toBe(true);
  return s as unknown as CalibrationSession<CalibratedAxes>;
}

describe('a calibration value opened and left as it was', () => {
  it('leaves the figure calibrated, and is no change', () => {
    const s = xy();
    expect(s.setCalibrationValues('x2', ['10'])).toBe(false);
    expect(s.setCalibrationValues('x2', [' 10 '])).toBe(false);
    expect(s.isCalibrated()).toBe(true);
    expect(s.setCalibrationValues('x2', ['20'])).toBe(true);
  });
});

describe('the arrow keys on a selection over several lines', () => {
  it('move every selected point, whichever line it is on', () => {
    const s = xy();
    s.addDataPoint(200, 200);
    s.addDataset('two');
    s.addDataPoint(300, 300);
    s.addDataPoint(350, 300);
    s.nudgeSelection([{ index: 0, point: 0 }, { index: 1, point: 1 }], 1, -2);
    const at = (i: number) => s.getDatasets()[i]!.getAllPixels().map((p) => [p.x, p.y]);
    expect(at(0)).toEqual([[201, 198]]);
    expect(at(1)).toEqual([[300, 300], [351, 298]]);
    expect(s.getActiveDatasetIndex()).toBe(1);
  });
});
