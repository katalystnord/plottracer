/**
 * Originally ported from wpd-core's core/axes/circularChartRecorder.js.
 * Original: WebPlotDigitizer, Copyright (C) 2025 Ankit Rohatgi, AGPL-3.0.
 * See ../mathFunctions.ts for porting-provenance notes.
 *
 * ⚑ `calibrate()` VALIDATES EVERY VALUE AND CAN ANSWER FALSE, and
 * `isCalibrated()` reports what actually happened.
 *
 * Both matter here because the failures are silent: a radius that is not a
 * number becomes `NaN` and is baked into every later reading, and a blank Chart
 * Start Time read permissively becomes the Unix epoch, so every timestamp is
 * plausible and wrong. A calibration that cannot fail is not a check, and an
 * `isCalibrated()` that answers without looking is not an answer.
 */

import { taninverse, dist2d, normalizeAngleDeg, getCircleFrom3Pts } from '../mathFunctions.js';
import { InputParser } from '../inputParser.js';
import type { Calibration } from '../calibration.js';
import type { AxesMetadata } from './types.js';

export type RotationDirection = 'anticlockwise' | 'clockwise';
export type RotationTime = 'week' | 'day';

export class CircularChartRecorderAxes {
  calibration: Calibration | null = null;
  name = 'Circular Chart';
  private _metadata: AxesMetadata = {};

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
  /** Which side of the line from the chart's center to the pen's pivot the pen's arc lies: +1 clockwise of it on
   *  screen (y down), -1 the other way. Measured from the T0 clicks at calibrate; see pixelToData. */
  penSide: 1 | -1 = 1;
  thetaStartOffset = 0;
  timeFormat: string | null = null;
  /** The Chart Start Time exactly as entered -- see getStartTime for why the
   *  string is kept rather than re-derived from tStart and a format. */
  private startTimeInput: string | null = null;
  time0 = 0;
  timeMax = 0;
  tStart: number | null = null;
  tEnd: number | null = null;
  rotationDirection: RotationDirection = 'anticlockwise';
  rotationTime: RotationTime = 'week';

  private _isCalibrated = false;

  isCalibrated(): boolean {
    return this._isCalibrated;
  }

