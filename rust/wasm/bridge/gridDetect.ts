/**
 * algorithms/gridDetect.ts with its work done by plottracer-core (algorithms::grid_detect). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { DetectDividersOptions, DetectDividersResult, DividerCandidate, PlotBox } from '../../../algorithms/gridDetect';
import { bytesOf, flatPoints } from './marshal';
import * as w from './wasm';

export type { DetectDividersOptions, DetectDividersResult, DividerCandidate, PlotBox } from '../../../algorithms/gridDetect';

function candidatesIn(c: readonly DividerCandidate[]): Float64Array {
  const out = new Float64Array(c.length * 2);
  c.forEach((d, i) => out.set([d.position, d.strength], i * 2));
  return out;
}

export function detectDividers(
  src: Uint8ClampedArray | Uint8Array,
  width: number,
  height: number,
  box: PlotBox,
  axis: 'x' | 'y',
  options: DetectDividersOptions = {},
): DetectDividersResult {
  const opts = new Float64Array([options.crossSamples ?? NaN, options.mergeWithin ?? NaN, options.minStrength ?? NaN]);
  const r = w.detectDividers(bytesOf(src), width, height, flatPoints(box), axis, opts);
  const c = r.candidates;
  const candidates: DividerCandidate[] = [];
  for (let i = 0; i < c.length; i += 2) candidates.push({ position: c[i]!, strength: c[i + 1]! });
  const out = { candidates, profile: Array.from(r.profile) };
  r.free();
  return out;
}

export function reconcileWithCount(
  candidates: readonly DividerCandidate[],
  expectedCells: number,
): { agrees: boolean; found: number; expected: number; missing: number } {
  const [agrees, found, expected, missing] = w.reconcileWithCount(candidatesIn(candidates), expectedCells);
  return { agrees: agrees === 1, found: found!, expected: expected!, missing: missing! };
}

export function proposeDividers(candidates: readonly DividerCandidate[], expectedCells: number): number[] | null {
  const r = w.proposeDividers(candidatesIn(candidates), expectedCells);
  return r ? Array.from(r) : null;
}

export function proposeAllDividers(candidates: readonly DividerCandidate[]): number[] {
  return Array.from(w.proposeAllDividers(candidatesIn(candidates)));
}
