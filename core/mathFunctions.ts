// Small pure numeric helpers shared by the axes classes, the pie tools and the
// calibration preview: a full-turn angle, 2-D distances, 2x2 matrix algebra,
// circle and ellipse fitting, an angle normalizer and a scale-free measure of
// how parallel two directions are.
// Written from docs/cleanroom/spec/core/mathFunctions.md (clean-room rewrite, 2026-12-21)

const TWO_PI = 2 * Math.PI;

/**
 * Direction of (x, y) anticlockwise from +x, in radians, in [0, 2pi).
 * Anything not strictly above the x axis is shifted by a full turn and a
 * result of a full turn or more collapses to 0. The polar axes depend on the
 * consequence for signed zeros: (-0, x < 0) gives pi while (+0, x < 0) gives 0.
 */
export function taninverse(y: number, x: number): number {
  const t = Math.atan2(y, x);
  const angle = y > 0 ? t : t + TWO_PI;
  return angle >= TWO_PI ? 0 : angle;
}

export function sqDist2d(x1: number, y1: number, x2: number, y2: number): number {
  const dx = x1 - x2;
  const dy = y1 - y2;
  return dx * dx + dy * dy;
}

export function dist2d(x1: number, y1: number, x2: number, y2: number): number {
  return Math.sqrt(sqDist2d(x1, y1, x2, y2));
}

/** Row-major [a, b, c, d] for the matrix with rows (a, b) and (c, d). */
export type Mat2x2 = [number, number, number, number];
export type Vec2 = [number, number];

export const mat = {
  det2x2([a, b, c, d]: Mat2x2): number {
    return a * d - b * c;
  },
  /** No singularity check: a singular matrix yields IEEE infinities or NaN. */
  inv2x2(m: Mat2x2): Mat2x2 {
    const [a, b, c, d] = m;
    const det = a * d - b * c;
    return [d / det, -b / det, -c / det, a / det];
  },
  mult2x2([a, b, c, d]: Mat2x2, [e, f, g, h]: Mat2x2): Mat2x2 {
    return [a * e + b * g, a * f + b * h, c * e + d * g, c * f + d * h];
  },
  /** Matrix times a column vector. */
  mult2x2Vec([a, b, c, d]: Mat2x2, [x, y]: Vec2): Vec2 {
    return [a * x + b * y, c * x + d * y];
  },
  /** Row vector times a matrix. */
  multVec2x2([x, y]: Vec2, [a, b, c, d]: Mat2x2): Vec2 {
    return [x * a + y * c, x * b + y * d];
  },
};

/** Kept for its type only; nothing builds one. */
export interface CubicSpline {
  x: number[];
  y: number[];
  len: number;
  d: number[];
}

export interface Circle {
  x0: number;
  y0: number;
  radius: number;
}

/**
 * The circle through three points: radius from the side lengths and Heron's
 * area, center from barycentric weights. No validation; degenerate input gives
 * non-finite numbers, which callers test for.
 */
export function getCircleFrom3Pts(pts: [Vec2, Vec2, Vec2]): Circle {
  const [A, B, C] = pts;
  const a = dist2d(B[0], B[1], C[0], C[1]);
  const b = dist2d(C[0], C[1], A[0], A[1]);
  const c = dist2d(A[0], A[1], B[0], B[1]);
  const s = (a + b + c) / 2;
  const radius = (a * b * c) / (4 * Math.sqrt(s * (s - a) * (s - b) * (s - c)));
  const a2 = a * a;
  const b2 = b * b;
  const c2 = c * c;
  const wA = a2 * (b2 + c2 - a2);
  const wB = b2 * (a2 + c2 - b2);
  const wC = c2 * (a2 + b2 - c2);
  const wSum = wA + wB + wC;
  return {
    x0: (wA * A[0] + wB * B[0] + wC * C[0]) / wSum,
    y0: (wA * A[1] + wB * B[1] + wC * C[1]) / wSum,
    radius,
  };
}

