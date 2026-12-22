/**
 * algorithms/colorFilter.ts with its work done by plottracer-core (algorithms::color_filter). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { ColorFilterMode, ColorFilterResult, FilterRegion, RGB } from '../../../algorithms/colorFilter';
import * as w from './wasm';

export type { ColorFilterMode, ColorFilterResult, FilterRegion, RGB } from '../../../algorithms/colorFilter';

const noRegion = new Float64Array(0);

export function colorFilter(
  src: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  target: RGB,
  tolerance: number,
  mode: ColorFilterMode = 'foreground',
  region?: FilterRegion,
): ColorFilterResult {
  const r = w.colorFilter(
    src instanceof Uint8Array ? src : new Uint8Array(src.buffer, src.byteOffset, src.length),
    width,
    height,
    target[0],
    target[1],
    target[2],
    tolerance,
    mode === 'background',
    region ? new Float64Array([region.x, region.y, region.width, region.height]) : noRegion,
  );
  const out = { mask: r.mask, count: r.count };
  r.free();
  return out;
}

export function maskToRGBA(
  mask: Uint8Array,
  width: number,
  height: number,
  rgba: readonly [number, number, number, number],
): Uint8ClampedArray {
  const b = w.maskToRGBA(mask, width, height, rgba[0], rgba[1], rgba[2], rgba[3]);
  return new Uint8ClampedArray(b.buffer, b.byteOffset, b.length);
}
