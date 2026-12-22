import { test } from 'vitest';
import {
  barTraceReport,
  blobTraceReport,
  categoryMissReport,
  colorTraceRefusal,
  curveTraceReport,
  emptyCategoryNames,
  formatCount,
  overBroadNote,
  spiderTraceReport,
  swatchHoldBackOffer,
  type ReportedReading,
} from '../../../engine/colorTraceReport';
import { Golden, rng } from './_golden';

/** Every sentence a color trace says, for seeded outcomes. Counts are en-US on every computer (v2.9.1), so this runs
 * in any locale. */
test('golden: engine/color_trace_report', () => {
  const g = new Golden('engine_color_trace_report');
  for (const n of [0, 1, -1, 999, 1000, -1000, 1234567, 1234.5678, 999.9995, 0.0004, 0.0005, -0.0004, -0.0005, -1e-7, -1234.5678, 12.3456, 1e15, 2 ** 53, 1e21, 5e21, NaN, Infinity, -Infinity]) {
    g.add('formatCount', { n }, () => formatCount(n));
  }
  const r = rng(235);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: readonly T[]): T => xs[int(xs.length)]!;

  for (const isCalibrated of [true, false]) {
    for (const kind of [undefined, 'curve', 'along-axes', 'bounding-box', 'none'] as const) {
      for (const hasSlots of [true, false]) {
        for (const hasImage of [true, false]) {
          g.add('colorTraceRefusal', { isCalibrated, kind: kind ?? null, hasSlots, hasImage }, () =>
            colorTraceRefusal({ isCalibrated, autoExtractKind: kind, hasSlots, hasImage })
          );
        }
      }
    }
  }
  const sizes = (): [number, number, number] => {
    const w = pick([1, 100, 640, 1920]), h = pick([1, 80, 480, 1080]);
    const matched = pick([0, 1, 999, 1000, 1234567, int(w * h + 1), Math.floor(w * h * 0.3), 1234.5678, 999.9995, 0.0004, 12.3456, 1e21, 5e21]);
    return [matched, w, h];
  };
  for (let k = 0; k < 80; k++) {
    const [m, w, h] = sizes();
    g.add('overBroadNote', { m, w, h }, () => overBroadNote(m, w, h));
    const n = int(4);
    const noun = pick(['bar', 'span', 'box']);
    g.add('barTraceReport', { n, noun, m, w, h }, () => barTraceReport(n, noun, m, w, h));
    g.add('blobTraceReport', { n, m, w, h }, () => blobTraceReport(n, m, w, h));
    g.add('curveTraceReport', { n, m, w, h }, () => curveTraceReport(n, m, w, h));
  }
  for (let k = 0; k < 120; k++) {
    const readings: ReportedReading[] = Array.from({ length: int(7) }, (_, index) => ({
      index,
      name: pick(['', 'Speed', 'Power', 'Range']),
      point: r() < 0.5 ? { x: 1, y: 2 } : null,
      reason: pick([null, 'none-found', 'ambiguous', 'clipped'] as const),
    }));
    const placed = int(readings.length + 1);
    const [m, w, h] = sizes();
    const input = { readings: readings.map((x) => ({ ...x, point: x.point !== null })), placed, m, w, h };
    g.add('spiderTraceReport', input, () => spiderTraceReport({ readings, placed, matched: m, width: w, height: h }));
  }
  for (const names of [[], ['A'], ['A', 'B'], ['Category 3', 'x', 'y']]) g.add('categoryMissReport', { names }, () => categoryMissReport(names));
  for (const held of [-1, 0, 1, 2, 7]) g.add('swatchHoldBackOffer', { held }, () => swatchHoldBackOffer(held));
  for (let k = 0; k < 30; k++) {
    const bands = Array.from({ length: int(6) }, () => int(10));
    const shift = pick([-2, 0, 1]);
    const categories = Array.from({ length: int(6) }, () => pick(['', 'North', 'South', 'East']));
    g.add('emptyCategoryNames', { bands, shift, categories }, () => emptyCategoryNames(bands, (b) => b + shift, categories));
  }
  g.write();
});
