import { test } from 'vitest';
import {
  solveLinearSystem, fitPolynomial, evaluatePolynomial, hasVariation, computeFitStats, getFitPoints, formatPolynomial,
  CURVE_FIT_MAX_DEGREE,
} from '../../../algorithms/curveFit';
import { Dataset } from '../../../core/dataset';
import { Golden, rng } from './_golden';

/** Builds a real Dataset (slots and tuples) and an affine or one-value axes, so getFitPoints is exercised through the
 * model it reads; the Rust receives the pixels and getAllTuples(), its seam. */
export function datasetCase(r: () => number) {
  const ds = new Dataset();
  const n = Math.floor(r() * 9);
  for (let i = 0; i < n; i++) ds.addPixel(Math.round(r() * 400), Math.round(r() * 300));
  const slots = r() < 0.5 ? [] : ['Value', 'SD upper', 'SD lower', 'SD left', 'SD right'].slice(0, 1 + Math.floor(r() * 5));
  ds.setSlotNames(slots);
  if (slots.length) {
    const nt = Math.floor(r() * 4);
    for (let t = 0; t < nt; t++) {
      ds.addEmptyTupleAt(t);
      for (let s = 0; s < slots.length; s++) if (n && r() < 0.6) ds.addToTupleAt(t, s, Math.floor(r() * n));
    }
  }
  const ax = { a: 0.01 + r(), b: (r() - 0.5) * 0.1, c: (r() - 0.5) * 0.1, d: -(0.01 + r()), e: r() * 10, f: r() * 10, oneD: r() < 0.15 };
  const axes = { pixelToData: (x: number, y: number) => (ax.oneD ? [ax.a * x + ax.e] : [ax.a * x + ax.b * y + ax.e, ax.c * x + ax.d * y + ax.f]) };
  const pixels = ds.getAllPixels().map((p) => [p.x, p.y]);
  return { ds, axes, input: [pixels, slots.length ? ds.getAllTuples() : null, ax] };
}

