import { test } from 'vitest';
import {
  paperOf, inkCoverage, insideBox, masked, lineMask, ridgePoints, neighbourPairs, ridgeChains, type Box,
} from '../../../algorithms/findLines/ink';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

function fnvInts(v: ArrayLike<number>): number {
  let h = 0x811c9dc5;
  for (let i = 0; i < v.length; i++) {
    const x = v[i]! | 0;
    for (let k = 0; k < 4; k++) h = Math.imul(h ^ ((x >>> (8 * k)) & 255), 0x01000193) >>> 0;
  }
  return h;
}
function plane(v: ArrayLike<number>, every = 97): unknown {
  let s = 0;
  for (let i = 0; i < v.length; i++) s += v[i]!;
  const e: number[] = [];
  for (let i = 0; i < v.length; i += every) e.push(v[i]!);
  return { n: v.length, sum: s, every: e };
}

/** Figures of the repository with an ink and a plot box, as the Find lines tests use them. */
const FIGS: { path: string; ink: [number, number, number]; box: Box; masks: Box[] }[] = [
  { path: 'samples/contour-potential-energy.png', ink: [0x22, 0x22, 0x22], box: { x0: 75.73, y0: 39.33, x1: 872.81, y1: 633.64 }, masks: [] },
  { path: 'samples/xy-multiseries-modulus.png', ink: [39, 174, 96], box: { x0: 86.3, y0: 38.9, x1: 885.7, y1: 637.4 }, masks: [{ x0: 772.9, y0: 46.8, x1: 876.9, y1: 131.6 }] },
  { path: 'samples/xy-multiseries-modulus.png', ink: [31, 78, 121], box: { x0: 86.3, y0: 38.9, x1: 885.7, y1: 637.4 }, masks: [] },
  { path: 'algorithms/__tests__/fixtures/findLines/k-cross-0.png', ink: [0x44, 0x44, 0x44], box: { x0: 54.29166666666668, y0: 18, x1: 931.375, y1: 627.3333333333334 }, masks: [] },
  { path: 'algorithms/__tests__/fixtures/findLines/contour-coloured-key.png', ink: [255, 255, 255], box: { x0: 58.03, y0: 39.33, x1: 719.61, y1: 636.72 }, masks: [] },
];

test('golden: algorithms/find_lines/ink', () => {
  const g = new Golden('ink');
  const r = rng(17);
  for (const f of FIGS) {
    const img = readPng(f.path);
    const { width: w, height: h } = img;
    const paper = paperOf(img.data, w, h);
    g.add('paperOf', [f.path], () => ({ lum: paper.lum, ch0: plane(paper.ch[0]!) }));
    for (const size of [9, 5]) {
      const cov = inkCoverage(img.data, w, h, f.ink, size, paper);
      g.add('inkCoverage', [f.path, f.ink, size], () => ({ alpha: plane(cov.alpha), residual: plane(cov.residual), contrast: plane(cov.contrast) }));
      if (size !== 9) continue;
      for (const [thr, resTol, inset] of [[0.3, 70, 3], [0.5, 20, 0]] as const) {
        const m = lineMask(cov, w, h, f.box, f.masks, thr, resTol, inset);
        g.add('lineMask', [f.path, f.ink, f.box, f.masks, thr, resTol, inset], () => ({ fnv: fnvInts(m), n: m.reduce((s, v) => s + v, 0) }));
      }
      const rp = ridgePoints(cov, w, h, f.box);
      g.add('ridgePoints', [f.path, f.ink, f.box, 0.7, 0.03, 3, 0.12, 70], () => ({
        count: rp.count, px: plane(rp.px, 7), py: plane(rp.py, 7), dx: plane(rp.dx, 7), dy: plane(rp.dy, 7),
      }));
      const pairs = neighbourPairs(rp.px, rp.py, 2.2);
      g.add('neighbourPairs', [f.path, f.ink, f.box, 2.2], () => ({ n: pairs.length, fnv: fnvInts(pairs.flat()) }));
      const ch = ridgeChains(rp);
      g.add('ridgeChains', [f.path, f.ink, f.box, 2.2, 0.75, 35], () => ({ n: ch.length, lengths: fnvInts(ch.map((c) => c.length)), fnv: fnvInts(ch.flat()) }));
      const ch2 = ridgeChains(rp, 3, 1.2, 50);
      g.add('ridgeChains', [f.path, f.ink, f.box, 3, 1.2, 50], () => ({ n: ch2.length, lengths: fnvInts(ch2.map((c) => c.length)), fnv: fnvInts(ch2.flat()) }));
    }
  }
  // the small predicates, at their edges
  for (let i = 0; i < 300; i++) {
    const b: Box = { x0: r() * 20, y0: r() * 20, x1: 20 + r() * 20, y1: 20 + r() * 20 };
    const x = Math.floor(r() * 45) - 2, y = Math.floor(r() * 45) - 2, inset = Math.floor(r() * 4);
    g.add('insideBox', [x, y, b, inset], () => insideBox(x, y, b, inset));
    const ms: Box[] = Array.from({ length: Math.floor(r() * 3) }, () => ({ x0: r() * 30 - 5, y0: r() * 30 - 5, x1: r() * 40, y1: r() * 40 }));
    g.add('masked', [x, y, ms], () => masked(x, y, ms));
  }
  // small synthetic point sets for the pairing and chaining
  for (let i = 0; i < 40; i++) {
    const n = Math.floor(r() * 80);
    const px = Float64Array.from({ length: n }, () => r() * 30), py = Float64Array.from({ length: n }, () => r() * 30);
    const ang = Array.from({ length: n }, () => r() * Math.PI);
    const rp = { px, py, dx: Float64Array.from(ang.map(Math.cos)), dy: Float64Array.from(ang.map(Math.sin)), count: n };
    g.add('neighbourPairs.raw', [Array.from(px), Array.from(py), 3], () => neighbourPairs(px, py, 3));
    g.add('ridgeChains.raw', [Array.from(px), Array.from(py), Array.from(rp.dx), Array.from(rp.dy), 4, 2, 60], () => ridgeChains(rp, 4, 2, 60));
  }
  g.write();
});
