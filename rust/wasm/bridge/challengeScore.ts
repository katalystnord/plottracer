/**
 * algorithms/challengeScore.ts with its work done by plottracer-core (algorithms::challenge_score). Same exports
 * and types; the rustSwap plugin puts this file in the module's place.
 */
import type { AxisRanges, Pt, RoundScore, ScoreFamily } from '../../../algorithms/challengeScore';
import { flatPoints, listsIn } from './marshal';
import * as w from './wasm';

export type { AxisRanges, Pt, RoundBreakdown, RoundScore, ScoreFamily } from '../../../algorithms/challengeScore';
export {
  COVERAGE_PENALTY_S,
  ERROR_SECONDS_PER_UNIT,
  EXTRA_POINT_S,
  EXTRA_SERIES_S,
  MISS_POINT_S,
  MISS_SERIES_S,
  SCATTER_MATCH_THRESHOLD,
} from '../../../algorithms/challengeScore';

function scoreOf(r: ArrayLike<number>): RoundScore {
  return {
    rawSeconds: r[0]!,
    penaltySeconds: r[1]!,
    adjustedSeconds: r[2]!,
    breakdown: {
      matchedCount: r[3]!,
      misses: r[4]!,
      extras: r[5]!,
      meanErrorFrac: r[6]!,
      errorSeconds: r[7]!,
      coverageSeconds: r[8]!,
      missSeconds: r[9]!,
      extraSeconds: r[10]!,
    },
  };
}

export function interpY(sortedByX: readonly Pt[], x: number): number | null {
  const r = w.interpY(flatPoints(sortedByX), x);
  return r.length === 1 ? r[0]! : null;
}

export function scoreRound(
  family: ScoreFamily,
  userSeries: readonly Pt[][],
  truthSeries: readonly Pt[][],
  ranges: AxisRanges,
  rawSeconds: number,
): RoundScore {
  const u = listsIn(userSeries);
  const t = listsIn(truthSeries);
  return scoreOf(w.scoreRound(family, u.counts, flatPoints(u.items), t.counts, flatPoints(t.items), ranges.xRange, ranges.yRange, rawSeconds));
}

export function scoreOrderedRound(userItems: readonly number[][], truthItems: readonly number[][], valueRange: number, rawSeconds: number): RoundScore {
  const u = listsIn(userItems);
  const t = listsIn(truthItems);
  return scoreOf(w.scoreOrderedRound(u.counts, Float64Array.from(u.items), t.counts, Float64Array.from(t.items), valueRange, rawSeconds));
}