function isUsableCircle(c: Circle): boolean {
  return Number.isFinite(c.x0) && Number.isFinite(c.y0) && Number.isFinite(c.radius) && c.radius > 0;
}

/**
 * Best circle through three or more points. Three points give the exact
 * circumcircle; more use an algebraic least-squares fit for the center and the
 * mean point distance for the radius, which tracks the points better than the
 * algebraic radius does.
 */
export function fitCircle(pts: readonly Vec2[]): Circle | null {
  const n = pts.length;
  if (n < 3) return null;
  if (n === 3) {
    const c = getCircleFrom3Pts([pts[0]!, pts[1]!, pts[2]!]);
    return isUsableCircle(c) ? c : null;
  }
  let sx = 0, sy = 0, sxx = 0, syy = 0, sxy = 0, sz = 0, sxz = 0, syz = 0;
  for (const [x, y] of pts) {
    const z = x * x + y * y;
    sx += x;
    sy += y;
    sxx += x * x;
    syy += y * y;
    sxy += x * y;
    sz += z;
    sxz += x * z;
    syz += y * z;
  }
  const cxx = sxx - (sx * sx) / n;
  const cxy = sxy - (sx * sy) / n;
  const cyy = syy - (sy * sy) / n;
  const cxz = sxz - (sx * sz) / n;
  const cyz = syz - (sy * sz) / n;
  const det = cxx * cyy - cxy * cxy;
  if (!Number.isFinite(det) || Math.abs(det) < 1e-12) return null;
  // Cramer's rule on the 2x2 system for the center.
  const rx = cxz / 2;
  const ry = cyz / 2;
  const x0 = (rx * cyy - cxy * ry) / det;
  const y0 = (cxx * ry - cxy * rx) / det;
  let total = 0;
  for (const [x, y] of pts) total += Math.hypot(x - x0, y - y0);
  const radius = total / n;
  return Number.isFinite(radius) && radius > 0 ? { x0, y0, radius } : null;
}

export interface Ellipse {
  x0: number;
  y0: number;
  ax: number;
  ay: number;
  bx: number;
  by: number;
}

/**
 * Solves the n-by-n system held row-major in `M` (augmented with `r`) by
 * Gaussian elimination with partial pivoting, in place. Null when a column
 * has no usable pivot (numerically singular).
 */
function solveLinear(M: Float64Array, r: Float64Array): Float64Array | null {
  const n = r.length;
  const at = (row: number, col: number): number => M[row * n + col]!;
  for (let col = 0; col < n; col++) {
    let pivotRow = col;
    for (let row = col + 1; row < n; row++) {
      if (Math.abs(at(row, col)) > Math.abs(at(pivotRow, col))) pivotRow = row;
    }
    if (!(Math.abs(at(pivotRow, col)) >= 1e-12)) return null;
    if (pivotRow !== col) {
      for (let k = 0; k < n; k++) {
        const tmp = at(col, k);
        M[col * n + k] = at(pivotRow, k);
        M[pivotRow * n + k] = tmp;
      }
      const tmp = r[col]!;
      r[col] = r[pivotRow]!;
      r[pivotRow] = tmp;
    }
    for (let row = col + 1; row < n; row++) {
      const f = at(row, col) / at(col, col);
      if (f === 0) continue;
      for (let k = col; k < n; k++) M[row * n + k] = at(row, k) - f * at(col, k);
      r[row] = r[row]! - f * r[col]!;
    }
  }
  const v = new Float64Array(n);
  for (let row = n - 1; row >= 0; row--) {
    let acc = r[row]!;
    for (let k = row + 1; k < n; k++) acc -= at(row, k) * v[k]!;
    v[row] = acc / at(row, row);
  }
  return v;
}

/**
 * Least-squares ellipse through five or more points, as its center plus the
 * semi-major vector (ax, ay) and the semi-minor vector (bx, by), the latter
 * always the former turned a quarter turn anticlockwise and rescaled. The
 * points are centered and scaled to unit size first so the conic fit stays
 * well conditioned at pixel magnitudes.
 */
