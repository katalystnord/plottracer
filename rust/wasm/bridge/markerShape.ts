/**
 * algorithms/markerShape.ts with its work done by plottracer-core (algorithms::marker_shape). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { MarkerShape } from '../../../algorithms/markerShape';
import * as w from './wasm';

export type { MarkerShape } from '../../../algorithms/markerShape';
export { SAME_MARKER } from '../../../algorithms/markerShape';

const shapeIn = (s: MarkerShape): Float64Array => Float64Array.from([s.size, s.fill, s.mass, s.area, ...s.reach]);

export function markerShape(pix: readonly number[], w_: number): MarkerShape | null {
  const r = w.markerShape(Float64Array.from(pix), w_);
  if (r.length === 0) return null;
  return { size: r[0]!, reach: Array.from(r.subarray(4)), fill: r[1]!, mass: r[2]!, area: r[3]! };
}

export function markerDistance(a: MarkerShape, b: MarkerShape): number {
  return w.markerDistance(shapeIn(a), shapeIn(b));
}
