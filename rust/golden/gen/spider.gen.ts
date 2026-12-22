import { test } from 'vitest';
import { Calibration } from '../../../core/calibration';
import { SpiderAxes } from '../../../core/axes/spider';
import { Golden, rng } from './_golden';

type Slot = number | string | null | undefined;
const slot = (v: Slot): unknown => (typeof v === 'number' ? { n: v } : v === undefined ? null : v);

test('golden: model/axes/spider', () => {
  const g = new Golden('spider');
  const r = rng(1313);
  const int = (n: number) => Math.floor(r() * n);
  const pick = <T,>(xs: T[]): T => xs[int(xs.length)]!;
  const names: Slot[] = ['Cost index', 'Water-vapour barrier', '', null, undefined, 7, ' padded ', 'Strength'];

  for (let c = 0; c < 450; c++) {
    const log = r() < 0.25;
    const dim = r() < 0.8 ? 3 : 2;
    const nSpokes = pick([0, 1, 3, 4, 5, 6, 8]);
    const ox = Math.round(200 + r() * 400), oy = Math.round(200 + r() * 400);
    const even = r() < 0.6;
    const start = r() * 2 * Math.PI;
    const pts: [number, number, Slot, Slot, Slot][] = [[ox, oy, '', '', pick(['', null])]];
    for (let k = 0; k < nSpokes; k++) {
      const ang = even ? start + (k * 2 * Math.PI) / nSpokes : r() * 2 * Math.PI;
      const len = 30 + r() * 300;
      const centre = log ? pick(['1', '0.1', 1]) : pick(['0', '0', 0, '10', '-5']);
      const known = log ? pick(['10', '100', '1000']) : pick(['100', '5', 50, '1e3', '2.5']);
      pts.push([Math.round((ox + len * Math.cos(ang)) * 4) / 4, Math.round((oy - len * Math.sin(ang)) * 4) / 4, known, centre, pick(names)]);
    }
    const m = r();
    if (pts.length > 1) {
      const k = 1 + int(pts.length - 1);
      if (m < 0.05) { pts[k]![0] = ox; pts[k]![1] = oy; }
      else if (m < 0.1) pts[k]![2] = pts[k]![3];
      else if (m < 0.15) pts[k]![2] = pick(['abc', '', null, '2024/01/01', '12:30', '[1, 2]', 'Infinity']);
      else if (m < 0.2 && log) pts[k]![3] = pick(['0', '-1']);
    }
    const pixels: [number, number][] = pts.map((p) => [p[0], p[1]]);
    for (let k = 0; k < 6; k++) pixels.push([Math.round(r() * 800), Math.round(r() * 800)]);
    pixels.push([2 * ox - (pts[1]?.[0] ?? ox), 2 * oy - (pts[1]?.[1] ?? oy)]);
    const probes: [number, number][] = [];
    for (let k = 0; k <= nSpokes; k++) probes.push([k, pick([0, 1, 10, 55, -3, 0.5, 1000])]);
    probes.push([-1, 5]);

    const cal = new Calibration(dim);
    for (const [px, py, dx, dy, dz] of pts) cal.addPoint(px, py, dx as string, dy as string, dz as string);
    const input = { dim, log, points: pts.map(([px, py, dx, dy, dz]) => [px, py, slot(dx), slot(dy), slot(dz)]), pixels, probes };
    g.add('spider', input, () => {
      const a = new SpiderAxes();
      const required = a.numCalibrationPointsRequired();
      const ok = a.calibrate(cal, log);
      const out = {
        required,
        ok,
        isCalibrated: a.isCalibrated(),
        isLog: a.isLog(),
        origin: a.getOrigin(),
        spokes: a.getSpokes().map((s) => ({ ...s })),
        count: a.getSpokeCount(),
        requiredAfter: a.numCalibrationPointsRequired(),
        labels: Array.from({ length: nSpokes + 1 }, (_, k) => a.getSpokeLabel(k)),
        projections: pixels.map(([x, y]) => Array.from({ length: nSpokes + 1 }, (_, k) => a.projectOnSpoke(k, x, y))),
        nearest: pixels.map(([x, y]) => a.nearestSpoke(x, y)),
        readings: pixels.map(([x, y]) => a.pixelToData(x, y)),
        inverse: probes.map(([k, v]) => a.dataToPixel(k, v)),
        renamed: [a.setSpokeName(0, 'Renamed'), a.setSpokeName(nSpokes, 'Out')],
        labelsAfter: Array.from({ length: nSpokes + 1 }, (_, k) => a.getSpokeLabel(k)),
      };
      return out;
    });
  }
  g.write();
});
