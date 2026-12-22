import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { BarAxes } from '../../../core/axes/bar';
import { Golden, rng } from './_golden';

type Slot = number | string | null | undefined;
const slot = (v: Slot): unknown => (typeof v === 'number' ? { n: v } : v === undefined ? null : v);

test('golden: model/axes/bar', () => {
  const g = new Golden('bar');
  const r = rng(808);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;

  for (let c = 0; c < 900; c++) {
    const log = r() < 0.25, rotated = r() < 0.3;
    let v1: Slot, v2: Slot;
    if (log) {
      const a = 10 ** (int(6) - 2);
      v1 = String(a); v2 = String(a * 10 ** (1 + int(3)));
    } else {
      const a = Math.round((r() - 0.3) * 100);
      v1 = r() < 0.7 ? String(a) : a;
      v2 = String(a + 1 + int(200));
    }
    // A value axis at some angle: mostly upright or horizontal, sometimes diagonal, either direction.
    const ang = r() < 0.7 ? pick([90, 270, 0, 180]) + (r() - 0.5) * 20 : r() * 360;
    const len = 50 + r() * 500;
    const x1 = Math.round(r() * 600), y1 = Math.round(200 + r() * 600);
    const x2 = Math.round((x1 + len * Math.cos((ang * Math.PI) / 180)) * 2) / 2;
    const y2 = Math.round((y1 - len * Math.sin((ang * Math.PI) / 180)) * 2) / 2;
    const pts: [number, number, Slot, Slot][] = [[x1, y1, '', v1], [x2, y2, '', v2]];
    const m = r();
    if (m < 0.05) pts.pop();
    else if (m < 0.1) pts[1]![3] = pts[0]![3];
    else if (m < 0.15) pts[1]![3] = pick(['abc', '', null, '2024/01/01', '12:30', '[1, 2]', 'Infinity', '0x10']);
    else if (m < 0.18) { pts[1]![0] = x1; pts[1]![1] = y1; }
    else if (m < 0.22 && log) pts[0]![3] = pick(['0', '-1', 0]);
    // A third click on the category line: on the axis, near it, beyond either end.
    if (r() < 0.6 && pts.length === 2) {
      const t = pick([0, -0.001, 0.002, -0.3, 1.3, 0.5, r() * 1.6 - 0.3]);
      const dx = x2 - x1, dy = y2 - y1;
      pts.push([x1 + dx * t + (r() - 0.5) * 40, y1 + dy * t + (r() - 0.5) * 40, '', '']);
    }
    const baseline: [boolean, number] = [r() < 0.7, pick([0, 5, -3, NaN, Infinity, 1e-3])];
    const stacked = r() < 0.3, flipped = r() < 0.3;
    const pixels: [number, number][] = pts.map((p) => [p[0], p[1]]);
    for (let k = 0; k < 5; k++) pixels.push([Math.round(r() * 800), Math.round(r() * 1000)]);
    const n1 = Number(v1), n2 = Number(v2);
    const values = [n1, n2, (n1 + n2) / 2, n1 - (n2 - n1), 0, -1, Number.isFinite(n1) ? n1 * 3 : 7];

    const cal = new Calibration(2);
    for (const [px, py, dx, dy] of pts) cal.addPoint(px, py, dx as string, dy as string);
    const input = { points: pts.map(([px, py, dx, dy]) => [px, py, slot(dx), slot(dy)]), log, rotated, baseline, stacked, flipped, pixels, values };
    g.add('bar', input, () => {
      const a = new BarAxes();
      const before = a.getBaselineValue();
      a.setBaseline(baseline[0], baseline[1]);
      a.setStacked(stacked);
      a.setCandlesFlipped(flipped);
      const ok = a.calibrate(cal, log, rotated);
      return {
        before,
        ok,
        isCalibrated: a.isCalibrated(),
        isLog: a.isLog(), isRotated: a.isRotated(),
        hasDeclaredBaseline: a.hasDeclaredBaseline(), isStacked: a.isStacked(), candlesFlipped: a.candlesFlipped(),
        baselineValue: a.getBaselineValue(),
        orientation: a.getOrientation(),
        calculated: a.calculateOrientation(),
        readings: pixels.map(([x, y]) => a.pixelToData(x, y)),
        inverse: values.map((v) => a.dataToPixel(v)),
      };
    });
  }
  g.write();
});
