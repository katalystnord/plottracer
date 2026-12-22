/**
 * core/exportPrecision.ts with its work done by plottracer-core (model::export_precision). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { DataMappableAxes, PixelReadableAxes, PrecisionMode, ValueRounder } from '../../../core/exportPrecision';
import { axes2 } from './marshal';
import * as w from './wasm';

export type { DataMappableAxes, PixelReadableAxes, PrecisionMode, ValueRounder } from '../../../core/exportPrecision';

const noAxes = axes2({ pixelToData: () => [] });

export function halfPixelResolution(axes: PixelReadableAxes, px: number, py: number): number[] {
  return Array.from(w.halfPixelResolution(axes2(axes), px, py));
}

export function roundToResolution(v: number, halfStep: number): number {
  return w.roundToResolution(v, halfStep);
}

export function resolutionAtData(axes: DataMappableAxes, coords: number[]): number[] {
  return Array.from(w.resolutionAtData(axes2(axes), Float64Array.from(coords)));
}

export const FULL_PRECISION_ROUNDER: ValueRounder = {
  at: (c, d) => w.rounderAt(noAxes, true, Float64Array.from(c), d),
  scalarAt: (v, c, d) => w.rounderScalarAt(noAxes, true, v, Float64Array.from(c), d),
};

export function makeRounder(axes: DataMappableAxes, mode: PrecisionMode): ValueRounder {
  // the core's Full rounder is one value, as the TypeScript's is one object
  if (mode === 'full') return FULL_PRECISION_ROUNDER;
  const a = axes2(axes);
  return {
    scalarAt: (v, c, d) => w.rounderScalarAt(a, false, v, Float64Array.from(c), d),
    at: (c, d) => w.rounderAt(a, false, Float64Array.from(c), d),
  };
}
