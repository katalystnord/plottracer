/**
 * core/mathFunctions.ts with its work done by plottracer-core (model::math_functions). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { Circle, Ellipse, Mat2x2, Vec2 } from '../../../core/mathFunctions';
import * as w from './wasm';

export type { Circle, CubicSpline, Ellipse, Mat2x2, Vec2 } from '../../../core/mathFunctions';
export { MIN_READABLE_SINE } from '../../../core/mathFunctions';

const m4 = (m: Mat2x2): Float64Array => new Float64Array(m);
const vecs = (pts: readonly Vec2[]): Float64Array => Float64Array.from(pts.flat());
const circleOf = (r: ArrayLike<number>): Circle => ({ x0: r[0]!, y0: r[1]!, radius: r[2]! });

export function taninverse(y: number, x: number): number {
  return w.taninverse(y, x);
}

export function sqDist2d(x1: number, y1: number, x2: number, y2: number): number {
  return w.sqDist2d(x1, y1, x2, y2);
}

export function dist2d(x1: number, y1: number, x2: number, y2: number): number {
  return w.dist2d(x1, y1, x2, y2);
}

export const mat = {
  det2x2(m: Mat2x2): number {
    return w.matDet2x2(m4(m));
  },
  inv2x2(m: Mat2x2): Mat2x2 {
    return Array.from(w.matInv2x2(m4(m))) as Mat2x2;
  },
  mult2x2(a: Mat2x2, b: Mat2x2): Mat2x2 {
    return Array.from(w.matMult2x2(m4(a), m4(b))) as Mat2x2;
  },
  mult2x2Vec(m: Mat2x2, v: Vec2): Vec2 {
    return Array.from(w.matMult2x2Vec(m4(m), new Float64Array(v))) as Vec2;
  },
  multVec2x2(v: Vec2, m: Mat2x2): Vec2 {
    return Array.from(w.matMultVec2x2(new Float64Array(v), m4(m))) as Vec2;
  },
};

export function getCircleFrom3Pts(pts: [Vec2, Vec2, Vec2]): Circle {
  return circleOf(w.getCircleFrom3Pts(vecs(pts)));
}

export function fitCircle(pts: readonly Vec2[]): Circle | null {
  const r = w.fitCircle(vecs(pts));
  return r.length === 3 ? circleOf(r) : null;
}

export function fitEllipse(pts: readonly Vec2[]): Ellipse | null {
  const r = w.fitEllipse(vecs(pts));
  return r.length === 6 ? { x0: r[0]!, y0: r[1]!, ax: r[2]!, ay: r[3]!, bx: r[4]!, by: r[5]! } : null;
}

export function circleFitResidual(pts: readonly Vec2[], circle: Circle): number {
  return w.circleFitResidual(vecs(pts), circle.x0, circle.y0, circle.radius);
}

export function normalizeAngleDeg(angleDeg: number): number {
  return w.normalizeAngleDeg(angleDeg);
}

export function sineBetween(ax: number, ay: number, bx: number, by: number): number {
  return w.sineBetween(ax, ay, bx, by);
}