  calibrate(calib: Calibration, startTimeInput: string, rotationTime: RotationTime, rotationDirection: RotationDirection): boolean {
    this._isCalibrated = false;
    // v2.0 pre-launch audit: guard the count before indexing (see
    // map.ts/ternary.ts/polar.ts's identical fix for the full reasoning).
    if (calib.getCount() < 5) return false;
    const cp0 = calib.getPoint(0)!;
    const cp1 = calib.getPoint(1)!;
    const cp2 = calib.getPoint(2)!;
    const cp3 = calib.getPoint(3)!;
    const cp4 = calib.getPoint(4)!;

    const ip = new InputParser();
    const t0 = cp0.dx;
    const time0 = ip.parse(t0);
    if (!ip.isValid || typeof time0 !== 'number') return false;
    this.time0 = time0;
    if (ip.isDate) {
      this.timeFormat = ip.formatting;
    }
    const date0 = new Date(this.time0);
    const tStart = ip.parse(startTimeInput);
    if (!ip.isValid || typeof tStart !== 'number') return false;
    this.tStart = tStart;
    this.startTimeInput = startTimeInput;
    const dateEnd = new Date(this.tStart);

    // ⚑⚑ AN UNRECOGNISED PERIOD IS REFUSED, and it used to fall through this
    // chain in silence. There was no `else`: `timeMax` kept its declared 0 and
    // `tEnd` its declared null, and `pixelToData` then computed
    // `(tEnd - tStart) * … + tStart`, where `null - tStart` coerces to
    // `-tStart`. Every reading came back a finite, plausible, WRONG timestamp
    // with `calibrate()` reporting success.
    //
    // ⚠️ NOTHING IS NON-FINITE ANYWHERE IN THAT, so no sanitiser can catch it
    // downstream - and it is self-sustaining, because serialize writes
    // `getRotationTime()` straight back out, so a bad value survives a
    // re-calibrate and a re-save.
    //
    // ⚑ REACHABLE FROM A FILE, which is why the guard belongs HERE rather than
    // at the reader: `core/plotData.ts` passes `axData.rotationTime` through
    // with a cast and no whitelist, and discards this method's verdict. The
    // model refusing is what `loadCalibrated`'s own `isCalibrated()` check can
    // still see.
    if (rotationTime === 'week') {
      this.timeMax = parseFloat(String(date0.setDate(date0.getDate() + 7)));
      this.tEnd = parseFloat(String(dateEnd.setDate(dateEnd.getDate() + 7)));
    } else if (rotationTime === 'day') {
      this.timeMax = parseFloat(String(date0.setHours(date0.getHours() + 24)));
      this.tEnd = parseFloat(String(dateEnd.setHours(dateEnd.getHours() + 24)));
    } else {
      return false;
    }

    const r0Parsed = ip.parse(cp0.dy);
    if (!ip.isValid || ip.isDate || typeof r0Parsed !== 'number') return false;
    const r2Parsed = ip.parse(cp2.dy);
    if (!ip.isValid || ip.isDate || typeof r2Parsed !== 'number') return false;
    // ⚑ Same rule as polar's and bar's: two identical declared radii give the
    // radial scale no range, and every reading afterwards comes back null with
    // calibrate() reporting success. Found 2026-07-31 by
    // engine/__tests__/everyAxesTypeRefuses.test.ts asking every type at once.
    if (r0Parsed === r2Parsed) return false;
    const r0 = r0Parsed;
    const r2 = r2Parsed;

    const penArcPts: [[number, number], [number, number], [number, number]] = [
      [cp0.px, cp0.py],
      [cp1.px, cp1.py],
      [cp2.px, cp2.py],
    ];
    const penCircle = getCircleFrom3Pts(penArcPts);

    const chartArcPts: [[number, number], [number, number], [number, number]] = [
      [cp2.px, cp2.py],
      [cp3.px, cp3.py],
      [cp4.px, cp4.py],
    ];
    const chartCircle = getCircleFrom3Pts(chartArcPts);

    // ⚑ THREE COLLINEAR CLICKS DESCRIBE NO CIRCLE. Both arcs are fitted from
    // exactly three points, and the prompts invite a straight line -- "a point
    // on the pen's time axis", "a second point on the same time axis", "a
    // third point on the same time axis". Unguarded, the fit returned nulls,
    // calibrate() returned true anyway, and readings came back NaN beside
    // plausible finite numbers. (Round-2 audit.)
    if (
      !Number.isFinite(penCircle.x0) ||
      !Number.isFinite(penCircle.y0) ||
      !Number.isFinite(penCircle.radius) ||
      !(penCircle.radius > 0)
    ) {
      return false;
    }
    if (
      !Number.isFinite(chartCircle.x0) ||
      !Number.isFinite(chartCircle.y0) ||
      !Number.isFinite(chartCircle.radius) ||
      !(chartCircle.radius > 0)
    ) {
      return false;
    }

    this.thetac0 =
      (taninverse(penCircle.y0 - chartCircle.y0, penCircle.x0 - chartCircle.x0) * 180.0) / Math.PI;

    // ⚑⚑ THE PEN'S ARC MAY LIE ON EITHER SIDE OF THE CENTER-TO-PIVOT LINE, and nothing about the rotation direction
    // says which (core/__tests__/ccrPenSide.test.ts). It is measured from the three T0 clicks, which all lie on that
    // arc: each one's cross product with the line, summed, so a click lying ON the line (where the pen's angle is
    // zero and the sides agree) counts for nothing rather than deciding.
    const side = penArcPts.reduce(
      (sum, [x, y]) => sum + (penCircle.x0! - chartCircle.x0!) * (y - chartCircle.y0!) - (penCircle.y0! - chartCircle.y0!) * (x - chartCircle.x0!),
      0
    );
    this.penSide = side >= 0 ? 1 : -1;

    this.thetaStartOffset = (360.0 * (this.tStart - this.time0)) / (this.timeMax - this.time0);

    this.xChart = chartCircle.x0;
    this.yChart = chartCircle.y0;
    this.xPen = penCircle.x0;
    this.yPen = penCircle.y0;
    this.rPen = penCircle.radius;
    this.rMin = r0;
    this.rMax = r2;
    this.rMinPx = dist2d(cp0.px, cp0.py, chartCircle.x0, chartCircle.y0);
    this.rMaxPx = dist2d(cp2.px, cp2.py, chartCircle.x0, chartCircle.y0);
    this.chartToPenDist = dist2d(chartCircle.x0, chartCircle.y0, penCircle.x0, penCircle.y0);
    this.rotationDirection = rotationDirection;
    this.rotationTime = rotationTime;
    this.calibration = calib;

    this._isCalibrated = true;
    return true;
  }

