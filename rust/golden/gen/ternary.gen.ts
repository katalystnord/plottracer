import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { TernaryAxes } from '../../../core/axes/ternary';
import { Golden, rng } from './_golden';

type Slot = number | string | null | undefined;
const slot = (v: Slot): unknown => (typeof v === 'number' ? { n: v } : v === undefined ? null : v);

test('golden: model/axes/ternary', () => {
  const g = new Golden('ternary');
  const r = rng(1010);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
  const names: Slot[] = ['Sand', ' Silt ', 'Clay', '', '  ', null, undefined, 0, 12.5, -0, 1e21, 1e-7, NaN, 'Quartz (%)'];

  for (let c = 0; c < 500; c++) {
    const dim = r() < 0.8 ? 3 : 2;
    const range100 = r() < 0.5;
    const cx = 100 + r() * 400, cy = 100 + r() * 400, s = 50 + r() * 300, rot = r() * 2 * Math.PI;
    const corner = (k: number): [number, number] => {
      const a = rot + (k * 2 * Math.PI) / 3 + (r() - 0.5) * 0.5;
      return [Math.round((cx + s * Math.cos(a)) * 4) / 4, Math.round((cy + s * Math.sin(a)) * 4) / 4];
    };
    const pts: [number, number, Slot][] = [0, 1, 2].map((k) => [...corner(k), pick(names)] as [number, number, Slot]);
    const m = r();
    if (m < 0.06) pts.splice(int(3), 1 + int(2));
    else if (m < 0.1) { pts[2]![0] = pts[0]![0]; pts[2]![1] = pts[0]![1]; }
    else if (m < 0.14) { pts[2]![0] = (pts[0]![0] + pts[1]![0]) / 2; pts[2]![1] = (pts[0]![1] + pts[1]![1]) / 2; }
    else if (m < 0.17) pts[1]![0] = NaN;
    const pixels: [number, number][] = pts.map((p) => [p[0], p[1]]);
    for (let k = 0; k < 6; k++) pixels.push([Math.round(r() * 800), Math.round(r() * 800)]);
    const cal = new Calibration(dim);
    for (const [px, py, nm] of pts) cal.addPoint(px, py, '', '', nm as string);
    g.add('ternary', { dim, range100, points: pts.map(([px, py, nm]) => [px, py, slot(nm)]), pixels }, () => {
      const a = new TernaryAxes();
      const before = a.getCornerNames();
      const ok = a.calibrate(cal, range100);
      return {
        before,
        ok,
        isCalibrated: a.isCalibrated(),
        range100: a.isRange100(),
        names: a.getCornerNames(),
        labels: a.getAxesLabels(),
        readings: pixels.map(([x, y]) => a.pixelToData(x, y)),
      };
    });
  }
  g.write();
});
