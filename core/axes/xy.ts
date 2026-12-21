// Cartesian X/Y axes (also used for histograms). Four clicks with known
// values define an affine map between pixels and the axes' coordinates, so
// rotated and skewed charts read correctly. Either axis may be logarithmic,
// including an all-negative "negative decade" axis, and values may be dates.
// Written from docs/cleanroom/spec/core/axes/xy.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';
import { mat, type Mat2x2, type Vec2 } from '../mathFunctions.js';
import { logEndpointsUsable } from './logScale.js';
import { copyMetadata, parseSingleValue, toPixel, type ParsedValue } from './axesShared.js';
import type { AxesMetadata } from './types.js';

/** How a value maps onto its axis coordinate. */
type Scale = 'linear' | 'log' | 'negLog';

function toAxis(scale: Scale, v: number): number {
  if (scale === 'log') return Math.log10(v);
  if (scale === 'negLog') return Math.log10(-v);
  return v;
}

function fromAxis(scale: Scale, u: number): number {
  if (scale === 'log') return Math.pow(10, u);
  if (scale === 'negLog') return -Math.pow(10, u);
  return u;
}

/** Everything a successful calibration derives; replaced whole each time. */
interface Fit {
  calibrated: boolean;
  scaleX: Scale;
  scaleY: Scale;
  forward: Mat2x2;
  offset: Vec2;
  inverse: Mat2x2;
  // Axis coordinates of the four reference values, for getBounds().
  refs: { x1: number; x2: number; y3: number; y4: number };
  dateX: boolean;
  dateY: boolean;
  formatX: string | null;
  formatY: string | null;
}

function emptyFit(): Fit {
  return {
    calibrated: false,
    scaleX: 'linear',
    scaleY: 'linear',
    forward: [0, 0, 0, 0],
    offset: [0, 0],
    inverse: [0, 0, 0, 0],
    refs: { x1: 0, x2: 0, y3: 0, y4: 0 },
    dateX: false,
    dateY: false,
    formatX: null,
    formatY: null,
  };
}

/** The scale for one axis, or null when its references cannot be logged. */
function scaleFor(isLog: boolean, a: number, b: number): Scale | null {
  if (!isLog) return 'linear';
  if (!logEndpointsUsable(a, b)) return null;
  return a < 0 ? 'negLog' : 'log';
}

/** Both references parsed, and both dates or both plain numbers. */
function pairOf(a: unknown, b: unknown): [ParsedValue, ParsedValue] | null {
  const pa = parseSingleValue(a);
  const pb = parseSingleValue(b);
  if (!pa || !pb || pa.isDate !== pb.isDate) return null;
  return [pa, pb];
}

const allFinite = (xs: readonly number[]): boolean => xs.every((v) => Number.isFinite(v));

export class XYAxes {
  calibration: Calibration | null = null;
  name = 'XY';
  private fit: Fit = emptyFit();
  private logX = false;
  private logY = false;
  private aligned = false;
  private metadata: AxesMetadata = {};

  getBounds(): { x1: number; x2: number; y3: number; y4: number } {
    const { scaleX, scaleY, refs } = this.fit;
    return {
      x1: fromAxis(scaleX, refs.x1),
      x2: fromAxis(scaleX, refs.x2),
      y3: fromAxis(scaleY, refs.y3),
      y4: fromAxis(scaleY, refs.y4),
    };
  }

  isCalibrated(): boolean {
    return this.fit.calibrated;
  }

  calibrate(calib: Calibration, isLogX: boolean, isLogY: boolean, noRotationCorrection: boolean): boolean {
    // Each call starts from nothing, so no earlier calibration can leak in.
    // The declared flags are kept even on refusal so a saved project writes
    // back what the user chose rather than a default.
    this.calibration = calib;
    this.fit = emptyFit();
    this.logX = isLogX;
    this.logY = isLogY;
    this.aligned = noRotationCorrection;
    const fit = this.solve(calib, isLogX, isLogY, noRotationCorrection);
    if (!fit) return false;
    this.fit = fit;
    return true;
  }

