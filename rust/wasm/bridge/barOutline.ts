/**
 * algorithms/barOutline.ts with its work done by plottracer-core (algorithms::bar_outline). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { Box } from '../../../algorithms/barOutline';
import { bytesOf } from './marshal';
import * as w from './wasm';

export type { Box } from '../../../algorithms/barOutline';
export { MAX_OUTLINE_PX } from '../../../algorithms/barOutline';

export function extendAcrossOutline(
  data: Uint8Array | Uint8ClampedArray,
  width: number,
  height: number,
  box: Box,
  categoryAxis: 'x' | 'y',
  fillLuma: number,
): Box {
  const b = new Float64Array([box.minX, box.minY, box.maxX, box.maxY]);
  const [minX, minY, maxX, maxY] = w.extendAcrossOutline(bytesOf(data), width, height, b, categoryAxis, fillLuma);
  return { minX: minX!, minY: minY!, maxX: maxX!, maxY: maxY! };
}
