// How each axes type travels in a version 4 project file: the flags written
// next to its calibration points, and how an entry is turned back into a
// calibrated axes object. Writing and reading sit side by side per type so the
// two directions are easy to check against each other.
// Written from docs/cleanroom/spec/core/plotData.md (clean-room rewrite, 2026-12-21)

import { Calibration } from './calibration.js';
import { XYAxes } from './axes/xy.js';
import { BarAxes } from './axes/bar.js';
import { PolarAxes } from './axes/polar.js';
import { TernaryAxes } from './axes/ternary.js';
import { MapAxes, type OriginLocation } from './axes/map.js';
import { ImageAxes } from './axes/image.js';
import { CircularChartRecorderAxes, type RotationDirection, type RotationTime } from './axes/circularChartRecorder.js';
import { SpiderAxes } from './axes/spider.js';
import { PieAxes } from './axes/pie.js';
import type { SerializedAxesData, SerializedCalibrationPoint } from './plotDataFormat.js';

export type AnyAxes =
  | XYAxes
  | BarAxes
  | PolarAxes
  | TernaryAxes
  | MapAxes
  | ImageAxes
  | CircularChartRecorderAxes
  | SpiderAxes
  | PieAxes;

/** The `type` strings the loader builds; any other axes entry is skipped. */
export const DESERIALIZED_AXES_TYPES: ReadonlySet<string> = new Set([
  'XYAxes',
  'BarAxes',
  'PolarAxes',
  'TernaryAxes',
  'MapAxes',
  'SpiderAxes',
  'PieAxes',
  'ImageAxes',
  'CircularChartRecorderAxes',
]);

export function axesTypeName(ax: AnyAxes): string {
  if (ax instanceof XYAxes) return 'XYAxes';
  if (ax instanceof BarAxes) return 'BarAxes';
  if (ax instanceof PolarAxes) return 'PolarAxes';
  if (ax instanceof TernaryAxes) return 'TernaryAxes';
  if (ax instanceof MapAxes) return 'MapAxes';
  if (ax instanceof ImageAxes) return 'ImageAxes';
  if (ax instanceof CircularChartRecorderAxes) return 'CircularChartRecorderAxes';
  if (ax instanceof SpiderAxes) return 'SpiderAxes';
  return 'PieAxes';
}

/** The type-specific flags, in the order they are written. */
export function axesFlags(ax: AnyAxes): Partial<SerializedAxesData> {
  if (ax instanceof XYAxes) return { isLogX: ax.isLogX(), isLogY: ax.isLogY(), noRotation: ax.noRotation() };
  if (ax instanceof BarAxes) {
    return {
      isLog: ax.isLog(),
      isRotated: ax.isRotated(),
      hasBaseline: ax.hasDeclaredBaseline(),
      baselineValue: ax.getBaselineValue(),
      isStacked: ax.isStacked(),
      candlesFlipped: ax.candlesFlipped(),
    };
  }
  if (ax instanceof PolarAxes) {
    return {
      isDegrees: ax.isThetaDegrees(),
      isClockwise: ax.isThetaClockwise(),
      isLog: ax.isRadialLog(),
      isCircular: ax.isCircularPlot(),
    };
  }
  if (ax instanceof TernaryAxes) return { isRange100: ax.isRange100() };
  if (ax instanceof MapAxes) {
    return {
      scaleLength: ax.getScaleLength(),
      unitString: ax.getUnits(),
      originLocation: ax.getOriginLocation(),
      imageHeight: ax.getImageHeight(),
    };
  }
  if (ax instanceof CircularChartRecorderAxes) {
    return {
      startTime: ax.getStartTime(),
      rotationTime: ax.getRotationTime(),
      rotationDirection: ax.getRotationDirection(),
    };
  }
  if (ax instanceof SpiderAxes) return { isLog: ax.isLog() };
  return {};
}

/**
 * The calibration points of an axes as written to the file. An axes that
 * holds no calibration at all (never calibrated) writes an empty list rather
 * than failing the whole save.
 */
