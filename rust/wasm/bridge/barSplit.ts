/**
 * algorithms/barSplit.ts with its work done by plottracer-core (algorithms::bar_split). Same exports and types;
 * the rustSwap plugin puts this file in the module's place.
 */
import type { ExpectationReport, RunColumn, SplitOptions, SplitPiece, SplitReport } from '../../../algorithms/barSplit';
import * as w from './wasm';

export type { ExpectationReport, RunColumn, SplitOptions, SplitPiece, SplitReport } from '../../../algorithms/barSplit';

function columnsOut(r: ArrayLike<number>): RunColumn[] {
  const out: RunColumn[] = [];
  for (let o = 0; o < r.length; o += 3) out.push({ at: r[o]!, min: r[o + 1]!, max: r[o + 2]! });
  return out;
}

export function splitRunAtDividers(columns: readonly RunColumn[], dividers: readonly number[], options: SplitOptions = {}): SplitReport {
  const cols = new Float64Array(columns.length * 3);
  columns.forEach((c, i) => cols.set([c.at, c.min, c.max], i * 3));
  const r = w.splitRunAtDividers(cols, Float64Array.from(dividers), options.minColumns ?? NaN);
  const pieces: SplitPiece[] = [];
  let o = 1;
  for (let k = 0; k < r[0]!; k++, o += 9) {
    pieces.push({
      from: r[o]!,
      to: r[o + 1]!,
      atFrom: r[o + 2]!,
      atTo: r[o + 3]!,
      min: (r[o + 4] === 1 ? r[o + 5]! : undefined) as number,
      max: (r[o + 6] === 1 ? r[o + 7]! : undefined) as number,
      columns: r[o + 8]!,
    });
  }
  return { pieces, emptyBands: Array.from(r.subarray(o)) };
}

export function reconcileWithExpected(
  report: { pieces: readonly unknown[]; emptyBands: readonly number[] },
  expected: number,
): ExpectationReport {
  const r = w.reconcileWithExpected(report.pieces.length, Uint32Array.from(report.emptyBands), expected);
  return { expected: r[0]!, found: r[1]!, complete: r[2] === 1, emptyBands: Array.from(r.subarray(3)) };
}

export function runColumnsFromMembers(members: Int32Array | readonly number[], width: number, categoryAxis: 'x' | 'y'): RunColumn[] {
  return columnsOut(w.runColumnsFromMembers(Int32Array.from(members), width, categoryAxis));
}
