// Polar (r, theta) axes. Three clicks: the origin, then two points of known
// radius, the first with a known angle. A circular figure is read by pixel
// distance and screen angle; a distorted one (tilted, squashed, photographed)
// through the affine map the two clicks fix exactly, which needs the second
// point's angle too.
// Written from docs/cleanroom/spec/core/axes/polar.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';
import { mat, MIN_READABLE_SINE, sineBetween, taninverse, type Mat2x2, type Vec2 } from '../mathFunctions.js';
import { logPositiveEndpointsUsable } from './logScale.js';
import { copyMetadata, parsePlainNumber, toPixel } from './axesShared.js';
import type { AxesMetadata } from './types.js';

const TWO_PI = 2 * Math.PI;
const SELF_CHECK_TOLERANCE = 1e-6;

/** Settings that shape every reading, captured at calibration time. */
interface Frame {
  x0: number;
  y0: number;
  degrees: boolean;
  logR: boolean;
}

/** Radius by pixel distance, angle by screen direction. */
interface CircularFit {
  kind: 'circular';
  d1: number;
  rho1: number;
  slope: number; // radial coordinate per pixel of distance
  alpha: number; // screen angle that reads as zero degrees
  clockwise: boolean;
}

/** An affine picture of a true polar plot, undone by `unmap`. */
interface DistortedFit {
  kind: 'distorted';
  unmap: Mat2x2;
  rho0: number;
  sigma: 1 | -1; // +1 when the radial value grows outward
  s: 1 | -1; // -1 for a clockwise figure
}

interface Fit {
  calibrated: boolean;
  frame: Frame;
  reading: CircularFit | DistortedFit;
}

function emptyFit(): Fit {
  return {
    calibrated: false,
    frame: { x0: 0, y0: 0, degrees: false, logR: false },
    reading: { kind: 'circular', d1: 0, rho1: 0, slope: NaN, alpha: 0, clockwise: false },
  };
}

/** Screen angle of a pixel about the origin, anticlockwise (image y is down). */
function screenAngle(frame: Frame, px: number, py: number): number {
  return taninverse(-(py - frame.y0), px - frame.x0);
}

/** A free-text slot read with Number(); undefined means it was left blank. */
function looseNumber(slot: unknown): number | undefined {
  const text = slot === null || slot === undefined ? '' : String(slot).trim();
  return text === '' ? undefined : Number(text);
}

/** Smallest distance between two angles, in radians, ignoring whole turns. */
function angleGap(a: number, b: number): number {
  const d = (((a - b) % TWO_PI) + TWO_PI) % TWO_PI;
  return Math.min(d, TWO_PI - d);
}

export class PolarAxes {
  calibration: Calibration | null = null;
  name = 'Polar';
  private fit: Fit = emptyFit();
  private circular = true;
  private degrees = false;
  private clockwise = false;
  private logR = false;
  private metadata: AxesMetadata = {};

  isCalibrated(): boolean {
    return this.fit.calibrated;
  }

  calibrate(
    calib: Calibration,
    is_degrees: boolean,
    is_clockwise: boolean,
    is_log_r: boolean,
    is_circular = true
  ): boolean {
    // Every call starts from nothing; the declarations are kept as passed so
    // a refused axes still saves what the user chose.
    this.calibration = calib;
    this.fit = emptyFit();
    this.circular = is_circular;
    this.degrees = is_degrees;
    this.clockwise = is_clockwise;
    this.logR = is_log_r;
    const fit = this.solve(calib);
    if (!fit) return false;
    this.fit = fit;
    return true;
  }

  private solve(calib: Calibration): Fit | null {
    if (calib.getCount() < 3) return null;
    const o = calib.getPoint(0);
    const p1 = calib.getPoint(1);
    const p2 = calib.getPoint(2);
    if (!o || !p1 || !p2) return null;

    const r1 = parsePlainNumber(p1.dx);
    const theta1Typed = parsePlainNumber(p1.dy);
    const r2 = parsePlainNumber(p2.dx);
    if (r1 === null || theta1Typed === null || r2 === null || r1 === r2) return null;
    if (this.logR && !logPositiveEndpointsUsable(r1, r2)) return null;

    const frame: Frame = { x0: o.px, y0: o.py, degrees: this.degrees, logR: this.logR };
    const toRad = this.degrees ? Math.PI / 180 : 1;
    const theta1 = theta1Typed * toRad;
    const rho = (r: number): number => (this.logR ? Math.log10(r) : r);
    const rho1 = rho(r1);
    const rho2 = rho(r2);

    let reading: CircularFit | DistortedFit | null;
    if (this.circular) {
      const d1 = Math.hypot(p1.px - o.px, p1.py - o.py);
      const d2 = Math.hypot(p2.px - o.px, p2.py - o.py);
      const slope = (rho2 - rho1) / (d2 - d1);
      // Equal distances from the origin leave no radial scale to read by.
      if (!Number.isFinite(slope)) return null;
      const phi1 = screenAngle(frame, p1.px, p1.py);
      const alpha = this.clockwise ? phi1 + theta1 : phi1 - theta1;
      reading = { kind: 'circular', d1, rho1, slope, alpha, clockwise: this.clockwise };
    } else {
      reading = this.solveDistorted(frame, o.dx, p2.dy, [p1.px, p1.py], [p2.px, p2.py], rho1, rho2, theta1, rho);
      if (!reading) return null;
    }
    return { calibrated: true, frame, reading };
  }

