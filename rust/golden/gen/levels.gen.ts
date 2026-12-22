import { test } from 'vitest';
import { inferLevels, inferLevelsInScale, type LevelInput } from '../../../algorithms/findLines/levels';
import type { Pt } from '../../../algorithms/findLines/geom';
import { Golden, rng } from './_golden';

/** Concentric circles, radius r0 + gap k (contour lines of a cone), as the unit tests draw them; optionally squashed
 * and rounded to the pixel, as found lines are. */
function rings(n: number, r0 = 30, gap = 20, sq = 1, step = 1, px = false): Pt[][] {
  return [...Array(n).keys()].map((k) => {
    const r = r0 + gap * k;
    return [...Array(Math.floor(361 / step)).keys()].map((i) => {
      const a = i * step;
      const p: Pt = [200 + r * Math.cos((a * Math.PI) / 180), 200 + sq * r * Math.sin((a * Math.PI) / 180)];
      return px ? [Math.round(p[0]), Math.round(p[1])] as Pt : p;
    });
  });
}
/** Parallel wavy lines across the plot. */
function waves(n: number, gap: number, amp: number): Pt[][] {
  return [...Array(n).keys()].map((k) => [...Array(380).keys()].map((x) => [x + 10, 30 + gap * k + amp * Math.sin(x / 40)] as Pt));
}

test('golden: algorithms/find_lines/levels', () => {
  const g = new Golden('levels');
  const r = rng(29);
  const run = (L: Pt[][], reads: (number | null)[], log: boolean | null, min = 3) => {
    const lines: LevelInput[] = L.map((points, k) => ({ points, read: reads[k] ?? null }));
    if (log === null) g.add('inferLevels', [lines, 400, 400, min], () => inferLevels(lines, 400, 400, min));
    else g.add('inferLevelsInScale', [lines, 400, 400, log, min], () => inferLevelsInScale(lines, 400, 400, log, min));
  };
  // the unit tests' cases
  const R5 = rings(5);
  for (const reads of [[10, 20, null, 40, 50], [10, 20, 30, null, null], [1, 2, 5, 10, null], [10, 20, 80, 40, 50]]) run(R5, reads, null);
  run(R5, [1, 10, null, 1000, 10000], true);
  run(R5, [1, 10, null, 1000, 10000], false);
  run(R5, [0, 10, null, 1000, 10000], true);
  run(R5, [-5, 10, null, 1000, 10000], true);
  run(R5, [1, 10, null, null, 10000], true);
  run(R5, [0.1, 0.2, null, 0.4, 0.5], null);
  run(R5, [0.1, 0.3, null, 0.4, 0.5], true);
  // seeded: rings and waves, steps of many sizes, gaps in the reads, misreads, logs
  for (let i = 0; i < 56; i++) {
    const n = 2 + Math.floor(r() * 7);
    const L = i % 2 === 0
      ? rings(n, 20 + r() * 20, 12 + r() * 20, 0.6 + r() * 0.4, 1 + Math.floor(r() * 3), r() < 0.5)
      : waves(n, 18 + r() * 25, r() * 20);
    const step = [1, 2, 5, 0.1, 0.25, 10, 3][Math.floor(r() * 7)]!;
    const base = Math.floor(r() * 10) * step - (r() < 0.2 ? 20 * step : 0);
    const log = r() < 0.3;
    const reads = L.map((_, k) => {
      if (r() < 0.35) return null;
      let v = log ? 10 ** (k - 2) : base + k * step;
      if (r() < 0.12) v = v * (1 + Math.floor(r() * 3)) + step * Math.floor(r() * 4);
      return v;
    });
    run(L, reads, i % 3 === 0 ? null : log, 1 + Math.floor(r() * 4));
  }
  g.write();
});
