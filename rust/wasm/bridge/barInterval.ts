/**
 * core/barInterval.ts with its work done by plottracer-core (model::bar_interval). Same exports and types; the
 * rustSwap plugin puts this file in the module's place.
 */
import type { BarEnd, BarInterval } from '../../../core/barInterval';
import type { PixelReadableAxes } from '../../../core/exportPrecision';
import { axes2 } from './marshal';
import * as w from './wasm';

export type { BarEnd, BarInterval } from '../../../core/barInterval';
export { BASELINE_TOLERANCE_PX } from '../../../core/barInterval';

function intervalOf(r: ArrayLike<number>): BarInterval | null {
  return r.length === 5 ? { min: r[0]!, max: r[1]!, near: r[2]!, far: r[3]!, onBaseline: r[4] === 1 } : null;
}

export function nearEndIsFirst(v1: number, v2: number, baseline: number): boolean {
  return w.nearEndIsFirst(v1, v2, baseline);
}

export function barInterval(v1: number, v2: number, baseline: number, resolution: number): BarInterval | null {
  return intervalOf(w.barInterval(v1, v2, baseline, resolution));
}

export function barSeating(a: BarEnd, b: BarEnd, baseline: number, axes: PixelReadableAxes): BarInterval | null {
  const end = (e: BarEnd) => new Float64Array([e.value, e.px, e.py]);
  return intervalOf(w.barSeating(end(a), end(b), baseline, axes2(axes)));
}
