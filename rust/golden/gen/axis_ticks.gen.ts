import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import { detectAxisTicks, findAxisTicks, type DetectTicksOptions, type Point2D } from '../../../algorithms/axisTicks';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnv(bytes: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) h = Math.imul(h ^ bytes[i]!, 0x01000193) >>> 0;
  return h >>> 0;
}

const ROOT = path.resolve(__dirname, '../../..');
const SAMPLES = [
  'heatmap-weld-temperature', 'heatmap-timecourse', 'heatmap-assay-log', 'xy-stress-strain',
  'histogram-pore-size', 'contour-potential-energy', 'scatter-crosslink-modulus', 'bar-tensile-strength',
];
const TICKS = ['ticks-out', 'ticks-in', 'ticks-inout', 'histogram-ticks-out', 'groups-brackets'];

/** Paper, an axis line and some ticks out, in, or both, plus clutter: the shapes the finder meets. */
function figure(r: () => number) {
  const width = 30 + Math.floor(r() * 35), height = 24 + Math.floor(r() * 16);
  const paper = r() < 0.8 ? 255 : 120 + Math.floor(r() * 100);
  const data = new Array(width * height * 4).fill(paper);
  for (let k = 3; k < data.length; k += 4) data[k] = 255;
  const ink = Math.floor(r() * 60);
  const set = (x: number, y: number, v = ink) => {
    if (x < 0 || y < 0 || x >= width || y >= height) return;
    const o = (y * width + x) * 4;
    data[o] = data[o + 1] = data[o + 2] = v;
  };
  const axisY = 10 + Math.floor(r() * (height - 20));
  const spine = 1 + Math.floor(r() * 3);
  for (let x = 4; x < width - 4; x++) for (let t = 0; t < spine; t++) set(x, axisY + t);
  const pitch = 4 + Math.floor(r() * 12);
  const dir = r();
  const len = 2 + Math.floor(r() * 8);
  const w = 1 + Math.floor(r() * 3);
  for (let x = 4 + Math.floor(r() * pitch); x < width - 4; x += pitch + (r() < 0.2 ? Math.floor(r() * 5) : 0)) {
    for (let k = 0; k < w; k++) for (let d = 1; d <= len; d++) {
      if (dir < 0.4 || dir > 0.8) set(x + k, axisY + spine - 1 + d, r() < 0.1 ? Math.round((ink + paper) / 2) : ink);
      if (dir >= 0.4) set(x + k, axisY - d);
    }
  }
  if (r() < 0.3) { // a bar standing on the axis
    const bx = Math.floor(r() * width), bw = 3 + Math.floor(r() * 12);
    for (let x = bx; x < bx + bw; x++) for (let y = axisY - 15; y < axisY; y++) set(x, y, 90);
  }
  if (r() < 0.2) for (let i = 0; i < data.length; i += 4) if (r() < 0.05) data[i] = data[i + 1] = data[i + 2] = Math.floor(r() * 256);
  return { image: { data, width, height }, from: { x: 4 + r() * 2, y: axisY + (r() < 0.5 ? 0 : 0.4) }, to: { x: width - 5 - r() * 2, y: axisY }, outward: { x: 0, y: 1 } };
}

function options(r: () => number): DetectTicksOptions {
  const o: DetectTicksOptions = {};
  if (r() < 0.25) o.band = [[0, 8], [1, 12], [2, 6], [3, 3.5], [1, 1.5], [0.5, 9.5]][Math.floor(r() * 6)] as [number, number];
  if (r() < 0.2) o.minContrast = [10, 40, 80, 200][Math.floor(r() * 4)];
  if (r() < 0.2) o.minDepth = [1, 2, 3, 5, 2.5][Math.floor(r() * 5)];
  if (r() < 0.2) o.mergeWithin = [0, 1, 3, 8, 2.5][Math.floor(r() * 5)];
  if (r() < 0.2) o.maxWidth = [1, 3, 6, 20][Math.floor(r() * 4)];
  return o;
}

