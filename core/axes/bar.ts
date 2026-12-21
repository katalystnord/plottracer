// A one-dimensional value axis for bar-like charts (bars, box plots,
// candlesticks). Two clicks with known values define a line; a pixel reads by
// projecting it onto that line. The class also keeps the figure's baseline,
// stacked and flipped-candle declarations, and derives the bars' baseline
// from an optional third click on the category line.
// Written from docs/cleanroom/spec/core/axes/bar.md (clean-room rewrite, 2026-12-21)

import type { Calibration } from '../calibration.js';
import { BASELINE_TOLERANCE_PX } from '../barInterval.js';
import { taninverse } from '../mathFunctions.js';
import { logPositiveEndpointsUsable } from './logScale.js';
import { copyMetadata, parsePlainNumber, toPixel } from './axesShared.js';
import type { AxesMetadata } from './types.js';

export interface Orientation {
  axes: 'X' | 'Y';
  direction: 'increasing' | 'decreasing';
  angle: number;
}

/** Half-width, in degrees, of the band around each compass direction. */
const ORIENTATION_TOLERANCE = 30;

/** Classifies the direction from (x1, y1) to (x2, y2); angle is anticlockwise on screen. */
function orientationOf(x1: number, y1: number, x2: number, y2: number): Orientation {
  const angle = (taninverse(-(y2 - y1), x2 - x1) * 180) / Math.PI;
  const near = (target: number): boolean => Math.abs(angle - target) < ORIENTATION_TOLERANCE;
  if (near(90)) return { axes: 'Y', direction: 'increasing', angle };
  if (near(270)) return { axes: 'Y', direction: 'decreasing', angle };
  if (near(0) || near(360)) return { axes: 'X', direction: 'increasing', angle };
  if (near(180)) return { axes: 'X', direction: 'decreasing', angle };
  // Diagonals fall between the bands and are treated as an upright axis.
  return { axes: 'Y', direction: 'increasing', angle };
}

/** What a successful calibration derives; replaced whole on every call. */
interface Fit {
  calibrated: boolean;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  v1: number;
  v2: number;
  w1: number; // axis coordinates (log10 of the value on a log axis)
  w2: number;
  log: boolean;
  orientation: Orientation;
}

function emptyFit(): Fit {
  return {
    calibrated: false,
    x1: 0,
    y1: 0,
    x2: 0,
    y2: 0,
    v1: 0,
    v2: 0,
    w1: 0,
    w2: 0,
    log: false,
    orientation: { axes: 'Y', direction: 'increasing', angle: 0 },
  };
}

export class BarAxes {
  calibration: Calibration | null = null;
  name = 'Bar';
  private fit: Fit = emptyFit();
  private log = false;
  private rotated = false;
  // Per-figure declarations: they belong to the figure, not to a calibration,
  // so calibrate() leaves them alone.
  private declaredBaseline = { has: true, value: 0 };
  private stacked = false;
  private flipped = false;
  private metadata: AxesMetadata = {};

  isCalibrated(): boolean {
    return this.fit.calibrated;
  }

  calibrate(calibration: Calibration, isLog: boolean, isRotated: boolean): boolean {
    // Every call starts from nothing. The declared flags are kept as passed so
    // a refused axes still saves what the user chose.
    this.calibration = calibration;
    this.fit = emptyFit();
    this.log = isLog;
    this.rotated = isRotated;
    const fit = this.solve(calibration, isLog, isRotated);
    if (!fit) return false;
    this.fit = fit;
    return true;
  }

