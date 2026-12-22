import { test } from 'vitest';
import path from 'node:path';
import { runSegmentFill } from '../../../engine/segmentFillRun';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

const ROOT = path.resolve(__dirname, '../../..');
const toHex = (data: ArrayLike<number>) => Array.from(data, (v) => v.toString(16).padStart(2, '0')).join('');
/** An image as a palette and one base-36 index character per pixel (synthetic figures use few colors). */
function packed(d: ArrayLike<number>, w: number, h: number): unknown {
  const pal: number[][] = [];
  const keys = new Map<number, number>();
  let idx = '';
  for (let p = 0; p < d.length; p += 4) {
    const k = ((d[p]! << 24) | (d[p + 1]! << 16) | (d[p + 2]! << 8) | d[p + 3]!) >>> 0;
    let j = keys.get(k);
    if (j === undefined) {
      j = pal.length;
      if (j >= 36) return { w, h, hex: toHex(d) };
      keys.set(k, j);
      pal.push([d[p]!, d[p + 1]!, d[p + 2]!, d[p + 3]!]);
    }
    idx += j.toString(36);
  }
  return { w, h, pal, idx };
}

/** White paper with a few strokes (lines and arcs) of a few inks, some anti-aliased. */
function synth(r: () => number, w: number, h: number): Uint8ClampedArray {
  const d = new Uint8ClampedArray(w * h * 4).fill(255);
  const inks = Array.from({ length: 1 + Math.floor(r() * 3) }, () => [Math.floor(r() * 200), Math.floor(r() * 200), Math.floor(r() * 200)]);
  const put = (x: number, y: number, c: number[], a = 1) => {
    x = Math.round(x); y = Math.round(y);
    if (x < 0 || y < 0 || x >= w || y >= h) return;
    const i = (y * w + x) * 4;
    for (let k = 0; k < 3; k++) d[i + k] = Math.round(d[i + k]! * (1 - a) + c[k]! * a);
  };
  for (let s = 0; s < 1 + Math.floor(r() * 4); s++) {
    const c = inks[Math.floor(r() * inks.length)]!;
    const kind = r();
    const n = 3 * (w + h);
    const ax = r() * w, ay = r() * h, bx = r() * w, by = r() * h, amp = r() * h * 0.4, f = r() * 4;
    const thick = 1 + Math.floor(r() * 3);
    for (let t = 0; t <= n; t++) {
      const u = t / n;
      const x = ax + (bx - ax) * u;
      const y = kind < 0.5 ? ay + (by - ay) * u : ay + amp * Math.sin(f * Math.PI * u);
      if (kind > 0.85 && Math.floor(u * 12) % 2) continue; // dashed
      for (let k = 0; k < thick; k++) put(x, y + k, c);
      if (r() < 0.2) put(x, y + thick, c, 0.4);
    }
  }
  return d;
}

test('golden: engine/segmentFillRun', () => {
  const g = new Golden('engine_segment_fill_run');
  const r = rng(26);
  const ri = (n: number) => Math.floor(r() * n);
  for (let i = 0; i < 220; i++) {
    const w = 8 + ri(50), h = 8 + ri(40);
    const img = synth(r, w, h);
    const src = packed(img, w, h);
    // Seeds: on ink (found by scanning), random, fractional, far outside the image.
    let seed: [number, number] = [r() * w, r() * h];
    if (r() < 0.6) {
      for (let k = 0; k < 200; k++) {
        const x = ri(w), y = ri(h);
        if (img[(y * w + x) * 4]! < 220) { seed = [x + (r() - 0.5) * 0.9, y]; break; }
      }
    } else if (r() < 0.3) seed = [(r() - 0.5) * 4 * w, (r() - 0.5) * 4 * h];
    const threshold = [0, 10, 40, 120, 500][ri(5)]!;
    const maxPoints = r() < 0.5 ? undefined : 1 + ri(30);
    const region = r() < 0.6 ? undefined : { x: r() * w * 0.5 - 2, y: r() * h * 0.5 - 2, width: r() * w, height: r() * h };
    g.add('runSegmentFill', [src, seed[0], seed[1], threshold, maxPoints, region], () =>
      runSegmentFill(img, w, h, seed[0], seed[1], threshold, maxPoints, region)
    );
  }
  // The bundled figures: clicks on the curves and on paper.
  const figs: [string, [number, number][]][] = [
    ['samples/xy-stress-strain.png', []],
    ['samples/xy-dashed-release.png', []],
    ['samples/xy-multiseries-modulus.png', []],
  ];
  for (const [file] of figs) {
    const img = readPng(path.join(ROOT, file));
    const { width: w, height: h, data } = img;
    let n = 0;
    for (let k = 0; k < 4000 && n < 10; k++) {
      const x = ri(w), y = ri(h), p = (y * w + x) * 4;
      const sat = Math.max(data[p]!, data[p + 1]!, data[p + 2]!) - Math.min(data[p]!, data[p + 1]!, data[p + 2]!);
      if (sat < 60 && n > 1) continue;
      n++;
      const maxPoints = r() < 0.5 ? undefined : 50;
      const region = n % 3 === 0 ? { x: w * 0.1, y: h * 0.05, width: w * 0.8, height: h * 0.8 } : undefined;
      g.add('runSegmentFill', [{ file }, x, y, 60, maxPoints, region], () => runSegmentFill(data, w, h, x, y, 60, maxPoints, region));
    }
  }
  g.write();
});
