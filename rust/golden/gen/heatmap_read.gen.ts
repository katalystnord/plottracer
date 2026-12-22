import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import { sampleColorBar, stripFromCorners, type ColorBarSample, type Point2D } from '../../../algorithms/colorBar';
import type { ColorScale } from '../../../algorithms/colorScale';
import { readHeatmap, type PixelProjector, type ReadHeatmapOptions } from '../../../algorithms/heatmapRead';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnv(bytes: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) h = Math.imul(h ^ bytes[i]!, 0x01000193) >>> 0;
  return h >>> 0;
}

const ROOT = path.resolve(__dirname, '../../..');

/**
 * A projector as plain data, replayed identically in Rust: pixel = origin + X * ex + Y * ey, where X is the data
 * x (or log10 of it on a log axis), likewise Y.
 */
interface Proj { ox: number; oy: number; ex: [number, number]; ey: [number, number]; logX: boolean; logY: boolean }
function projector(p: Proj): PixelProjector {
  return {
    dataToPixel(x, y) {
      const X = p.logX ? Math.log10(x) : x, Y = p.logY ? Math.log10(y) : y;
      return { x: p.ox + X * p.ex[0] + Y * p.ey[0], y: p.oy + X * p.ex[1] + Y * p.ey[1] };
    },
  };
}
/** The projector two calibration anchors per axis give, axis-aligned. */
function fromAnchors(x1: { px: number; value: number }, x2: { px: number; value: number }, y1: { py: number; value: number }, y2: { py: number; value: number }): Proj {
  const sx = (x2.px - x1.px) / (x2.value - x1.value), sy = (y2.py - y1.py) / (y2.value - y1.value);
  return { ox: x1.px - x1.value * sx, oy: y1.py - y1.value * sy, ex: [sx, 0], ey: [0, sy], logX: false, logY: false };
}

function options(r: () => number): ReadHeatmapOptions {
  const o: ReadHeatmapOptions = {};
  if (r() < 0.25) o.inset = [0, 0.1, 0.45, 0.6, -1, NaN][Math.floor(r() * 6)];
  if (r() < 0.25) o.maxSamplesPerAxis = [1, 2, 3, 7, 0, 4.6][Math.floor(r() * 6)];
  if (r() < 0.25) o.tolerance = [0, 4, 30, 400][Math.floor(r() * 4)];
  return o;
}

const MAPS: ((u: number) => number[])[] = [
  (u) => [255 * u, 255 * u, 255 * u],
  (u) => [68 + 185 * u * u, 1 + 230 * u, 84 + 60 * Math.sin(Math.PI * u) - 50 * u],
  (u) => [255 * Math.min(1, Math.max(0, 1.5 - Math.abs(4 * u - 3))), 255 * Math.min(1, Math.max(0, 1.5 - Math.abs(4 * u - 2))), 255 * Math.min(1, Math.max(0, 1.5 - Math.abs(4 * u - 1)))],
];