  private solve(calibration: Calibration, isLog: boolean, isRotated: boolean): Fit | null {
    if (calibration.getCount() < 2) return null;
    const a = calibration.getPoint(0);
    const b = calibration.getPoint(1);
    if (!a || !b) return null;
    const v1 = parsePlainNumber(a.dy);
    const v2 = parsePlainNumber(b.dy);
    if (v1 === null || v2 === null || v1 === v2) return null;
    if (isLog && !logPositiveEndpointsUsable(v1, v2)) return null;
    // Two clicks on one pixel define no line to project onto.
    if (a.px === b.px && a.py === b.py) return null;

    let x2 = b.px;
    let y2 = b.py;
    if (!isRotated) {
      // Square the line up to whichever image axis it was meant to follow.
      if (orientationOf(a.px, a.py, x2, y2).axes === 'Y') x2 = a.px;
      else y2 = a.py;
    }
    const w = (v: number): number => (isLog ? Math.log10(v) : v);
    return {
      calibrated: true,
      x1: a.px,
      y1: a.py,
      x2,
      y2,
      v1,
      v2,
      w1: w(v1),
      w2: w(v2),
      log: isLog,
      orientation: orientationOf(a.px, a.py, x2, y2),
    };
  }

  pixelToData(pxi: number, pyi: number): number[] {
    const f = this.fit;
    const dx = f.x2 - f.x1;
    const dy = f.y2 - f.y1;
    const t = ((toPixel(pxi) - f.x1) * dx + (toPixel(pyi) - f.y1) * dy) / (dx * dx + dy * dy);
    const w = f.w1 + t * (f.w2 - f.w1);
    return [f.log ? Math.pow(10, w) : w];
  }

  dataToPixel(value: number, _unused?: number): { x: number; y: number } {
    const f = this.fit;
    const span = f.w2 - f.w1;
    if (!f.calibrated || (f.log && !(value > 0)) || span === 0) return { x: NaN, y: NaN };
    const t = ((f.log ? Math.log10(value) : value) - f.w1) / span;
    return { x: f.x1 + t * (f.x2 - f.x1), y: f.y1 + t * (f.y2 - f.y1) };
  }

  isLog(): boolean {
    return this.log;
  }

  isRotated(): boolean {
    return this.rotated;
  }

  setBaseline(has: boolean, value: number): void {
    this.declaredBaseline = { has, value: Number.isFinite(value) ? value : 0 };
  }

  hasDeclaredBaseline(): boolean {
    return this.declaredBaseline.has;
  }

  setStacked(stacked: boolean): void {
    this.stacked = stacked;
  }

  isStacked(): boolean {
    return this.stacked;
  }

  setCandlesFlipped(flipped: boolean): void {
    this.flipped = flipped;
  }

  candlesFlipped(): boolean {
    return this.flipped;
  }

  /**
   * The value bars are measured from. A third click on the category line
   * says where the bars stand; zero wins when it is on the drawn axis (within
   * a couple of pixels, or on the side of that click where the axis runs),
   * because a bar chart's baseline is zero unless the axis cannot reach it.
   */
  getBaselineValue(): number {
    const tick = this.calibration?.getPoint(2);
    if (tick) {
      const b = this.pixelToData(tick.px, tick.py)[0];
      if (b !== undefined && Number.isFinite(b)) {
        if (this.fit.log) return b;
        const f = this.fit;
        const pxPerUnit = Math.hypot(f.x2 - f.x1, f.y2 - f.y1) / Math.abs(f.v2 - f.v1);
        if (Math.abs(b) * pxPerUnit <= BASELINE_TOLERANCE_PX) return 0;
        const far = Math.abs(f.v1 - b) >= Math.abs(f.v2 - b) ? f.v1 : f.v2;
        return Math.sign(0 - b) === Math.sign(far - b) ? 0 : b;
      }
    }
    return this.declaredBaseline.value;
  }

  calculateOrientation(): Orientation {
    const f = this.fit;
    return orientationOf(f.x1, f.y1, f.x2, f.y2);
  }

  getOrientation(): Orientation {
    return { ...this.fit.orientation };
  }

  getMetadata(): AxesMetadata {
    return copyMetadata(this.metadata);
  }

  setMetadata(obj: AxesMetadata): void {
    this.metadata = copyMetadata(obj);
  }

  numCalibrationPointsRequired(): number {
    return 2;
  }

  getDimensions(): number {
    return 2;
  }

  getAxesLabels(): string[] {
    return ['Category', 'Y'];
  }
}
