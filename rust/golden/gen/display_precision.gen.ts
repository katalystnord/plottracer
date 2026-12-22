import { test, vi } from 'vitest';
import { makeDisplayRounder } from '../../../core/displayPrecision';
import { axesFromEntry } from '../../../core/plotDataAxes';
import type { SerializedAxesData } from '../../../core/plotDataFormat';
import type { DataMappableAxes } from '../../../core/exportPrecision';
import { Golden, rng } from './_golden';

const NOW = Date.UTC(2024, 2, 5, 12);

/**
 * The display rounder's four routes on axes described as project-file entries (rebuilt on the Rust side by
 * axes_from_entry), and with no axes at all (the pass-through). Pixels and coordinates are seeded; the dimension
 * indexes stay within the coordinates given, since the pass-through returns `coords[dim]` as it is.
 */
test('golden: model/display_precision', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('display_precision');
    const r = rng(2323);
    const int = (n: number) => Math.floor(r() * n);
    const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
    const pt = (px: number, py: number, dx: unknown, dy: unknown, dz: unknown = null) => ({ px, py, dx, dy, dz });
    const entry = (): unknown => {
      switch (int(7)) {
        case 0: {
          const logX = r() < 0.4, logY = r() < 0.4;
          const xs = logX ? ['0.01', '1000'] : [String(int(10)), String(10 + int(1000))];
          const ys = logY ? ['0.001', '10'] : [String(-int(5)), String(1 + int(50))];
          return { name: 'XY', type: 'XYAxes', isLogX: logX, isLogY: logY, calibrationPoints: [pt(50, 500, xs[0], ''), pt(550, 500 + int(5), xs[1], ''), pt(50, 500, '', ys[0]), pt(50 + int(5), 40, '', ys[1])] };
        }
        case 1:
          return { name: 'Bar', type: 'BarAxes', isLog: r() < 0.3, calibrationPoints: [pt(100, 500, '', '1'), pt(100, 50, '', String(10 + int(1000)))] };
        case 2:
          return { name: 'I', type: 'ImageAxes' };
        case 3: {
          const n = 3 + int(3);
          return { name: 'S', type: 'SpiderAxes', calibrationPoints: [pt(300, 300, '', ''), ...Array.from({ length: n }, (_, k) => pt(300 + 200 * Math.cos((2 * Math.PI * k) / n), 300 - 200 * Math.sin((2 * Math.PI * k) / n), String(10 + k), '0', `S${k}`))] };
        }
        case 4:
          return { name: 'P', type: 'PolarAxes', isDegrees: true, calibrationPoints: [pt(300, 300, 0, 0), pt(420, 300, 10, 0), pt(300, 220, 5, 90)] };
        case 5:
          return { name: 'M', type: 'MapAxes', scaleLength: 200, calibrationPoints: [pt(90, 730, 0, 0), pt(290, 730, 0, 0)] };
        default:
          return null;
      }
    };
    for (let c = 0; c < 400; c++) {
      const e = entry();
      const axes = e === null ? null : (axesFromEntry(e as SerializedAxesData) as unknown as DataMappableAxes);
      const rounder = makeDisplayRounder(axes);
      const px = Math.round(r() * 6000) / 10, py = Math.round(r() * 6000) / 10;
      const coords = Array.from({ length: 1 + int(3) }, () => (r() < 0.1 ? pick([0, -0.5, 1e-9, 12345.678]) : (r() - 0.3) * 10 ** (int(8) - 4)));
      const dims = coords.map((_, i) => i);
      const scalar = (r() - 0.5) * 10 ** (int(8) - 4);
      g.add('rounder', { entry: e, now: NOW, px, py, coords, scalar }, () => ({
        atPixel: dims.map((d) => rounder.atPixel(px, py, coords, d)),
        scalarAtPixel: dims.map((d) => rounder.scalarAtPixel(scalar, px, py, d)),
        atData: dims.map((d) => rounder.atData(coords, d)),
        scalarAtData: dims.map((d) => rounder.scalarAtData(scalar, coords, d)),
      }));
    }
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
