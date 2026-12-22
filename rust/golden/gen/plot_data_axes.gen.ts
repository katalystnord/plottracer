import { test, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { axesFromEntry, axesFlags, axesTypeName, calibrationPointsOf, type AnyAxes } from '../../../core/plotDataAxes';
import type { SerializedAxesData } from '../../../core/plotDataFormat';
import { Golden, rng } from './_golden';

/** "Now" for bare-time calibration values; run with TZ=UTC (the Rust replays with a UTC clock). */
const NOW = Date.UTC(2024, 2, 5, 12);
const PROBES: [number, number][] = [[0, 0], [123.5, 456.25], [400, 300], [-20, 1000]];

/** What a test can observe of an axes built from an entry: what the writer would write, and its readings. */
export function axesSummary(ax: AnyAxes | null): unknown {
  if (ax === null) return null;
  return {
    type: axesTypeName(ax),
    name: ax.name,
    flags: axesFlags(ax),
    cal: calibrationPointsOf(ax),
    metadata: ax.getMetadata(),
    calibrated: ax.isCalibrated(),
    labels: ax.getAxesLabels(),
    probes: PROBES.map(([x, y]) => ax.pixelToData(x, y)),
  };
}

/**
 * axesFromEntry on (a) every axes entry of the repository's project fixtures and (b) seeded entries per type,
 * built around calibrations that succeed (so the readings mean something) with flags, metadata and values drawn
 * from loose pools: numbers as text, dates, bare times, null, absent keys, booleans where a flag should be.
 */
test('golden: model/plot_data_axes', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('plot_data_axes');
    const add = (entry: unknown) => g.add('axesFromEntry', { entry, now: NOW }, () => axesSummary(axesFromEntry(entry as SerializedAxesData)));

    for (const f of ['core/__tests__/fixtures/real-project.json', 'engine/__tests__/fixtures/wpd/wpd4.json', 'engine/__tests__/fixtures/wpd/wpd4_2_with_masks.json']) {
      for (const e of JSON.parse(readFileSync(f, 'utf8')).axesColl) add(e);
    }

    const r = rng(9090);
    const int = (n: number) => Math.floor(r() * n);
    const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
    const flag = (): unknown => (r() < 0.8 ? r() < 0.5 : pick<unknown>([null, 0, 1, '', 'yes', [], {}]));
    const val = (v: number): unknown => {
      const k = r();
      if (k < 0.5) return String(v);
      if (k < 0.85) return v;
      if (k < 0.9) return null;
      return pick<unknown>(['', 'abc', ` ${v} `, '2024/01/05', '12:30']);
    };
    const meta = (): unknown =>
      pick<unknown>([undefined, undefined, {}, { note: 'a', b: 2 }, { zeta: 1, alpha: [1, 2], '2': 'two', '10': 'ten' }, null, 5, 'str']);
    const maybe = (o: Record<string, unknown>, k: string, v: () => unknown, p = 0.85) => {
      if (r() < p) o[k] = v();
    };

    const types = ['XYAxes', 'BarAxes', 'PolarAxes', 'TernaryAxes', 'MapAxes', 'SpiderAxes', 'PieAxes', 'ImageAxes', 'CircularChartRecorderAxes'];
    for (let i = 0; i < 900; i++) {
      const type = r() < 0.03 ? pick<unknown>(['LineAxes', null, 3, undefined]) : pick(types);
      const e: Record<string, unknown> = { name: pick(['Axes 1', 'XY', 'Stress', 'Ω axes', '']) };
      if (type !== undefined) e['type'] = type;
      const m = meta();
      if (m !== undefined) e['metadata'] = m;
      const pts: unknown[] = [];
      const P = (px: number, py: number, dx: unknown, dy: unknown, dz: unknown = null) => pts.push({ px, py, dx, dy, dz });
      const x0 = 50 + int(100), y0 = 400 + int(100);
      switch (type) {
        case 'XYAxes': {
          const date = r() < 0.15;
          const a = int(10), b = a + 1 + int(100);
          const xa = date ? '2024/01/01' : val(a), xb = date ? '2024/02/0' + (1 + int(9)) : val(b);
          P(x0, y0, xa, ''); P(x0 + 300 + int(5), y0, xb, ''); P(x0, y0, '', val(0)); P(x0 + int(3), y0 - 300, '', val(1 + int(50)));
          maybe(e, 'isLogX', flag); maybe(e, 'isLogY', flag); maybe(e, 'noRotation', flag);
          break;
        }
        case 'BarAxes': {
          P(x0, y0, '', val(0)); P(x0, y0 - 300, '', val(1 + int(100)));
          if (r() < 0.3) P(x0 + 50, y0 + pick([0, 3, -40]), '', '');
          maybe(e, 'isLog', () => (r() < 0.8 ? false : flag()));
          maybe(e, 'isRotated', () => (r() < 0.8 ? r() < 0.3 : pick<unknown>([null])));
          maybe(e, 'hasBaseline', flag, 0.6);
          maybe(e, 'baselineValue', () => pick<unknown>([0, 5, -2.5, '3', null, 7]), 0.6);
          maybe(e, 'isStacked', flag, 0.5);
          maybe(e, 'candlesFlipped', flag, 0.5);
          break;
        }
        case 'PolarAxes': {
          P(300, 300, val(0), val(0)); P(300 + 100 + int(50), 300, val(10), val(0)); P(300, 300 - 80, val(5), val(90));
          maybe(e, 'isDegrees', flag); maybe(e, 'isClockwise', flag); maybe(e, 'isLog', () => (r() < 0.9 ? false : flag()));
          maybe(e, 'isCircular', flag, 0.5);
          break;
        }
        case 'TernaryAxes': {
          P(100, 500, 0, 0, pick<unknown>([null, 'A', 'Sand'])); P(500, 500, 0, 0, pick<unknown>([null, 'B', 'Silt'])); P(300, 154, 0, 0, pick<unknown>([null, 'C']));
          maybe(e, 'isRange100', flag);
          break;
        }
        case 'MapAxes': {
          P(x0, y0, 0, 0); P(x0 + 100 + int(200), y0 + int(3), 0, 0);
          maybe(e, 'scaleLength', () => pick<unknown>([200, '200', 50.5, '1e2', 0, -3, 'abc', null, true]));
          maybe(e, 'unitString', () => pick<unknown>(['km', 'mm', '']));
          maybe(e, 'originLocation', () => pick<unknown>(['top-left', 'bottom-left', 'top-left', null, 'middle', 4]), 0.6);
          maybe(e, 'imageHeight', () => pick<unknown>([800, '800', 799.7, ' 12px', 'abc', null, 1e21, -5, [600]]), 0.6);
          break;
        }
        case 'SpiderAxes': {
          P(300, 300, '', '');
          const n = 2 + int(5);
          for (let k = 0; k < n; k++) {
            const ang = (2 * Math.PI * k) / n;
            P(300 + 200 * Math.cos(ang), 300 - 200 * Math.sin(ang), val(10 + int(10)), val(0), pick<unknown>([`Axis ${k}`, null, '']));
          }
          maybe(e, 'isLog', () => (r() < 0.85 ? false : flag()));
          break;
        }
        case 'PieAxes': {
          const n = 3 + int(4), rad = 100 + int(100);
          for (let k = 0; k < n; k++) {
            const ang = r() * 2 * Math.PI;
            P(300 + rad * Math.cos(ang), 300 + rad * Math.sin(ang), '', '');
          }
          if (r() < 0.6) {
            const md: Record<string, unknown> = {};
            maybe(md, 'pieTotal', () => pick<unknown>(['100', '250', 42, '0', 'abc', null, { a: 1 }]));
            maybe(md, 'pieSweep', () => pick<unknown>(['360', '180', 270, '-5', null]));
            maybe(md, 'pieTilted', () => pick<unknown>(['false', 'true', true, false, null]));
            e['metadata'] = md;
          }
          break;
        }
        case 'ImageAxes':
          if (r() < 0.3) P(1, 2, 3, 4);
          break;
        case 'CircularChartRecorderAxes': {
          P(200, 200, pick<unknown>(['2024/01/01 00:00', '2024/03/31 12:00', '12:30', '', 'abc']), val(1));
          P(400, 200, '', ''); P(300, 100, '', val(10)); P(200, 400, '', ''); P(400, 400, '', '');
          maybe(e, 'startTime', () => pick<unknown>(['2024/01/01 00:00', '2024/03/30 06:00', '08:00', null, '', 'abc']));
          maybe(e, 'rotationTime', () => pick<unknown>(['week', 'day', 'week', 'month', null]));
          maybe(e, 'rotationDirection', () => pick<unknown>(['clockwise', 'anticlockwise', null]));
          break;
        }
      }
      // Spider and Pie keep non-object metadata as it was (the others read it as {}); the Rust axes hold a map,
      // so that damaged-file case is left out (a deviation listed in plot_data_axes.rs).
      if ((type === 'SpiderAxes' || type === 'PieAxes') && 'metadata' in e && (e['metadata'] === null || typeof e['metadata'] !== 'object')) delete e['metadata'];
      if (type !== 'ImageAxes' || pts.length > 0) {
        const k = r();
        if (k < 0.9) e['calibrationPoints'] = pts;
        else if (k < 0.95) e['calibrationPoints'] = null;
        else if (k < 0.97) e['calibrationPoints'] = [];
        else e['calibrationPoints'] = [...pts.slice(0, 1), null];
      }
      add(e);
    }
    add(null);
    add('XYAxes');
    add({ type: 'XYAxes', name: 'no points' });
    add({ type: 'XYAxes', name: 'object points', calibrationPoints: { px: 1 } });
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