  pixelToData(pxi: number, pyi: number): number[] {
    const rPx = dist2d(pxi, pyi, this.xChart, this.yChart);
    const r = ((this.rMax - this.rMin) * (rPx - this.rMinPx)) / (this.rMaxPx - this.rMinPx) + this.rMin;

    const thetap = taninverse(pyi - this.yChart, pxi - this.xChart);
    // A point just out of the pen's reach (by rounding, or a click a little outside) is taken as at the arc's end,
    // as WebPlotDigitizer does, rather than read as NaN.
    const cosAlpha =
      (this.chartToPenDist * this.chartToPenDist + rPx * rPx - this.rPen * this.rPen) / (2.0 * this.chartToPenDist * rPx);
    const alpha = Math.acos(Math.max(-1, Math.min(1, cosAlpha)));
    // The paper angle the pen was at when it drew this point: the arc crosses this radius alpha round from the
    // pivot's direction, on the side measured at calibrate. Later ink lies clockwise of earlier ink on screen for a
    // chart turning anticlockwise, and the other way for one turning clockwise.
    const thetacDeg = normalizeAngleDeg(((thetap - this.penSide * alpha) * 180.0) / Math.PI);
    const sense = this.rotationDirection === 'clockwise' ? -1 : 1;
    const timeVal =
      ((this.tEnd! - this.tStart!) * normalizeAngleDeg(sense * (thetacDeg - this.thetac0) - this.thetaStartOffset)) / 360.0 +
      this.tStart!;

    return [timeVal, r];
  }

  dataToPixel(_t: number, _r: number): { x: number; y: number } {
    return { x: 0, y: 0 };
  }

  /**
   * The Chart Start Time, as the user gave it.
   *
   * ⚑ THIS RETURNS THE INPUT, NOT A RE-RENDERING OF IT, and that is the fix for
   * a project that could not be reopened. It used to format `tStart` back into a
   * string using `timeFormat` - a format captured from a DIFFERENT field (the
   * first calibration point's own value). Two things fell out of that:
   *
   *   1. A CCR calibrated with plain NUMBERS has no date format at all, so this
   *      returned null, `plotData` serialized `startTime: null`, and reopening
   *      called `calibrate(..., null, ...)`, which fails at InputParser. The
   *      project came back UNCALIBRATED - every reading gone - with the figure
   *      and the points still on screen.
   *   2. Even with a date format, it was the WRONG field's format: a dated first
   *      point with a numeric start time re-rendered that number as a date, and
   *      the reopened file then parsed a different value than was typed.
   *
   * Storing what was measured rather than re-deriving it is tenets 9 and 10 in
   * one line: the string the user entered round-trips exactly, for dates and
   * numbers alike, and no format has to be guessed to make it work.
   */
  getStartTime(): string | null {
    return this.startTimeInput;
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

  isDate(col: number): boolean {
    return col === 0;
  }

  getMetadata(): AxesMetadata {
    return JSON.parse(JSON.stringify(this._metadata));
  }

  setMetadata(obj: AxesMetadata): void {
    this._metadata = JSON.parse(JSON.stringify(obj));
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