export function fitEllipse(pts: readonly Vec2[]): Ellipse | null {
  const n = pts.length;
  if (n < 5) return null;
  let mx = 0, my = 0;
  for (const [x, y] of pts) {
    mx += x;
    my += y;
  }
  mx /= n;
  my /= n;
  let scale = 0;
  for (const [x, y] of pts) scale = Math.max(scale, Math.hypot(x - mx, y - my));
  if (!(scale > 0)) return null;

  // Normal equations for A x^2 + B xy + C y^2 + D x + E y = 1.
  const N = new Float64Array(25);
  const rhs = new Float64Array(5);
  for (const [px, py] of pts) {
    const x = (px - mx) / scale;
    const y = (py - my) / scale;
    const row = [x * x, x * y, y * y, x, y];
    for (let i = 0; i < 5; i++) {
      rhs[i] = rhs[i]! + row[i]!;
      for (let j = 0; j < 5; j++) N[i * 5 + j] = N[i * 5 + j]! + row[i]! * row[j]!;
    }
  }
  const sol = solveLinear(N, rhs);
  if (!sol) return null;
  const [A, B, C, D, E] = [sol[0]!, sol[1]!, sol[2]!, sol[3]!, sol[4]!];
  const disc = B * B - 4 * A * C;
  if (!(disc < 0)) return null;

  const cx = (B * E - 2 * C * D) / -disc;
  const cy = (B * D - 2 * A * E) / -disc;
  const F = -1 + (D * cx + E * cy) / 2;
  const theta = Math.atan2(B, A - C) / 2;
  const q = Math.sqrt(Math.max(0, (A - C) * (A - C) + B * B));
  const r1 = Math.sqrt(-F / ((A + C + q) / 2));
  const r2 = Math.sqrt(-F / ((A + C - q) / 2));
  if (!(Number.isFinite(r1) && r1 > 0 && Number.isFinite(r2) && r2 > 0)) return null;

  let c = Math.cos(theta);
  let s = Math.sin(theta);
  let major = r1;
  let minor = r2;
  if (r2 > r1) {
    [c, s] = [-s, c];
    major = r2;
    minor = r1;
  }
  return {
    x0: cx * scale + mx,
    y0: cy * scale + my,
    ax: major * scale * c,
    ay: major * scale * s,
    bx: minor * scale * -s,
    by: minor * scale * c,
  };
}

/** Root-mean-square radial error of the points against a circle; 0 for no points. */
export function circleFitResidual(pts: readonly Vec2[], circle: Circle): number {
  if (pts.length === 0) return 0;
  let sum = 0;
  for (const [x, y] of pts) {
    const e = Math.hypot(x - circle.x0, y - circle.y0) - circle.radius;
    sum += e * e;
  }
  return Math.sqrt(sum / pts.length);
}

/**
 * Degrees folded into [0, 360) with the remainder operator, so signed zeros
 * survive as they are. A tiny negative input can round up to exactly 360 when
 * shifted; that is folded to 0 to honor the range.
 */
export function normalizeAngleDeg(angleDeg: number): number {
  let r = angleDeg % 360;
  if (r < 0) r += 360;
  return r === 360 ? 0 : r;
}

/** |sin| of the angle between two vectors, in [0, 1]; 0 when it cannot be measured. */
export function sineBetween(ax: number, ay: number, bx: number, by: number): number {
  const lengths = Math.hypot(ax, ay) * Math.hypot(bx, by);
  if (!(lengths > 0) || !Number.isFinite(lengths)) return 0;
  const sine = Math.abs(ax * by - ay * bx) / lengths;
  return Number.isFinite(sine) ? sine : 0;
}

/** Below this sine (about 0.57 degrees) two directions count as parallel. */
export const MIN_READABLE_SINE = 0.01;
