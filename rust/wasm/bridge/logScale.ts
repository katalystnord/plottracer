/**
 * core/axes/logScale.ts with its work done by plottracer-core (model::axes::log_scale). Same exports; the
 * rustSwap plugin puts this file in the module's place.
 */
import * as w from './wasm';

/** A value as the core's Option: a number is Some, anything else (null, undefined, a non-number) None. */
const num = (v: unknown): number | undefined => (typeof v === 'number' ? v : undefined);

export function logEndpointsUsable(a: number | null | undefined, b: number | null | undefined): boolean {
  return w.logEndpointsUsable(num(a), num(b));
}

export function logPositiveEndpointsUsable(a: number | null | undefined, b: number | null | undefined): boolean {
  return w.logPositiveEndpointsUsable(num(a), num(b));
}
