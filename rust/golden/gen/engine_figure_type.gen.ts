import { test } from 'vitest';
import { suggestGraphType } from '../../../engine/figureType';
import { Golden, rng } from './_golden';

test('golden: engine/figure_type', () => {
  const g = new Golden('engine_figure_type');
  const r = rng(301);
  for (let i = 0; i < 400; i++) {
    const own = [0, 0, 0].map(() => (r() - 0.5) * 16);
    if (r() < 0.2) own[Math.floor(r() * 3)] += 10;
    const doc = Array.from({ length: 26 }, () => (r() - 0.5) * 12);
    if (r() < 0.5) doc[[4, 5, 25, 13, 12, 21][Math.floor(r() * 6)]!] += 8 + r() * 6;
    g.add('suggestGraphType', [own, doc], () => suggestGraphType(own, doc));
  }
  const odd: [number[], number[]][] = [
    [[0, 0, 0], Array(26).fill(0)],
    [[1000, -1000, -1000], Array(26).fill(-1000)],
    [[0, 50, 0], Array(26).fill(0)],
    [[5, 0, 0], [...Array(25).fill(-30), 30]],
    [[0, 0], Array(26).fill(1)],
    [[0, 0, 0], [1, 2, 3]],
    [[0, 0, 0], [...Array(26).fill(0), 50]],
    [[0, 0, 0], []],
    [[NaN, 0, 0], Array(26).fill(0)],
    [[Infinity, 0, 0], Array(26).fill(0)],
  ];
  for (const [own, doc] of odd) g.add('suggestGraphType', [own, doc], () => suggestGraphType(own, doc));
  g.write();
});