/** A small heatmap with its key underneath: unequal cells drawn from the key's own LUT, optional hatch or label. */
function figure(r: () => number) {
  const width = 55 + Math.floor(r() * 30), height = 60 + Math.floor(r() * 16);
  const map = MAPS[Math.floor(r() * MAPS.length)]!;
  const lut = (u: number) => map(Math.min(255, Math.floor(u * 256)) / 255).map((v) => Math.max(0, Math.min(255, Math.round(v))));
  const data = new Array(width * height * 4).fill(255);
  const set = (x: number, y: number, c: number[]) => { const o = (y * width + x) * 4; data[o] = c[0]; data[o + 1] = c[1]; data[o + 2] = c[2]; };
  const plot = { x0: 5, x1: width - 6, y0: 5, y1: height - 25 };
  const cuts = (a: number, b: number) => { const c = [a]; let at = a; while (at < b) { at = Math.min(b, at + 6 + Math.floor(r() * 15)); c.push(at); } return c; };
  const xs = cuts(plot.x0, plot.x1), ys = cuts(plot.y0, plot.y1);
  for (let cy = 0; cy < ys.length - 1; cy++) for (let cx = 0; cx < xs.length - 1; cx++) {
    const u = r() < 0.1 ? -1 : r();
    const c = u < 0 ? [255, 0, 0] : lut(u);
    const hatch = r() < 0.15;
    for (let y = ys[cy]!; y < ys[cy + 1]!; y++) for (let x = xs[cx]!; x < xs[cx + 1]!; x++) set(x, y, hatch && (x + y) % 3 === 0 ? [0, 0, 0] : c);
  }
  if (r() < 0.3) for (let i = 0; i < data.length; i += 4) if (r() < 0.02) data[i + 3] = 0;
  const key = { x0: 5, x1: width - 6, y0: height - 18, y1: height - 8 };
  for (let y = key.y0; y <= key.y1; y++) for (let x = key.x0; x <= key.x1; x++) set(x, y, lut((x - key.x0) / (key.x1 - key.x0)));
  // data space: x 0..10 across the plot, y 0..5 bottom to top
  const proj: Proj = { ox: plot.x0, oy: plot.y1, ex: [(plot.x1 - plot.x0) / 10, 0], ey: [0, -(plot.y1 - plot.y0) / 5], logX: false, logY: false };
  const toX = (px: number) => ((px - plot.x0) / (plot.x1 - plot.x0)) * 10, toY = (py: number) => ((plot.y1 - py) / (plot.y1 - plot.y0)) * 5;
  let xd = xs.map(toX), yd = ys.map(toY).reverse();
  if (r() < 0.15) { // log x axis: data 1..1000 across the plot
    proj.logX = true; proj.ex = [(plot.x1 - plot.x0) / 3, 0]; proj.ox = plot.x0 - proj.ex[0] * 0;
    xd = xs.map((px) => 10 ** (((px - plot.x0) / (plot.x1 - plot.x0)) * 3));
  }
  if (r() < 0.15) { const a = 0.05; proj.ex = [proj.ex[0] * Math.cos(a), proj.ex[0] * Math.sin(a)]; } // slightly rotated
  if (r() < 0.05) xd = [xd[0]!];
  if (r() < 0.05) xd = [...xd, xd[1]!];
  if (r() < 0.03) yd = [0, NaN];
  const corners = stripFromCorners({ x: key.x0, y: key.y0 }, { x: key.x1, y: key.y1 })!;
  const ticks = [
    { point: { x: key.x0 + (key.x1 - key.x0) * 0.2, y: key.y0 }, value: r() < 0.3 ? 1 : 20 },
    { point: { x: key.x0 + (key.x1 - key.x0) * 0.8, y: key.y0 }, value: r() < 0.3 ? 100 : 80 },
  ];
  return { image: { data, width, height }, proj, xd, yd, strip: corners, ticks, log: ticks[0]!.value === 1 && ticks[1]!.value === 100 };
}

