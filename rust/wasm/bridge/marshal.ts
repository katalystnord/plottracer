/** Argument translation shared by the bridges: how a TypeScript value crosses into the wasm and back. */

/** Points as one flat `[x0, y0, x1, y1, ...]` array. */
export function flatPoints(ps: readonly { x: number; y: number }[]): Float64Array {
  const out = new Float64Array(ps.length * 2);
  ps.forEach((p, i) => {
    out[2 * i] = p.x;
    out[2 * i + 1] = p.y;
  });
  return out;
}

/** The flat array back into points. */
export function pointsOf(xy: ArrayLike<number>): { x: number; y: number }[] {
  const out: { x: number; y: number }[] = [];
  for (let i = 0; i + 1 < xy.length; i += 2) out.push({ x: xy[i]!, y: xy[i + 1]! });
  return out;
}

/** Image bytes as the Uint8Array wasm-bindgen takes, without a copy. */
export function bytesOf(src: Uint8ClampedArray | Uint8Array): Uint8Array {
  return src instanceof Uint8Array ? src : new Uint8Array(src.buffer, src.byteOffset, src.length);
}

/** NaN, the wasm side's "absent", as undefined. */
export function opt(v: number): number | undefined {
  return Number.isNaN(v) ? undefined : v;
}

/** A three-channel color, or the TypeScript's out-of-range read (`undefined` channels) for an empty result. */
export function rgbOf(c: ArrayLike<number>): [number, number, number] {
  return [c[0]!, c[1]!, c[2]!] as [number, number, number];
}
