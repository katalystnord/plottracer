import { test } from 'vitest';
import path from 'node:path';
import { runBlobDetect } from '../../../engine/blobDetectRun';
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

/** Scatter markers (discs, squares, rings; some overlapping, some with an error bar of their ink) on white. */
function synth(r: () => number, w: number, h: number): { d: Uint8ClampedArray; inks: number[][] } {
  const d = new Uint8ClampedArray(w * h * 4).fill(255);
  const inks = Array.from({ length: 1 + Math.floor(r() * 2) }, () => [Math.floor(r() * 200), Math.floor(r() * 200), Math.floor(r() * 200)]);
  const put = (x: number, y: number, c: number[]) => {
    if (x < 0 || y < 0 || x >= w || y >= h) return;
    const i = (y * w + x) * 4;
    d[i] = c[0]!; d[i + 1] = c[1]!; d[i + 2] = c[2]!;
  };
  const rad = 2 + Math.floor(r() * 4);
  const n = 3 + Math.floor(r() * 12);
  for (let k = 0; k < n; k++) {
    const c = inks[Math.floor(r() * inks.length)]!;
    const cx = Math.floor(r() * w), cy = Math.floor(r() * h);
    const shape = r();
    const rr = r() < 0.85 ? rad : rad + 3;
    for (let y = -rr; y <= rr; y++)
      for (let x = -rr; x <= rr; x++) {
        const q = Math.hypot(x, y);
        if (shape < 0.6 ? q <= rr : shape < 0.85 ? true : q <= rr && q >= rr - 1.5) put(cx + x, cy + y, c);
      }
    if (r() < 0.3) for (let y = -4 * rr; y <= 4 * rr; y++) put(cx, cy + y, c); // an error bar
    if (r() < 0.2) {
      // a second marker drawn over this one
      const ox = Math.round(rr * (0.6 + r())), oy = Math.round(rr * (r() - 0.5));
      for (let y = -rr; y <= rr; y++) for (let x = -rr; x <= rr; x++) if (Math.hypot(x, y) <= rr) put(cx + ox + x, cy + oy + y, c);
    }
  }
  return { d, inks };
}

test('golden: engine/blobDetectRun', () => {
  const g = new Golden('engine_blob_detect_run');
  const r = rng(122);
  const ri = (n: number) => Math.floor(r() * n);
  for (let i = 0; i < 220; i++) {
    const w = 20 + ri(60), h = 20 + ri(50);
    const { d, inks } = synth(r, w, h);
    const src = packed(d, w, h);
    const target = r() < 0.85 ? inks[ri(inks.length)]! : [ri(256), ri(256), ri(256)];
    const tol = [0, 10, 40, 120][ri(4)]!;
    const mode = r() < 0.1 ? 'background' : undefined;
    const region = r() < 0.7 ? undefined : { x: r() * w * 0.4, y: r() * h * 0.4, width: w * (0.3 + r()), height: h * (0.3 + r()) };
    const opts = r() < 0.4 ? undefined : { minDiameter: r() < 0.5 ? undefined : [0, 2, 4, 9][ri(4)], maxDiameter: r() < 0.6 ? undefined : [6, 12, 40][ri(3)] };
    g.add('runBlobDetect', [src, target, tol, mode, region, opts], () => runBlobDetect(d, w, h, target as [number, number, number], tol, mode as never, region, opts));
  }
  for (const file of ['samples/scatter-crosslink-modulus.png', 'samples/map-collection-sites.png', 'samples/errorbar-tensile-cure.png']) {
    const { width: w, height: h, data } = readPng(path.join(ROOT, file));
    const seen = new Map<string, number>();
    for (let p = 0; p < data.length; p += 4) {
      const sat = Math.max(data[p]!, data[p + 1]!, data[p + 2]!) - Math.min(data[p]!, data[p + 1]!, data[p + 2]!);
      if (sat > 60) { const k = `${data[p]},${data[p + 1]},${data[p + 2]}`; seen.set(k, (seen.get(k) ?? 0) + 1); }
    }
    const inks = [...seen.entries()].sort((a, b) => b[1] - a[1]).slice(0, 3).map(([k]) => k.split(',').map(Number));
    for (const target of inks) {
      for (const opts of [undefined, { minDiameter: 4 }]) {
        g.add('runBlobDetect', [{ file }, target, 60, undefined, undefined, opts], () => runBlobDetect(data, w, h, target as [number, number, number], 60, 'foreground', undefined, opts));
      }
    }
  }
  g.write();
});
