/**
 * algorithms/detectedBars.ts with its work done by plottracer-core (algorithms::detected_bars). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { BarBox, DetectedBarProposal } from '../../../algorithms/detectedBars';
import * as w from './wasm';

export type { BarBox, DetectedBarProposal } from '../../../algorithms/detectedBars';
export { DETECTED_BAR_SCORE, OWN_COLOUR, OWN_INK, SAME_BAR } from '../../../algorithms/detectedBars';

const boxOf = (x0: number, y0: number, x1: number, y1: number): BarBox => ({ start: { x: x0, y: y0 }, end: { x: x1, y: y1 } });

export function withDetectedBars<B extends BarBox>(
  boxes: readonly B[],
  detected: readonly DetectedBarProposal[],
  belongs: (b: BarBox) => boolean,
  inDataArea: (b: BarBox) => boolean,
  make: (b: BarBox) => B,
): B[] {
  const d = new Float64Array(detected.length * 5);
  detected.forEach((p, i) => d.set([p.x0, p.y0, p.x1, p.y1, p.score], i * 5));
  const r = w.withDetectedBars(
    boxes.length,
    d,
    { test: (x0: number, y0: number, x1: number, y1: number) => belongs(boxOf(x0, y0, x1, y1)) },
    { test: (x0: number, y0: number, x1: number, y1: number) => inDataArea(boxOf(x0, y0, x1, y1)) },
  );
  if (!r) return [...boxes];
  const kept: BarBox[] = [];
  for (let o = 0; o < r.length; o += 4) kept.push(boxOf(r[o]!, r[o + 1]!, r[o + 2]!, r[o + 3]!));
  return kept.map(make);
}