test('golden: algorithms/heatmap_read', () => {
  const g = new Golden('heatmap_read');
  const r = rng(17);
  const run = (img: { data: Uint8ClampedArray; width: number; height: number }, proj: Proj, xd: number[], yd: number[], s: { from: Point2D; to: Point2D; thickness: number }, ticks: { point: Point2D; value: number }[], log: boolean, opts: ReadHeatmapOptions) => {
    const res = sampleColorBar(img.data, img.width, img.height, s.from, s.to, { thickness: s.thickness });
    if (!res.strip) return { strip: res.reason, cells: null };
    const scale: ColorScale = { strip: res.strip, ticks: [ticks[0]!, ticks[1]!], log };
    return { strip: null, cells: readHeatmap(img.data, img.width, img.height, projector(proj), xd, yd, scale, opts) };
  };

  for (const s of ['heatmap-weld-temperature', 'heatmap-timecourse', 'heatmap-assay-log']) {
    const f = `samples/${s}.png`;
    const t = JSON.parse(readFileSync(path.join(ROOT, `samples/${s}.truth.json`), 'utf8'));
    const a = t.calibration.anchors;
    const img = readPng(path.join(ROOT, f));
    g.add('png', { path: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    const proj = fromAnchors(a.x1, a.x2, a.y1, a.y2);
    const strip = stripFromCorners({ x: a.k1.px, y: a.k1.py }, { x: a.k2.px, y: a.k2.py })!;
    const ticks = [{ point: { x: a.kv1.px, y: a.kv1.py }, value: a.kv1.value }, { point: { x: a.kv2.px, y: a.kv2.py }, value: a.kv2.value }];
    for (const opts of [{}, options(r), { tolerance: 4 }]) {
      const input = { path: f, proj, xDividers: t.grid.x, yDividers: t.grid.y, strip, ticks, log: !!t.axes.value.log, options: opts };
      g.add('image', input, () => run(img, proj, t.grid.x, t.grid.y, strip, ticks, input.log, opts));
    }
  }
  const cb = JSON.parse(readFileSync(path.join(ROOT, 'engine/__tests__/fixtures/colorbars/truth.json'), 'utf8'));
  for (const fig of cb.figures) {
    if (!fig.frame) continue;
    const f = `engine/__tests__/fixtures/colorbars/${fig.file}`;
    const img = readPng(path.join(ROOT, f));
    g.add('png', { path: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    const fr = fig.frame;
    const proj = fromAnchors({ px: fr.x1.x, value: fr.x1.value }, { px: fr.x2.x, value: fr.x2.value }, { py: fr.y1.y, value: fr.y1.value }, { py: fr.y2.y, value: fr.y2.value });
    const strip = { from: fig.key.from, to: fig.key.to, thickness: Math.max(1, Math.round(fig.key.height_px * 0.6)) };
    const ticks = fig.key.ticks.map((k: { x: number; y: number; value: number }) => ({ point: { x: k.x, y: k.y }, value: k.value }));
    for (const opts of [{}, options(r)]) {
      const input = { path: f, proj, xDividers: fig.grid.x, yDividers: fig.grid.y, strip, ticks, log: false, options: opts };
      g.add('image', input, () => run(img, proj, fig.grid.x, fig.grid.y, strip, ticks, false, opts));
    }
  }
  for (let i = 0; i < 40; i++) {
    const fig = figure(r);
    const opts = options(r);
    const img = { ...fig.image, data: new Uint8ClampedArray(fig.image.data) };
    g.add('synthetic', { image: fig.image, proj: fig.proj, xDividers: fig.xd, yDividers: fig.yd, strip: fig.strip, ticks: fig.ticks, log: fig.log, options: opts }, () =>
      run(img, fig.proj, fig.xd, fig.yd, fig.strip, fig.ticks, fig.log, opts));
  }
  // A strip given directly, no image behind the key: a cell entirely off the image reads nothing.
  {
    const samples: ColorBarSample[] = Array.from({ length: 50 }, (_, i) => ({ t: i / 49, rgb: [i * 5, i * 5, i * 5], noise: 0 }));
    const scale: ColorScale = { strip: { samples, from: { x: 0, y: 0 }, to: { x: 49, y: 0 }, thickness: 1 }, ticks: [{ point: { x: 0, y: 0 }, value: 0 }, { point: { x: 49, y: 0 }, value: 1 }], log: false };
    const data = new Array(10 * 10 * 4).fill(100);
    const proj: Proj = { ox: 0, oy: 0, ex: [5, 0], ey: [0, 5], logX: false, logY: false };
    g.add('direct', { image: { data, width: 10, height: 10 }, proj, xDividers: [0, 1, 2, 5], yDividers: [0, 1, 2], samples }, () =>
      readHeatmap(new Uint8ClampedArray(data), 10, 10, projector(proj), [0, 1, 2, 5], [0, 1, 2], scale));
  }
  g.write();
});
