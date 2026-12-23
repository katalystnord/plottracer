/**
 * Originally ported from the pure functions of
 * ui-patches/engauge-algos.js's Curve Fitting section (built 2026-07,
 * clean-room reimplementation of the same "naive" normal-equations
 * approach Engauge itself uses - see that file's header for the original
 * provenance note). Ported per CLAUDE.md's Step 1 scope.
 */

import type { Dataset } from '../core/dataset.js';
import type { AnyAxes } from '../core/plotData.js';

export interface Point2D {
  x: number;
  y: number;
}

export const CURVE_FIT_MAX_DEGREE = 9;

/**
 * Solve A*x = b via Gaussian elimination with partial pivoting.
 * Throws on a singular (or near-singular) matrix rather than guessing at
 * a reduced-order fit.
 *
 * ⚑ The near-singular test is `Math.abs(pivot) < 1e-10`, and **every
 * comparison against NaN is false**, so that test alone cannot see a matrix
 * that has already overflowed to Infinity/NaN - it would wave the worst input
 * through and return an all-NaN solution. The non-finite check below is
 * therefore separate from, not folded into, the singularity check: they are
 * different failures and they need different words. See the "overflowed fit"
 * tests in curveFit.test.ts for why returning NaN is unacceptable (the
 * metadata clone rewrites it as null, and null arithmetic draws a flat line).
 */
export function solveLinearSystem(A: number[][], b: number[]): number[] {
  const n = b.length;
  const M = A.map((row, i) => row.concat([b[i]!]));

  for (let col = 0; col < n; col++) {
    let pivotRow = col;
    for (let r = col + 1; r < n; r++) {
      if (Math.abs(M[r]![col]!) > Math.abs(M[pivotRow]![col]!)) pivotRow = r;
    }
    if (!Number.isFinite(M[pivotRow]![col]!)) {
      throw new Error(
        'The system holds values too large to solve - they overflowed to infinity, so no solution can be computed.',
      );
    }
    if (Math.abs(M[pivotRow]![col]!) < 1e-10) {
      throw new Error('Singular matrix - not enough distinct points for this degree.');
    }
    if (pivotRow !== col) {
      const tmp = M[col]!;
      M[col] = M[pivotRow]!;
      M[pivotRow] = tmp;
    }
    for (let r2 = col + 1; r2 < n; r2++) {
      const factor = M[r2]![col]! / M[col]![col]!;
      for (let c = col; c <= n; c++) M[r2]![c] = M[r2]![c]! - factor * M[col]![c]!;
    }
  }

  const x = new Array<number>(n);
  for (let i = n - 1; i >= 0; i--) {
    let sum = M[i]![n]!;
    for (let j = i + 1; j < n; j++) sum -= M[i]![j]! * x[j]!;
    x[i] = sum / M[i]![i]!;
  }
  if (!x.every((v) => Number.isFinite(v))) {
    throw new Error(
      'The system holds values too large to solve - the solution overflowed and is not a number.',
    );
  }
  return x;
}

/**
 * points: [{x,y}, ...]. Returns coefficients [a0, a1, ..., aDegree] for y = a0 + a1*x + ... + aDegree*x^degree.
 *
 * Solved in u = (x - middle) / half the span, which runs from -1 to 1 whatever x is measured in, and written back in x.
 * In x itself, micrometers told in meters made every pivot smaller than the solver's limit and were refused as too few
 * points, and the years 1980 to 2020 lost most of the digits of a cubic.
 */
export function fitPolynomial(points: Point2D[], degree: number): number[] {
  let from = Infinity, to = -Infinity;
  for (const { x } of points) {
    from = Math.min(from, x);
    to = Math.max(to, x);
  }
  const middle = from + (to - from) / 2, half = (to - from) / 2;
  if (!Number.isFinite(middle) || !(half > 0)) return fitInPlace(points, degree);
  const inU = fitInPlace(points.map((p) => ({ x: (p.x - middle) / half, y: p.y })), degree);
  // Horner's scheme over polynomials: r = r * u + c, with u = (x - middle) / half
  let r: number[] = [];
  for (let k = degree; k >= 0; k--) {
    const next = new Array<number>(Math.min(r.length + 1, degree + 1)).fill(0);
    r.forEach((c, i) => {
      next[i] = next[i]! - (c * middle) / half;
      next[i + 1] = next[i + 1]! + c / half;
    });
    next[0] = next[0]! + inU[k]!;
    r = next;
  }
  // Written back in x, a coefficient can leave what a number holds although the fit itself was solved. Past the top it
  // is infinite; past the bottom it is 0, a flat line drawn as if it were the answer.
  if (!r.every((v) => Number.isFinite(v)) || (inU[degree] !== 0 && Math.abs(r[degree]!) < Number.MIN_VALUE * 2 ** 52)) {
    throw half > 1
      ? tooLarge(degree)
      : new Error(`These x values are too small for a degree ${String(degree)} fit: its coefficients overflow to infinity. Use a lower degree, or rescale the x values.`);
  }
  return r;
}

