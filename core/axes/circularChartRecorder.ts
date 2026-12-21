// Axes for a circular chart recorder disc: paper that turns once a week or a
// day under a pen on a pivoting arm. Magnitude is the distance from the chart
// center; time is the paper's rotation, recovered by following the pen's arc
// (lines of equal time are arcs, not radii). Five clicks: three on one pen
// arc, two more on the outer magnitude circle.
// Written from docs/cleanroom/spec/core/axes/circularChartRecorder.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';
import { getCircleFrom3Pts, normalizeAngleDeg, taninverse, type Circle, type Vec2 } from '../mathFunctions.js';
import { copyMetadata, parsePlainNumber, parseSingleValue, toPixel } from './axesShared.js';
import type { AxesMetadata } from './types.js';

export type RotationDirection = 'anticlockwise' | 'clockwise';
export type RotationTime = 'week' | 'day';

const DEG = 180 / Math.PI;

function usableCircle(c: Circle): boolean {
  return Number.isFinite(c.x0) && Number.isFinite(c.y0) && Number.isFinite(c.radius) && c.radius > 0;
}

/**
 * One period after t, on the host's local calendar, so the same clock time
 * comes round again (a week across a daylight-saving change is 167 or 169
 * hours; kept as it was, see differences.md). Null for an unknown period.
 */
function periodAfter(t: number, period: string): number | null {
  const days = period === 'week' ? 7 : period === 'day' ? 1 : 0;
  if (days === 0) return null;
  const d = new Date(t);
  d.setDate(d.getDate() + days);
  return d.getTime();
}

export class CircularChartRecorderAxes {
  calibration: Calibration | null = null;
  name = 'Circular Chart';
  xChart = 0;
  yChart = 0;
  xPen = 0;
  yPen = 0;
  rPen = 0;
  rMax = 0;
  rMin = 0;
  rMinPx = 0;
  rMaxPx = 0;
  chartToPenDist = 0;
  thetac0 = 0;
  penSide: 1 | -1 = 1;
  thetaStartOffset = 0;
  timeFormat: string | null = null;
  time0 = 0;
  timeMax = 0;
  tStart: number | null = null;
  tEnd: number | null = null;
  rotationDirection: RotationDirection = 'anticlockwise';
  rotationTime: RotationTime = 'week';
  private calibrated = false;
  private startTimeText: string | null = null;
  private metadata: AxesMetadata = {};

  isCalibrated(): boolean {
    return this.calibrated;
  }

  /** Back to a never-calibrated state, so no calibration leaks into the next. */
  private clear(): void {
    this.calibrated = false;
    this.xChart = this.yChart = this.xPen = this.yPen = this.rPen = 0;
    this.rMax = this.rMin = this.rMinPx = this.rMaxPx = 0;
    this.chartToPenDist = this.thetac0 = this.thetaStartOffset = 0;
    this.penSide = 1;
    this.timeFormat = null;
    this.time0 = this.timeMax = 0;
    this.tStart = this.tEnd = null;
  }

  calibrate(
    calib: Calibration,
    startTimeInput: string,
    rotationTime: RotationTime,
    rotationDirection: RotationDirection
  ): boolean {
    // Assigned in every case, so a refused axes still saves its clicks; the
    // typed start time and the two choices are kept as passed for the same
    // reason. Everything derived starts from nothing.
    this.calibration = calib;
    this.clear();
    this.startTimeText = typeof startTimeInput === 'string' ? startTimeInput : null;
    this.rotationTime = rotationTime;
    this.rotationDirection = rotationDirection;
    this.calibrated = this.solve(calib, startTimeInput, rotationTime);
    if (!this.calibrated) this.clear();
    return this.calibrated;
  }