test('golden: algorithms/axis_ticks', () => {
  const g = new Golden('axis_ticks');
  const r = rng(13);
  const files = [...SAMPLES.map((s) => `samples/${s}.png`), ...TICKS.map((s) => `algorithms/__tests__/fixtures/ticks/${s}.png`)];
  for (const f of files) {
    const img = readPng(path.join(ROOT, f));
    g.add('png', { path: f }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
  }

  const both = (img: { data: Uint8ClampedArray; width: number; height: number }, from: Point2D, to: Point2D, outward: Point2D, opts: DetectTicksOptions) => ({
    detect: detectAxisTicks(img, from, to, outward, opts),
    find: findAxisTicks(img, from, to, outward, opts),
  });

  for (const s of SAMPLES) {
    const f = `samples/${s}.png`;
    const img = readPng(path.join(ROOT, f));
    const a = (JSON.parse(readFileSync(path.join(ROOT, `samples/${s}.truth.json`), 'utf8')).calibration?.anchors ?? {}) as Record<string, { px: number; py: number }>;
    const axes: [Point2D, Point2D, Point2D][] = [];
    if (a.x1 && a.x2) axes.push([{ x: a.x1.px, y: a.x1.py }, { x: a.x2.px, y: a.x2.py }, { x: 0, y: 1 }]);
    if (a.y1 && a.y2) axes.push([{ x: a.y1.px, y: a.y1.py }, { x: a.y2.px, y: a.y2.py }, { x: -1, y: 0 }]);
    for (const [from, to, outward] of axes) {
      const cases: [Point2D, Point2D, Point2D, DetectTicksOptions][] = [
        [from, to, outward, {}],
        [from, to, { x: -outward.x, y: -outward.y }, {}],
        [from, { x: from.x + (to.x - from.x) * 0.15, y: from.y + (to.y - from.y) * 0.15 }, outward, {}],
        [to, from, outward, options(r)],
        [from, to, outward, options(r)],
      ];
      for (const [fr, t, o, opts] of cases) g.add('image', { path: f, from: fr, to: t, outward: o, options: opts }, () => both(img, fr, t, o, opts));
    }
    g.add('image', { path: f, from: { x: 100, y: 100 }, to: { x: 100, y: 100 }, outward: { x: 0, y: 1 }, options: {} }, () => both(img, { x: 100, y: 100 }, { x: 100, y: 100 }, { x: 0, y: 1 }, {}));
  }
  for (const s of TICKS) {
    const f = `algorithms/__tests__/fixtures/ticks/${s}.png`;
    const img = readPng(path.join(ROOT, f));
    const truth = JSON.parse(readFileSync(path.join(ROOT, `algorithms/__tests__/fixtures/ticks/${s}.truth.json`), 'utf8')) as { axes: Record<string, { from: number[]; to: number[]; outward: number[] }> };
    for (const t of Object.values(truth.axes)) {
      const from = { x: t.from[0]!, y: t.from[1]! }, to = { x: t.to[0]!, y: t.to[1]! }, outward = { x: t.outward[0]!, y: t.outward[1]! };
      for (const opts of [{}, options(r)]) g.add('image', { path: f, from, to, outward, options: opts }, () => both(img, from, to, outward, opts));
    }
  }

  for (let i = 0; i < 90; i++) {
    const fig = figure(r);
    const src = { ...fig.image, data: new Uint8ClampedArray(fig.image.data) };
    const opts = options(r);
    let { from, to } = fig;
    if (r() < 0.05) to = { x: from.x + 1, y: from.y };
    if (r() < 0.03) from = { x: NaN, y: from.y };
    if (r() < 0.1) to = { x: to.x + 30, y: to.y + 2 }; // runs off the image
    g.add('synthetic', { image: fig.image, from, to, outward: fig.outward, options: opts }, () => both(src, from, to, fig.outward, opts));
  }
  g.write();
});
