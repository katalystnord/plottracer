/**
 * algorithms/histogram.ts with its work done by plottracer-core (algorithms::histogram). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { BinCorner, HistogramBin } from '../../../algorithms/histogram';
import * as w from './wasm';

export type { BinCorner, HistogramBin } from '../../../algorithms/histogram';

function binOf(r: ArrayLike<number>, o: number): HistogramBin {
  const bin: HistogramBin = { binStart: r[o]!, binEnd: r[o + 1]!, value: r[o + 2]! };
  if (!Number.isNaN(r[o + 3]!)) bin.valueErr = r[o + 3]!;
  return bin;
}

export function binFromCorners(a: BinCorner, b: BinCorner): HistogramBin {
  return binOf(w.binFromCorners(a.x, a.y, b.x, b.y), 0);
}

export function binsFromCorners(tuples: readonly (readonly (BinCorner | null)[])[]): (HistogramBin | null)[] {
  const corners = new Float64Array(tuples.length * 4);
  const present = new Uint8Array(tuples.length);
  tuples.forEach(([a, b], i) => {
    if (a != null) {
      corners[4 * i] = a.x;
      corners[4 * i + 1] = a.y;
      present[i] |= 1;
    }
    if (b != null) {
      corners[4 * i + 2] = b.x;
      corners[4 * i + 3] = b.y;
      present[i] |= 2;
    }
  });
  const r = w.binsFromCorners(corners, present);
  const out: (HistogramBin | null)[] = [];
  for (let i = 0; i < tuples.length; i++) out.push(r[5 * i] === 1 ? binOf(r, 5 * i + 1) : null);
  return out;
}
