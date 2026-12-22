import { test } from 'vitest';
import path from 'node:path';
import { axisQuarterTurn, axisRunsAlong, cropForOcr, labelRegionsInBand, normalizeOcrText, upscaleBy, upscaleForOcr, type QuarterTurn } from '../../../engine/ocrRegion';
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
const crop = (c: { data: ArrayLike<number>; width: number; height: number } | null) => (c ? { width: c.width, height: c.height, data: pix(c.data) } : null);

test('golden: engine/ocrRegion', () => {
  const g = new Golden('engine_ocr_region');
  const r = rng(30);
  const ri = (n: number) => Math.floor(r() * n);
  for (let c = 0; c < 80; c++) {
    const w = 1 + ri(20), h = 1 + ri(20);
    const d = new Uint8ClampedArray(w * h * 4);
    for (let i = 0; i < d.length; i++) d[i] = ri(256);
    const src = { w, h, hex: toHex(d) };
    const rect = { x: ri(w + 6) - 3, y: ri(h + 6) - 3, width: ri(w + 6) - 3, height: ri(h + 6) - 3 };
    const turns = ri(4) as QuarterTurn;
    g.add('cropForOcr', [src, rect, turns], () => crop(cropForOcr(d, w, h, rect, turns)));
    const c2 = { data: d, width: w, height: h };
    const min = r() < 0.5 ? undefined : 1 + ri(60);
    g.add('upscaleForOcr', [src, min], () => crop(upscaleForOcr(c2, min)));
    const f = ri(7);
    g.add('upscaleBy', [src, f], () => crop(upscaleBy(c2, f)));
  }
  for (const [file, rect] of [['engine/__tests__/fixtures/ocr/label-flax.png', null], ['samples/bar-tensile-strength.png', { x: 120, y: 665, width: 120, height: 22 }]] as const) {
    const img = readPng(path.join(ROOT, file));
    const rc = rect ?? { x: 0, y: 0, width: img.width, height: img.height };
    for (const turns of [0, 1, 3] as QuarterTurn[]) {
      g.add('cropForOcr', [{ file }, rc, turns], () => crop(cropForOcr(img.data, img.width, img.height, rc, turns)));
    }
    const c0 = cropForOcr(img.data, img.width, img.height, rc, 0)!;
    g.add('upscaleForOcr', [{ file, rect: rc }, undefined], () => crop(upscaleForOcr(c0)));
  }
  const strs = ['', ' ', 'Kenaf', '  Kenaf\n', 'Sea\nisland', 'a\t\tb', '\u00a0x\u2003y\ufeff', 'line1\r\nline2 ', '\u0085x', ' \u2028 z \u3000'];
  for (const s of strs) g.add('normalizeOcrText', [s], () => normalizeOcrText(s));
  for (let c = 0; c < 80; c++) {
    const n = r() < 0.1 ? ri(6) : 4;
    const rows = Array.from({ length: n }, () => (r() < 0.05 ? [] : Array.from({ length: 1 + ri(6) }, () => Math.round(r() * 100))));
    if (r() < 0.2 && n === 4) rows[1] = [...rows[0]!];
    g.add('axisQuarterTurn', [rows], () => axisQuarterTurn(rows));
  }
  for (let c = 0; c < 120; c++) {
    const along = r() < 0.6 ? 'x' : 'y';
    const n = ri(7);
    const pitch = 10 + r() * 60, start = r() * 100;
    let dividers = Array.from({ length: n }, (_, i) => (along === 'x' ? { x: start + i * pitch + (r() < 0.2 ? r() : 0), y: 300 } : { x: 300, y: start + i * pitch }));
    if (r() < 0.25) dividers = dividers.reverse();
    const band = { x: r() * 200 - 20, y: r() * 200 - 20, width: r() * 400, height: r() * 400 };
    g.add('labelRegionsInBand', [band, dividers, along], () => labelRegionsInBand(band, dividers, along));
    const a = { x: r() * 100, y: r() * 100 }, b = r() < 0.1 ? { x: a.x + 5, y: a.y + 5 } : { x: r() * 100, y: r() * 100 };
    g.add('axisRunsAlong', [a, b], () => axisRunsAlong(a, b));
  }
  g.write();
});
