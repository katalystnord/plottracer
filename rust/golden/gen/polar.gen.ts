import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { PolarAxes } from '../../../core/axes/polar';
import { Golden, rng } from './_golden';

type Slot = number | string | null | undefined;
const slot = (v: Slot): unknown => (typeof v === 'number' ? { n: String(v) } : v === undefined ? null : v);
/** Pixels as their shortest JavaScript text, read back with `str::parse`: equal distances must stay equal. */
const t = (x: number): string => String(x);

test('golden: model/axes/polar', () => {
  const g = new Golden('polar');
  const r = rng(909);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;

  const emit = (pts: [number, number, Slot, Slot][], degrees: boolean, clockwise: boolean, logR: boolean, circular: boolean | undefined, pixels: [number, number][]) => {
    const cal = new Calibration(2);
    for (const [px, py, dx, dy] of pts) cal.addPoint(px, py, dx as string, dy as string);
    const input = { points: pts.map(([px, py, dx, dy]) => [t(px), t(py), slot(dx), slot(dy)]), degrees, clockwise, logR, circular: circular ?? null, pixels: pixels.map(([x, y]) => [t(x), t(y)]) };
    g.add('polar', input, () => {
      const a = new PolarAxes();
      const ok = circular === undefined ? a.calibrate(cal, degrees, clockwise, logR) : a.calibrate(cal, degrees, clockwise, logR, circular);
      return {
        ok,
        isCalibrated: a.isCalibrated(),
        circular: a.isCircularPlot(), degrees: a.isThetaDegrees(), clockwise: a.isThetaClockwise(), logR: a.isRadialLog(),
        readings: pixels.map(([x, y]) => a.pixelToData(x, y)),
        inverse: a.dataToPixel(1, 2),
      };
    });
  };

  // The unit tests' setups.
  for (const logR of [false, true]) {
    emit([[100, 100, '0', '0'], [200, 100, '10', '0'], [300, 100, logR ? '100' : '20', '0']], true, false, logR, undefined,
      [[100, 100], [150, 100], [200, 50], [100, 300], [300, 100], [50, 50]]);
  }
  emit([[100, 100, '0', '0'], [200, 100, '0', '0'], [300, 100, '20', '0']], true, false, false, undefined, [[150, 150]]);
  emit([[100, 100, '0', '0'], [200, 100, '10', '0']], true, false, false, undefined, [[150, 150]]);
  // Signed zeros in the screen angle: a pixel exactly left of the origin, on the axis row.
  emit([[100, 100, '0', '0'], [200, 100, '10', '0'], [300, 100, '20', '0']], true, false, false, true, [[50, 100], [100, 100], [150, 100], [100, 50], [-0, 100]]);

  for (let c = 0; c < 900; c++) {
    const degrees = r() < 0.6, clockwise = r() < 0.4, logR = r() < 0.25;
    const circular = r() < 0.15 ? undefined : r() < 0.55;
    const ox = Math.round(200 + r() * 400), oy = Math.round(200 + r() * 400);
    // Radial scale: value at center rho0, pixels per unit k (negative k: values grow inward).
    const rho0 = logR ? int(3) - 1 : pick([0, 0, 10, -5]);
    const k = (r() < 0.85 ? 1 : -1) * (5 + r() * 40);
    const offset = r() * 2 * Math.PI;
    const rv = (u: number) => (logR ? 10 ** u : u);
    const th1 = r() * 2 * Math.PI, th2 = th1 + (0.3 + r() * 2.5) * (r() < 0.5 ? 1 : -1);
    const u1 = rho0 + (1 + r() * 5) * Math.sign(k), u2 = u1 + (1 + r() * 5) * Math.sign(k);
    // Distortion for the non-circular case: an affine squash and shear.
    const A = circular === false && r() < 0.8 ? [1 + (r() - 0.5) * 0.8, (r() - 0.5) * 0.6, (r() - 0.5) * 0.6, 1 + (r() - 0.5) * 0.8] : [1, 0, 0, 1];
    const s = clockwise ? -1 : 1;
    const toPx = (u: number, th: number): [number, number] => {
      const d = Math.abs((u - rho0) * k);
      const qx = d * Math.cos(s * th + offset), qy = d * Math.sin(s * th + offset);
      return [Math.round((ox + A[0]! * qx + A[1]! * qy) * 100) / 100, Math.round((oy - (A[2]! * qx + A[3]! * qy)) * 100) / 100];
    };
    const ang = (th: number) => (degrees ? (th * 180) / Math.PI : th);
    const txt = (v: number): Slot => (r() < 0.8 ? String(Number(v.toPrecision(12))) : Number(v.toPrecision(12)));
    const pts: [number, number, Slot, Slot][] = [
      [ox, oy, pick([String(rv(rho0)), '', null, String(rv(rho0))]), pick(['0', '', null])],
      [...toPx(u1, th1), txt(rv(u1)), txt(ang(th1))],
      [...toPx(u2, th2), txt(rv(u2)), pick([txt(ang(th2)), txt(ang(th2)), '', null, 'abc'])],
    ];
    const m = r();
    if (m < 0.05) pts.pop();
    else if (m < 0.1) pts[2]![2] = pts[1]![2];
    else if (m < 0.14) pts[1]![3] = pick(['abc', '', null, '2024/01/01', '[1, 2]']);
    else if (m < 0.18 && logR) pts[1]![2] = pick(['0', '-1']);
    else if (m < 0.21) { pts[2]![0] = pts[1]![0]; pts[2]![1] = pts[1]![1]; }
    else if (m < 0.24) pts[0]![2] = pick(['1e999', 'NaN', 'x', ' ', '0x10', -3]);
    else if (m < 0.27) { pts[2]![0] = 2 * pts[0]![0] - pts[1]![0]; pts[2]![1] = 2 * pts[0]![1] - pts[1]![1]; }
    const pixels: [number, number][] = pts.map((p) => [p[0], p[1]]);
    for (let q = 0; q < 6; q++) pixels.push([Math.round(r() * 800 * 4) / 4, Math.round(r() * 800 * 4) / 4]);
    pixels.push([ox - 50, oy], [ox, oy - 50], [ox + 50, oy]);
    emit(pts, degrees, clockwise, logR, circular, pixels);
  }
  g.write();
});
