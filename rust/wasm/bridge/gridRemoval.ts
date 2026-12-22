/**
 * algorithms/gridRemoval.ts with its work done by plottracer-core (algorithms::grid_removal). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { GridRemovalResult, RGB } from '../../../algorithms/gridRemoval';
import { bytesOf } from './marshal';
import * as w from './wasm';

export type { GridRemovalResult, RGB } from '../../../algorithms/gridRemoval';

export function removeGridLinesOp(
  src: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  gridRGB: RGB,
  replaceRGB: RGB,
  tolerance: number,
): GridRemovalResult {
  const d = w.removeGridLinesOp(bytesOf(src), width, height, ...gridRGB, ...replaceRGB, tolerance);
  return { data: new Uint8ClampedArray(d.buffer, d.byteOffset, d.length), width, height, keepZoom: true };
}

export function hexToRGB(hex: string): RGB | null {
  const c = w.hexToRGB(hex);
  return c.length === 3 ? [c[0]!, c[1]!, c[2]!] : null;
}
