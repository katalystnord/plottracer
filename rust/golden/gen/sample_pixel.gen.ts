import { test } from 'vitest';
import path from 'node:path';
import { sampleInkRgb, samplePixelRgb, type PixelSource } from '../../../algorithms/samplePixel';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnv(bytes: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) h = Math.imul(h ^ bytes[i]!, 0x01000193) >>> 0;
  return h >>> 0;
}

const ROOT = path.resolve(__dirname, '../../..');
const FIXTURES = ['samples/contour-potential-energy.png', 'samples/xy-multiseries-modulus.png', 'samples/heatmap-weld-temperature.png'];

/** Paper with a few anti-aliased strokes and a frame, the shape the pipette is for. */
function figure(r: () => number): { data: number[]; width: number; height: number } {
  const width = 8 + Math.floor(r() * 30), height = 8 + Math.floor(r() * 30);
  const paper = r() < 0.7 ? 255 : Math.floor(r() * 256);
  const data = new Array(width * height * 4).fill(paper);
  for (let k = 3; k < data.length; k += 4) data[k] = 255;
  const strokes = Math.floor(r() * 4);
  for (let s = 0; s < strokes; s++) {
    const vertical = r() < 0.5;
    const at = Math.floor(r() * (vertical ? width : height));
    const ink = [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)];
    const thick = 1 + Math.floor(r() * 4);
    for (let i = 0; i < (vertical ? height : width); i++) {
      for (let t = -1; t <= thick; t++) {
        const x = vertical ? at + t : i, y = vertical ? i : at + t;
        if (x < 0 || y < 0 || x >= width || y >= height) continue;
        const o = (y * width + x) * 4;
        const edge = t === -1 || t === thick;
        for (let c = 0; c < 3; c++) data[o + c] = edge ? Math.round((ink[c]! + paper) / 2) : ink[c]!;
      }
    }
  }
  if (r() < 0.2) for (let i = 0; i < data.length; i += 4) if (r() < 0.2) for (let c = 0; c < 3; c++) data[i + c] = Math.floor(r() * 256);
  return { data, width, height };
}

test('golden: algorithms/sample_pixel', () => {
  const g = new Golden('sample_pixel');
  const r = rng(12);
  for (const f of FIXTURES) {
    const img = readPng(path.join(ROOT, f));
    g.add('png', { path: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
  }
  const coord = (n: number) => {
    const u = r();
    if (u < 0.05) return NaN;
    if (u < 0.15) return [-3, -0.5, 0.5, 2.5, -2.5, n - 0.5, n + 4, 0.49999999999999994][Math.floor(r() * 8)]!;
    return r() * n;
  };
  for (let i = 0; i < 160; i++) {
    const fig = figure(r);
    const src: PixelSource = { data: new Uint8ClampedArray(fig.data), width: fig.width, height: fig.height };
    const x = coord(fig.width), y = coord(fig.height);
    const radius = r() < 0.7 ? 3 : [0, 1, 2, 5, -1][Math.floor(r() * 5)]!;
    g.add('both', { image: fig, x, y, radius }, () => ({ pixel: samplePixelRgb(src, x, y), ink: sampleInkRgb(src, x, y, radius) }));
  }
  // The unit test's figure: a 3 px anti-aliased black line down x = 10.
  {
    const w = 21, h = 21;
    const data = new Array(w * h * 4).fill(255);
    for (let y = 0; y < h; y++) for (const [x, v] of [[9, 179], [10, 0], [11, 179]] as const) {
      const o = (y * w + x) * 4;
      data[o] = data[o + 1] = data[o + 2] = v;
    }
    const src = { data: new Uint8ClampedArray(data), width: w, height: h };
    for (const [x, y] of [[9, 10], [12, 10], [10, 10], [0, 0], [20, 20]] as const) {
      g.add('both', { image: { data, width: w, height: h }, x, y, radius: 3 }, () => ({ pixel: samplePixelRgb(src, x, y), ink: sampleInkRgb(src, x, y) }));
    }
  }
  for (const f of FIXTURES) {
    const img = readPng(path.join(ROOT, f));
    for (let i = 0; i < 40; i++) {
      const x = r() * img.width, y = r() * img.height;
      g.add('bothImage', { path: f, x, y, radius: 3 }, () => ({ pixel: samplePixelRgb(img, x, y), ink: sampleInkRgb(img, x, y) }));
    }
  }
  g.write();
});
