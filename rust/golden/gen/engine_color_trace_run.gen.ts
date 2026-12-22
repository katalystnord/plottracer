import { test } from 'vitest';
import path from 'node:path';
import { pickedColourAdopts, runColorTrace, tracingADifferentColour } from '../../../engine/colorTraceRun';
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

/** White paper with strokes of a few inks; returns the inks too, so targets can hit them. */
function synth(r: () => number, w: number, h: number): { d: Uint8ClampedArray; inks: number[][] } {
  const d = new Uint8ClampedArray(w * h * 4).fill(255);
  const inks = Array.from({ length: 1 + Math.floor(r() * 3) }, () => [Math.floor(r() * 220), Math.floor(r() * 220), Math.floor(r() * 220)]);
  for (let s = 0; s < 1 + Math.floor(r() * 4); s++) {
    const c = inks[Math.floor(r() * inks.length)]!;
    const n = 3 * (w + h);
    const ay = r() * h, amp = r() * h * 0.4, f = r() * 4, dashed = r() < 0.3;
    for (let t = 0; t <= n; t++) {
      const u = t / n;
      if (dashed && Math.floor(u * 10) % 2) continue;
      const x = Math.round(u * (w - 1)), y = Math.round(ay + amp * Math.sin(f * Math.PI * u));
      if (y < 0 || y >= h) continue;
      const i = (y * w + x) * 4;
      d[i] = c[0]!; d[i + 1] = c[1]!; d[i + 2] = c[2]!;
      if (r() < 0.05) d[i + 3] = 0;
    }
  }
  return { d, inks };
}

test('golden: engine/colorTraceRun', () => {
  const g = new Golden('engine_color_trace_run');
  const r = rng(118);
  const ri = (n: number) => Math.floor(r() * n);
  for (let i = 0; i < 200; i++) {
    const w = 6 + ri(60), h = 6 + ri(40);
    const { d, inks } = synth(r, w, h);
    const src = packed(d, w, h);
    const target = r() < 0.8 ? inks[ri(inks.length)]! : [ri(256), ri(256), ri(256)];
    const tol = [0, 5, 30, 80, 300][ri(5)]!;
    const mode = r() < 0.15 ? 'background' : r() < 0.5 ? undefined : 'foreground';
    const region = r() < 0.6 ? undefined : { x: r() * w * 0.6 - 3, y: r() * h * 0.6 - 3, width: r() * w, height: r() * h };
    const maxPoints = r() < 0.5 ? undefined : 1 + ri(40);
    g.add('runColorTrace', [src, target, tol, mode, region, maxPoints], () => runColorTrace(d, w, h, target as [number, number, number], tol, mode as never, region, maxPoints));
  }
  // The bundled figures with the series inks their generator drew (sampled from the figure itself).
  for (const file of ['samples/xy-multiseries-modulus.png', 'samples/xy-dashed-release.png', 'samples/xy-stress-strain.png']) {
    const { width: w, height: h, data } = readPng(path.join(ROOT, file));
    const seen = new Map<string, number>();
    for (let p = 0; p < data.length; p += 4) {
      const sat = Math.max(data[p]!, data[p + 1]!, data[p + 2]!) - Math.min(data[p]!, data[p + 1]!, data[p + 2]!);
      if (sat > 80) { const k = `${data[p]},${data[p + 1]},${data[p + 2]}`; seen.set(k, (seen.get(k) ?? 0) + 1); }
    }
    const inks = [...seen.entries()].sort((a, b) => b[1] - a[1]).slice(0, 3).map(([k]) => k.split(',').map(Number));
    for (const target of inks) {
      for (const tol of [20, 60]) {
        const region = tol === 60 ? { x: w * 0.12, y: h * 0.08, width: w * 0.8, height: h * 0.78 } : undefined;
        g.add('runColorTrace', [{ file }, target, tol, undefined, region, undefined], () => runColorTrace(data, w, h, target as [number, number, number], tol, 'foreground', region));
      }
    }
  }
  for (let i = 0; i < 300; i++) {
    const a = [ri(256), ri(256), ri(256)] as const;
    const b = r() < 0.3 ? ([a[0] + ri(31) - 15, a[1] + ri(31) - 15, a[2] + ri(31) - 15] as const) : ([ri(256), ri(256), ri(256)] as const);
    const n = r() < 0.3 ? 0 : ri(100);
    g.add('tracingADifferentColour', [a, b, n], () => tracingADifferentColour(a, b, n));
    if (i < 20) g.add('pickedColourAdopts', [n], () => pickedColourAdopts(n));
  }
  // The threshold itself: exactly 90 apart is not different, 91 is.
  g.add('tracingADifferentColour', [[0, 0, 0], [30, 30, 30], 1], () => tracingADifferentColour([0, 0, 0], [30, 30, 30], 1));
  g.add('tracingADifferentColour', [[0, 0, 0], [30, 30, 31], 1], () => tracingADifferentColour([0, 0, 0], [30, 30, 31], 1));
  g.write();
});
