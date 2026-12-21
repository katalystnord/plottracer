import { test } from 'vitest';
import path from 'node:path';
import {
  floodFill,
  pointsFromColumnRuns,
  nearestNeighbourOrder,
  orderByNearestNeighbour,
  bestInsertionIndex,
  subsample,
  type Point2D,
} from '../../../algorithms/segmentFill';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');

/** FNV-1a over 32-bit words; the Rust test computes the same to compare a large array compactly. */
function fnv(values: ArrayLike<number>): number {
  let h = 2166136261;
  for (let i = 0; i < values.length; i++) {
    h ^= values[i]! >>> 0;
    h = Math.imul(h, 16777619) >>> 0;
  }
  return h;
}

/** A mask as {count, hash of the set indices}. */
function maskSummary(mask: Uint8Array): { count: number; hash: number } {
  const set: number[] = [];
  for (let i = 0; i < mask.length; i++) if (mask[i]) set.push(i);
  return { count: set.length, hash: fnv(set) };
}

const toHex = (data: ArrayLike<number>) => Array.from(data, (v) => v.toString(16).padStart(2, '0')).join('');

/** A small synthetic RGBA image: a few palette colors in rectangles and lines, with per-pixel noise. */
function synthImage(r: () => number, w: number, h: number): Uint8ClampedArray {
  const ri = (n: number) => Math.floor(r() * n);
  const palette = Array.from({ length: 2 + ri(4) }, () => [ri(256), ri(256), ri(256)]);
  const px = new Array<number>(w * h).fill(0);
  for (let k = 0; k < 3 + ri(8); k++) {
    const c = ri(palette.length);
    if (r() < 0.5) {
      const x0 = ri(w), y0 = ri(h), x1 = x0 + ri(w), y1 = y0 + ri(h);
      for (let y = y0; y < Math.min(h, y1); y++) for (let x = x0; x < Math.min(w, x1); x++) px[y * w + x] = c;
    } else {
      const steps = w + h;
      const ax = ri(w), ay = ri(h), bx = ri(w), by = ri(h);
      for (let s = 0; s <= steps; s++) {
        const x = Math.round(ax + ((bx - ax) * s) / steps), y = Math.round(ay + ((by - ay) * s) / steps);
        px[y * w + x] = c;
      }
    }
  }
  const noise = r() < 0.5 ? 0 : ri(20);
  const out = new Uint8ClampedArray(w * h * 4);
  for (let i = 0; i < w * h; i++) {
    const p = palette[px[i]!]!;
    for (let c = 0; c < 3; c++) out[i * 4 + c] = p[c]! + (noise ? ri(2 * noise + 1) - noise : 0);
    out[i * 4 + 3] = 255;
  }
  return out;
}

