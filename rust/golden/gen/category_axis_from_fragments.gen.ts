import { test } from 'vitest';
import path from 'node:path';
import {
  measureCategoryAxisFromFragments,
  fragmentEdgeTolerancePx,
  MIN_EXTENT_RATIO,
  MIN_FRAGMENTS,
  type FragmentBox,
} from '../../../algorithms/categoryAxisFromFragments';
import { detectBlobs } from '../../../algorithms/blobDetect';
import { readPng, type DecodedImage } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');

function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}
function colorMask(img: DecodedImage, rgb: number[], tol: number): Uint8Array {
  const m = new Uint8Array(img.width * img.height);
  for (let i = 0; i < m.length; i++) {
    const dr = img.data[i * 4]! - rgb[0]!, dg = img.data[i * 4 + 1]! - rgb[1]!, db = img.data[i * 4 + 2]! - rgb[2]!;
    m[i] = dr * dr + dg * dg + db * db <= tol * tol ? 1 : 0;
  }
  return m;
}
function inkColors(img: DecodedImage, k: number): number[][] {
  const counts = new Map<number, number>();
  for (let i = 0; i < img.width * img.height; i++) {
    const r = img.data[i * 4]!, g = img.data[i * 4 + 1]!, b = img.data[i * 4 + 2]!;
    if (Math.min(r, g, b) > 225) continue;
    const key = (r << 16) | (g << 8) | b;
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0] - b[0])
    .slice(0, k)
    .map(([c]) => [(c >> 16) & 255, (c >> 8) & 255, c & 255]);
}

test('golden: algorithms/category_axis_from_fragments', () => {
  const g = new Golden('category_axis_from_fragments');
  const r = rng(101);
  const ri = (n: number) => Math.floor(r() * n);
  g.add('constants', [], () => [MIN_EXTENT_RATIO, MIN_FRAGMENTS]);

  for (const [w, h] of [[900, 700], [100, 100], [4000, 3000], [0, 10], [NaN, 5], [399, 1000], [500, 500], [300.5, 700]]) {
    g.add('fragmentEdgeTolerancePx', [w, h], () => fragmentEdgeTolerancePx(w!, h!));
  }

  const slabs = (alongX: boolean, a0: number, a1: number, start: number, count: number, pitch: number, jitter: number): FragmentBox[] =>
    Array.from({ length: count }, (_, i) => {
      const j = () => (jitter ? ri(2 * jitter + 1) - jitter : 0);
      const lo = start + i * pitch, hi = lo + 6;
      return alongX
        ? { minX: a0 + j(), maxX: a1 + j(), minY: lo, maxY: hi }
        : { minY: a0 + j(), maxY: a1 + j(), minX: lo, maxX: hi };
    });
  for (let i = 0; i < 400; i++) {
    const boxes: FragmentBox[] = [];
    const alongX = r() < 0.5;
    for (let b = 0; b < ri(5); b++) {
      const a0 = ri(500);
      boxes.push(...slabs(alongX, a0, a0 + 10 + ri(30), ri(300), 1 + ri(10), 5 + ri(10), ri(4)));
    }
    for (let k = 0; k < ri(6); k++) {
      const x = r() * 500, y = r() * 500;
      boxes.push({ minX: x, minY: y, maxX: x + r() * 40, maxY: y + r() * 40 });
    }
    const tol = [2, 0, 1, 3.5, 5, NaN][ri(6)]!;
    g.add('measureCategoryAxisFromFragments', [boxes, tol], () => measureCategoryAxisFromFragments(boxes, tol));
  }

  // Exactly at the gate: 2 distinct x extents against 6 distinct y extents is a ratio of 3.
  {
    const boxes: FragmentBox[] = Array.from({ length: 6 }, (_, i) => ({
      minX: i < 3 ? 10 : 50, maxX: i < 3 ? 30 : 70, minY: 100 + i * 10, maxY: 106 + i * 10,
    }));
    g.add('measureCategoryAxisFromFragments', [boxes, 2], () => measureCategoryAxisFromFragments(boxes, 2));
    const fewer = boxes.slice(0, 3);
    g.add('measureCategoryAxisFromFragments', [fewer, 2], () => measureCategoryAxisFromFragments(fewer, 2));
  }

  // The repository's figures: the boxes of each ink color's blobs.
  for (const f of ['samples/bar-hatched-extraction-yield.png', 'samples/bar-grouped-viability.png', 'samples/histogram-pore-size.png', 'samples/bar-stacked-cost.png']) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    const tolPx = fragmentEdgeTolerancePx(img.width, img.height);
    for (const rgb of inkColors(img, 4)) {
      const tol = 30;
      g.add('measurePng', { png: f, rgb, tol, tolPx }, () =>
        measureCategoryAxisFromFragments(detectBlobs(colorMask(img, rgb, tol), img.width, img.height, { minDiameter: 2 }).map((b) => b.bbox), tolPx));
    }
  }
  g.write();
});
