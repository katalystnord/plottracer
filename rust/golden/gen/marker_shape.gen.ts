import { test } from 'vitest';
import { markerShape, markerDistance, SAME_MARKER } from '../../../algorithms/markerShape';
import { Golden, rng } from './_golden';

/** Marker pixels from a spec, rebuilt identically in the Rust test: shapes unioned in order, first occurrence kept. */
type ShapeSpec =
  | { k: 'disc' | 'square' | 'ring' | 'plus' | 'cross' | 'tri'; r: number; cx: number; cy: number }
  | { k: 'area'; x0: number; y0: number; x1: number; y1: number }
  | { k: 'frame' }
  | { k: 'raw'; pix: number[] };
function shapePixels(s: ShapeSpec, W: number): number[] {
  const p: number[] = [];
  if (s.k === 'raw') return s.pix;
  if (s.k === 'area') { for (let y = s.y0; y < s.y1; y++) for (let x = s.x0; x < s.x1; x++) p.push(y * W + x); return p; }
  if (s.k === 'frame') {
    for (let x = 50; x < 1150; x++) p.push(50 * W + x, 750 * W + x);
    for (let y = 50; y <= 750; y++) p.push(y * W + 50, y * W + 1149);
    return p;
  }
  const R = Math.ceil(s.r);
  for (let y = -R; y <= R; y++) {
    for (let x = -R; x <= R; x++) {
      const d2 = x * x + y * y;
      const inS =
        s.k === 'disc' ? d2 <= s.r * s.r
        : s.k === 'square' ? Math.max(Math.abs(x), Math.abs(y)) <= s.r
        : s.k === 'ring' ? d2 <= s.r * s.r && d2 > (s.r - 1.5) * (s.r - 1.5)
        : s.k === 'plus' ? x === 0 || y === 0
        : s.k === 'cross' ? Math.abs(x) === Math.abs(y)
        : Math.abs(x) * 2 <= y + R;
      if (inS) p.push((y + s.cy) * W + x + s.cx);
    }
  }
  return p;
}
function pixelsOf(specs: ShapeSpec[], W: number): number[] {
  return [...new Set(specs.flatMap((s) => shapePixels(s, W)))];
}

test('golden: algorithms/marker_shape', () => {
  const g = new Golden('marker_shape');
  const r = rng(15);
  g.add('SAME_MARKER', [], () => SAME_MARKER);
  const kinds = ['disc', 'square', 'ring', 'plus', 'cross', 'tri'] as const;
  const one = (): ShapeSpec => ({ k: kinds[Math.floor(r() * kinds.length)]!, r: 1 + Math.round(r() * 16) / 2, cx: 40 + Math.floor(r() * 20), cy: 40 + Math.floor(r() * 20) });
  const specsList: { specs: ShapeSpec[]; w: number }[] = [
    { specs: [], w: 100 },
    { specs: [{ k: 'raw', pix: [5, 6, 7] }], w: 100 },
    { specs: [{ k: 'raw', pix: [5, 6, 7, 8] }], w: 100 },
    { specs: [{ k: 'raw', pix: [5, 5, 5, 5] }], w: 100 },
    { specs: [{ k: 'raw', pix: [0, 1, 100, 101] }], w: 100 },
    { specs: [{ k: 'raw', pix: [3, 9, 15, 21, 27] }], w: 3 },
  ];
  for (let i = 0; i < 160; i++) {
    const w = r() < 0.8 ? 120 : 61 + Math.floor(r() * 40);
    const specs: ShapeSpec[] = [one()];
    if (r() < 0.3) specs.push(one());
    if (r() < 0.15) specs.push({ k: 'raw', pix: Array.from({ length: Math.floor(r() * 12) }, () => Math.floor(r() * w * 100)) });
    specsList.push({ specs, w });
  }
  const shapes = specsList.map(({ specs, w }) => {
    const pix = pixelsOf(specs, w);
    g.add('markerShape', [specs, w], () => markerShape(pix, w));
    return markerShape(pix, w);
  }).filter((s) => s !== null);
  for (let i = 0; i < 300; i++) {
    const a = shapes[Math.floor(r() * shapes.length)]!, b = shapes[Math.floor(r() * shapes.length)]!;
    g.add('markerDistance', [a, b], () => markerDistance(a, b));
  }
  g.write();
});
