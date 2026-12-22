/**
 * algorithms/errorExtent.ts with its work done by plottracer-core (algorithms::error_extent). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import { ERROR_ROLES, type ErrorBarPoint, type ErrorRole } from '../../../algorithms/errorBar';
import type { ErrorDeltas } from '../../../algorithms/errorExtent';
import { barsIn, barsOut, tuplesIn } from './marshal';
import * as w from './wasm';

export type { ErrorDeltas } from '../../../algorithms/errorExtent';

export const ERROR_EXTENT_SLOTS: readonly string[] = w.errorExtentSlots();

const names = (s: readonly string[]): string[] => [...s];

export function ownSlotCount(slotNames: readonly string[]): number {
  return w.ownSlotCount(names(slotNames));
}

export function errorGroupCount(slotNames: readonly string[]): number {
  return w.errorGroupCount(names(slotNames));
}

export function hasErrorSlots(slotNames: readonly string[]): boolean {
  return w.hasErrorSlots(names(slotNames));
}

export function slotForRole(role: ErrorRole, slotNames: readonly string[] = ERROR_EXTENT_SLOTS, valueIndex: number = 0): number {
  return w.slotForRole(role, names(slotNames), valueIndex);
}

export function roleForSlot(
  slot: number,
  slotNames: readonly string[] = ERROR_EXTENT_SLOTS,
): { role: ErrorRole; valueIndex: number } | null {
  const r = w.roleForSlot(slot, names(slotNames));
  return r.length === 2 ? { role: ERROR_ROLES[r[0]!]!, valueIndex: r[1]! } : null;
}

export function ownSlotNames(slotNames: readonly string[]): string[] {
  return w.ownSlotNames(names(slotNames));
}

export function errorTailNames(slotNames: readonly string[]): string[] {
  return w.errorTailNames(names(slotNames));
}

export function errorSlotNames(base: string, ownSlots: readonly string[] = ['Value'], groupLabels: readonly string[] = ['']): string[] {
  return w.errorSlotNames(base, names(ownSlots), names(groupLabels));
}

export function errorBarsFromTuples(
  tuples: readonly (readonly (number | null)[])[],
  pointAt: (pixelIndex: number) => { x: number; y: number } | null,
  slotNames: readonly string[] = ERROR_EXTENT_SLOTS,
): ErrorBarPoint[] {
  const { lengths, entries } = tuplesIn(tuples);
  const lookup = {
    at: (i: number) => {
      const p = pointAt(i);
      return p ? new Float64Array([p.x, p.y]) : new Float64Array(0);
    },
  };
  return barsOut(w.errorBarsFromTuples(lengths, entries, lookup, names(slotNames)));
}

const DELTA_FIELDS = ['yUpper', 'yLower', 'xLeft', 'xRight'] as const;

export function deltasFromBar(bar: ErrorBarPoint): ErrorDeltas {
  const r = w.deltasFromBar(barsIn([bar]));
  const out: ErrorDeltas = {};
  DELTA_FIELDS.forEach((f, k) => {
    if (r[4]! & (1 << k)) out[f] = r[k]!;
  });
  return out;
}
