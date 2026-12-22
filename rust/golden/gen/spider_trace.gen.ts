import { test } from 'vitest';
import { readFileSync } from 'node:fs';
import { traceSpiderAlongSpokes, type SpokeRay, type SpiderTraceOptions } from '../../../algorithms/spiderTrace';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

/** A mask from a spec, rebuilt identically in tests/spider_trace.rs: rings and discs (sqrt of squares), a wedge (a
 * triangle by sign tests), listed pixels; or, for a repository figure, the pixels within RGB distance `tol` of
 * `ink` (a plain stand-in for colorFilter, which another package ports). */
type MaskOp =
  | { k: 'ring'; cx: number; cy: number; r: number; thick: number }
  | { k: 'disc'; cx: number; cy: number; r: number }
  | { k: 'tri'; ax: number; ay: number; bx: number; by: number; cx: number; cy: number }
  | { k: 'pix'; idx: number[] };
type MaskSpec = { w: number; h: number; ops: MaskOp[] } | { file: string; ink: [number, number, number]; tol: number };
const cross = (ax: number, ay: number, bx: number, by: number, px: number, py: number) => (bx - ax) * (py - ay) - (by - ay) * (px - ax);
function maskOf(s: MaskSpec): { mask: Uint8Array; w: number; h: number } {
  if ('file' in s) {
    const img = readPng(s.file);
    const mask = new Uint8Array(img.width * img.height);
    for (let i = 0; i < mask.length; i++) {
      const dr = img.data[i * 4]! - s.ink[0], dg = img.data[i * 4 + 1]! - s.ink[1], db = img.data[i * 4 + 2]! - s.ink[2];
      if (Math.sqrt(dr * dr + dg * dg + db * db) <= s.tol) mask[i] = 1;
    }
    return { mask, w: img.width, h: img.height };
  }
  const mask = new Uint8Array(s.w * s.h);
  for (const op of s.ops) {
    if (op.k === 'pix') { for (const i of op.idx) mask[i] = 1; continue; }
    for (let y = 0; y < s.h; y++) for (let x = 0; x < s.w; x++) {
      let on = false;
      if (op.k === 'ring') on = Math.abs(Math.sqrt((x - op.cx) ** 2 + (y - op.cy) ** 2) - op.r) <= op.thick / 2;
      else if (op.k === 'disc') on = Math.sqrt((x - op.cx) ** 2 + (y - op.cy) ** 2) <= op.r;
      else {
        const d1 = cross(op.ax, op.ay, op.bx, op.by, x, y), d2 = cross(op.bx, op.by, op.cx, op.cy, x, y), d3 = cross(op.cx, op.cy, op.ax, op.ay, x, y);
        on = (d1 >= 0 && d2 >= 0 && d3 >= 0) || (d1 <= 0 && d2 <= 0 && d3 <= 0);
      }
      if (on) mask[y * s.w + x] = 1;
    }
  }
  return { mask, w: s.w, h: s.h };
}

