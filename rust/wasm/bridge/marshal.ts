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

/** Numbers per blob in a blob list (see plottracer-wasm's marshal.rs). */
const BLOB_STRIDE = 9;

interface BlobShape {
  centroid: { x: number; y: number };
  area: number;
  diameter: number;
  bbox: { minX: number; minY: number; maxX: number; maxY: number };
  members?: Int32Array;
}

/** Blobs into the wasm: nine numbers each and their members concatenated. */
export function blobsIn(blobs: readonly BlobShape[]): { meta: Float64Array; members: Int32Array } {
  const meta = new Float64Array(blobs.length * BLOB_STRIDE);
  let total = 0;
  for (const b of blobs) total += b.members?.length ?? 0;
  const members = new Int32Array(total);
  let at = 0;
  blobs.forEach((b, i) => {
    const o = i * BLOB_STRIDE;
    // a caller may hand over a partial blob (only the bbox a reader needs); what is missing crosses as NaN
    meta.set([b.centroid?.x ?? NaN, b.centroid?.y ?? NaN, b.area ?? NaN, b.diameter ?? NaN, b.bbox.minX, b.bbox.minY, b.bbox.maxX, b.bbox.maxY], o);
    meta[o + 8] = b.members ? b.members.length : -1;
    if (b.members) {
      members.set(b.members, at);
      at += b.members.length;
    }
  });
  return { meta, members };
}

/** A BlobList from the wasm back into blobs; frees it. */
export function blobsOut(list: { meta: Float64Array; members: Int32Array; free(): void }): BlobShape[] {
  const meta = list.meta;
  const members = list.members;
  list.free();
  const out: BlobShape[] = [];
  let at = 0;
  for (let o = 0; o < meta.length; o += BLOB_STRIDE) {
    const b: BlobShape = {
      centroid: { x: meta[o]!, y: meta[o + 1]! },
      area: meta[o + 2]!,
      diameter: meta[o + 3]!,
      bbox: { minX: meta[o + 4]!, minY: meta[o + 5]!, maxX: meta[o + 6]!, maxY: meta[o + 7]! },
    };
    const n = meta[o + 8]!;
    if (n >= 0) {
      b.members = members.slice(at, at + n);
      at += n;
    }
    out.push(b);
  }
  return out;
}

/** A Dataset reduced to its pixels and, when it has slots, its tuples: the seam getFitPoints is ported through. */
export function datasetSeam(dataset: {
  getAllPixels(): { x: number; y: number }[];
  hasSlots(): boolean;
  getAllTuples(): (number | null)[][];
}): { pixels: Float64Array; hasSlots: boolean; lengths: Uint32Array; entries: Int32Array } {
  const pixels = flatPoints(dataset.getAllPixels());
  const hasSlots = dataset.hasSlots();
  const tuples = hasSlots ? dataset.getAllTuples() : [];
  const lengths = Uint32Array.from(tuples, (t) => t.length);
  const entries = tupleEntries(tuples);
  return { pixels, hasSlots, lengths, entries };
}

/** An axes object as the wasm's PointMap: `map(x, y)` is its pixelToData. */
export function pixelToDataMap(axes: { pixelToData(x: number, y: number): number[] }): { map(x: number, y: number): Float64Array } {
  return { map: (x, y) => Float64Array.from(axes.pixelToData(x, y)) };
}

/** Numbers per error bar (see plottracer-wasm's marshal.rs, bars_flat). */
const BAR_STRIDE = 9;
const BAR_FIELDS = ['y', 'yUpper', 'yLower', 'xLeft', 'xRight', 'tupleIndex', 'valueIndex'] as const;

interface BarShape {
  x: number;
  y?: number;
  yUpper?: number;
  yLower?: number;
  xLeft?: number;
  xRight?: number;
  tupleIndex?: number;
  valueIndex?: number;
}