test('golden: algorithms/segment_fill', () => {
  const g = new Golden('segment_fill');
  const r = rng(11);
  const ri = (n: number) => Math.floor(r() * n);

  const files = [
    'samples/xy-stress-strain.png',
    'samples/xy-dashed-release.png',
    'samples/xy-multiseries-modulus.png',
    'samples/bar-hatched-extraction-yield.png',
    'engine/__tests__/fixtures/errorbars/sns-bar-sd.png',
  ];
  for (const f of files) {
    const img = readPng(path.join(ROOT, f));
    g.add('readPng', { png: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
  }

  // Synthetic images, small enough to carry their pixels.
  const thresholds = [0, 5, 10, 30, 80, 500, NaN, -1, Infinity, 12.5];
  for (let i = 0; i < 160; i++) {
    const w = 1 + ri(36), h = 1 + ri(36);
    const data = synthImage(r, w, h);
    const sx = ri(w), sy = ri(h);
    const threshold = thresholds[ri(thresholds.length)]!;
    const bounds =
      r() < 0.4
        ? { x0: (r() - 0.2) * w, y0: (r() - 0.2) * h, x1: r() * 1.3 * w, y1: r() * 1.3 * h }
        : undefined;
    const gap = [1, 0, 2, 0.5, -1, NaN, 5][ri(7)]!;
    g.add('floodFill', { pixels: toHex(data), width: w, height: h, seedX: sx, seedY: sy, threshold, bounds, gap }, () => {
      const res = floodFill(data, w, h, sx, sy, threshold, bounds);
      const points = pointsFromColumnRuns(res.mask, w, h, gap);
      return { filled: res.filled, mask: maskSummary(res.mask), points, order: nearestNeighbourOrder(points) };
    });
  }

  // The repository's own figures: a click on a curve, on a bar, on the paper (which hits the fill cap).
  for (const f of files) {
    const img = readPng(path.join(ROOT, f));
    const seeds: [number, number][] = [[5, 5]];
    // Seeds on dark or colored pixels, where a user would click a curve.
    for (let tries = 0; seeds.length < 5 && tries < 100000; tries++) {
      const x = ri(img.width), y = ri(img.height);
      const k = (y * img.width + x) * 4;
      if (img.data[k]! + img.data[k + 1]! + img.data[k + 2]! < 600) seeds.push([x, y]);
    }
    seeds.forEach(([sx, sy], n) => {
      const threshold = [10, 40, 120, 25, 60][n]!;
      const bounds =
        n === 2 ? { x0: sx - 150.5, y0: sy - 90, x1: sx + 200, y1: sy + 120.25 } : undefined;
      g.add('floodFill', { png: f, seedX: sx, seedY: sy, threshold, bounds, gap: 1 }, () => {
        const res = floodFill(img.data, img.width, img.height, sx, sy, threshold, bounds);
        const points = pointsFromColumnRuns(res.mask, img.width, img.height, 1);
        const order = points.length <= 4000 ? nearestNeighbourOrder(points) : null;
        return { filled: res.filled, mask: maskSummary(res.mask), points: { n: points.length, hash: fnv(points.flatMap((p) => [p.x, p.y])) }, order: order && { n: order.length, hash: fnv(order) } };
      });
    });
  }

  // pointsFromColumnRuns on masks with holes and branches.
  for (let i = 0; i < 120; i++) {
    const w = 1 + ri(20), h = 1 + ri(30);
    const density = r();
    const mask = new Uint8Array(w * h).map(() => (r() < density ? 1 : 0));
    const gap = [1, 0, 2, 0.5, -1, NaN, 5, Infinity][ri(8)]!;
    g.add('pointsFromColumnRuns', { mask: Array.from(mask).join(''), width: w, height: h, gap }, () =>
      pointsFromColumnRuns(mask, w, h, gap));
  }
  // The default gap.
  {
    const mask = Uint8Array.from([1, 0, 1, 0, 0, 1, 1, 1, 0, 0, 0, 1]);
    g.add('pointsFromColumnRuns', { mask: Array.from(mask).join(''), width: 1, height: 12, gap: '__undefined__' }, () =>
      pointsFromColumnRuns(mask, 1, 12));
  }

  // Ordering, with ties (integer grid) and non-finite coordinates.
  const special = [NaN, Infinity, -Infinity];
  const coord = (grid: boolean) => (r() < 0.04 ? special[ri(3)]! : grid ? ri(8) : (r() - 0.5) * 100);
  for (let i = 0; i < 200; i++) {
    const n = ri(25);
    const grid = r() < 0.5;
    const pts: Point2D[] = Array.from({ length: n }, () => ({ x: coord(grid), y: coord(grid) }));
    g.add('nearestNeighbourOrder', [pts], () => nearestNeighbourOrder(pts));
    g.add('orderByNearestNeighbour', [pts], () => orderByNearestNeighbour(pts));
    const q = { x: coord(grid), y: coord(grid) };
    g.add('bestInsertionIndex', [pts, q], () => bestInsertionIndex(pts, q));
  }
  // bestInsertionIndex: the unit tests' cases.
  const P = (x: number, y: number) => ({ x, y });
  for (const [series, q] of [
    [[], P(3, 3)],
    [[P(0, 0)], P(5, 5)],
    [[P(0, 0), P(1, 0), P(2, 0)], P(3, 0)],
    [[P(0, 0), P(2, 0), P(4, 0)], P(1, 0)],
    [[P(0, 0), P(2, 0), P(4, 0)], P(3, 0)],
    [[P(1, 0), P(2, 0), P(3, 0)], P(0, 0)],
    [[P(0, 0), P(1, 0), P(2, 0), P(3, 0), P(4, 0)], P(2, 0)],
    [[P(0, 0), P(2, 4), P(4, 0)], P(3, 2)],
  ] as [Point2D[], Point2D][]) {
    g.add('bestInsertionIndex', [series, q], () => bestInsertionIndex(series, q));
  }

  // subsample: points carry their index in x, so the output names which ones were kept.
  for (let i = 0; i < 120; i++) {
    const n = ri(60);
    const pts = Array.from({ length: n }, (_, k) => ({ x: k, y: r() }));
    const max = ri(70);
    g.add('subsample', [pts, max], () => subsample(pts, max));
  }

  g.write();
});
