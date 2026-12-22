import { test } from 'vitest';
import {
  gaussianKernel, gaussian, greyFilter, greyClosing, greyOpening, distanceTransform, dilateCross, label, skeletonize, type Plane,
} from '../../../algorithms/findLines/raster';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

/** FNV-1a over integers, each as four little-endian bytes. */
function fnvInts(v: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < v.length; i++) {
    const x = v[i]! | 0;
    for (let k = 0; k < 4; k++) h = Math.imul(h ^ ((x >>> (8 * k)) & 255), 0x01000193) >>> 0;
  }
  return h;
}
/** A float plane: whole when small, else its sum and every 97th value. */
function plane(v: Float64Array): unknown {
  if (v.length <= 600) return Array.from(v);
  let s = 0;
  for (const x of v) s += x;
  const every: number[] = [];
  for (let i = 0; i < v.length; i += 97) every.push(v[i]!);
  return { n: v.length, sum: s, every };
}

/** A crop of a figure: its pixels' luminance, and a mask of the dark ones. Recorded as the crop, not the pixels. */
export function crop(path: string, x0: number, y0: number, w: number, h: number) {
  const img = readPng(path);
  const lum = new Float64Array(w * h), dark = new Uint8Array(w * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const o = ((y0 + y) * img.width + x0 + x) * 4;
    const l = (img.data[o]! + img.data[o + 1]! + img.data[o + 2]!) / 3;
    lum[y * w + x] = l;
    dark[y * w + x] = l < 160 ? 1 : 0;
  }
  return { lum, dark };
}

test('golden: algorithms/find_lines/raster', () => {
  const g = new Golden('raster');
  const r = rng(3);
  for (const s of [0.3, 0.7, 1, 1.5, 2.2, 3]) for (const o of [0, 1, 2] as const) g.add('gaussianKernel', [s, o], () => gaussianKernel(s, o));
  // small random planes and masks, whole
  for (let i = 0; i < 60; i++) {
    const w = 1 + Math.floor(r() * 24), h = 1 + Math.floor(r() * 20);
    const data = new Float64Array(w * h).map(() => (r() < 0.3 ? 0 : r() * 255));
    const mask = new Uint8Array(w * h).map(() => (r() < 0.45 ? 1 : 0));
    const p: Plane = { data, width: w, height: h };
    const sigma = [0.7, 1, 2][i % 3]!, oy = (i % 3) as 0 | 1 | 2, ox = ((i >> 1) % 3) as 0 | 1 | 2;
    g.add('gaussian', [Array.from(data), w, h, sigma, oy, ox], () => plane(gaussian(p, sigma, oy, ox)));
    const size = [1, 2, 3, 9][i % 4]!;
    g.add('greyFilter', [Array.from(data), w, h, size, i % 2 === 0], () => plane(greyFilter(p, size, i % 2 === 0)));
    g.add('greyClosing', [Array.from(data), w, h, size], () => plane(greyClosing(p, size)));
    g.add('greyOpening', [Array.from(data), w, h, size], () => plane(greyOpening(p, size)));
    g.add('distanceTransform', [Array.from(mask), w, h], () => plane(distanceTransform(mask, w, h)));
    g.add('dilateCross', [Array.from(mask), w, h, i % 4], () => Array.from(dilateCross(mask, w, h, i % 4)));
    g.add('label', [Array.from(mask), w, h, i % 2 === 1], () => {
      const L = label(mask, w, h, i % 2 === 1);
      return { labels: Array.from(L.labels), count: L.count };
    });
    g.add('skeletonize', [Array.from(mask), w, h], () => Array.from(skeletonize(mask, w, h)));
  }
  // crops of the repository's figures
  const crops: [string, number, number, number, number][] = [
    ['samples/contour-potential-energy.png', 80, 40, 220, 160],
    ['samples/xy-multiseries-modulus.png', 60, 30, 300, 200],
    ['samples/xy-dashed-release.png', 50, 20, 260, 180],
    ['algorithms/__tests__/fixtures/findLines/k-cross-0.png', 0, 0, 200, 150],
  ];
  for (const [path, x0, y0, w, h] of crops) {
    const { lum, dark } = crop(path, x0, y0, w, h);
    const p: Plane = { data: lum, width: w, height: h };
    const c = [path, x0, y0, w, h];
    g.add('crop.gaussian', [c, 0.7, 1, 1], () => plane(gaussian(p, 0.7, 1, 1)));
    g.add('crop.gaussian', [c, 0.7, 2, 0], () => plane(gaussian(p, 0.7, 2, 0)));
    g.add('crop.greyClosing', [c, 9], () => plane(greyClosing(p, 9)));
    g.add('crop.greyOpening', [c, 9], () => plane(greyOpening(p, 9)));
    g.add('crop.distanceTransform', [c], () => plane(distanceTransform(dark, w, h)));
    g.add('crop.dilateCross', [c, 2], () => fnvInts(dilateCross(dark, w, h, 2)));
    g.add('crop.label', [c, true], () => { const L = label(dark, w, h, true); return { fnv: fnvInts(L.labels), count: L.count }; });
    g.add('crop.label', [c, false], () => { const L = label(dark, w, h, false); return { fnv: fnvInts(L.labels), count: L.count }; });
    g.add('crop.skeletonize', [c], () => fnvInts(skeletonize(dark, w, h)));
  }
  g.write();
});
