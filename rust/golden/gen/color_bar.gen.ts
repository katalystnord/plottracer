import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import {
  checkStripGeometry, checkStripSamples, colorAtPosition, colorDistance, countColorLevels, invertColor, lookupColor,
  medoidColor, percentileOfSorted, positionOnStrip, sampleColorBar, stripFromCorners,
  type ColorBarSample, type ColorBarStrip, type Point2D,
} from '../../../algorithms/colorBar';
import type { RGB } from '../../../algorithms/colorFilter';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnv(bytes: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) h = Math.imul(h ^ bytes[i]!, 0x01000193) >>> 0;
  return h >>> 0;
}

const ROOT = path.resolve(__dirname, '../../..');

/** Colormaps of the shapes the module is written for: linear, jet-like, cyclic, banded, monochrome, LUT steps. */
const MAPS: Record<string, (u: number) => RGB> = {
  gray: (u) => [255 * u, 255 * u, 255 * u],
  narrowGray: (u) => [100 + 60 * u, 100 + 60 * u, 100 + 60 * u],
  viridisish: (u) => [68 + 185 * u * u, 1 + 230 * u, 84 + 60 * Math.sin(Math.PI * u) - 50 * u],
  jet: (u) => [255 * Math.min(1, Math.max(0, 1.5 - Math.abs(4 * u - 3))), 255 * Math.min(1, Math.max(0, 1.5 - Math.abs(4 * u - 2))), 255 * Math.min(1, Math.max(0, 1.5 - Math.abs(4 * u - 1)))],
  cyclic: (u) => [127.5 + 127.5 * Math.cos(2 * Math.PI * u), 127.5 + 127.5 * Math.cos(2 * Math.PI * (u - 1 / 3)), 127.5 + 127.5 * Math.cos(2 * Math.PI * (u - 2 / 3))],
  banded: (u) => { const b = Math.min(5, Math.floor(u * 6)); return [40 * b, 255 - 40 * b, (b * 97) % 256]; },
  flat: (u) => [120 + 3 * u, 60, 200],
};
const MAP_NAMES = Object.keys(MAPS);

function synthStrip(r: () => number): ColorBarStrip {
  const map = MAPS[MAP_NAMES[Math.floor(r() * MAP_NAMES.length)]!]!;
  const n = [2, 3, 10, 59, 60, 120, 300][Math.floor(r() * 7)]!;
  const lut = r() < 0.4 ? [8, 32, 256][Math.floor(r() * 3)]! : 0;
  const noisy = r() < 0.3 ? 2 + r() * 30 : 0;
  const reversed = r() < 0.2;
  const samples: ColorBarSample[] = [];
  for (let i = 0; i < n; i++) {
    if (r() < 0.05 && i > 0 && i < n - 1) continue; // a dropped, transparent position
    const t = i / (n - 1);
    let u = reversed ? 1 - t : t;
    if (lut) u = Math.min(lut - 1, Math.floor(u * lut)) / (lut - 1);
    const c = map(u).map((v) => Math.max(0, Math.min(255, Math.round(v + (noisy ? (r() - 0.5) * noisy : 0))))) as unknown as RGB;
    samples.push({ t, rgb: c, noise: noisy ? r() * noisy : r() < 0.1 ? r() * 10 : 0 });
  }
  return { samples, from: { x: 10, y: 20 }, to: { x: 10 + n, y: 20 }, thickness: 1 };
}

function queries(r: () => number, strip: ColorBarStrip): RGB[] {
  const out: RGB[] = [];
  const s = strip.samples;
  for (let k = 0; k < 6; k++) {
    const base = s[Math.floor(r() * s.length)]!.rgb;
    const u = r();
    if (u < 0.35) out.push(base);
    else if (u < 0.7) out.push(base.map((v) => v + Math.round((r() - 0.5) * 20)) as unknown as RGB);
    else if (u < 0.9) out.push([Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)]);
    else out.push([NaN, 0, 0]);
  }
  return out;
}

const readingsOf = (samples: readonly ColorBarSample[], qs: RGB[], noises: number[]) =>
  qs.map((q) => ({
    invert: invertColor({ samples, from: { x: 0, y: 0 }, to: { x: 1, y: 0 }, thickness: 1 }, q),
    lookup: noises.map((n) => lookupColor({ samples, from: { x: 0, y: 0 }, to: { x: 1, y: 0 }, thickness: 1 }, q, n)),
  }));