const tooLarge = (degree: number): Error =>
  new Error(
    `These x values are too large for a degree ${String(degree)} fit: raising them to the power ${String(2 * degree)} overflows to infinity, so no coefficients can be computed. Use a lower degree, or rescale the x values closer to zero.`,
  );

function fitInPlace(points: Point2D[], degree: number): number[] {
  const n = degree + 1;
  const XtX: number[][] = [];
  const Xty: number[] = [];
  for (let i = 0; i < n; i++) {
    XtX.push(new Array(n).fill(0));
    Xty.push(0);
  }
  points.forEach((p) => {
    const powers = new Array<number>(2 * n - 1);
    powers[0] = 1;
    for (let k = 1; k < powers.length; k++) powers[k] = powers[k - 1]! * p.x;
    for (let r = 0; r < n; r++) {
      Xty[r] = Xty[r]! + powers[r]! * p.y;
      for (let c = 0; c < n; c++) XtX[r]![c] = XtX[r]![c]! + powers[r + c]!;
    }
  });
  // The normal equations raise x to the power 2*degree, so a large x and a high
  // degree overflow to Infinity long before anything else complains. Caught here
  // rather than in the solver because only this function knows the two things
  // the user can actually change: the degree, and how far x sits from zero.
  // Naming the point count instead - which is what the singularity refusal below
  // would say - would send them to fix something that is not broken.
  if (!XtX.every((row) => row.every((v) => Number.isFinite(v))) || !Xty.every((v) => Number.isFinite(v))) {
    throw tooLarge(degree);
  }
  return solveLinearSystem(XtX, Xty);
}

export function evaluatePolynomial(coefficients: number[], x: number): number {
  let y = 0;
  for (let i = coefficients.length - 1; i >= 0; i--) y = y * x + coefficients[i]!;
  return y;
}

export interface FitStats {
  /** Absent for a flat series: R² is undefined with no variation to explain. */
  rSquared?: number;
  rms: number;
}

/**
 * Whether the values vary at all, for R². ⚑ Not `ssTot > 0`: a series flat on
 * the figure comes back through the calibration as 4 and 4.000000000000001, and
 * that noise (SStot near 1e-30) made R² a nonsense such as -1.58 where the card
 * says R² needs variation (found 2026-11-29). Variation below a billionth of the
 * values' own size is rounding, not data.
 */
export function hasVariation(ssTot: number, n: number, meanY: number): boolean {
  const floor = 1e-9 * Math.max(Math.abs(meanY), 1e-300);
  return ssTot > n * floor * floor;
}

export function computeFitStats(points: Point2D[], coefficients: number[]): FitStats {
  const meanY = points.reduce((s, p) => s + p.y, 0) / points.length;
  let ssRes = 0;
  let ssTot = 0;
  points.forEach((p) => {
    const resid = p.y - evaluatePolynomial(coefficients, p.x);
    ssRes += resid * resid;
    ssTot += (p.y - meanY) * (p.y - meanY);
  });
  return {
    // Absent when the series is flat -- see algorithms/nonlinearFit.ts, which
    // copied this fallback. R² divides by zero when SStot is 0; a written-in 1
    // claims a perfect fit for a model that explained nothing.
    ...(hasVariation(ssTot, points.length, meanY) ? { rSquared: 1 - ssRes / ssTot } : {}),
    rms: Math.sqrt(ssRes / points.length),
  };
}

/**
 * Gathers {x, y} data-space points for fitting. For datasets with point
 * groups (Error Bar Groups), only the primary group (index 0, "Value") is
 * included - otherwise the Upper/Lower bound points would be fit as if
 * they were independent curve samples.
 */
export function getFitPoints(dataset: Dataset, axes: AnyAxes): Point2D[] {
  const hasGroups = dataset.hasSlots();
  const pts: Point2D[] = [];
  for (let i = 0; i < dataset.getCount(); i++) {
    if (hasGroups) {
      const tupleIdx = dataset.getTupleIndex(i);
      const groupIdx = dataset.getSlotIndexInTuple(tupleIdx, i);
      if (groupIdx !== 0) continue;
    }
    const px = dataset.getPixel(i);
    const d = axes.pixelToData(px.x, px.y);
    pts.push({ x: d[0]!, y: d[1]! });
  }
  return pts;
}

export function formatPolynomial(coefficients: number[]): string {
  const terms = coefficients.map((c, i) => {
    if (i === 0) return c.toPrecision(5);
    if (i === 1) return (c >= 0 ? ' + ' : ' - ') + Math.abs(c).toPrecision(5) + '·x';
    return (c >= 0 ? ' + ' : ' - ') + Math.abs(c).toPrecision(5) + '·x^' + i;
  });
  return 'y = ' + terms.join('');
}
