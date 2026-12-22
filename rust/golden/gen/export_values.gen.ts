import { test, vi } from 'vitest';
import { valueAtPixel, exportLabelsFor, type ExportableAxes } from '../../../core/exportValues';
import { axesFromEntry } from '../../../core/plotDataAxes';
import type { SerializedAxesData } from '../../../core/plotDataFormat';
import type { PixelPoint } from '../../../core/dataset';
import { Golden, rng } from './_golden';

/** Run with TZ=UTC; bare-time calibration values land on NOW's date. */
const NOW = Date.UTC(2024, 2, 5, 12);

/**
 * valueAtPixel and exportLabelsFor on axes described as project-file entries (rebuilt on the Rust side by
 * axes_from_entry): the unit tests' figures (a plain XY, a date X, a small-magnitude Y, a bar, a circular chart
 * recorder) and seeded ones of every type, with points whose metadata carries labels of every shape. `override`
 * replaces the axes' readings, as the unit tests do to reach the non-finite and out-of-range date guards; `fake`
 * is an axes with no class at all.
 */
test('golden: model/export_values', () => {
  if (process.env.TZ !== 'UTC') throw new Error('run with TZ=UTC');
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const g = new Golden('export_values');
    const r = rng(6060);
    const int = (n: number) => Math.floor(r() * n);
    const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
    const pt = (px: number, py: number, dx: unknown, dy: unknown, dz: unknown = null) => ({ px, py, dx, dy, dz });

    const xy = (x: [unknown, unknown], y: [unknown, unknown], extra: Record<string, unknown> = {}) => ({
      name: 'XY', type: 'XYAxes', noRotation: true, ...extra,
      calibrationPoints: [pt(100, 300, x[0], ''), pt(400, 300, x[1], ''), pt(100, 300, '', y[0]), pt(100, 0, '', y[1])],
    });
    const fixed: unknown[] = [
      xy(['0', '10'], ['0', '10']),
      xy(['2024/01/01', '2024/01/11'], ['0', '10']),
      xy(['0', '10'], ['0', '0.01']),
      { name: 'Bar', type: 'BarAxes', isLog: false, isRotated: false, calibrationPoints: [pt(100, 300, '', '0'), pt(100, 100, '', '100')] },
      {
        name: 'CCR', type: 'CircularChartRecorderAxes', startTime: '2024/01/01 00:00', rotationTime: 'week', rotationDirection: 'clockwise',
        calibrationPoints: [pt(200, 200, '2024/01/01 00:00', '1'), pt(400, 200, '', ''), pt(300, 100, '', '10'), pt(200, 400, '', ''), pt(400, 400, '', '')],
      },
    ];
    const random = (): unknown => {
      switch (int(9)) {
        case 0:
          return xy([pick(['2024/01/01', '2024/01/01 06:00', '2023/12/31 23:59:30', '1999/07/04']), pick(['2024/02/01', '2024/01/02 18:30', '2024/01/01 00:00:10'])],
            [pick(['0', '2024/01/01']), pick(['10', '2024/03/01'])]);
        case 1:
          return xy([pick(['0.01', '1', '-1000']), pick(['1000', '10', '-0.1'])], [String(int(5)), String(10 + int(100))], { isLogX: true, isLogY: r() < 0.3 });
        case 2:
          return xy([String(int(10)), String(10 + int(1000))], [String(-int(5)), String(1 + int(50))]);
        case 3:
          return { name: 'Bar', type: 'BarAxes', isRotated: r() < 0.3, calibrationPoints: [pt(100, 300, '', '0'), pt(100, 100, '', String(1 + int(500)))] };
        case 4:
          return {
            name: 'CCR', type: 'CircularChartRecorderAxes', startTime: pick(['2024/01/01 00:00', '2024/03/30 06:00', '07:15']),
            rotationTime: pick(['week', 'day']), rotationDirection: pick(['clockwise', 'anticlockwise']),
            calibrationPoints: [pt(200, 200, pick(['2024/01/01 00:00', '12:00', '5']), '1'), pt(400, 200, '', ''), pt(300, 100, '', '10'), pt(200, 400, '', ''), pt(400, 400, '', '')],
          };
        case 5:
          return { name: 'T', type: 'TernaryAxes', isRange100: r() < 0.5, calibrationPoints: [pt(100, 500, 0, 0, 'Sand'), pt(500, 500, 0, 0), pt(300, 154, 0, 0)] };
        case 6:
          return { name: 'P', type: 'PolarAxes', isDegrees: true, calibrationPoints: [pt(300, 300, 0, 0), pt(420, 300, 10, 0), pt(300, 220, 5, 90)] };
        case 7:
          return { name: 'M', type: 'MapAxes', scaleLength: 200, unitString: 'km', calibrationPoints: [pt(90, 730, 0, 0), pt(290, 730, 0, 0)] };
        default:
          return { name: 'I', type: 'ImageAxes' };
      }
    };
    const meta = (): unknown => pick<unknown>([undefined, undefined, null, { label: 'Control' }, { label: '' }, { label: 5 }, { other: 'x' }, {}]);

    const emit = (entry: unknown, override?: number[]) => {
      const axes = axesFromEntry(entry as SerializedAxesData);
      if (!axes) return;
      if (override) (axes as unknown as { pixelToData: () => number[] }).pixelToData = () => override;
      const pixels = Array.from({ length: 4 }, () => [Math.round(r() * 6000) / 10, Math.round(r() * 6000) / 10, meta()] as const);
      pixels.push([250, 150, undefined], [237, 150, undefined], [250, 198, undefined], [150, 200, { label: 'Control' }], [320, 180, undefined]);
      const input = { entry, override: override ?? null, now: NOW, pixels: pixels.map(([x, y, m]) => ({ x, y, metadata: m === undefined ? '__absent__' : m })) };
      g.add('valueAtPixel', input, () => ({
        labels: exportLabelsFor(axes as unknown as ExportableAxes),
        auto: pixels.map(([x, y, m]) => valueAtPixel(0, axes as unknown as ExportableAxes, { x, y, metadata: m } as PixelPoint)),
        full: pixels.map(([x, y, m]) => valueAtPixel(0, axes as unknown as ExportableAxes, { x, y, metadata: m } as PixelPoint, 'full')),
      }));
    };
    for (const e of fixed) emit(e);
    emit(fixed[1], [NaN, 5]);
    emit(fixed[1], [1e16, 5]);
    emit(fixed[1], [-8.64e15, 5]);
    emit(fixed[4], [NaN, 2]);
    emit(fixed[4], []);
    emit(fixed[3], []);
    emit(fixed[0], [Infinity, -Infinity, 7, NaN]);
    for (let i = 0; i < 300; i++) emit(random());
    g.write();
  } finally {
    vi.useRealTimers();
  }
});
