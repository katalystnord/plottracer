/**
 * algorithms/blobDetect.ts with its work done by plottracer-core (algorithms::blob_detect). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { Blob, BlobDetectOptions } from '../../../algorithms/blobDetect';
import type { Point2D } from '../../../algorithms/segmentFill';
import { blobsIn, blobsOut, pointsOf } from './marshal';
import * as w from './wasm';

export type { Blob, BlobDetectOptions } from '../../../algorithms/blobDetect';

export function detectBlobs(mask: Uint8Array, width: number, height: number, opts: BlobDetectOptions = {}): Blob[] {
  const r = w.detectBlobs(mask, width, height, opts.trackMembership === true, opts.minDiameter ?? NaN, opts.maxDiameter ?? NaN);
  return blobsOut(r);
}

export function markerCentres(
  blob: Blob,
  width: number,
  opts: { radius?: number; keep?: number; minDiameter?: number } = {},
): Point2D[] {
  const { meta, members } = blobsIn([blob]);
  return pointsOf(w.markerCentres(meta, members, width, opts.radius ?? NaN, opts.keep ?? NaN, opts.minDiameter ?? NaN));
}
