/**
 * algorithms/interpolate.ts with its work done by plottracer-core (algorithms::interpolate). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { OrderedSample } from '../../../algorithms/interpolate';
import type { Point2D } from '../../../algorithms/segmentFill';
import { flatPoints } from './marshal';
import * as w from './wasm';

export type { OrderedSample } from '../../../algorithms/interpolate';

export function interpolateCurveOrdered(anchors: readonly Point2D[], spacing = 4): OrderedSample[] {
  const r = w.interpolateCurveOrdered(flatPoints(anchors), spacing);
  const out: OrderedSample[] = [];
  for (let i = 0; i < r.length; i += 3) out.push({ x: r[i]!, y: r[i + 1]!, anchor: r[i + 2] === 1 });
  return out;
}
