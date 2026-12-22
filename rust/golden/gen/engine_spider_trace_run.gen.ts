import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import { runSpiderTrace, spiderBoxRegion } from '../../../engine/spiderTraceRun';
import { SpiderAxes } from '../../../core/axes/spider';
import { Calibration } from '../../../core/calibration';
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

/** A spider's calibration as plain data: origin + per spoke [px, py, known, name]; centre 0. */
interface Cal { origin: [number, number]; centre: string; spokes: [number, number, string, string][]; log: boolean }
function axesOf(c: Cal | null): SpiderAxes | null {
  if (!c) return null;
  const cal = new Calibration(3);
  cal.addPoint(c.origin[0], c.origin[1], '', '', '');
  for (const [px, py, known, name] of c.spokes) cal.addPoint(px, py, known, c.centre, name);
  const a = new SpiderAxes();
  a.calibrate(cal, c.log);
  return a;
}

test('golden: engine/spiderTraceRun', () => {
  const g = new Golden('engine_spider_trace_run');
  const r = rng(14);
  const ri = (n: number) => Math.floor(r() * n);
  const INK = [220, 30, 30];
  for (let i = 0; i < 120; i++) {
    const W = 60 + ri(80), H = 60 + ri(80);
    const cx = W / 2 + (r() - 0.5) * 10, cy = H / 2 + (r() - 0.5) * 10, R = Math.min(W, H) * (0.25 + r() * 0.2);
    const n = [0, 3, 4, 5, 6][ri(5)]!;
    const cal: Cal = {
      origin: [Math.round(cx), Math.round(cy)],
      centre: r() < 0.9 ? '0' : '1',
      log: r() < 0.1,
      spokes: Array.from({ length: n }, (_, k) => {
        const a = (2 * Math.PI * k) / n;
        return [Math.round((cx + R * Math.sin(a)) * 4) / 4, Math.round((cy - R * Math.cos(a)) * 4) / 4, ['100', '10', '5'][ri(3)]!, ['A', 'B', '', 'Cost'][ri(4)]!] as [number, number, string, string];
      }),
    };
    if (r() < 0.05 && n) cal.spokes[0]![0] = cal.origin[0], cal.spokes[0]![1] = cal.origin[1];
    const d = new Uint8ClampedArray(W * H * 4).fill(255);
    // a polygon of the ink, plus sometimes a ring (ambiguous) and a fill
    const rad = Array.from({ length: Math.max(n, 3) }, () => R * (0.2 + r() * 0.9));
    const fill = r() < 0.2, ring = r() < 0.25;
    for (let y = 0; y < H; y++)
      for (let x = 0; x < W; x++) {
        const dx = x - cx, dy = y - cy, q = Math.hypot(dx, dy);
        let ang = Math.atan2(dx, -dy); if (ang < 0) ang += 2 * Math.PI;
        const m = rad.length, s = (ang / (2 * Math.PI)) * m, k0 = Math.floor(s) % m, f = s - Math.floor(s);
        const edge = rad[k0]! * (1 - f) + rad[(k0 + 1) % m]! * f;
        const on = fill ? q <= edge : Math.abs(q - edge) <= 1.5;
        const onRing = ring && Math.abs(q - R * 0.5) <= 1;
        if (on || onRing) { const p = (y * W + x) * 4; d[p] = INK[0]!; d[p + 1] = INK[1]!; d[p + 2] = INK[2]!; }
      }
    const src = packed(d, W, H);
    const useCal = r() < 0.07 ? null : cal;
    const a = axesOf(useCal);
    const target = r() < 0.9 ? INK : [0, 200, 0];
    const tol = [30, 60, 0][ri(3)]!;
    const region = r() < 0.5 ? undefined : spiderBoxRegion(a) ?? undefined;
    // Only keys that are set: a key present with the value undefined overrides the default with undefined.
    const options: Record<string, number> | undefined = r() < 0.6 ? undefined : {};
    if (options) {
      if (r() < 0.5) options.crossingMaxFraction = 0.3;
      if (r() < 0.5) options.overshoot = 0.05;
      if (r() < 0.3) options.step = 1;
    }
    g.add('runSpiderTrace', [src, useCal, target, tol, undefined, region, options], () => runSpiderTrace(d, W, H, a, target as [number, number, number], tol, undefined, region, options));
    const over = r() < 0.5 ? undefined : r() * 0.5;
    g.add('spiderBoxRegion', [useCal, over], () => spiderBoxRegion(a, over));
  }
  g.add('spiderBoxRegion', [null, undefined], () => spiderBoxRegion(undefined));

  // The bundled radar chart, against its own truth's calibration and the generator's three inks.
  const truth = JSON.parse(readFileSync(path.join(ROOT, 'samples/spider-material-profile.truth.json'), 'utf8'));
  const an = truth.calibration.anchors;
  const cal: Cal = {
    origin: [an.origin.px, an.origin.py],
    centre: '0',
    log: false,
    spokes: truth.axes.map((_: unknown, i: number) => {
      const s = an[`spoke${i + 1}`];
      return [s.px, s.py, String(s.value), s.name];
    }),
  };
  const a = axesOf(cal)!;
  const file = 'samples/spider-material-profile.png';
  const { width: w, height: h, data } = readPng(path.join(ROOT, file));
  for (const ink of [[0x1f, 0x4e, 0x79], [0xc1, 0x55, 0x3b], [0x3a, 0x9d, 0x5d]]) {
    for (const region of [undefined, spiderBoxRegion(a) ?? undefined]) {
      g.add('runSpiderTrace', [{ file }, cal, ink, 60, undefined, region, undefined], () => runSpiderTrace(data, w, h, a, ink as [number, number, number], 60, undefined, region));
    }
  }
  g.add('spiderBoxRegion', [cal, undefined], () => spiderBoxRegion(a));
  g.write();
});
