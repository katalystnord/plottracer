import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { MapAxes, type OriginLocation } from '../../../core/axes/map';
import { Golden, rng } from './_golden';

/** Numbers as { n }, so a typed "NaN" text and the number NaN stay apart. */
const val = (v: unknown): unknown => (typeof v === 'number' ? { n: v } : v === undefined ? null : v);

test('golden: model/axes/map', () => {
  const g = new Golden('map');
  const r = rng(1111);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;

  for (let c = 0; c < 500; c++) {
    const x1 = Math.round(r() * 600), y1 = Math.round(r() * 600);
    const pts: [number, number][] = [[x1, y1], [x1 + Math.round((r() - 0.5) * 400), y1 + (r() < 0.5 ? 0 : Math.round((r() - 0.5) * 100))]];
    const m = r();
    if (m < 0.06) pts.pop();
    else if (m < 0.1) pts[1] = [x1, y1];
    else if (m < 0.12) pts[1] = [NaN, 3];
    const length = pick<number | string>([100, '100', '2.5', 0.001, '1e3', 0, '0', -5, '-5', 'abc', '', '12:30', '2024/01/01', NaN, Infinity, '1e999', ' 50 ', 1 + r() * 1000]);
    const units = pick<string | undefined>(['mm', 'km', '\u00b5m', undefined, '']);
    const origin = pick<string | null | undefined>(['top-left', 'bottom-left', null, undefined, 'centre', 'Top-Left']);
    const height = pick<number | string>([600, '600', '600px', 'abc', '', NaN, Infinity, '  480', -0, 1080.5, '1e3']);
    const pixels: [number, number][] = [...pts];
    for (let k = 0; k < 5; k++) pixels.push([Math.round(r() * 800), Math.round(r() * 800)]);
    const scalars = [0, 1, 12.5, -3, 1e6];
    const cal = new Calibration(2);
    for (const [px, py] of pts) cal.addPoint(px, py, '', '');
    const input = { points: pts, length: val(length), units: units ?? null, origin: origin ?? null, height: val(height), pixels, scalars };
    g.add('map', input, () => {
      const a = new MapAxes();
      const ok = a.calibrate(cal, length, units, origin as OriginLocation, height);
      return {
        ok,
        isCalibrated: a.isCalibrated(),
        scaleLength: a.getScaleLength(),
        units: a.getUnits() ?? null,
        origin: a.getOriginLocation(),
        imageHeight: a.getImageHeight(),
        readings: pixels.map(([x, y]) => a.pixelToData(x, y)),
        distances: scalars.map((s) => a.pixelToDataDistance(s)),
        areas: scalars.map((s) => a.pixelToDataArea(s)),
      };
    });
  }
  g.write();
});
