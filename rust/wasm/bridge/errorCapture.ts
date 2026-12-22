/**
 * algorithms/errorCapture.ts with its work done by plottracer-core (algorithms::error_capture). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { ErrorRole } from '../../../algorithms/errorBar';
import type { DataPixelMapping, Point2D } from '../../../algorithms/errorCapture';
import { flatPoints } from './marshal';
import * as w from './wasm';

export type { DataPixelMapping, Point2D } from '../../../algorithms/errorCapture';

const pointOf = (r: ArrayLike<number>): Point2D => ({ x: r[0]!, y: r[1]! });

export function roleFromDrag(datumPixel: Point2D, capPixel: Point2D): ErrorRole | null {
  return (w.roleFromDrag(datumPixel.x, datumPixel.y, capPixel.x, capPixel.y) as ErrorRole | undefined) ?? null;
}

export function oppositeRole(role: ErrorRole): ErrorRole {
  return w.oppositeRole(role) as ErrorRole;
}

export function capFreeDirection(axes: DataPixelMapping, datumPixel: Point2D, role: ErrorRole): Point2D | null {
  const bridge = {
    toData: (x: number, y: number) => Float64Array.from(axes.pixelToData(x, y)),
    toPixel: (x: number, y: number) => {
      const p = axes.dataToPixel(x, y);
      return new Float64Array([p.x, p.y]);
    },
  };
  const r = w.capFreeDirection(bridge, datumPixel.x, datumPixel.y, role);
  return r.length === 2 ? pointOf(r) : null;
}

export function freeAxisFor(role: ErrorRole): 'x' | 'y' {
  return w.freeAxisFor(role) as 'x' | 'y';
}

export function constrainCap(datumPixel: Point2D, capPixel: Point2D, direction: Point2D | null): Point2D {
  if (!direction) return capPixel; // the Rust answers the cap itself; this keeps it the caller's own object
  const dir = new Float64Array([direction.x, direction.y]);
  return pointOf(w.constrainCap(datumPixel.x, datumPixel.y, capPixel.x, capPixel.y, dir));
}

export function mirrorCap(datumPixel: Point2D, capPixel: Point2D): Point2D {
  return pointOf(w.mirrorCap(datumPixel.x, datumPixel.y, capPixel.x, capPixel.y));
}

export function nearestPixel(
  candidates: readonly Point2D[],
  pixel: Point2D,
  maxDistance: number,
  skip?: (index: number) => boolean,
): { index: number; point: Point2D } | null {
  const i = w.nearestPixel(flatPoints(candidates), pixel.x, pixel.y, maxDistance, skip ? { test: skip } : undefined);
  return i < 0 ? null : { index: i, point: candidates[i]! };
}

export function errorSeriesName(base: string, role: ErrorRole): string {
  return w.errorSeriesName(base, role);
}

export function errorSeriesBase(name: string, role: ErrorRole): string {
  return w.errorSeriesBase(name, role);
}
