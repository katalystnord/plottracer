import { test } from 'vitest';
import path from 'node:path';
import { deskewBand, findBandAngle } from '../../../engine/ocrDeskew';
import { cropImage } from '../../../engine/imageEdit';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');
const toHex = (data: ArrayLike<number>) => Array.from(data, (v) => v.toString(16).padStart(2, '0')).join('');
function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}
const pix = (data: ArrayLike<number>) => (data.length <= 4096 ? { hex: toHex(data) } : { hash: fnv(data), len: data.length });
const PROBES: [number, number][] = [[0, 0], [10, 10], [3.5, 7.25], [60, 40], [-5, 100]];

test('golden: engine/ocrDeskew', async () => {
  const g = new Golden('engine_ocr_deskew');
  const r = rng(45);
  const ri = (n: number) => Math.floor(r() * n);
  // findBandAngle against readers defined by a table of scores per whole degree (-180..180): peaked, flat, blank,
  // negative, NaN in places; and the coarse and fine steps the tests use plus odd ones.
  for (let c = 0; c < 150; c++) {
    const kind = r();
    const peak = Math.round((r() - 0.5) * 200), width = 5 + r() * 30, top = 20 + r() * 80;
    const table = Array.from({ length: 361 }, (_, i) => {
      const deg = i - 180;
      if (kind < 0.1) return 0;
      if (kind < 0.15) return -1;
      if (kind < 0.2) return 42;
      if (kind < 0.23 && deg % 30 === 0) return NaN;
      return Math.max(0, top * Math.exp(-((deg - peak) ** 2) / (2 * width * width)) + (r() < 0.3 ? r() * 5 : 0));
    });
    const steps: [number, number][] = [[15, 5], [15, 5], [10, 2], [30, 10], [7.5, 2.5], [45, 15]];
    const [coarse, fine] = steps[ri(steps.length)]!;
    g.add('findBandAngle', [table, coarse, fine], async () => null);
    const out = await findBandAngle(async (rad) => table[Math.round((rad * 180) / Math.PI) + 180]!, coarse, fine);
    g.cases[g.cases.length - 1]!.output = JSON.parse(JSON.stringify(out, (_, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v)));
  }
  // deskewBand on seeded bands (small, with recorded pixels) and on crops of real figures (hashed).
  for (let c = 0; c < 60; c++) {
    const w = 1 + ri(24), h = 1 + ri(12);
    const d = new Uint8ClampedArray(w * h * 4);
    for (let i = 0; i < d.length; i++) d[i] = r() < 0.7 ? 255 : ri(256);
    const rad = [0, Math.PI / 4, -Math.PI / 4, Math.PI / 2, -Math.PI / 2, Math.PI / 6, (r() - 0.5) * Math.PI][ri(7)]!;
    g.add('deskewBand', [{ w, h, hex: toHex(d) }, rad], () => {
      const b = deskewBand(d, w, h, rad);
      return { width: b.width, height: b.height, data: pix(b.data), toSource: PROBES.map(([x, y]) => b.toSource(x, y)) };
    });
  }
  for (const [file, rect] of [
    ['samples/candlestick-trading-week.png', { x: 60, y: 600, width: 800, height: 90 }],
    ['samples/bar-tensile-strength.png', { x: 100, y: 660, width: 700, height: 40 }],
    ['engine/__tests__/fixtures/ocr/band-ticks-18-30.png', { x: 0, y: 0, width: 4000, height: 4000 }],
  ] as const) {
    const img = readPng(path.join(ROOT, file));
    const crop = cropImage(img.data, img.width, img.height, rect)!;
    for (const deg of [-45, 0, 30, 90]) {
      const rad = (deg * Math.PI) / 180;
      g.add('deskewBand', [{ file, rect }, rad], () => {
        const b = deskewBand(crop.data, crop.width, crop.height, rad);
        return { width: b.width, height: b.height, data: pix(b.data), toSource: PROBES.map(([x, y]) => b.toSource(x, y)) };
      });
    }
  }
  g.write();
});