  private solve(calib: Calibration, isLogX: boolean, isLogY: boolean, axisAligned: boolean): Fit | null {
    if (calib.getCount() < 4) return null;
    const p1 = calib.getPoint(0);
    const p2 = calib.getPoint(1);
    const p3 = calib.getPoint(2);
    const p4 = calib.getPoint(3);
    if (!p1 || !p2 || !p3 || !p4) return null;

    const xs = pairOf(p1.dx, p2.dx);
    const ys = pairOf(p3.dy, p4.dy);
    if (!xs || !ys) return null;
    const [X1, X2] = xs;
    const [Y1, Y2] = ys;
    if (X1.value === X2.value || Y1.value === Y2.value) return null;

    const scaleX = scaleFor(isLogX, X1.value, X2.value);
    const scaleY = scaleFor(isLogY, Y1.value, Y2.value);
    if (!scaleX || !scaleY) return null;

    const u1 = toAxis(scaleX, X1.value);
    const u2 = toAxis(scaleX, X2.value);
    const v3 = toAxis(scaleY, Y1.value);
    const v4 = toAxis(scaleY, Y2.value);
    const dU = u1 - u2;
    const dV = v3 - v4;

    // Columns: the X reference direction and the Y reference direction. The
    // map sends the first to (dU, 0) and the second to (0, dV), which makes
    // each reference line a line of constant value on the other axis.
    const basis: Mat2x2 = [p1.px - p2.px, p3.px - p4.px, p1.py - p2.py, p3.py - p4.py];
    let forward = mat.mult2x2([dU, 0, 0, dV], mat.inv2x2(basis));

    if (axisAligned) {
      const [a, b, c, d] = forward;
      forward =
        Math.abs(a * d) > Math.abs(b * c)
          ? [(u2 - u1) / (p2.px - p1.px), 0, 0, (v4 - v3) / (p4.py - p3.py)]
          : [0, (u2 - u1) / (p2.py - p1.py), (v4 - v3) / (p4.px - p3.px), 0];
    }

    const [a, b, c, d] = forward;
    const offset: Vec2 = [u1 - a * p1.px - b * p1.py, v3 - c * p3.px - d * p3.py];
    const det = mat.det2x2(forward);
    // Coincident references or parallel axis lines leave nothing to read by.
    if (!allFinite([...forward, ...offset, det]) || det === 0) return null;

    return {
      calibrated: true,
      scaleX,
      scaleY,
      forward,
      offset,
      inverse: mat.inv2x2(forward),
      refs: { x1: u1, x2: u2, y3: v3, y4: v4 },
      dateX: X1.isDate,
      dateY: Y1.isDate,
      formatX: X2.format,
      formatY: Y2.format,
    };
  }

  pixelToData(pxi: number, pyi: number): number[] {
    const { forward, offset, scaleX, scaleY } = this.fit;
    const [u, v] = mat.mult2x2Vec(forward, [toPixel(pxi), toPixel(pyi)]);
    return [fromAxis(scaleX, u + offset[0]), fromAxis(scaleY, v + offset[1])];
  }

  dataToPixel(x: number, y: number): { x: number; y: number } {
    const { inverse, offset, scaleX, scaleY } = this.fit;
    const rel: Vec2 = [toAxis(scaleX, x) - offset[0], toAxis(scaleY, y) - offset[1]];
    const [px, py] = mat.mult2x2Vec(inverse, rel);
    return { x: px, y: py };
  }

  isDate(varIndex: number): boolean {
    return varIndex === 0 ? this.fit.dateX : this.fit.dateY;
  }

  getInitialDateFormat(varIndex: number): string | null {
    return varIndex === 0 ? this.fit.formatX : this.fit.formatY;
  }

  isLogX(): boolean {
    return this.logX;
  }

  isLogXNegative(): boolean {
    return this.fit.scaleX === 'negLog';
  }

  isLogY(): boolean {
    return this.logY;
  }

  isLogYNegative(): boolean {
    return this.fit.scaleY === 'negLog';
  }

  noRotation(): boolean {
    return this.aligned;
  }

  getOrientation(): { axes: string; direction: string; angle: number } {
    return { axes: 'Y', direction: 'increasing', angle: 90 };
  }

  getMetadata(): AxesMetadata {
    return copyMetadata(this.metadata);
  }

  setMetadata(obj: AxesMetadata): void {
    this.metadata = copyMetadata(obj);
  }

  numCalibrationPointsRequired(): number {
    return 4;
  }

  getDimensions(): number {
    return 2;
  }

  getAxesLabels(): string[] {
    return ['X', 'Y'];
  }
}