/** A small figure carrying a key bar, framed, with optional transparent stretches and a printed tick. */
function keyImage(r: () => number) {
  const width = 30 + Math.floor(r() * 60), height = 12 + Math.floor(r() * 14);
  const map = MAPS[MAP_NAMES[Math.floor(r() * MAP_NAMES.length)]!]!;
  const data = new Array(width * height * 4).fill(255);
  const x0 = 2, x1 = width - 3, y0 = 2, y1 = height - 3;
  const lut = r() < 0.5 ? 256 : 0;
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    const o = (y * width + x) * 4;
    if (x >= x0 && x <= x1 && y >= y0 && y <= y1) {
      const frame = x === x0 || x === x1 || y === y0 || y === y1;
      let u = (x - x0) / (x1 - x0);
      if (lut) u = Math.min(lut - 1, Math.floor(u * lut)) / (lut - 1);
      const c = frame ? [0, 0, 0] : map(u).map((v) => Math.max(0, Math.min(255, Math.round(v + (r() < 0.05 ? (r() - 0.5) * 60 : 0)))));
      data[o] = c[0]; data[o + 1] = c[1]; data[o + 2] = c[2];
    }
    data[o + 3] = r() < 0.03 ? 0 : 255;
  }
  return { data, width, height, corners: [{ x: x0, y: y0 }, { x: x1, y: y1 }] as [Point2D, Point2D] };
}