  private solveDistorted(
    frame: Frame,
    centerSlot: unknown,
    theta2Slot: unknown,
    p1: Vec2,
    p2: Vec2,
    rho1: number,
    rho2: number,
    theta1: number,
    rho: (r: number) => number
  ): DistortedFit | null {
    const c0 = looseNumber(centerSlot) ?? 0;
    if (!Number.isFinite(c0) || (frame.logR && !(c0 > 0))) return null;
    const rho0 = rho(c0);

    const theta2Typed = looseNumber(theta2Slot);
    if (theta2Typed === undefined || !Number.isFinite(theta2Typed)) return null;
    const theta2 = theta2Typed * (frame.degrees ? Math.PI / 180 : 1);

    // Both references must lie on the same side of the center value.
    const a1 = rho1 - rho0;
    const a2 = rho2 - rho0;
    if (a1 === 0 || a2 === 0 || a1 > 0 !== a2 > 0) return null;
    const sigma: 1 | -1 = a1 > 0 ? 1 : -1;
    const s: 1 | -1 = this.clockwise ? -1 : 1;

    // Where the two references sit on an undistorted plot.
    const q1: Vec2 = [Math.abs(a1) * Math.cos(s * theta1), Math.abs(a1) * Math.sin(s * theta1)];
    const q2: Vec2 = [Math.abs(a2) * Math.cos(s * theta2), Math.abs(a2) * Math.sin(s * theta2)];
    const cross = q1[0] * q2[1] - q1[1] * q2[0];
    if (!Number.isFinite(cross) || sineBetween(q1[0], q1[1], q2[0], q2[1]) < MIN_READABLE_SINE) return null;

    // The map from the undistorted plot to the screen, about the origin.
    const e1: Vec2 = [p1[0] - frame.x0, p1[1] - frame.y0];
    const e2: Vec2 = [p2[0] - frame.x0, p2[1] - frame.y0];
    const toScreen = mat.mult2x2([e1[0], e2[0], e1[1], e2[1]], mat.inv2x2([q1[0], q2[0], q1[1], q2[1]]));
    const det = mat.det2x2(toScreen);
    const [m00, m01, m10, m11] = toScreen;
    // A figure seen almost edge-on cannot be undone reliably.
    if (!Number.isFinite(det) || sineBetween(m00, m10, m01, m11) < MIN_READABLE_SINE) return null;

    const fit: DistortedFit = { kind: 'distorted', unmap: mat.inv2x2(toScreen), rho0, sigma, s };
    const backTo = (p: Vec2, wantRho: number, wantTheta: number): boolean => {
      const got = this.readDistorted(frame, fit, p[0], p[1]);
      const tol = SELF_CHECK_TOLERANCE * Math.max(Math.abs(rho1 - rho2), Math.abs(wantRho), 1);
      return (
        Number.isFinite(got.rho) &&
        Number.isFinite(got.theta) &&
        Math.abs(got.rho - wantRho) <= tol &&
        angleGap(got.theta, wantTheta) <= SELF_CHECK_TOLERANCE
      );
    };
    return backTo(p1, rho1, theta1) && backTo(p2, rho2, theta2) ? fit : null;
  }

  /** Radial coordinate and angle in radians for a distorted figure. */
  private readDistorted(frame: Frame, fit: DistortedFit, px: number, py: number): { rho: number; theta: number } {
    const [u, v] = mat.mult2x2Vec(fit.unmap, [px - frame.x0, py - frame.y0]);
    let theta = fit.s * Math.atan2(v, u);
    if (theta < 0) theta += TWO_PI;
    return { rho: fit.sigma * Math.sqrt(u * u + v * v) + fit.rho0, theta };
  }

  isCircularPlot(): boolean {
    return this.circular;
  }

  isThetaDegrees(): boolean {
    return this.degrees;
  }

  isThetaClockwise(): boolean {
    return this.clockwise;
  }

  isRadialLog(): boolean {
    return this.logR;
  }

  pixelToData(pxi: number, pyi: number): number[] {
    const px = toPixel(pxi);
    const py = toPixel(pyi);
    const { frame, reading } = this.fit;
    let rho: number;
    let theta: number;
    if (reading.kind === 'distorted') {
      ({ rho, theta } = this.readDistorted(frame, reading, px, py));
    } else {
      const d = Math.hypot(px - frame.x0, py - frame.y0);
      rho = reading.slope * (d - reading.d1) + reading.rho1;
      const phi = screenAngle(frame, px, py);
      // One correction only: readings are deliberately not folded into a
      // single turn (kept as it was; see differences.md).
      theta = reading.clockwise ? reading.alpha - phi : phi - reading.alpha;
      if (theta < 0) theta += TWO_PI;
    }
    const r = frame.logR ? Math.pow(10, rho) : rho;
    return [r, frame.degrees ? (theta * 180) / Math.PI : theta];
  }

  /** There is no unique inverse a caller could rely on; kept as a stub. */
  dataToPixel(_r: number, _theta: number): { x: number; y: number } {
    return { x: 0, y: 0 };
  }

  getMetadata(): AxesMetadata {
    return copyMetadata(this.metadata);
  }

  setMetadata(obj: AxesMetadata): void {
    this.metadata = copyMetadata(obj);
  }

  numCalibrationPointsRequired(): number {
    return 3;
  }

  getDimensions(): number {
    return 2;
  }

  getAxesLabels(): string[] {
    return ['r', '\u03b8'];
  }
}