/** Error bars into the wasm: x, the seven optional fields (NaN when absent) and a mask of the present ones. */
export function barsIn(bars: readonly BarShape[]): Float64Array {
  const out = new Float64Array(bars.length * BAR_STRIDE);
  bars.forEach((b, i) => {
    const o = i * BAR_STRIDE;
    out[o] = b.x;
    let mask = 0;
    BAR_FIELDS.forEach((f, k) => {
      const v = b[f];
      if (v !== undefined) mask |= 1 << k;
      out[o + 1 + k] = v ?? NaN;
    });
    out[o + 8] = mask;
  });
  return out;
}

/** Error bars from the wasm, with only the present fields set. */
export function barsOut(flat: ArrayLike<number>): BarShape[] {
  const out: BarShape[] = [];
  for (let o = 0; o < flat.length; o += BAR_STRIDE) {
    const bar: BarShape = { x: flat[o]! };
    const mask = flat[o + 8]!;
    BAR_FIELDS.forEach((f, k) => {
      if (mask & (1 << k)) bar[f] = flat[o + 1 + k]!;
    });
    out.push(bar);
  }
  return out;
}

/** Tuples as their lengths and their entries concatenated, -1 for an empty slot. */
/**
 * Every slot of every tuple, an empty one as -1. A capture writes a slot by index, so a tuple can be SPARSE: `flat()`
 * would skip its holes while `length` counts them, and the entries would fall short of the lengths. `Array.from`
 * visits holes as undefined.
 */
function tupleEntries(tuples: readonly (readonly (number | null | undefined)[])[]): Int32Array {
  return Int32Array.from(tuples.flatMap((t) => Array.from(t, (e) => e ?? -1)));
}

export function tuplesIn(tuples: readonly (readonly (number | null | undefined)[])[]): { lengths: Uint32Array; entries: Int32Array } {
  return {
    lengths: Uint32Array.from(tuples, (t) => t.length),
    entries: tupleEntries(tuples),
  };
}

/** Lists as their lengths and their items concatenated. */
export function listsIn<T>(lists: readonly (readonly T[])[]): { counts: Uint32Array; items: T[] } {
  return { counts: Uint32Array.from(lists, (l) => l.length), items: lists.flat() as T[] };
}

function sameBlob(a: BlobShape, b: BlobShape): boolean {
  if (
    !Object.is(a.centroid.x, b.centroid.x) || !Object.is(a.centroid.y, b.centroid.y) || !Object.is(a.area, b.area) ||
    !Object.is(a.diameter, b.diameter) || !Object.is(a.bbox.minX, b.bbox.minX) || !Object.is(a.bbox.minY, b.bbox.minY) ||
    !Object.is(a.bbox.maxX, b.bbox.maxX) || !Object.is(a.bbox.maxY, b.bbox.maxY)
  ) {
    return false;
  }
  if (!a.members || !b.members) return !a.members && !b.members;
  return a.members.length === b.members.length && a.members.every((m, i) => m === b.members![i]);
}

/**
 * A blob list the wasm answered, with every blob it passed through untouched replaced by the caller's own object
 * (which may carry fields of its own), as the TypeScript returns them. A joined blob equals no input: its area is
 * the sum of two or more.
 */
export function withOriginals<B extends BlobShape>(out: BlobShape[], inputs: readonly B[]): B[] {
  const claimed = new Set<number>();
  return out.map((b) => {
    const k = inputs.findIndex((input, i) => !claimed.has(i) && sameBlob(b, input));
    if (k < 0) return b as B;
    claimed.add(k);
    return inputs[k]!;
  });
}

/** The host's time zone, as the wasm's Zone: minutes east of UTC in effect at a UTC instant. */
export const hostZone = { offset: (ms: number): number => -new Date(ms).getTimezoneOffset() };

/** An axes object as the wasm's Axes2: its pixelToData and, when it has one, its dataToPixel. */
export function axes2(axes: {
  pixelToData(x: number, y: number): number[];
  dataToPixel?(x: number, y: number): { x: number; y: number };
}): { toData(x: number, y: number): Float64Array; toPixel(x: number, y: number): Float64Array } {
  return {
    toData: (x, y) => Float64Array.from(axes.pixelToData(x, y), (v) => v ?? NaN),
    toPixel: (x, y) => {
      const p = axes.dataToPixel!(x, y);
      return new Float64Array([p.x, p.y]);
    },
  };
}