test('golden: algorithms/color_bar', () => {
  const g = new Golden('color_bar');
  const r = rng(14);
  const int = (n: number) => Math.floor(r() * n);

  // Pure helpers.
  for (let i = 0; i < 120; i++) {
    const n = int(12);
    const sorted = Array.from({ length: n }, () => (r() < 0.2 ? 0 : r() * 400)).sort((a, b) => a - b);
    const p = r() < 0.15 ? [0, 1, 0.75, 0.9, -0.5, 1.5, NaN][int(7)]! : r();
    g.add('percentileOfSorted', { sorted, p }, () => percentileOfSorted(sorted, p));
    const colors = Array.from({ length: int(9) }, () => [int(256), int(256), int(256)] as RGB);
    if (colors.length > 2 && r() < 0.3) colors.push(colors[0]!, colors[0]!);
    g.add('medoidColor', { colors }, () => medoidColor(colors));
    const a: RGB = [r() * 300 - 20, int(256), int(256)], b: RGB = [int(256), int(256), r() < 0.1 ? NaN : int(256)];
    g.add('colorDistance', { a, b }, () => colorDistance(a, b));
    const pt = (): Point2D => ({ x: r() < 0.05 ? [NaN, Infinity][int(2)]! : r() * 300 - 20, y: r() < 0.5 ? r() * 50 : r() * 300 });
    const p1 = pt(), p2 = r() < 0.15 ? { x: p1.x + r() * 9, y: p1.y } : pt();
    g.add('checkStripGeometry', { from: p1, to: p2 }, () => checkStripGeometry(p1, p2));
    g.add('stripFromCorners', { a: p1, b: p2 }, () => stripFromCorners(p1, p2));
    const q = r() < 0.1 ? { x: NaN, y: 0 } : pt();
    const end = r() < 0.1 ? p1 : p2;
    g.add('positionOnStrip', { from: p1, to: end, point: q }, () => positionOnStrip({ from: p1, to: end }, q));
  }
  // positionOnStrip with a degenerate strip, deterministically.
  g.add('positionOnStrip', { from: { x: 1, y: 1 }, to: { x: 1, y: 1 }, point: { x: 2, y: 2 } }, () => positionOnStrip({ from: { x: 1, y: 1 }, to: { x: 1, y: 1 } }, { x: 2, y: 2 }));

  // Synthetic strips: every query function on each.
  for (let i = 0; i < 120; i++) {
    const strip = synthStrip(r);
    const ts = [-0.1, 0, 1, 1.2, NaN, Infinity, r(), r(), r()];
    const qs = queries(r, strip);
    const noises = [0, r() * 40, 400, NaN];
    g.add('strip', { samples: strip.samples, ts, queries: qs, noises }, () => ({
      levels: countColorLevels(strip.samples),
      check: checkStripSamples(strip.samples),
      colors: ts.map((t) => colorAtPosition(strip, t)),
      readings: readingsOf(strip.samples, qs, noises),
    }));
  }
  g.add('strip', { samples: [], ts: [0.5], queries: [[1, 2, 3]], noises: [0] }, () => ({
    levels: countColorLevels([]), check: checkStripSamples([]), colors: [colorAtPosition({ samples: [] }, 0.5)], readings: readingsOf([], [[1, 2, 3]], [0]),
  }));

  // Sampling small drawn keys.
  for (let i = 0; i < 70; i++) {
    const k = keyImage(r);
    const src = new Uint8ClampedArray(k.data);
    const c = stripFromCorners(k.corners[0], k.corners[1])!;
    const variants: [Point2D, Point2D, number | undefined][] = [
      [c.from, c.to, c.thickness],
      [c.to, c.from, undefined],
      [{ x: c.from.x, y: 0 }, { x: c.from.x, y: k.height - 1 }, 3], // across the bar
      [c.from, { x: c.to.x + 5, y: c.to.y }, 1], // off the image
      [c.from, { x: c.from.x + 4, y: c.from.y }, 1],
      [{ x: c.from.x + r() * 3, y: c.from.y + r() }, { x: c.to.x - r() * 3, y: c.to.y - r() * 3 }, r() < 0.2 ? NaN : r() * 9],
    ];
    const vs = variants.map(([from, to, thickness]) => ({ from, to, thickness }));
    g.add('sampleColorBar', { image: { data: k.data, width: k.width, height: k.height }, variants: vs }, () =>
      vs.map((v) => sampleColorBar(src, k.width, k.height, v.from, v.to, v.thickness === undefined ? {} : { thickness: v.thickness })));
  }

  // The repository's own keys: sample, then read cells and random pixels through the strip.
  const fixtures: { path: string; from: Point2D; to: Point2D; thickness: number; cells: Point2D[] }[] = [];
  for (const s of ['heatmap-weld-temperature', 'heatmap-timecourse', 'heatmap-assay-log']) {
    const t = JSON.parse(readFileSync(path.join(ROOT, `samples/${s}.truth.json`), 'utf8'));
    const a = t.calibration.anchors;
    const c = stripFromCorners({ x: a.k1.px, y: a.k1.py }, { x: a.k2.px, y: a.k2.py })!;
    fixtures.push({ path: `samples/${s}.png`, from: c.from, to: c.to, thickness: c.thickness, cells: [] });
  }
  const cb = JSON.parse(readFileSync(path.join(ROOT, 'engine/__tests__/fixtures/colorbars/truth.json'), 'utf8'));
  for (const f of cb.figures) {
    fixtures.push({
      path: `engine/__tests__/fixtures/colorbars/${f.file}`, from: f.key.from, to: f.key.to,
      thickness: Math.max(1, Math.round(f.key.height_px * 0.6)), cells: (f.cells ?? []).map((c: { x: number; y: number }) => ({ x: c.x, y: c.y })),
    });
  }
  for (const f of fixtures) {
    const img = readPng(path.join(ROOT, f.path));
    g.add('png', { path: f.path }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    for (const thickness of f.path.includes('jpeg') || f.path.includes('weld') ? [f.thickness, 1, 700, 5000] : [f.thickness]) {
      const res = sampleColorBar(img.data, img.width, img.height, f.from, f.to, { thickness });
      const qs: RGB[] = [];
      const at = (p: Point2D): RGB => { const o = (Math.round(p.y) * img.width + Math.round(p.x)) * 4; return [img.data[o]!, img.data[o + 1]!, img.data[o + 2]!]; };
      for (const c of f.cells) qs.push(at(c));
      for (let k = 0; k < 8; k++) qs.push(at({ x: int(img.width), y: int(img.height) }));
      const noises = [0, 10, 40];
      const ts = [0, 0.1, 0.5, 0.77, 1];
      g.add('fixture', { path: f.path, from: f.from, to: f.to, thickness, queries: qs, noises, ts }, () => ({
        result: res,
        colors: res.strip ? ts.map((t) => colorAtPosition(res.strip!, t)) : null,
        readings: res.strip ? readingsOf(res.strip.samples, qs, noises) : null,
      }));
    }
  }
  g.write();
});