test('golden: algorithms/spider_trace', () => {
  const g = new Golden('spider_trace');
  const r = rng(17);
  const spokesAt = (degs: number[], len: number): SpokeRay[] => degs.map((deg) => {
    const rad = (deg * Math.PI) / 180;
    return { ux: Math.sin(rad), uy: -Math.cos(rad), lengthPx: len };
  });
  const run = (spec: MaskSpec, origin: { x: number; y: number }, spokes: SpokeRay[], opts?: SpiderTraceOptions) => {
    const { mask, w, h } = maskOf(spec);
    g.add('traceSpiderAlongSpokes', [spec, origin, spokes, opts ?? null], () => traceSpiderAlongSpokes(mask, w, h, origin, spokes, opts));
  };
  const O = { x: 150, y: 150 };
  const S3 = spokesAt([0, 120, 240], 100);
  // the unit tests' figures: a ring, a ring plus a grid ring, a hub, a filled polygon, a spike's wedge, clipped ink
  run({ w: 300, h: 300, ops: [{ k: 'ring', cx: 150, cy: 150, r: 50, thick: 4 }] }, O, S3);
  run({ w: 300, h: 300, ops: [{ k: 'ring', cx: 150, cy: 150, r: 50, thick: 4 }, { k: 'ring', cx: 150, cy: 150, r: 80, thick: 2 }] }, O, S3);
  run({ w: 300, h: 300, ops: [{ k: 'disc', cx: 150, cy: 150, r: 3 }, { k: 'ring', cx: 150, cy: 150, r: 60, thick: 3 }] }, O, S3);
  run({ w: 300, h: 300, ops: [{ k: 'disc', cx: 150, cy: 150, r: 70 }] }, O, S3);
  run({ w: 300, h: 300, ops: [{ k: 'tri', ax: 140, ay: 140, bx: 160, by: 140, cx: 150, cy: 55 }] }, O, S3);
  run({ w: 300, h: 300, ops: [{ k: 'ring', cx: 150, cy: 150, r: 120, thick: 20 }] }, O, S3);
  run({ w: 300, h: 300, ops: [] }, O, S3);
  run({ w: 300, h: 300, ops: [{ k: 'ring', cx: 150, cy: 150, r: 50, thick: 4 }] }, { x: 290, y: 290 }, spokesAt([0, 90, 135, 180, 270], 100));
  for (let i = 0; i < 80; i++) {
    const ops: MaskOp[] = [];
    const n = Math.floor(r() * 4);
    for (let k = 0; k < n; k++) {
      const t = r();
      if (t < 0.5) ops.push({ k: 'ring', cx: 100 + Math.round(r() * 6) / 2, cy: 100 + Math.round(r() * 6) / 2, r: 5 + r() * 90, thick: 0.5 + r() * 10 });
      else if (t < 0.7) ops.push({ k: 'disc', cx: 100 + (r() - 0.5) * 120, cy: 100 + (r() - 0.5) * 120, r: r() * 30 });
      else if (t < 0.9) ops.push({ k: 'tri', ax: 100 + (r() - 0.5) * 20, ay: 100 + (r() - 0.5) * 20, bx: r() * 200, by: r() * 200, cx: r() * 200, cy: r() * 200 });
      else ops.push({ k: 'pix', idx: Array.from({ length: 30 }, () => Math.floor(r() * 200 * 200)) });
    }
    const m = 2 + Math.floor(r() * 7);
    const spokes = Array.from({ length: m }, (_, k) => {
      const a = (k * 2 * Math.PI) / m + (r() - 0.5) * 0.2;
      return { ux: Math.sin(a), uy: -Math.cos(a), lengthPx: 20 + r() * 100 };
    });
    const opts: SpiderTraceOptions | undefined = r() < 0.5 ? undefined : {
      ...(r() < 0.5 ? { overshoot: r() * 0.5 } : {}),
      ...(r() < 0.5 ? { step: [0.25, 0.5, 1, 0.3][Math.floor(r() * 4)]! } : {}),
      ...(r() < 0.5 ? { minRunPx: r() * 4 } : {}),
      ...(r() < 0.5 ? { ignoreCentrePx: r() * 10 } : {}),
      ...(r() < 0.5 ? { crossingMaxFraction: r() * 0.6 } : {}),
    };
    run({ w: 200, h: 200, ops }, { x: 100 + Math.round((r() - 0.5) * 8) / 2, y: 100 + Math.round((r() - 0.5) * 8) / 2 }, spokes, opts);
  }
  // the bundled spider example, each series' ink (samples/generators/gen_samples.py's colors)
  const truth = JSON.parse(readFileSync('samples/spider-material-profile.truth.json', 'utf8'));
  const a = truth.calibration.anchors;
  const origin = { x: a.origin.px, y: a.origin.py };
  const spokes: SpokeRay[] = [1, 2, 3, 4, 5, 6].map((k) => {
    const dx = a[`spoke${k}`].px - origin.x, dy = a[`spoke${k}`].py - origin.y, len = Math.hypot(dx, dy);
    return { ux: dx / len, uy: dy / len, lengthPx: len };
  });
  for (const ink of [[0x1f, 0x4e, 0x79], [0xc1, 0x55, 0x3b], [0x3a, 0x9d, 0x5d]] as [number, number, number][]) {
    for (const tol of [30, 60, 120]) run({ file: 'samples/spider-material-profile.png', ink, tol }, origin, spokes);
    run({ file: 'samples/spider-material-profile.png', ink, tol: 60 }, origin, spokes, { overshoot: 0.05, step: 0.25 });
  }
  g.write();
});
