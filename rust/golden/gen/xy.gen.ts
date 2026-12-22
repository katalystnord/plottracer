import { test, vi } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { XYAxes } from '../../../core/axes/xy';
import { Golden, rng } from './_golden';

type Slot = number | string | null | undefined;
/** A slot value in the input: numbers as { n }, so a typed "NaN" text and the number NaN stay apart. */
const slot = (v: Slot): unknown => (typeof v === 'number' ? { n: v } : v === undefined ? null : v);

/** "Now" for bare-time references (`12:30`): noon UTC, the same date in every zone near Europe. */
const NOW = Date.UTC(2024, 2, 5, 12);

test('golden: model/axes/xy', () => {
  const g = new Golden('xy');
  const r = rng(707);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
  vi.useFakeTimers({ toFake: ['Date'] });
  vi.setSystemTime(NOW);
  try {
    const run = (points: [number, number, Slot, Slot][], logX: boolean, logY: boolean, noRot: boolean, pixels: [number, number][], data: [number, number][]) => {
      const cal = new Calibration(2);
      for (const [px, py, dx, dy] of points) cal.addPoint(px, py, dx as string, dy as string);
      const input = { points: points.map(([px, py, dx, dy]) => [px, py, slot(dx), slot(dy)]), logX, logY, noRot, pixels, data, now: NOW };
      g.add('xy', input, () => {
        const a = new XYAxes();
        const ok = a.calibrate(cal, logX, logY, noRot);
        return {
          ok,
          isCalibrated: a.isCalibrated(),
          bounds: a.getBounds(),
          isDate: [a.isDate(0), a.isDate(1)],
          format: [a.getInitialDateFormat(0), a.getInitialDateFormat(1)],
          isLogX: a.isLogX(), isLogXNegative: a.isLogXNegative(), isLogY: a.isLogY(), isLogYNegative: a.isLogYNegative(),
          noRotation: a.noRotation(),
          readings: pixels.map(([x, y]) => a.pixelToData(x, y)),
          inverse: data.map(([x, y]) => a.dataToPixel(x, y)),
        };
      });
    };

    // The unit tests' plain figure.
    run([[100, 500, '0', '0'], [500, 500, '10', '0'], [100, 500, '0', '0'], [100, 100, '0', '10']], false, false, false,
      [[100, 500], [300, 300], [500, 100], [0, 0]], [[5, 5], [0, 0], [10, 10]]);

    const values = (log: boolean, neg: boolean): [number, number] => {
      if (log) {
        const a = 10 ** (int(8) - 4), b = a * 10 ** (1 + int(4));
        return neg ? [-a, -b] : [a, b];
      }
      const a = Math.round((r() - 0.5) * 200), b = a + (1 + int(100)) * (r() < 0.5 ? 1 : 0.25);
      return [a, b];
    };
    const fmt = (v: number): Slot => {
      const k = r();
      if (k < 0.6) return String(v);
      if (k < 0.8) return v;
      if (k < 0.9) return ` ${v} `;
      return v.toExponential();
    };

    for (let c = 0; c < 900; c++) {
      const logX = r() < 0.25, logY = r() < 0.25, noRot = r() < 0.25;
      const negX = logX && r() < 0.3, negY = logY && r() < 0.3;
      const [x1, x2] = values(logX, negX);
      const [y1, y2] = values(logY, negY);
      // A random affine picture: scale, rotation, skew, origin.
      const sx = 1 + r() * 50, sy = 1 + r() * 50;
      const rot = r() < 0.4 ? 0 : (r() - 0.5) * (r() < 0.8 ? 0.2 : 6);
      const skew = r() < 0.6 ? 0 : (r() - 0.5) * 0.5;
      const ox = r() * 800, oy = 100 + r() * 800;
      const ax = (u: number) => (logX ? Math.log10(Math.abs(u)) : u);
      const ay = (v: number) => (logY ? Math.log10(Math.abs(v)) : v);
      const toPx = (u: number, v: number): [number, number] => {
        const X = u * sx + v * sy * skew, Y = -v * sy;
        return [Math.round((ox + X * Math.cos(rot) - Y * Math.sin(rot)) * 4) / 4, Math.round((oy + X * Math.sin(rot) + Y * Math.cos(rot)) * 4) / 4];
      };
      const yMid = (ay(y1) + ay(y2)) / 2, xMid = (ax(x1) + ax(x2)) / 2;
      let pts: [number, number, Slot, Slot][] = [
        [...toPx(ax(x1), yMid), fmt(x1), pick(['', null, '0', undefined])],
        [...toPx(ax(x2), yMid), fmt(x2), pick(['', null])],
        [...toPx(xMid, ay(y1)), pick(['', null]), fmt(y1)],
        [...toPx(xMid, ay(y2)), pick(['', null]), fmt(y2)],
      ];
      // Edge mutations.
      const m = r();
      if (m < 0.05) pts = pts.slice(0, int(4));
      else if (m < 0.1) pts[1]![2] = pts[0]![2];
      else if (m < 0.14) pts[3]![3] = pick(['abc', '', null, '2^3', '1e999', '[1, 2]', 'NaN', 'Infinity']);
      else if (m < 0.18) { pts[0]![2] = '2024/01/01'; pts[1]![2] = pick(['2024/06/30', '2025/01/01 12:00', '10']); }
      else if (m < 0.21) { pts[2]![3] = '12:30'; pts[3]![3] = pick(['18:45:30', '13:00', '2024/03/05']); }
      else if (m < 0.24) { pts[1]![0] = pts[0]![0]; pts[1]![1] = pts[0]![1]; }
      else if (m < 0.27) { pts[3]![0] = pts[2]![0] + (pts[1]![0] - pts[0]![0]); pts[3]![1] = pts[2]![1] + (pts[1]![1] - pts[0]![1]); }
      else if (m < 0.31 && (logX || logY)) { pts[0]![2] = pick([0, '0', -1, '-5']); pts[3]![3] = pick([0, '-1']); }
      else if (m < 0.33) pts.push([int(800), int(800), '99', '99']);
      else if (m < 0.35) { pts[0]![2] = '2024/01/01'; pts[1]![2] = '2024/06/30'; pts[2]![3] = '2024/01/01 00:00'; pts[3]![3] = '2024/01/02 06:00'; }
      const pixels: [number, number][] = pts.map((p) => [p[0], p[1]]);
      for (let k = 0; k < 6; k++) pixels.push([Math.round(r() * 1000 * 4) / 4 - 100, Math.round(r() * 1000 * 4) / 4 - 100]);
      if (r() < 0.1) pixels.push([NaN, 5], [-0, -0]);
      const data: [number, number][] = [[x1, y1], [x2, y2]];
      for (let k = 0; k < 4; k++) data.push([x1 + (x2 - x1) * r() * 1.5, y1 + (y2 - y1) * r() * 1.5]);
      if (r() < 0.1) data.push([0, 0], [-1, -1]);
      run(pts, logX, logY, noRot, pixels, data);
    }
  } finally {
    vi.useRealTimers();
  }
  g.write();
});
