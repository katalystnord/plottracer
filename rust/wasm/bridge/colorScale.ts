/**
 * algorithms/colorScale.ts with its work done by plottracer-core (algorithms::color_scale). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { RGB } from '../../../algorithms/colorFilter';
import type { ColorScale, ColorScaleRefusal, ColorValueBand, ColorValueReading } from '../../../algorithms/colorScale';
import { samplesIn } from './colorBar';
import * as w from './wasm';

export type { ColorScale, ColorScaleRefusal, ColorScaleTick, ColorValueBand, ColorValueReading } from '../../../algorithms/colorScale';
export { MIN_TICK_SEPARATION_PX } from '../../../algorithms/colorScale';

/** A scale as its samples, its geometry and ticks, and `log`. */
export function scaleIn(scale: ColorScale): [Float64Array, Float64Array, boolean] {
  const { strip, ticks } = scale;
  const [a, b] = ticks;
  const g = new Float64Array([
    strip.from.x, strip.from.y, strip.to.x, strip.to.y, strip.thickness,
    a.point.x, a.point.y, a.value, b.point.x, b.point.y, b.value,
  ]);
  return [samplesIn(strip.samples), g, scale.log];
}

const optOut = (r: ArrayLike<number>): number | null => (r.length === 1 ? r[0]! : null);

export function checkColorScale(scale: ColorScale): ColorScaleRefusal | null {
  return (w.checkColorScale(...scaleIn(scale)) as ColorScaleRefusal | undefined) ?? null;
}

export function checkColorScaleValues(a: number, b: number, log: boolean): ColorScaleRefusal | null {
  return (w.checkColorScaleValues(a, b, log) as ColorScaleRefusal | undefined) ?? null;
}

export function positionAtValue(scale: ColorScale, value: number): number | null {
  return optOut(w.positionAtValue(...scaleIn(scale), value));
}

export function valueAtParam(t: number, ta: number, tb: number, va: number, vb: number, log: boolean): number | null {
  return optOut(w.valueAtParam(t, ta, tb, va, vb, log));
}

export function valueAtPosition(scale: ColorScale, t: number): number | null {
  return optOut(w.valueAtPosition(...scaleIn(scale), t));
}

const bandOut = (r: ArrayLike<number>, o: number): ColorValueBand => ({
  value: (r[o] === 1 ? r[o + 1]! : null) as number,
  low: r[o + 2]!,
  high: r[o + 3]!,
  distance: r[o + 4]!,
});

export function readColor(scale: ColorScale, rgb: RGB): ColorValueReading | null {
  const r = w.readColor(...scaleIn(scale), new Float64Array([rgb[0], rgb[1], rgb[2]]));
  if (r.length === 0) return null;
  const rivals: ColorValueBand[] = [];
  for (let o = 6; o < r.length; o += 5) rivals.push(bandOut(r, o));
  return { ...bandOut(r, 1), atKeyLimit: r[0] === 1, rivals };
}
