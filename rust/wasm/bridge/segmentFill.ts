/**
 * algorithms/segmentFill.ts with its work done by plottracer-core (algorithms::segment_fill). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { FloodFillResult, Point2D } from '../../../algorithms/segmentFill';
import { bytesOf, flatPoints, pointsOf } from './marshal';
import * as w from './wasm';

export type { FloodFillResult, Point2D } from '../../../algorithms/segmentFill';

const noBounds = new Float64Array(0);

export function floodFill(
  data: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  seedX: number,
  seedY: number,
  threshold: number,
  bounds?: { x0: number; y0: number; x1: number; y1: number },
): FloodFillResult {
  const b = bounds ? new Float64Array([bounds.x0, bounds.y0, bounds.x1, bounds.y1]) : noBounds;
  const r = w.floodFill(bytesOf(data), width, height, seedX, seedY, threshold, b);
  const out = { mask: r.mask, filled: r.filled };
  r.free();
  return out;
}

export function pointsFromColumnRuns(mask: Uint8Array, width: number, height: number, gap: number = 1): Point2D[] {
  return pointsOf(w.pointsFromColumnRuns(mask, width, height, gap));
}

export function nearestNeighbourOrder(points: readonly Point2D[]): number[] {
  return Array.from(w.nearestNeighbourOrder(flatPoints(points)));
}

export function orderByNearestNeighbour(points: readonly Point2D[]): Point2D[] {
  return pointsOf(w.orderByNearestNeighbour(flatPoints(points)));
}

export function bestInsertionIndex(existing: readonly Point2D[], q: Point2D): number {
  return w.bestInsertionIndex(flatPoints(existing), q.x, q.y);
}

export function subsample(points: Point2D[], maxPoints: number): Point2D[] {
  const kept = w.subsample(points.length, maxPoints);
  if (kept.length === points.length && kept.every((k, i) => k === i)) return points;
  return Array.from(kept, (k) => points[k]!);
}