export function calibrationPointsOf(ax: AnyAxes): SerializedCalibrationPoint[] {
  const cal = ax.calibration;
  const out: SerializedCalibrationPoint[] = [];
  if (!cal) return out;
  for (let i = 0; i < cal.getCount(); i++) {
    const p = cal.getPoint(i);
    if (p) out.push({ px: p.px, py: p.py, dx: p.dx, dy: p.dy, dz: p.dz });
  }
  return out;
}

export function calibrationFrom(points: readonly SerializedCalibrationPoint[] | undefined, dims: number): Calibration {
  const cal = new Calibration(dims);
  for (const p of points ?? []) {
    cal.addPoint(p.px, p.py, p.dx as string, p.dy as string, p.dz as string);
  }
  return cal;
}

function numberOr(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

/** Builds and calibrates one axes from a version 4 entry, or returns null for
 * a type the loader does not know. A refused calibration still yields the
 * axes (it keeps its points), so nothing the user clicked is lost. */
export function axesFromEntry(e: SerializedAxesData): AnyAxes | null {
  const dims = e.type === 'TernaryAxes' || e.type === 'SpiderAxes' ? 3 : 2;
  const cal = (): Calibration => calibrationFrom(e.calibrationPoints, dims);
  let ax: AnyAxes;
  switch (e.type) {
    case 'XYAxes': {
      const a = new XYAxes();
      a.calibrate(cal(), Boolean(e.isLogX), Boolean(e.isLogY), Boolean(e.noRotation));
      ax = a;
      break;
    }
    case 'BarAxes': {
      const a = new BarAxes();
      // isRotated passes through uncoerced (listed for David in differences.md).
      a.calibrate(cal(), Boolean(e.isLog), e.isRotated ?? false);
      const declared = e.hasBaseline === undefined || e.hasBaseline === null ? true : Boolean(e.hasBaseline);
      a.setBaseline(declared, numberOr(e.baselineValue, 0));
      a.setStacked(Boolean(e.isStacked));
      a.setCandlesFlipped(Boolean(e.candlesFlipped));
      ax = a;
      break;
    }
    case 'PolarAxes': {
      const a = new PolarAxes();
      // Every file from before the flag, WebPlotDigitizer's included, is circular.
      const circular = e.isCircular === undefined ? true : Boolean(e.isCircular);
      a.calibrate(cal(), Boolean(e.isDegrees), Boolean(e.isClockwise), Boolean(e.isLog), circular);
      ax = a;
      break;
    }
    case 'TernaryAxes': {
      const a = new TernaryAxes();
      a.calibrate(cal(), Boolean(e.isRange100));
      ax = a;
      break;
    }
    case 'MapAxes': {
      const a = new MapAxes();
      const origin: OriginLocation = e.originLocation ?? 'top-left';
      const height = e.imageHeight !== undefined && e.imageHeight !== null ? parseInt(String(e.imageHeight), 10) : 0;
      a.calibrate(cal(), e.scaleLength as number, e.unitString, origin, height);
      ax = a;
      break;
    }
    case 'SpiderAxes': {
      const a = new SpiderAxes();
      a.calibrate(cal(), Boolean(e.isLog));
      ax = a;
      break;
    }
    case 'PieAxes': {
      const a = new PieAxes();
      const meta = e.metadata ?? {};
      const total = parseFloat(String(meta['pieTotal'] ?? '100'));
      const sweep = parseFloat(String(meta['pieSweep'] ?? '360'));
      const tilted = String(meta['pieTilted'] ?? 'false') === 'true';
      a.calibrate(cal(), total, sweep, tilted);
      ax = a;
      break;
    }
    case 'ImageAxes': {
      const a = new ImageAxes();
      a.calibrate();
      ax = a;
      break;
    }
    case 'CircularChartRecorderAxes': {
      const a = new CircularChartRecorderAxes();
      const time: RotationTime = e.rotationTime ?? 'week';
      const direction: RotationDirection = e.rotationDirection ?? 'anticlockwise';
      a.calibrate(cal(), e.startTime as string, time, direction);
      ax = a;
      break;
    }
    default:
      return null;
  }
  ax.name = e.name;
  if (e.metadata !== undefined) ax.setMetadata(e.metadata);
  return ax;
}
