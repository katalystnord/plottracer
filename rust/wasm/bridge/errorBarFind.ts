/**
 * algorithms/errorBarFind.ts with its work done by plottracer-core (algorithms::error_bar_find). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { ErrorEnd, Point2D, RasterImage, RGB } from '../../../algorithms/errorBarFind';
import { bytesOf } from './marshal';
import * as w from './wasm';

export type { ErrorEnd, Point2D, RasterImage, RGB } from '../../../algorithms/errorBarFind';

function endOf(r: ArrayLike<number>, o: number): ErrorEnd {
  if (r[o] === 1) return { kind: 'found', end: { x: r[o + 1]!, y: r[o + 2]! }, capped: r[o + 3] === 1 };
  return { kind: 'absent', why: r[o] === 2 ? 'runs-on' : 'no-stem' };
}

export function findErrorEnd(img: RasterImage, datum: Point2D, dir: Point2D, paper: RGB, maxLength: number): ErrorEnd {
  const r = w.findErrorEnd(bytesOf(img.data), img.width, img.height, datum.x, datum.y, dir.x, dir.y, Float64Array.from(paper), maxLength);
  return endOf(r, 0);
}

export function findErrorEnds(
  img: RasterImage,
  datum: Point2D,
  dir: Point2D,
  paper: RGB,
  maxForward: number,
  maxBack: number,
): [ErrorEnd, ErrorEnd] {
  const r = w.findErrorEnds(bytesOf(img.data), img.width, img.height, datum.x, datum.y, dir.x, dir.y, Float64Array.from(paper), maxForward, maxBack);
  return [endOf(r, 0), endOf(r, 4)];
}