test('golden: algorithms/curve_fit', () => {
  const g = new Golden('curve_fit');
  const r = rng(19);
  g.add('CURVE_FIT_MAX_DEGREE', [], () => CURVE_FIT_MAX_DEGREE);
  // the unit tests' cases: an exact quadratic, too few points, overflow at degree 9, a flat and a near-flat series
  const quad = [0, 1, 2, 3, 4].map((x) => ({ x, y: 8.5 - 3 * x + 0.3 * x * x }));
  const bigX = Array.from({ length: 12 }, (_, i) => ({ x: 1e40 + i * 1e39, y: i }));
  const shifted = Array.from({ length: 12 }, (_, i) => ({ x: i - 5.5, y: Math.sin(i) }));
  const flat = [{ x: 0, y: 4 }, { x: 1, y: 4.000000000000001 }, { x: 2, y: 4 }];
  const pointSets: { x: number; y: number }[][] = [quad, bigX, shifted, flat, [{ x: 1, y: 1 }], [], [{ x: 2, y: 3 }, { x: 2, y: 5 }]];
  for (let i = 0; i < 120; i++) {
    const n = Math.floor(r() * 14);
    const scale = r() < 0.1 ? 1e30 : r() < 0.3 ? 1000 : 10;
    pointSets.push(Array.from({ length: n }, () => ({ x: (r() - 0.5) * scale, y: r() < 0.2 ? 3 : (r() - 0.5) * 50 })));
  }
  pointSets.push([{ x: NaN, y: 1 }, { x: 1, y: 2 }, { x: 2, y: 3 }], [{ x: Infinity, y: 1 }, { x: 1, y: 2 }]);
  // x in any unit: micrometers told in meters, years, and what no number holds
  for (const [from, step] of [[0, 1e-6], [1980, 5], [1e-60, 1e-60], [1e118, 1e117], [1e18, 1e10], [-1e9, 3], [5e-324, 5e-324], [-1.7e308, 3e307], [0, 1e-160]] as const)
    pointSets.push(Array.from({ length: 11 }, (_, i) => ({ x: from + i * step, y: 2 + Math.sin(i) * 3 })));
  for (let i = 0; i < 60; i++) {
    const scale = 10 ** Math.floor(r() * 60 - 30), at = (r() - 0.5) * scale * 10 ** Math.floor(r() * 6);
    pointSets.push(Array.from({ length: 3 + Math.floor(r() * 12) }, () => ({ x: at + r() * scale, y: (r() - 0.5) * 50 })));
  }
  for (const pts of pointSets) {
    for (const degree of [0, 1, 2, 3, 5, 9]) {
      g.add('fitPolynomial', [pts, degree], () => fitPolynomial(pts, degree));
      let coeffs: number[] | null = null;
      try { coeffs = fitPolynomial(pts, degree); } catch { /* refusals are recorded above */ }
      if (coeffs && pts.length) g.add('computeFitStats', [pts, coeffs], () => computeFitStats(pts, coeffs!));
    }
  }
  const matrices: [number[][], number[]][] = [
    [[[2, 1], [1, 3]], [3, 5]], [[[1, 2], [2, 4]], [1, 2]], [[[Infinity, 1], [1, 1]], [1, 1]], [[[1e-300, 0], [0, 1e-300]], [1, 1]],
    [[[1e-5, 1], [1, 1]], [1, 2]], [[[1e200, 1e200], [1e-200, 1]], [1e300, 1]], [[], []],
  ];
  for (let i = 0; i < 150; i++) {
    const n = 1 + Math.floor(r() * 5);
    const A = Array.from({ length: n }, () => Array.from({ length: n }, () => (r() < 0.15 ? 0 : (r() - 0.5) * 10 ** Math.floor(r() * 6 - 2))));
    matrices.push([A, Array.from({ length: n }, () => (r() - 0.5) * 100)]);
  }
  for (const [A, b] of matrices) g.add('solveLinearSystem', [A, b], () => solveLinearSystem(A, b));
  for (let i = 0; i < 200; i++) {
    const c = Array.from({ length: Math.floor(r() * 6) }, () => (r() - 0.5) * 20);
    const x = (r() - 0.5) * 20;
    g.add('evaluatePolynomial', [c, x], () => evaluatePolynomial(c, x));
    const ss = r() < 0.3 ? 0 : 10 ** (r() * 40 - 35), n = 1 + Math.floor(r() * 10), m = r() < 0.2 ? 0 : (r() - 0.5) * 10 ** (r() * 10 - 3);
    g.add('hasVariation', [ss, n, m], () => hasVariation(ss, n, m));
  }
  // formatting: toPrecision(5) of every magnitude, exact halves, zeros and the non-finite
  const special = [0, -0, 1, -1, 0.5, 1.23455, 1.23445, 12345.5, 123456, 1e21, 1e-7, 1e-6, 9.99995, 99999.5, 0.000123455,
    -2.5e-8, NaN, Infinity, -Infinity, 1.0000049999999999, 5e-324, 1.7976931348623157e308, 0.1, 1 / 3, 2 / 3, 125, 1.25, 3.5e15];
  for (const s of special) g.add('formatPolynomial', [[s, s, s]], () => formatPolynomial([s, s, s]));
  for (let i = 0; i < 300; i++) {
    const c = Array.from({ length: 1 + Math.floor(r() * 5) }, () => (r() - 0.5) * 10 ** Math.floor(r() * 30 - 15) * (r() < 0.1 ? 0 : 1));
    g.add('formatPolynomial', [c], () => formatPolynomial(c));
  }
  for (let i = 0; i < 200; i++) {
    const { ds, axes, input } = datasetCase(r);
    g.add('getFitPoints', input, () => getFitPoints(ds, axes as never));
  }
  g.write();
});
