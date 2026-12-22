/**
 * core/measurementValues.ts with its work done by plottracer-core (model::measurement_values). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { MeasureContext, MeasurementValue, MeasureTool, Point2D } from '../../../core/measurementValues';
import { axes2, flatPoints } from './marshal';
import * as w from './wasm';

export type {
  MeasureContext,
  MeasurementValue,
  MeasureScale,
  MeasureTool,
  Point2D,
  RecordedMeasureTool,
} from '../../../core/measurementValues';
export { RECORDED_MEASURE_TOOLS } from '../../../core/measurementValues';

export function measurementValue(tool: MeasureTool, points: readonly Point2D[], ctx: MeasureContext = {}): MeasurementValue | null {
  const r = w.measurementValue(
    tool,
    flatPoints(points),
    ctx.scale ? ctx.scale.unitPerPx : NaN,
    ctx.scale ? ctx.scale.unit : undefined,
    ctx.axes ? axes2(ctx.axes) : undefined,
  );
  const out = r.some ? { fields: r.fields, values: Array.from(r.values), unit: r.unit } : null;
  r.free();
  return out;
}

export function slopeDeltas(
  points: readonly Point2D[],
  axes: { pixelToData(px: number, py: number): number[] } | null | undefined,
): { dx: number; dy: number } | null {
  const r = w.slopeDeltas(flatPoints(points), axes ? axes2(axes) : undefined);
  return r.length === 2 ? { dx: r[0]!, dy: r[1]! } : null;
}

export function measurementPixelValue(tool: MeasureTool, points: readonly Point2D[]): number | null {
  const r = w.measurementPixelValue(tool, flatPoints(points));
  return r.length === 1 ? r[0]! : null;
}
