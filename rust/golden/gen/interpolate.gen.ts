import { test } from 'vitest';
import { interpolateCurveOrdered } from '../../../algorithms/interpolate';
import type { Point2D } from '../../../algorithms/segmentFill';
import { Golden, rng } from './_golden';

test('golden: algorithms/interpolate', () => {
  const g = new Golden('interpolate');
  const r = rng(31);
  const ri = (n: number) => Math.floor(r() * n);
  const spacings = [undefined, 4, 1, 2, 25, 0, -3, NaN, 0.7, Infinity];
  for (let i = 0; i < 400; i++) {
    const n = ri(8);
    const grid = r() < 0.3;
    const anchors: Point2D[] = [];
    for (let k = 0; k < n; k++) {
      const u = r();
      if (u < 0.03) anchors.push({ x: NaN, y: 5 });
      else if (u < 0.1 && anchors.length) anchors.push({ ...anchors[anchors.length - 1]! }); // a repeated anchor
      else anchors.push(grid ? { x: ri(20) * 10, y: ri(20) * 10 } : { x: r() * 300, y: r() * 300 });
    }
    const spacing = spacings[ri(spacings.length)];
    g.add('interpolateCurveOrdered', { anchors, spacing }, () => interpolateCurveOrdered(anchors, spacing));
  }
  // The unit tests' shapes: a doubling-back curve, collinear anchors.
  const arch = [{ x: 0, y: 0 }, { x: 50, y: 80 }, { x: 100, y: 0 }, { x: 60, y: -40 }, { x: 0, y: -20 }];
  for (const s of [1, 4, 25]) g.add('interpolateCurveOrdered', { anchors: arch, spacing: s }, () => interpolateCurveOrdered(arch, s));
  // The per-segment cap of 100,000 samples, summarized.
  const far = [{ x: 0, y: 0 }, { x: 300, y: 400 }];
  g.add('interpolateCap', { anchors: far, spacing: 0.001 }, () => {
    const out = interpolateCurveOrdered(far, 0.001);
    return { n: out.length, head: out.slice(0, 3), tail: out.slice(-3) };
  });
  g.write();
});
