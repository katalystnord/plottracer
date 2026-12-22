import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { PieAxes } from '../../../core/axes/pie';
import { Golden, rng } from './_golden';

test('golden: model/axes/pie', () => {
  const g = new Golden('pie');
  const r = rng(1212);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;

  for (let c = 0; c < 600; c++) {
    const tilted = r() < 0.35;
    const n = pick([0, 2, 3, 3, 4, 5, 6, 8, 12]);
    const cx = 200 + r() * 400, cy = 200 + r() * 400, a = 50 + r() * 300;
    const b = tilted ? a * (0.3 + r() * 0.7) : a, rot = tilted ? r() * Math.PI : 0;
    const noise = r() < 0.5 ? 0 : r() * 2;
    const collinear = r() < 0.05;
    const pts: [number, number][] = [];
    for (let k = 0; k < n; k++) {
      if (collinear) { pts.push([cx + k * 7, cy + k * 3]); continue; }
      const t = r() * 2 * Math.PI;
      const ex = a * Math.cos(t), ey = b * Math.sin(t);
      pts.push([cx + ex * Math.cos(rot) - ey * Math.sin(rot) + (r() - 0.5) * noise, cy + ex * Math.sin(rot) + ey * Math.cos(rot) + (r() - 0.5) * noise]);
    }
    const total = pick([100, 100, 184, 2500, 1, 0, -5, NaN, Infinity]);
    const sweep = pick([360, 360, 180, 270, 90, 0, -10, 400, NaN, 360.0001]);
    const pixels: [number, number][] = [...pts.slice(0, 3)];
    for (let k = 0; k < 5; k++) pixels.push([Math.round(r() * 900), Math.round(r() * 900)]);
    pixels.push([cx, cy - a], [cx + a, cy]);
    const apex: [number, number] = [cx + (r() - 0.5) * 40, cy + (r() - 0.5) * 40];
    const angles: [number, number, number][] = [];
    for (let k = 0; k < 5; k++) angles.push([r() * 7 - 0.5, r() * 7 - 0.5, pick([100, 184, -50, 0])]);
    angles.push([0, 0, 100], [1, 1 - 1e-12, 100], [6, 0.2, 100]);

    const cal = new Calibration(2);
    for (const [px, py] of pts) cal.addPoint(px, py, '', '');
    g.add('pie', { points: pts, total, sweep, tilted, pixels, apex, angles }, () => {
      const p = new PieAxes();
      const ok = p.calibrate(cal, total, sweep, tilted);
      return {
        ok,
        isCalibrated: p.isCalibrated(),
        sweep: p.getSweep(),
        residual: p.getFitResidual(),
        radius: p.getRadius(),
        defaultTotal: p.getDefaultTotal(),
        centre: p.getCentre(),
        valuePerPixel: [p.valuePerPixel(100), p.valuePerPixel(-2500), p.valuePerPixel(0)],
        readings: pixels.map(([x, y]) => p.pixelToData(x, y)),
        anglesAt: pixels.map(([x, y]) => [p.angleAt(x, y), p.angleAt(x, y, { x: apex[0], y: apex[1] })]),
        snapped: pixels.map(([x, y]) => [p.snapToRim(x, y), p.snapToRim(x, y, { x: apex[0], y: apex[1] })]),
        sectors: angles.map(([s, e, t]) => p.sectorValue(s, e, t)),
      };
    });
  }
  g.write();
});