  private solve(calib: Calibration, startTimeInput: unknown, rotationTime: string): boolean {
    if (calib.getCount() < 5) return false;
    const pts = [0, 1, 2, 3, 4].map((i) => calib.getPoint(i));
    const [p0, p1, p2, p3, p4] = pts;
    if (!p0 || !p1 || !p2 || !p3 || !p4) return false;

    const t0 = parseSingleValue(p0.dx);
    const start = parseSingleValue(startTimeInput);
    if (!t0 || !start) return false;
    const timeMax = periodAfter(t0.value, rotationTime);
    const tEnd = periodAfter(start.value, rotationTime);
    if (timeMax === null || tEnd === null) return false;

    const r0 = parsePlainNumber(p0.dy);
    const r2 = parsePlainNumber(p2.dy);
    if (r0 === null || r2 === null || r0 === r2) return false;

    const at = (p: { px: number; py: number }): Vec2 => [p.px, p.py];
    const pen = getCircleFrom3Pts([at(p0), at(p1), at(p2)]);
    const chart = getCircleFrom3Pts([at(p2), at(p3), at(p4)]);
    if (!usableCircle(pen) || !usableCircle(chart)) return false;

    this.xPen = pen.x0;
    this.yPen = pen.y0;
    this.rPen = pen.radius;
    this.xChart = chart.x0;
    this.yChart = chart.y0;
    this.chartToPenDist = Math.hypot(pen.x0 - chart.x0, pen.y0 - chart.y0);
    this.rMin = r0;
    this.rMax = r2;
    this.rMinPx = Math.hypot(p0.px - chart.x0, p0.py - chart.y0);
    this.rMaxPx = Math.hypot(p2.px - chart.x0, p2.py - chart.y0);
    // Image y grows downward and is not flipped here, so these angles run
    // clockwise on screen; readings use the same convention throughout.
    this.thetac0 = taninverse(pen.y0 - chart.y0, pen.x0 - chart.x0) * DEG;

    // Which side of the center-to-pivot line the pen arc bulges toward.
    const ux = pen.x0 - chart.x0;
    const uy = pen.y0 - chart.y0;
    const side = [p0, p1, p2].reduce((sum, p) => sum + ux * (p.py - chart.y0) - uy * (p.px - chart.x0), 0);
    this.penSide = side >= 0 ? 1 : -1;

    this.time0 = t0.value;
    this.timeFormat = t0.isDate ? t0.format : null;
    this.timeMax = timeMax;
    this.tStart = start.value;
    this.tEnd = tEnd;
    this.thetaStartOffset = (360 * (start.value - t0.value)) / (timeMax - t0.value);
    return true;
  }

  pixelToData(pxi: number, pyi: number): number[] {
    const px = toPixel(pxi);
    const py = toPixel(pyi);
    const dx = px - this.xChart;
    const dy = py - this.yChart;
    const rPx = Math.hypot(dx, dy);
    const magnitude = ((this.rMax - this.rMin) * (rPx - this.rMinPx)) / (this.rMaxPx - this.rMinPx) + this.rMin;

    // Follow the pen arc back to where it meets the paper's time line. A
    // point slightly out of the pen's reach reads as the arc's end.
    const D = this.chartToPenDist;
    const cosAlpha = (D * D + rPx * rPx - this.rPen * this.rPen) / (2 * D * rPx);
    const alpha = Math.acos(Math.min(1, Math.max(-1, cosAlpha)));
    const screen = taninverse(dy, dx);
    const paper = normalizeAngleDeg((screen - this.penSide * alpha) * DEG);

    const sense = this.rotationDirection === 'clockwise' ? -1 : 1;
    const turn = normalizeAngleDeg(sense * (paper - this.thetac0) - this.thetaStartOffset) / 360;
    const tStart = this.tStart ?? 0;
    const time = ((this.tEnd ?? 0) - tStart) * turn + tStart;
    return [time, magnitude];
  }

  /** No inverse is offered; kept as a stub. */
  dataToPixel(_t: number, _r: number): { x: number; y: number } {
    return { x: 0, y: 0 };
  }

  getStartTime(): string | null {
    return this.startTimeText;
  }

  getRotationTime(): RotationTime {
    return this.rotationTime;
  }

  getRotationDirection(): RotationDirection {
    return this.rotationDirection;
  }

  getTimeFormat(): string | null {
    return this.timeFormat;
  }

  getInitialDateFormat(col: number): string | null {
    return col === 0 ? this.timeFormat : null;
  }

  /** The time column is always a date column, calibrated or not. */
  isDate(col: number): boolean {
    return col === 0;
  }

  getMetadata(): AxesMetadata {
    return copyMetadata(this.metadata);
  }

  setMetadata(obj: AxesMetadata): void {
    this.metadata = copyMetadata(obj);
  }

  numCalibrationPointsRequired(): number {
    return 5;
  }

  getDimensions(): number {
    return 2;
  }

  getAxesLabels(): string[] {
    return ['Time', 'Magnitude'];
  }
}
