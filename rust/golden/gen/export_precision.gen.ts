import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { halfPixelResolution, roundToResolution, resolutionAtData, makeRounder, FULL_PRECISION_ROUNDER } from '../../../core/exportPrecision';
import { XYAxes } from '../../../core/axes/xy';
import { BarAxes } from '../../../core/axes/bar';
import { ImageAxes } from '../../../core/axes/image';
import { Golden, rng } from './_golden';

/**
 * roundToResolution on its own, and the resolution functions through real axes: an XY calibration (linear or
 * log on either axis), a Bar axis and the Image axes, described by `axes` in the input and rebuilt by the Rust.
 */
test('golden: model/export_precision', () => {
  const g = new Golden('export_precision');
  const r = rng(1515);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;

  const specials = [0, 1, -1, 0.0012, 1234.5678, -0.5, 1e-15, 1e15, NaN, Infinity, -Infinity, 2.5, -2.5, 0.125];
  for (let i = 0; i < 600; i++) {
    const v = r() < 0.3 ? pick(specials) : (r() - 0.5) * 10 ** (int(16) - 8);
    const h = r() < 0.2 ? pick([0, -1, NaN, Infinity, 1, 0.5, 1e-13, 1e-12, 1e-11, 10, 0.05, 0.005]) : 10 ** (r() * 14 - 10);
    g.add('roundToResolution', [v, h], () => roundToResolution(v, h));
  }

  for (let c = 0; c < 250; c++) {
    const kind = pick(['xy', 'xy', 'bar', 'image']);
    let axes: { pixelToData(px: number, py: number): number[]; dataToPixel(x: number, y: number): { x: number; y: number } };
    let desc: unknown;
    if (kind === 'xy') {
      const logX = r() < 0.4, logY = r() < 0.4;
      const xs = logX ? ['0.01', '1000'] : [String(int(10)), String(10 + int(1000))];
      const ys = logY ? ['0.001', '10'] : [String(-int(5)), String(1 + int(50))];
      const pts: [number, number, string, string][] = [[50, 500, xs[0]!, ''], [550, 500 + int(5), xs[1]!, ''], [50, 500, '', ys[0]!], [50 + int(5), 40, '', ys[1]!]];
      const cal = new Calibration(2);
      for (const [px, py, dx, dy] of pts) cal.addPoint(px, py, dx, dy);
      const a = new XYAxes();
      a.calibrate(cal, logX, logY, false);
      axes = a;
      desc = { kind, points: pts, logX, logY };
    } else if (kind === 'bar') {
      const log = r() < 0.3;
      const pts: [number, number, string, string][] = [[100, 500, '', log ? '1' : '0'], [100, 50, '', log ? '1000' : String(1 + int(100))]];
      const cal = new Calibration(2);
      for (const [px, py, dx, dy] of pts) cal.addPoint(px, py, dx, dy);
      const a = new BarAxes();
      a.calibrate(cal, log, false);
      axes = a;
      desc = { kind, points: pts, log };
    } else {
      axes = new ImageAxes();
      desc = { kind };
    }
    const pixels: [number, number][] = [];
    for (let k = 0; k < 4; k++) pixels.push([int(600), int(600)]);
    const coords: number[][] = [];
    for (let k = 0; k < 4; k++) coords.push([r() * 100, r() * 10]);
    coords.push([], [3], [0.5, 0.25, 9]);
    const rounder = makeRounder(axes, 'auto');
    const full = makeRounder(axes, 'full');
    g.add('axes', { axes: desc, pixels, coords }, () => ({
      half: pixels.map(([x, y]) => halfPixelResolution(axes, x, y)),
      atData: coords.map((cs) => resolutionAtData(axes, cs)),
      at: coords.map((cs) => [0, 1].map((d) => (cs.length > d ? rounder.at(cs, d) : null))),
      scalarAt: coords.map((cs) => [rounder.scalarAt(1.23456789, cs, 0), rounder.scalarAt(-0.000123456, cs, 1)]),
      full: coords.map((cs) => (cs.length > 0 ? [full.at(cs, 0), full.scalarAt(7.123456789, cs, 0), FULL_PRECISION_ROUNDER.at(cs, 0)] : null)),
    }));
  }
  g.write();
});
