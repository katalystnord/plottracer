/**
 * core/heatmapGrid.ts with its work done by plottracer-core (model::heatmap_grid). Same exports and types; the
 * rustSwap plugin puts this file in the module's place.
 */
import type { GridRefusal, HeatmapCell, SpanMap } from '../../../core/heatmapGrid';
import * as w from './wasm';

export type { GridRefusal, HeatmapCell, SpanMap } from '../../../core/heatmapGrid';

const arr = (r: Float64Array | undefined): number[] | null => (r ? Array.from(r) : null);
const f64 = (v: readonly number[]): Float64Array => Float64Array.from(v);

export function isPositionOnKey(t: number): boolean {
  return w.isPositionOnKey(t);
}

export function checkDividers(values: readonly number[]): { dividers: number[]; reason: null } | { dividers: null; reason: GridRefusal } {
  const r = w.checkDividers(f64(values));
  const d = r.dividers;
  const reason = r.reason as GridRefusal | undefined;
  r.free();
  return d ? { dividers: Array.from(d), reason: null } : { dividers: null, reason: reason! };
}

export function equalDividers(from: number, to: number, count: number): number[] | null {
  return arr(w.equalDividers(from, to, count));
}

export function moveDivider(dividers: readonly number[], index: number, value: number): number[] | null {
  return arr(w.moveDivider(f64(dividers), index, value));
}

export function insertDivider(dividers: readonly number[], value: number): number[] | null {
  return arr(w.insertDivider(f64(dividers), value));
}

export function removeDivider(dividers: readonly number[], index: number): number[] | null {
  return arr(w.removeDivider(f64(dividers), index));
}

export function cellsOf(xDividers: readonly number[], yDividers: readonly number[]): HeatmapCell[] | null {
  const r = w.cellsOf(f64(xDividers), f64(yDividers));
  if (!r) return null;
  const out: HeatmapCell[] = [];
  for (let o = 0; o < r.length; o += 6) out.push({ col: r[o]!, row: r[o + 1]!, xMin: r[o + 2]!, xMax: r[o + 3]!, yMin: r[o + 4]!, yMax: r[o + 5]! });
  return out;
}

export function cellIndexAt(xDividers: readonly number[], yDividers: readonly number[], x: number, y: number): { col: number; row: number } | null {
  const r = w.cellIndexAt(f64(xDividers), f64(yDividers), x, y);
  return r.length === 2 ? { col: r[0]!, row: r[1]! } : null;
}

export function gridParamsFrom(dividers: readonly number[], v1: number, v2: number, map?: SpanMap): number[] | null {
  return arr(w.gridParamsFrom(f64(dividers), v1, v2, map));
}

export function dividersFromParams(params: readonly number[], v1: number, v2: number, map?: SpanMap): number[] | null {
  return arr(w.dividersFromParams(f64(params), v1, v2, map));
}
