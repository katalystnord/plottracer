import { test } from 'vitest';
import path from 'node:path';
import { readFileSync } from 'node:fs';
import { detectDividers, proposeAllDividers, proposeDividers, reconcileWithCount, type DetectDividersOptions, type DividerCandidate, type PlotBox } from '../../../algorithms/gridDetect';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnv(bytes: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < bytes.length; i++) h = Math.imul(h ^ bytes[i]!, 0x01000193) >>> 0;
  return h >>> 0;
}

const ROOT = path.resolve(__dirname, '../../..');

function options(r: () => number): DetectDividersOptions {
  const o: DetectDividersOptions = {};
  if (r() < 0.25) o.crossSamples = [1, 2, 5, 24, 40, 7.5][Math.floor(r() * 6)];
  if (r() < 0.25) o.mergeWithin = [0, 0.01, 0.05, 0.2][Math.floor(r() * 4)];
  if (r() < 0.25) o.minStrength = [0, 4, 8, 30, 100][Math.floor(r() * 5)];
  return o;
}

/** A small heatmap: unequal cells of random colors, optional white rules, a rotated or partly off-image box. */
function grid(r: () => number) {
  const width = 28 + Math.floor(r() * 30), height = 24 + Math.floor(r() * 24);
  const data = new Array(width * height * 4).fill(255);
  const cuts = (n: number) => { const c = [0]; let at = 0; while (at < n) { at += 4 + Math.floor(r() * 12); c.push(Math.min(at, n)); } return c; };
  const xs = cuts(width), ys = cuts(height);
  const colors = new Map<string, number[]>();
  const rules = r() < 0.5 ? Math.floor(r() * 3) : 0;
  for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) {
    const cx = xs.findIndex((c) => c > x) - 1, cy = ys.findIndex((c) => c > y) - 1;
    const key = `${cx},${cy}`;
    if (!colors.has(key)) colors.set(key, [Math.floor(r() * 256), Math.floor(r() * 256), Math.floor(r() * 256)]);
    const onRule = rules > 0 && (xs.some((c) => c > 0 && x >= c - rules && x < c) || ys.some((c) => c > 0 && y >= c - rules && y < c));
    const c = onRule ? [255, 255, 255] : colors.get(key)!;
    const o = (y * width + x) * 4;
    data[o] = c[0]; data[o + 1] = c[1]; data[o + 2] = c[2]; data[o + 3] = r() < 0.02 ? 0 : 255;
  }
  const j = () => (r() < 0.3 ? (r() - 0.5) * 3 : 0);
  let box: PlotBox = [{ x: j(), y: height - 1 + j() }, { x: width - 1 + j(), y: height - 1 + j() }, { x: j(), y: j() }, { x: width - 1 + j(), y: j() }];
  if (r() < 0.1) box = [box[0], { x: box[0].x + 1, y: box[0].y }, { x: box[0].x, y: box[0].y - 1 }, { x: box[0].x + 1, y: box[0].y - 1 }];
  if (r() < 0.05) box = [{ x: NaN, y: 0 }, box[1], box[2], box[3]];
  if (r() < 0.1) box = box.map((p) => ({ x: p.x + 10, y: p.y })) as unknown as PlotBox;
  return { image: { data, width, height }, box };
}

test('golden: algorithms/grid_detect', () => {
  const g = new Golden('grid_detect');
  const r = rng(15);
  const fixtures: { path: string; box: PlotBox }[] = [];
  for (const s of ['heatmap-weld-temperature', 'heatmap-timecourse', 'heatmap-assay-log']) {
    const a = JSON.parse(readFileSync(path.join(ROOT, `samples/${s}.truth.json`), 'utf8')).calibration.anchors;
    fixtures.push({ path: `samples/${s}.png`, box: [{ x: a.x1.px, y: a.y1.py }, { x: a.x2.px, y: a.y1.py }, { x: a.x1.px, y: a.y2.py }, { x: a.x2.px, y: a.y2.py }] });
  }
  const cb = JSON.parse(readFileSync(path.join(ROOT, 'engine/__tests__/fixtures/colorbars/truth.json'), 'utf8'));
  for (const f of cb.figures) {
    if (!f.frame) continue;
    const fr = f.frame;
    fixtures.push({ path: `engine/__tests__/fixtures/colorbars/${f.file}`, box: [{ x: fr.x1.x, y: fr.y1.y }, { x: fr.x2.x, y: fr.y1.y }, { x: fr.x1.x, y: fr.y2.y }, { x: fr.x2.x, y: fr.y2.y }] });
  }
  for (const f of fixtures) {
    const img = readPng(path.join(ROOT, f.path));
    g.add('png', { path: f.path }, () => ({ width: img.width, height: img.height, hash: fnv(img.data) }));
    for (const axis of ['x', 'y'] as const) {
      for (const opts of [{}, options(r)]) {
        g.add('image', { path: f.path, box: f.box, axis, options: opts }, () => detectDividers(img.data, img.width, img.height, f.box, axis, opts));
      }
    }
  }
  for (let i = 0; i < 100; i++) {
    const gr = grid(r);
    const axis = r() < 0.5 ? 'x' : 'y';
    const opts = options(r);
    g.add('synthetic', { image: gr.image, box: gr.box, axis, options: opts }, () => detectDividers(new Uint8ClampedArray(gr.image.data), gr.image.width, gr.image.height, gr.box, axis, opts));
  }
  for (let i = 0; i < 200; i++) {
    const n = Math.floor(r() * 7);
    const candidates: DividerCandidate[] = Array.from({ length: n }, () => ({ position: r(), strength: r() < 0.2 ? 20 : 8 + r() * 100 }));
    const expected = r() < 0.2 ? [0, -1, 1, 2.5, NaN, Infinity][Math.floor(r() * 6)]! : 1 + Math.floor(r() * 8);
    g.add('count', { candidates, expected }, () => ({
      reconcile: reconcileWithCount(candidates, expected),
      propose: proposeDividers(candidates, expected),
      all: proposeAllDividers(candidates),
    }));
  }
  g.write();
});
