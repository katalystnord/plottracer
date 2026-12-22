import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import { cutEdgeLines, partitionSwatchSuspects, runBarDetect, swatchSuspectsIn } from '../../../engine/barDetectRun';
import { applyImageEditOp } from '../../../engine/imageEdit';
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

type Args = Parameters<typeof runBarDetect>;

/** A synthetic upright bar chart: axis lines, bars (touching, outlined, hatched, crossing a zero rule), swatches. */
function synth(r: () => number, w: number, h: number) {
  const d = new Uint8ClampedArray(w * h * 4).fill(255);
  const put = (x: number, y: number, c: number[]) => {
    if (x < 0 || y < 0 || x >= w || y >= h) return;
    const i = (y * w + x) * 4;
    d[i] = c[0]!; d[i + 1] = c[1]!; d[i + 2] = c[2]!;
  };
  const ink = [Math.floor(r() * 150), Math.floor(r() * 150), 100 + Math.floor(r() * 155)];
  const other = [200, 60, 40];
  const left = 6 + Math.floor(r() * 6), base = h - 6 - Math.floor(r() * 6), top = 4;
  const n = 2 + Math.floor(r() * 5);
  const band = (w - left - 4) / n;
  const touching = r() < 0.25, outlined = r() < 0.25, hatched = r() < 0.15, axisInk = r() < 0.15;
  const rule = r() < 0.2 ? Math.round(top + (base - top) * (0.3 + r() * 0.4)) : null;
  for (let k = 0; k < n; k++) {
    if (r() < 0.1) continue; // a missing category
    const bw = touching ? Math.ceil(band) : Math.max(2, Math.floor(band * (0.4 + r() * 0.5)));
    const x0 = Math.round(left + 2 + k * band + (touching ? 0 : (band - bw) / 2));
    const y0 = Math.round(top + r() * (base - top - 4));
    const y1 = rule !== null && r() < 0.5 ? Math.round(rule + (base - rule) * r()) : base;
    const c = r() < 0.85 ? ink : other;
    for (let y = y0; y < y1; y++)
      for (let x = x0; x < x0 + bw; x++) {
        const edge = outlined && (x === x0 || x === x0 + bw - 1 || y === y0);
        const hatch = hatched && (x + y) % 5 === 0;
        put(x, y, edge ? [20, 20, 20] : hatch ? [255, 255, 255] : c);
      }
  }
  if (rule !== null) for (let x = left; x < w; x++) put(x, rule, [255, 255, 255]);
  const axis = axisInk ? ink : [0, 0, 0];
  for (let x = left; x < w; x++) put(x, base, axis);
  for (let y = top; y <= base; y++) put(left, y, axis);
  if (r() < 0.3) {
    // a legend swatch floating in the plot
    const sx = Math.round(w * 0.6), sy = top + 2;
    for (let y = sy; y < sy + 4; y++) for (let x = sx; x < sx + 5; x++) put(x, y, ink);
  }
  const dividers = Array.from({ length: n + 1 }, (_, i) => left + 2 + i * band);
  return { d, ink, base, left, top, n, dividers, rule };
}

