/**
 * algorithms/spiderTrace.ts with its work done by plottracer-core (algorithms::spider_trace). Same exports and
 * types; the rustSwap plugin puts this file in the module's place.
 */
import type { SpiderTraceOptions, SpokeCandidate, SpokeRay, SpokeRun } from '../../../algorithms/spiderTrace';
import * as w from './wasm';

export type { SpiderTraceOptions, SpokeCandidate, SpokeRay, SpokeRun } from '../../../algorithms/spiderTrace';

const REASONS = [null, 'none-found', 'ambiguous', 'clipped'] as const;

export function traceSpiderAlongSpokes(
  mask: Uint8Array,
  width: number,
  height: number,
  origin: { x: number; y: number },
  spokes: readonly SpokeRay[],
  options: SpiderTraceOptions = {},
): SpokeCandidate[] {
  const rays = new Float64Array(spokes.length * 3);
  spokes.forEach((s, i) => rays.set([s.ux, s.uy, s.lengthPx], i * 3));
  const opts = new Float64Array([
    options.overshoot ?? NaN,
    options.step ?? NaN,
    options.minRunPx ?? NaN,
    options.ignoreCentrePx ?? NaN,
    options.crossingMaxFraction ?? NaN,
  ]);
  const r = w.traceSpiderAlongSpokes(mask, width, height, origin.x, origin.y, rays, opts);
  const out: SpokeCandidate[] = [];
  let o = 0;
  while (o < r.length) {
    const index = r[o]!;
    const atPx = Number.isNaN(r[o + 1]!) ? null : r[o + 1]!;
    const reason = REASONS[r[o + 2]!]!;
    const n = r[o + 3]!;
    o += 4;
    const runs: SpokeRun[] = [];
    for (let k = 0; k < n; k++, o += 3) runs.push({ fromPx: r[o]!, toPx: r[o + 1]!, atPx: r[o + 2]! });
    out.push({ index, runs, atPx, reason });
  }
  return out;
}
