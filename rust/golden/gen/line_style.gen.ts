import { test } from 'vitest';
import {
  assignStyles, inkTest, paperColour, runsAlong, styleAlong, styleDistance, styleOfRuns, styleOfSample, stylesDistinct,
  type LineStyle,
} from '../../../algorithms/lineStyle';
import { dashFigures, DASH_DIR } from '../../../algorithms/__tests__/helpers/dashCorpus';
import { readPng } from '../../../engine/__tests__/helpers/readPng';
import { Golden, rng } from './_golden';

/** FNV-1a over the RGBA bytes: the Rust decoder must read the same pixels. */
export function fnv(data: ArrayLike<number>): number {
  let hsh = 0x811c9dc5;
  for (let i = 0; i < data.length; i++) hsh = Math.imul(hsh ^ data[i]!, 0x01000193) >>> 0;
  return hsh;
}

test('golden: algorithms/line_style', () => {
  const g = new Golden('line_style');
  const r = rng(5);
  const white = [255, 255, 255] as const;
  // the dash-coded corpus: series sharing one ink, each with its pixel polyline and its legend sample
  for (const f of dashFigures()) {
    const path = `${DASH_DIR}/${f.name}.png`;
    const { data, width: w, height: h } = f.img;
    g.add('checksum', [path], () => ({ w, h, fnv: fnv(data) }));
    g.add('paperColour', [path], () => paperColour(data, w, h));
    for (const s of f.series) {
      const ink = inkTest(data, w, h, s.ink, white);
      const box = { x0: s.sample[0], y0: s.sample[1], x1: s.sample[2], y1: s.sample[3] };
      g.add('styleOfSample', [path, s.ink, white, box], () => styleOfSample(box, ink));
      const pts = s.px.map((x, i) => [x, s.py[i]!] as [number, number]);
      g.add('runsAlong', [path, s.ink, white, pts], () => runsAlong(pts, ink));
      g.add('styleAlong', [path, s.ink, white, pts], () => styleAlong(pts, ink));
      // a piece of it, as Find lines returns a line cut at a crossing
      const a = Math.floor(r() * pts.length), b = Math.min(pts.length, a + 5 + Math.floor(r() * 60));
      const piece = pts.slice(a, b);
      g.add('styleAlong', [path, s.ink, white, piece], () => styleAlong(piece, ink));
      // a gray paper and a nearby ink, so the ink test's thresholds are crossed both ways
      const paper = [250, 248, 240] as [number, number, number];
      const ink2 = s.ink.map((c) => Math.min(255, c + Math.floor(r() * 60))) as [number, number, number];
      const t2 = inkTest(data, w, h, ink2, paper);
      const probes = Array.from({ length: 200 }, () => [r() * (w + 4) - 2, r() * (h + 4) - 2] as [number, number]);
      g.add('inkTest', [path, ink2, paper, probes], () => probes.map(([x, y]) => t2(x, y)));
    }
  }
  for (const name of ['samples/xy-dashed-release.png', 'samples/xy-multiseries-modulus.png', 'samples/contour-potential-energy.png']) {
    const img = readPng(name);
    g.add('checksum', [name], () => ({ w: img.width, h: img.height, fnv: fnv(img.data) }));
    g.add('paperColour', [name], () => paperColour(img.data, img.width, img.height));
  }
  // the unit tests' runs, then random ones
  const fixed = [
    { on: [300], off: [] }, { on: [8, 8, 8, 8, 8], off: [3, 3, 3, 3, 3] }, { on: [13, 2, 13, 2, 13, 2], off: [3, 3, 3, 3, 3, 3] },
    { on: [1, 3, 1, 3, 1, 3, 1, 3], off: [4, 3, 4, 3, 4, 3, 4] },
    { on: [2, 2, 2, 2, 2, 2, 2, 2, 2, 2], off: [3, 3, 3, 3, 3, 3, 3, 3, 3, 3], allOn: [600, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2], length: 680 },
    { on: [], off: [] }, { on: [], off: [5] }, { on: [4], off: [5] }, { on: [3, 12], off: [4] }, { on: [3, 4], off: [4, 1] },
  ];
  for (const f of fixed) g.add('styleOfRuns', [f], () => styleOfRuns(f));
  const runs = () => {
    const n = Math.floor(r() * 14);
    const kinds = r() < 0.4 ? [1 + Math.floor(r() * 4), 6 + Math.floor(r() * 10)] : [1 + Math.floor(r() * 12)];
    const on = Array.from({ length: n }, (_, i) => kinds[i % kinds.length]! + (r() < 0.3 ? Math.floor(r() * 3) - 1 : 0));
    const off = Array.from({ length: Math.max(0, n + Math.floor(r() * 3) - 1) }, () => (r() < 0.15 ? 1 : 2 + Math.floor(r() * 5)));
    const o: { on: number[]; off: number[]; allOn?: number[]; length?: number } = { on, off };
    if (r() < 0.5) {
      o.allOn = [...on, ...(r() < 0.5 ? [Math.floor(r() * 500)] : [])];
      o.length = on.reduce((s, v) => s + v, 0) + off.reduce((s, v) => s + v, 0) + Math.floor(r() * 600);
    }
    return o;
  };
  for (let i = 0; i < 400; i++) {
    const x = runs();
    g.add('styleOfRuns', [x], () => styleOfRuns(x));
  }
  const style = (): LineStyle => {
    if (r() < 0.2) return { solid: true, twoKinds: false, period: null, duty: null, marks: Math.floor(r() * 3) };
    const tk = r() < 0.2 ? null : r() < 0.3;
    const period = r() < 0.1 ? null : [6, 7, 8, 11, 14, 21, 27][Math.floor(r() * 7)]! * (0.9 + r() * 0.2);
    return { solid: false, twoKinds: tk, period, duty: period === null ? null : 0.3 + r() * 0.5, marks: r() < 0.5 ? Math.floor(r() * 8) : 8 + Math.floor(r() * 100) };
  };
  for (let i = 0; i < 300; i++) {
    const a = style(), b = style();
    g.add('styleDistance', [a, b], () => styleDistance(a, b));
    const nE = Math.floor(r() * (i % 10 === 0 ? 12 : 6));
    const entries = Array.from({ length: nE }, () => (r() < 0.1 ? null : { ...style(), marks: 2 }));
    const lines = Array.from({ length: Math.floor(r() * (i % 10 === 0 ? 14 : 8)) }, () => {
      const base = entries.length && r() < 0.7 ? entries[Math.floor(r() * entries.length)] : null;
      const s = base ? { ...base, period: base.period === null ? null : base.period * (0.95 + r() * 0.1), marks: Math.floor(r() * 60) } : style();
      return s;
    });
    g.add('assignStyles', [lines, entries], () => assignStyles(lines, entries));
    const ent = entries.filter((e): e is LineStyle => e !== null);
    const margin = r() < 0.5 ? undefined : r() * 3;
    g.add('stylesDistinct', [ent, margin ?? null], () => stylesDistinct(ent, margin));
  }
  // the unit tests' pairings
  const solid: LineStyle = { solid: true, twoKinds: false, period: null, duty: null, marks: 1 };
  const broken = (period: number, marks = 20): LineStyle => ({ solid: false, twoKinds: false, period, duty: 0.5, marks });
  const periods = Array.from({ length: 10 }, (_, k) => Math.round(4 * 1.4 ** k));
  const cases: [LineStyle[], (LineStyle | null)[]][] = [
    [[solid, { solid: false, twoKinds: false, period: 14, duty: 0.71, marks: 42 }, { solid: false, twoKinds: true, period: 26, duty: 0.77, marks: 65 },
      { solid: false, twoKinds: false, period: 7, duty: 0.57, marks: 22 }, { solid: false, twoKinds: false, period: 8, duty: 0.5, marks: 121 }],
    [solid, { solid: false, twoKinds: null, period: 14, duty: 0.71, marks: 2 }, { solid: false, twoKinds: true, period: 27, duty: 0.78, marks: 2 }, { solid: false, twoKinds: false, period: 7, duty: 0.43, marks: 4 }]],
    [periods.map((p) => broken(p)), periods.map((p) => broken(p, 2))],
  ];
  for (const [l, e] of cases) g.add('assignStyles', [l, e], () => assignStyles(l, e));
  g.write();
});
