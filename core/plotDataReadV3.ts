// Reads WebPlotDigitizer's legacy version 3 project files (the `{ "wpd": ... }`
// envelope): one axes at most, its data series, and the distance and angle
// measurements. Interoperability at the file level only.
// Written from docs/cleanroom/spec/core/plotData.md (clean-room rewrite, 2026-12-21)

import { Dataset } from './dataset.js';
import { AngleMeasurement, DistanceMeasurement } from './connectedPoints.js';
import { XYAxes } from './axes/xy.js';
import { BarAxes } from './axes/bar.js';
import { PolarAxes } from './axes/polar.js';
import { TernaryAxes } from './axes/ternary.js';
import { MapAxes } from './axes/map.js';
import { ImageAxes } from './axes/image.js';
import type { PlotData } from './plotData.js';
import { calibrationFrom, type AnyAxes } from './plotDataAxes.js';
import type { PreV4Data } from './plotDataFormat.js';

/** The single axes a version 3 file describes, or null for a type this
 * format did not have (its series still load, bound to nothing). */
function legacyAxes(wpd: PreV4Data): AnyAxes | null {
  const params = wpd.axesParameters ?? {};
  const cal = (dims: number) => calibrationFrom(wpd.calibration, dims);
  switch (wpd.axesType) {
    case 'XYAxes': {
      const a = new XYAxes();
      a.calibrate(cal(2), Boolean(params['isLogX']), Boolean(params['isLogY']), false);
      return a;
    }
    case 'BarAxes': {
      const a = new BarAxes();
      a.calibrate(cal(2), Boolean(params['isLog']), false);
      return a;
    }
    case 'PolarAxes': {
      const a = new PolarAxes();
      a.calibrate(cal(2), Boolean(params['isDegrees']), Boolean(params['isClockwise']), false, true);
      return a;
    }
    case 'TernaryAxes': {
      const a = new TernaryAxes();
      a.calibrate(cal(3), Boolean(params['isRange100']));
      return a;
    }
    case 'MapAxes': {
      const a = new MapAxes();
      a.calibrate(cal(2), params['scaleLength'] as number, params['unitString'] as string, 'top-left', 0);
      return a;
    }
    case 'ImageAxes': {
      const a = new ImageAxes();
      a.calibrate();
      return a;
    }
    default:
      return null;
  }
}

function isCoordinate(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v);
}

/** Returns false when the file cannot be read; throws on a missing required
 * part, which the caller also reports as false. */
export function readVersion3(plot: PlotData, wpd: PreV4Data): boolean {
  if (wpd.axesType === undefined || wpd.axesType === null) return true;
  const missing = (v: unknown) => v === undefined || v === null;
  if (wpd.axesType !== 'ImageAxes' && (missing(wpd.calibration) || missing(wpd.axesParameters))) return false;

  const axes = legacyAxes(wpd);
  if (axes) plot.addAxes(axes);

  for (const series of wpd.dataSeries ?? []) {
    const ds = new Dataset();
    ds.name = series.name;
    if (!Array.isArray(series.metadataKeys)) throw new Error(`series "${series.name}" without metadataKeys`);
    const keys = series.metadataKeys.map((k) => k.toLowerCase());
    const firstKey = keys[0];
    if (firstKey !== undefined) ds.setMetadataKeys(keys);
    for (const p of series.data) {
      if (!isCoordinate(p.x) || !isCoordinate(p.y)) continue;
      if (firstKey === undefined) {
        ds.addPixel(p.x, p.y);
      } else {
        // Only the first key and value were ever meaningful in this format.
        const value = Array.isArray(p.metadata) ? p.metadata[0] : undefined;
        ds.addPixel(p.x, p.y, { [firstKey]: value });
      }
    }
    plot.addDataset(ds);
    plot.setAxesForDataset(ds, axes);
  }

  if (!missing(wpd.distanceMeasurementData)) {
    const ms = new DistanceMeasurement();
    for (const c of wpd.distanceMeasurementData as number[][]) ms.addConnection(c);
    plot.addMeasurement(ms);
    if (axes instanceof MapAxes) plot.setAxesForMeasurement(ms, axes);
  }
  if (!missing(wpd.angleMeasurementData)) {
    const ms = new AngleMeasurement();
    for (const c of wpd.angleMeasurementData as number[][]) ms.addConnection(c);
    plot.addMeasurement(ms);
  }
  return true;
}
