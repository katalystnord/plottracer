/**
 * algorithms/axisTicks.ts with its work done by plottracer-core (algorithms::axis_ticks). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { DetectTicksOptions, DetectTicksResult, Point2D, TickCandidate } from '../../../algorithms/axisTicks';
import type { PixelSource } from '../../../algorithms/samplePixel';
import { bytesOf } from './marshal';
import * as w from './wasm';

export type { DetectTicksOptions, DetectTicksResult, Point2D, TickCandidate } from '../../../algorithms/axisTicks';

function args(from: Point2D, to: Point2D, outward: Point2D, o: DetectTicksOptions): [Float64Array, Float64Array] {
  const line = new Float64Array([from.x, from.y, to.x, to.y, outward.x, outward.y]);
  const opts = new Float64Array([
    o.band?.[0] ?? NaN,
    o.band?.[1] ?? NaN,
    o.minContrast ?? NaN,
    o.minDepth ?? NaN,
    o.mergeWithin ?? NaN,
    o.maxWidth ?? NaN,
  ]);
  return [line, opts];
}

function resultOf(r: ArrayLike<number>): DetectTicksResult {
  const candidates: TickCandidate[] = [];
  for (let o = 3; o < r.length; o += 4) candidates.push({ position: r[o]!, pixel: { x: r[o + 1]!, y: r[o + 2]! }, depth: r[o + 3]! });
  return { candidates, evenness: Number.isNaN(r[0]!) ? null : r[0]!, pitch: Number.isNaN(r[1]!) ? null : r[1]! };
}

export function detectAxisTicks(
  src: PixelSource,
  from: Point2D,
  to: Point2D,
  outward: Point2D,
  options: DetectTicksOptions = {},
): DetectTicksResult {
  return resultOf(w.detectAxisTicks(bytesOf(src.data), src.width, src.height, ...args(from, to, outward, options)));
}

export function findAxisTicks(
  src: PixelSource,
  from: Point2D,
  to: Point2D,
  outward: Point2D,
  options: DetectTicksOptions = {},
): DetectTicksResult & { side: 'outward' | 'inward' } {
  const r = w.findAxisTicks(bytesOf(src.data), src.width, src.height, ...args(from, to, outward, options));
  return { ...resultOf(r), side: r[2] === 1 ? 'inward' : 'outward' };
}