test('golden: engine/barDetectRun', () => {
  const g = new Golden('engine_bar_detect_run');
  const r = rng(7);
  const ri = (n: number) => Math.floor(r() * n);
  const record = (src: unknown, a: Args) => {
    const [, , , ...rest] = a;
    g.add('runBarDetect', [src, ...rest], () => {
      const res = runBarDetect(...a);
      return 'error' in res ? res : { ...res, partition: partitionSwatchSuspects(res) };
    });
  };

  for (let i = 0; i < 200; i++) {
    const w = 40 + ri(70), h = 40 + ri(50);
    const s = synth(r, w, h);
    const src = packed(s.d, w, h);
    const target = (r() < 0.9 ? s.ink : [ri(256), ri(256), ri(256)]) as [number, number, number];
    const tol = [10, 30, 60][ri(3)]!;
    const region = r() < 0.5 ? undefined : { x: s.left + (r() - 0.5) * 4, y: s.top + (r() - 0.5) * 4, width: w - s.left - 3 + (r() - 0.5) * 4, height: s.base - s.top + (r() - 0.5) * 4 };
    const opts = r() < 0.3 ? undefined : { minDiameter: r() < 0.7 ? 3 : 8, ...(r() < 0.1 ? { maxDiameter: 20 } : {}) };
    const cats = r() < 0.45 ? { dividers: r() < 0.15 ? s.dividers.map((x) => x + 7) : s.dividers, categoryAxis: 'x' as const, ...(r() < 0.6 ? { expected: s.n } : {}) } : undefined;
    const baseline = r() < 0.4 ? { atPixel: s.base, tolerancePx: 2 } : undefined;
    const severed = s.rule !== null && r() < 0.7 ? { atPixel: s.rule, tolerancePx: 2 } : undefined;
    const detected = r() < 0.2
      ? Array.from({ length: 1 + ri(4) }, () => {
          const k = ri(s.n), x0 = s.dividers[k]! + r() * 3, x1 = s.dividers[k + 1]! - r() * 3;
          return { x0, y0: s.top + r() * (s.base - s.top), x1, y1: s.base + r() * 2, score: r() };
        })
      : undefined;
    const mode = r() < 0.05 ? ('background' as const) : 'foreground';
    record(src, [s.d, w, h, target, tol, mode, region, opts, cats, baseline, severed, detected]);
  }

  // The bundled bar figures, against their own truth's anchors, upright and turned (categories along y).
  for (const stem of ['bar-tensile-strength', 'bar-floating-temperature', 'bar-grouped-viability', 'bar-grouped-missing-assay', 'bar-hatched-extraction-yield', 'bar-stacked-cost', 'bar-box-plot-tensile-strength']) {
    const file = `samples/${stem}.png`;
    const img = readPng(path.join(ROOT, file));
    const a = JSON.parse(readFileSync(path.join(ROOT, `samples/${stem}.truth.json`), 'utf8')).calibration.anchors;
    const count = a.c2.value as number;
    const dividers = Array.from({ length: count + 1 }, (_, i) => a.c1.px + ((a.c2.px - a.c1.px) * i) / count);
    const zero = a.p1.py + ((0 - a.p1.value) * (a.p2.py - a.p1.py)) / (a.p2.value - a.p1.value);
    const region = { x: a.p1.px, y: a.p2.py - 10, width: a.c2.px - a.p1.px + 20, height: a.p1.py - a.p2.py + 10 };
    // the figure's inks: commonest saturated colors
    const seen = new Map<string, number>();
    const { data, width: w, height: h } = img;
    for (let p = 0; p < data.length; p += 4) {
      const sat = Math.max(data[p]!, data[p + 1]!, data[p + 2]!) - Math.min(data[p]!, data[p + 1]!, data[p + 2]!);
      if (sat > 50) { const k = `${data[p]},${data[p + 1]},${data[p + 2]}`; seen.set(k, (seen.get(k) ?? 0) + 1); }
    }
    const inks = [...seen.entries()].sort((x, y) => y[1] - x[1]).slice(0, 2).map(([k]) => k.split(',').map(Number) as [number, number, number]);
    for (const ink of inks) {
      const cats = { dividers, categoryAxis: 'x' as const, expected: count };
      const base = { atPixel: zero, tolerancePx: 2 };
      record({ file }, [data, w, h, ink, 30, 'foreground', undefined, { minDiameter: 3 }, undefined, undefined, undefined]);
      record({ file }, [data, w, h, ink, 30, 'foreground', undefined, { minDiameter: 3 }, cats, base, stem === 'bar-floating-temperature' ? base : undefined]);
      record({ file }, [data, w, h, ink, 60, 'foreground', region, { minDiameter: 3 }, undefined, base, undefined]);
      record({ file }, [data, w, h, ink, 30, 'foreground', region, undefined, { dividers, categoryAxis: 'x' }, undefined, undefined,
        [{ x0: dividers[0]! + 10, y0: a.p2.py + 100, x1: dividers[1]! - 10, y1: a.p1.py, score: 0.9 }, { x0: dividers[1]! + 12, y0: a.p2.py + 50, x1: dividers[2]! - 12, y1: a.p1.py, score: 0.7 }]]);
    }
    // turned a quarter clockwise: the categories run down the image, the values across
    if (['bar-tensile-strength', 'bar-floating-temperature', 'bar-hatched-extraction-yield'].includes(stem)) {
      const t = applyImageEditOp('rotate-cw', data, w, h);
      const turnedDividers = dividers.map((x) => t.mapPoint(x, 0).y);
      const zx = t.mapPoint(0, zero).x;
      const ink = inks[0]!;
      record({ file, turned: 'rotate-cw' }, [t.data, t.width, t.height, ink, 30, 'foreground', undefined, { minDiameter: 3 }, { dividers: turnedDividers, categoryAxis: 'y', expected: count }, { atPixel: zx, tolerancePx: 2 }, stem === 'bar-floating-temperature' ? { atPixel: zx, tolerancePx: 2 } : undefined]);
      record({ file, turned: 'rotate-cw' }, [t.data, t.width, t.height, ink, 30, 'foreground', undefined, { minDiameter: 3 }, undefined, undefined, undefined]);
    }
  }

  // swatchSuspectsIn and cutEdgeLines on their own.
  for (let i = 0; i < 150; i++) {
    const boxes = Array.from({ length: ri(8) }, () => {
      const x = r() * 100, y = r() * 100;
      return r() < 0.5 ? { start: { x, y }, end: { x: x + r() * 30, y: y + r() * 60 } } : { start: { x: x + r() * 30, y: y + r() * 60 }, end: { x, y } };
    });
    const axis = r() < 0.5 ? 'x' : 'y';
    const baseline = { atPixel: r() * 120, tolerancePx: [0, 2, 10][ri(3)]! };
    g.add('swatchSuspectsIn', [boxes, axis, baseline], () => swatchSuspectsIn(boxes, axis as 'x' | 'y', baseline));
  }
  for (let i = 0; i < 80; i++) {
    const w = 20 + ri(40), h = 20 + ri(40);
    const mask = new Uint8Array(w * h);
    for (let k = 0; k < 4; k++) {
      const horiz = r() < 0.5, at = ri(horiz ? h : w), from = ri(10), cover = r();
      for (let t = from; t < (horiz ? w : h) * cover + from; t++) {
        const x = horiz ? t : at, y = horiz ? at : t;
        if (x < w && y < h) mask[y * w + x] = 1;
      }
    }
    for (let k = 0; k < 3; k++) {
      const x0 = ri(w), y0 = ri(h), bw = 2 + ri(8), bh = 2 + ri(20);
      for (let y = y0; y < Math.min(h, y0 + bh); y++) for (let x = x0; x < Math.min(w, x0 + bw); x++) mask[y * w + x] = 1;
    }
    const region = { x: ri(w / 3) + (r() < 0.3 ? 0.5 : 0), y: ri(h / 3), width: w / 2 + ri(w / 2), height: h / 2 + ri(h / 2) - (r() < 0.3 ? 0.5 : 0) };
    const before = Array.from(mask).join('');
    g.add('cutEdgeLines', [{ w, h, mask: before }, region], () => {
      cutEdgeLines(mask, w, h, region);
      return Array.from(mask).join('');
    });
  }
  g.write();
});
