import { test } from 'vitest';
import { extentReaders, sameCategoryExtent, SAME_CATEGORY_OVERLAP } from '../../../algorithms/categoryExtent';
import type { Blob } from '../../../algorithms/blobDetect';
import { Golden, rng } from './_golden';

const blob = (minX: number, minY: number, maxX: number, maxY: number): Blob => ({
  centroid: { x: (minX + maxX) / 2, y: (minY + maxY) / 2 },
  area: 1,
  diameter: 1,
  bbox: { minX, minY, maxX, maxY },
});

test('golden: algorithms/category_extent', () => {
  const g = new Golden('category_extent');
  const r = rng(41);
  const ri = (n: number) => Math.floor(r() * n);
  g.add('SAME_CATEGORY_OVERLAP', [], () => SAME_CATEGORY_OVERLAP);
  const special = [NaN, Infinity, -Infinity];
  const v = () => (r() < 0.03 ? special[ri(3)]! : r() < 0.5 ? ri(40) : r() * 40);
  for (let i = 0; i < 600; i++) {
    const x0 = v(), y0 = v();
    const a = blob(x0, y0, x0 + v(), y0 + v());
    // Often a near copy of `a`, so the 0.9 boundary is exercised from both sides.
    const b =
      r() < 0.6
        ? blob(a.bbox.minX + ri(5) - 2, a.bbox.minY + ri(5) - 2, a.bbox.maxX + ri(5) - 2, a.bbox.maxY + ri(5) - 2)
        : blob(v(), v(), v() + 20, v() + 20);
    for (const axis of ['x', 'y'] as const) {
      g.add('sameCategoryExtent', [a.bbox, b.bbox, axis], () => sameCategoryExtent(a, b, axis));
      const e = extentReaders(axis);
      g.add('extentReaders', [a.bbox, axis], () => [e.valueLo(a), e.valueHi(a), e.catLo(a), e.catHi(a)]);
    }
  }
  // Exactly at the threshold: 9 of 10 shared.
  g.add('sameCategoryExtent', [blob(0, 0, 10, 5).bbox, blob(1, 9, 11, 20).bbox, 'x'], () =>
    sameCategoryExtent(blob(0, 0, 10, 5), blob(1, 9, 11, 20), 'x'));
  g.write();
});
