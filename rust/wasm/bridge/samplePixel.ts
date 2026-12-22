/**
 * algorithms/samplePixel.ts with its work done by plottracer-core (algorithms::sample_pixel). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { RGB } from '../../../algorithms/colorFilter';
import type { PixelSource } from '../../../algorithms/samplePixel';
import { bytesOf, rgbOf } from './marshal';
import * as w from './wasm';

export type { PixelSource } from '../../../algorithms/samplePixel';

export function samplePixelRgb(image: PixelSource, x: number, y: number): RGB {
  return rgbOf(w.samplePixelRgb(bytesOf(image.data), image.width, image.height, x, y));
}

export function sampleInkRgb(image: PixelSource, x: number, y: number, radius = 3): RGB {
  return rgbOf(w.sampleInkRgb(bytesOf(image.data), image.width, image.height, x, y, radius));
}
