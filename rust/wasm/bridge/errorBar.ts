/**
 * algorithms/errorBar.ts with its work done by plottracer-core (algorithms::error_bar). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { ErrorBarCorner, ErrorBarPoint, ErrorCapSeries, ErrorRole } from '../../../algorithms/errorBar';
import { barsOut, flatPoints } from './marshal';
import * as w from './wasm';

export type { ErrorBarCorner, ErrorBarPoint, ErrorCapSeries, ErrorRole } from '../../../algorithms/errorBar';
export { ERROR_ROLES, ROLE_FIELD } from '../../../algorithms/errorBar';

export function matchCapToDatum(data: readonly ErrorBarCorner[], cap: ErrorBarCorner, role: ErrorRole): number {
  return w.matchCapToDatum(flatPoints(data), cap.x, cap.y, role);
}

export function resolveErrorBars(data: readonly ErrorBarCorner[], series: readonly ErrorCapSeries[]): ErrorBarPoint[] {
  const roles = series.map((s) => s.role);
  const counts = Uint32Array.from(series, (s) => s.caps.length);
  const caps = flatPoints(series.flatMap((s) => s.caps));
  return barsOut(w.resolveErrorBars(flatPoints(data), roles, counts, caps));
}
