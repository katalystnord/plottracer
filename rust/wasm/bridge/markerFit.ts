/**
 * algorithms/markerFit.ts with its work done by plottracer-core (algorithms::marker_fit). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { BlobPixels, FittedMarker, MarkerTemplate } from '../../../algorithms/markerFit';
import * as w from './wasm';

export type { BlobPixels, FittedMarker, MarkerTemplate } from '../../../algorithms/markerFit';
export { ONE_MARKER } from '../../../algorithms/markerFit';

/** The default share of `splitBlob`, from the TypeScript module (the core's `EXPLAINED` has the same value). */
const EXPLAINED = 0.9;

function templatesIn(templates: readonly MarkerTemplate[]): [Uint32Array, Float64Array] {
  return [Uint32Array.from(templates, (t) => t.offsets.length), Float64Array.from(templates.flatMap((t) => t.offsets.flat()))];
}

function fittedOut(r: ArrayLike<number>): FittedMarker[] {
  const out: FittedMarker[] = [];
  for (let o = 0; o < r.length; o += 3) out.push({ x: r[o]!, y: r[o + 1]!, template: r[o + 2]! });
  return out;
}

const blobIn = (b: BlobPixels): Float64Array => new Float64Array([b.area, b.bbox.minX, b.bbox.minY, b.bbox.maxX, b.bbox.maxY]);

export function templateOf(pix: readonly number[], w_: number): MarkerTemplate {
  const r = w.templateOf(Float64Array.from(pix), w_);
  const offsets: [number, number][] = [];
  for (let o = 0; o < r.length; o += 2) offsets.push([r[o]!, r[o + 1]!]);
  return { offsets };
}

export function fitMarkers(blob: readonly number[], w_: number, templates: readonly MarkerTemplate[]): FittedMarker[] {
  return fittedOut(w.fitMarkers(Float64Array.from(blob), w_, ...templatesIn(templates)));
}

export function splitBlob(
  blob: readonly number[],
  w_: number,
  templates: readonly MarkerTemplate[],
  explainedShare = EXPLAINED,
): FittedMarker[] | null {
  const r = w.splitBlob(Float64Array.from(blob), w_, ...templatesIn(templates), explainedShare);
  return r ? fittedOut(r) : null;
}

export function compactBlob(b: BlobPixels, fill = true): boolean {
  return w.compactBlob(blobIn(b), fill);
}

export function typicalMarker<B extends BlobPixels>(blobs: readonly B[], keep: (b: B) => boolean = (b) => compactBlob(b), least = 3): B | null {
  const flat = new Float64Array(blobs.length * 5);
  blobs.forEach((b, i) => flat.set(blobIn(b), i * 5));
  const i = w.typicalMarker(flat, { test: (k: number) => keep(blobs[k]!) }, least);
  return i < 0 ? null : blobs[i]!;
}
