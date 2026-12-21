// First stage of automatic extraction: mark, pixel by pixel, which pixels of
// an RGBA image are within a Euclidean RGB distance of a target color (or, in
// background mode, are not), as a one-byte-per-pixel 0/1 mask with a count.
// Also paints such a mask as a translucent RGBA overlay for the preview.
// Pure and canvas-free.
// Written from docs/cleanroom/spec/algorithms/colorFilter.md (clean-room rewrite, 2026-12-21)

export type RGB = readonly [number, number, number];
export type ColorFilterMode = 'foreground' | 'background';

export interface FilterRegion {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ColorFilterResult {
  mask: Uint8Array;
  count: number;
}

/** Integer column and row bounds [x0, x1) by [y0, y1) a region covers, clipped to the image. */
function regionBounds(width: number, height: number, region?: FilterRegion) {
  if (!region) return { x0: 0, x1: width, y0: 0, y1: height };
  // Both ends floor, so a region starting mid-pixel still begins at that pixel's column.
  return {
    x0: Math.max(0, Math.floor(region.x)),
    x1: Math.min(width, Math.floor(region.x + region.width)),
    y0: Math.max(0, Math.floor(region.y)),
    y1: Math.min(height, Math.floor(region.y + region.height)),
  };
}

export function colorFilter(
  src: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  target: RGB,
  tolerance: number,
  mode: ColorFilterMode = 'foreground',
  region?: FilterRegion,
): ColorFilterResult {
  const mask = new Uint8Array(width * height);
  const { x0, x1, y0, y1 } = regionBounds(width, height, region);
  // Compare squared distances; squaring also makes the tolerance's sign irrelevant,
  // and a NaN tolerance makes nothing close.
  const limit = tolerance * tolerance;
  const wantClose = mode === 'foreground';
  const [tr, tg, tb] = target;
  let count = 0;
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) {
      const p = y * width + x;
      const o = p * 4;
      if (src[o + 3] === 0) continue; // fully transparent pixels never count
      // Bytes missing from a short `src` read as undefined: never close, never transparent.
      const dr = src[o]! - tr;
      const dg = src[o + 1]! - tg;
      const db = src[o + 2]! - tb;
      const close = dr * dr + dg * dg + db * db <= limit;
      if (close === wantClose) {
        mask[p] = 1;
        count++;
      }
    }
  }
  return { mask, count };
}

/** A transparent RGBA image with `rgba` wherever the mask entry is non-zero. */
export function maskToRGBA(
  mask: Uint8Array,
  width: number,
  height: number,
  rgba: readonly [number, number, number, number],
): Uint8ClampedArray {
  const n = width * height;
  const out = new Uint8ClampedArray(n * 4);
  const end = Math.min(n, mask.length);
  for (let p = 0; p < end; p++) {
    if (mask[p]) out.set(rgba, p * 4);
  }
  return out;
}
